//! The job that asks an AI model for the concept of each label. Its labels are
//! frozen in one row per batch, which is deleted once the batch settles. A
//! label's number is its place in the row, and a settled label is left empty.

use super::{PLACEMENTS, Placement, read_placements};
use crate::{
    Failure, Jobs,
    analysis::FailureCause,
    browse::visible,
    neo4j::{Store, Transaction},
    tasks::running,
    themes, writes,
};
use agr_domain::{
    ai::Task,
    concepts::{self, BATCH, Label, PROMPT, Work, excerpt},
    import::Account,
    jobs::{
        AnalysisProgress, Claim, Job, JobStore, Kind, Payload, Request, StoreError,
        tasks::{ATTEMPTS, Attempt, Lease, Settlement, fence},
    },
    themes::Kind as Findings,
};
use serde_json::{Value, json};
use std::time::Duration;

/// Rows written in one statement.
const ROWS: usize = 5000;
const READ: Duration = Duration::from_secs(30);

fn batch(lease: &Lease) -> Result<u64, Failure> {
    let number = lease.task.item.strip_prefix("labels:");
    number
        .and_then(|number| number.parse().ok())
        .ok_or(Failure::Protocol)
}

/// What a job with this choice would place now.
fn work(store: &Store<'_>, choices: &[bool]) -> Result<Vec<Work>, Failure> {
    let read = |statement: &str, params| {
        store.select_up_to(themes::RESPONSE_LIMIT, statement, params, READ)
    };
    let labels = format!(
        "{} WITH label, count(DISTINCT m) AS items WHERE label IS NOT NULL
         RETURN label ORDER BY items DESC, label",
        themes::members(None)
    );
    let mut params = themes::params(None, Findings::All);
    params["historical"] = json!(false);
    let labels = read(&labels, params)?
        .into_iter()
        .map(|row| row[0].as_str().map(str::to_owned).ok_or(Failure::Protocol))
        .collect::<Result<Vec<_>, _>>()?;
    let placements = read_placements(&read(PLACEMENTS, json!({}))?)?;
    Ok(choices
        .iter()
        .map(|all| concepts::work(labels.clone(), &placements, *all))
        .collect())
}

/// Fix the labels of a job when it first runs, and copy what is already known.
// shortcut: one transaction copies every new form of a placed word. Copy in
// parts if a library has more of those than Neo4j can write at once.
pub(crate) fn freeze(
    store: &Store<'_>,
    tx: &Transaction<'_>,
    job: &mut Job,
) -> Result<(), Failure> {
    let Payload::Concepts { all, .. } = job.payload else {
        return Ok(());
    };
    if job.analysis.is_some() {
        return Ok(());
    }
    // The caller holds the library's write lock, so nothing moves in between.
    let Work { known, ask } = work(store, &[all])?.pop().ok_or(Failure::Protocol)?;
    for rows in known.chunks(ROWS) {
        let rows: Vec<_> = rows
            .iter()
            .map(|(label, Placement { concept, owner })| {
                json!({"label": label, "concept": concept, "origin": if *owner { "owner" } else { "ai" }})
            })
            .collect();
        tx.run(
            "UNWIND $rows AS row
             MERGE (p:AGRConceptLabel {label: row.label})
             SET p.concept = row.concept, p.origin = row.origin
             REMOVE p.attempt, p.prompt_version",
            json!({"rows": rows}),
        )?;
    }
    if !known.is_empty() {
        writes::advance_visible(tx)?;
    }
    let batches: Vec<_> = ask
        .chunks(BATCH)
        .enumerate()
        .map(|(at, labels)| json!({"batch": at + 1, "labels": labels}))
        .collect();
    for rows in batches.chunks(ROWS / BATCH) {
        tx.run(
            "UNWIND $rows AS row
             CREATE (:AGRConceptWork {job_id: $job, batch: row.batch, labels: row.labels})",
            json!({"job": job.id, "rows": rows}),
        )?;
    }
    let progress = AnalysisProgress {
        total: (known.len() + ask.len()) as u64,
        succeeded: known.len() as u64,
        ..AnalysisProgress::default()
    };
    tx.run(
        "MATCH (j:AGRJob {id: $job})
         SET j.analysis_total = $total, j.analysis_succeeded = $known,
             j.concept_batches = $batches, j.concept_batch = 0",
        json!({"job": job.id, "total": progress.total, "known": progress.succeeded,
            "batches": ask.len().div_ceil(BATCH)}),
    )?;
    job.analysis = Some(progress);
    Ok(())
}

/// Plan one batch at a time, so this job never sends two at once and stops
/// planning while a batch waits.
pub(crate) fn plan_page(tx: &Transaction<'_>, claim: &Claim) -> Result<(), Failure> {
    tx.run(
        "MATCH (j:AGRJob {id: $job})
         WHERE j.concept_batch < j.concept_batches AND NOT EXISTS {
             MATCH (t:AGRTask {job_id: $job}) WHERE t.state IN ['ready', 'leased', 'waiting']
         }
         SET j.concept_batch = j.concept_batch + 1
         WITH 'labels:' + toString(j.concept_batch) AS item
         MERGE (t:AGRTask {key: $job + '|' + item + '|' + $category})
         ON CREATE SET t.job_id = $job, t.item = item, t.category = $category, t.state = 'ready', t.attempts = 0",
        json!({"job": claim.job_id, "category": Task::PlaceConcepts.id()}),
    )?;
    Ok(())
}

/// A batch to send.
pub struct Batch {
    pub prompt: String,
    pub numbers: Vec<usize>,
    /// Every item that the prompt quotes or takes a label from.
    pub media: Vec<String>,
    pub repair: bool,
}

/// Count labels of a batch in `counter`, and empty their places.
fn settle(
    tx: &Transaction<'_>,
    job: &str,
    batch: u64,
    counter: &str,
    numbers: &Value,
) -> Result<(), Failure> {
    tx.run(
        &format!(
            "MATCH (j:AGRJob {{id: $job}}), (w:AGRConceptWork {{job_id: $job, batch: $batch}})
             SET j.{counter} = coalesce(j.{counter}, 0) + size($numbers),
                 w.labels = [at IN range(1, size(w.labels)) |
                     CASE WHEN at IN $numbers THEN '' ELSE w.labels[at - 1] END]"
        ),
        json!({"job": job, "batch": batch, "numbers": numbers}),
    )?;
    Ok(())
}

/// Delete the batch, and count the labels that are left in `counter`.
fn close(tx: &Transaction<'_>, job: &str, batch: u64, counter: &str) -> Result<(), Failure> {
    tx.run(
        &format!(
            "MATCH (j:AGRJob {{id: $job}}), (w:AGRConceptWork {{job_id: $job, batch: $batch}})
             SET j.{counter} = coalesce(j.{counter}, 0) + size([label IN w.labels WHERE label <> ''])
             DELETE w"
        ),
        json!({"job": job, "batch": batch}),
    )?;
    Ok(())
}

fn done(tx: &Transaction<'_>, lease: &Lease, state: &str) -> Result<(), Failure> {
    tx.run(
        "MATCH (t:AGRTask {key: $key}) SET t.state = $state REMOVE t.lease, t.wait, t.analysis_feedback, t.concept_media
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result, a.analysis_inputs",
        json!({"key": lease.task.key(), "state": state}),
    )?;
    Ok(())
}

impl Jobs {
    /// What setup shows for each choice of labels.
    pub fn concepts_estimate(&self) -> Result<Value, Failure> {
        let works = work(&self.0.store(), &[false, true])?;
        let show = |work: &Work| {
            json!({"labels": work.known.len() + work.ask.len(), "known": work.known.len(),
                "calls": work.ask.len().div_ceil(BATCH)})
        };
        Ok(json!({"waiting": show(&works[0]), "all": show(&works[1]),
            "metered": self.0.ai.as_ref().and_then(|service| service.concepts_metered())}))
    }

    pub fn concepts_request(
        &self,
        all: bool,
        id: String,
        limit: u32,
    ) -> Result<Request, StoreError> {
        let account = Account {
            key: String::new(),
            address: String::new(),
        };
        // Recover a committed start even if its labels changed.
        let payload = match self.job(&id)? {
            Some(job) if job.payload.kind() == Kind::Concepts => job.payload,
            Some(_) => return Err(StoreError::Rejected),
            None => {
                let works = work(&self.0.store(), &[all])?;
                let calls = works[0].ask.len().div_ceil(BATCH) as u64;
                Payload::Concepts {
                    all,
                    estimated_labels: (works[0].known.len() + works[0].ask.len()) as u64,
                    estimated_calls: calls,
                }
            }
        };
        Ok(Request {
            id,
            account,
            payload,
            limit,
        })
    }

    /// The labels of a leased batch that still need a concept, each with the
    /// saved text that its first current finding quotes. `None` once the batch
    /// is settled because no label is left.
    pub fn concepts_input(&self, lease: &Lease) -> Result<Option<Batch>, StoreError> {
        let number = batch(lease)?;
        let job = &lease.task.job_id;
        self.write(|tx| {
            running(tx, job, lease.generation)?;
            let mut params = themes::params(None, Findings::All);
            params["historical"] = json!(false);
            params["job"] = json!(job);
            params["batch"] = json!(number);
            params["task"] = json!(lease.task.key());
            // The lowest IDs make a retry send the same text.
            let rows = tx.run(
                &format!(
                    "MATCH (w:AGRConceptWork {{job_id: $job, batch: $batch}})
                     UNWIND range(1, size(w.labels)) AS number
                     WITH number, w.labels[number - 1] AS label ORDER BY number
                     WHERE label <> ''
                     RETURN number, EXISTS {{ MATCH (:AGRConceptLabel {{label: label, origin: 'owner'}}) }},
                         head(COLLECT {{
                             MATCH (v:AGRClaimValue {{label: label}})<-[:AGR_CLAIM_VALUE]-(c:AGRClaim {{effective: true}})
                                 -[:AGR_CLAIM_OF]->(m:AGRMedia)
                             WHERE {} AND {}
                             WITH m, c, v ORDER BY m.id, c.id LIMIT 1
                             RETURN {{media: m.id, text: coalesce(v.owner_name, v.text), kind: v.kind,
                                 quoted: head(COLLECT {{
                                     MATCH (c)-[cite:AGR_CITES]->(source:AGRMedia), (g:AGRGeneratedText {{id: cite.version}})
                                     WHERE NOT coalesce(source.historical, false)
                                     WITH source, cite, g ORDER BY source.id, cite.version, cite.start LIMIT 1
                                     RETURN {{media: source.id, quote: cite.quote, text: g.text}}
                                 }})}}
                         }}),
                         head(COLLECT {{ MATCH (t:AGRTask {{key: $task}}) RETURN t.analysis_feedback }})",
                    themes::FINDING,
                    visible("m")
                ),
                params,
            )?;
            let (mut labels, mut media, mut gone) = (vec![], vec![], vec![]);
            for row in &rows {
                let number = row[0].as_u64().ok_or(Failure::Protocol)? as usize;
                let found = &row[2];
                if row[1] == true || found.is_null() {
                    gone.push(number);
                    continue;
                }
                let text = |value: &Value| value.as_str().map(str::to_owned);
                let quoted = &found["quoted"];
                media.extend(text(&found["media"]));
                media.extend(text(&quoted["media"]));
                labels.push(Label {
                    number,
                    text: text(&found["text"]).ok_or(Failure::Protocol)?,
                    kind: text(&found["kind"]).ok_or(Failure::Protocol)?,
                    excerpt: quoted["text"]
                        .as_str()
                        .map(|text| excerpt(text, quoted["quote"].as_str().unwrap_or_default())),
                });
            }
            settle(tx, job, number, "analysis_skipped", &json!(gone))?;
            if labels.is_empty() {
                close(tx, job, number, "analysis_skipped")?;
                done(tx, lease, "done")?;
                return Ok(None);
            }
            media.sort_unstable();
            media.dedup();
            tx.run(
                "MATCH (t:AGRTask {key: $key}) SET t.concept_media = $media",
                json!({"key": lease.task.key(), "media": media}),
            )?;
            let problems: Option<Vec<String>> = rows[0][3]
                .as_str()
                .and_then(|problems| serde_json::from_str(problems).ok());
            Ok(Some(Batch {
                prompt: concepts::prompt(&labels, problems.as_deref()),
                numbers: labels.iter().map(|label| label.number).collect(),
                media,
                repair: problems.is_some(),
            }))
        })
    }
}

/// Whether every item that the prepared request quotes is still in the library.
/// If not, the batch is ready to be prepared again without it.
pub(crate) fn current(tx: &Transaction<'_>, lease: &Lease) -> Result<bool, Failure> {
    let stale = tx.run(
        "MATCH (t:AGRTask {key: $key})
         WHERE any(id IN t.concept_media WHERE NOT EXISTS { MATCH (:AGRMedia {id: id}) })
         SET t.state = 'ready' REMOVE t.lease, t.concept_media
         RETURN t.key",
        json!({"key": lease.task.key()}),
    )?;
    Ok(stale.is_empty())
}

/// Name the items behind a settled reply, so that removing one drops it.
pub(crate) fn retain(
    tx: &Transaction<'_>,
    attempt: &Attempt,
    result: &str,
) -> Result<bool, Failure> {
    let answer: Value = serde_json::from_str(result).unwrap_or(Value::Null);
    tx.run(
        "MATCH (a:AGRAttempt {id: $id}) SET a.analysis_inputs = $media",
        json!({"id": attempt.id, "media": answer["media"]}),
    )?;
    Ok(true)
}

/// Whether this attempt was already used, so a replay changes nothing.
pub(crate) fn receipt(tx: &Transaction<'_>, lease: &Lease, attempt: &str) -> Result<bool, Failure> {
    let rows = tx.run(
        "MATCH (a:AGRAttempt {id: $attempt, concepts_used: true, task: $key}) RETURN a.id",
        json!({"attempt": attempt, "key": lease.task.key()}),
    )?;
    Ok(!rows.is_empty())
}

/// Check one reply and save the whole batch, or send it again.
pub(crate) fn publish(
    tx: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
    failure: &mut Option<FailureCause>,
) -> Result<bool, Failure> {
    if attempt.task != lease.task.key()
        || attempt.job_id != job.id
        || attempt.settled != Some(Settlement::Used)
        || attempt.result.is_some() && !fence(job, lease, Some(&lease.revision), attempt)
    {
        return Ok(false);
    }
    tx.run(
        "MATCH (a:AGRAttempt {id: $id}) SET a.concepts_used = true",
        json!({"id": attempt.id}),
    )?;
    let answer: Value = attempt
        .result
        .as_deref()
        .and_then(|result| serde_json::from_str(result).ok())
        .unwrap_or(Value::Null);
    let numbers: Vec<usize> = serde_json::from_value(answer["numbers"].clone()).unwrap_or_default();
    let placed = match concepts::check(answer["reply"].as_str().unwrap_or_default(), &numbers) {
        Ok(placed) if !numbers.is_empty() => placed,
        checked => {
            // `reserve` counted this attempt, so the task's count includes it.
            let rows = tx.run(
                "MATCH (t:AGRTask {key: $key}) RETURN t.attempts",
                json!({"key": lease.task.key()}),
            )?;
            let attempts = rows.first().and_then(|row| row[0].as_u64());
            if attempts.ok_or(Failure::Protocol)? >= u64::from(ATTEMPTS) {
                fail(tx, lease, FailureCause::InvalidResponse)?;
                *failure = Some(FailureCause::InvalidResponse);
                return Ok(true);
            }
            // A removal drops a kept reply, which leaves nothing to repair.
            let problems = checked
                .err()
                .filter(|_| attempt.result.is_some())
                .map(|problems| json!(problems).to_string());
            tx.run(
                "MATCH (t:AGRTask {key: $key})
                 SET t.state = 'ready', t.analysis_feedback = $problems REMOVE t.lease, t.wait
                 WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
                json!({"key": lease.task.key(), "problems": problems}),
            )?;
            return Ok(true);
        }
    };
    let rows: Vec<_> = placed
        .iter()
        .map(|(number, concept)| json!({"number": number, "concept": concept.map(|c| c.id)}))
        .collect();
    let number = batch(lease)?;
    let saved = tx.run(
        "MATCH (w:AGRConceptWork {job_id: $job, batch: $batch})
         UNWIND $rows AS row
         WITH row, w.labels[row.number - 1] AS label
         // The owner may have placed or renamed the label during the call.
         WHERE label <> '' AND EXISTS { MATCH (:AGRClaimValue {label: label}) }
           AND NOT EXISTS { MATCH (:AGRConceptLabel {label: label, origin: 'owner'}) }
         MERGE (p:AGRConceptLabel {label: label})
         SET p.concept = row.concept, p.origin = 'ai', p.attempt = $attempt, p.prompt_version = $version
         RETURN row.number",
        json!({"job": job.id, "batch": number, "rows": rows, "attempt": attempt.id,
            "version": PROMPT.version}),
    )?;
    if !saved.is_empty() {
        writes::advance_visible(tx)?;
    }
    settle(
        tx,
        &job.id,
        number,
        "analysis_succeeded",
        &json!(saved.concat()),
    )?;
    close(tx, &job.id, number, "analysis_skipped")?;
    done(tx, lease, "done")?;
    Ok(true)
}

/// Leave the batch's labels as they were, with one Problem.
pub(crate) fn fail(
    tx: &Transaction<'_>,
    lease: &Lease,
    cause: FailureCause,
) -> Result<(), Failure> {
    tx.run(
        "MERGE (i:AGRIssue {key: $key})
         SET i.code = 'concepts_failed', i.import_id = $job, i.position = $batch, i.analysis_cause = $cause",
        json!({"job": lease.task.job_id, "batch": batch(lease)?, "key": lease.task.key(),
            "cause": cause.codes().1}),
    )?;
    close(tx, &lease.task.job_id, batch(lease)?, "calls_failed")?;
    done(tx, lease, "failed")
}

/// Drop the labels that a canceled job did not reach.
pub(crate) fn cancel(tx: &Transaction<'_>, job: &str) -> Result<(), Failure> {
    tx.run(
        "MATCH (w:AGRConceptWork {job_id: $job}) WHERE w.batch IS NOT NULL DELETE w",
        json!({"job": job}),
    )?;
    Ok(())
}
