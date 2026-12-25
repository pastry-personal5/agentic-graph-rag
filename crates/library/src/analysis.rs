//! Frozen Analyze jobs, evidence reads, and atomic claim publication.

use super::{Failure, Jobs, follow_up, jobs, neo4j::Transaction, web, writes};
use agr_domain::evidence::{self as analysis, Evidence};
use agr_domain::{
    ai::Task,
    import::{Digest, quicktime_capture},
    jobs::{
        AnalysisProgress, Claim, Event, Job, JobStore, Kind, Payload, StoreError,
        tasks::{ATTEMPTS, AiTask, Attempt, Lease, Settlement, TaskState, fence},
    },
};
use serde_json::{Value, json};

mod steps;
pub use steps::Step;

/// What Analyze works on. It never includes historical records.
pub(super) const SCOPE: &str = "NOT coalesce(m.historical,false) AND m.kind IN ['photo', 'video'] AND ($account IS NULL OR EXISTS {
    MATCH (c:AGRCopy {key: m.id + ':' + $account})-[:AGR_COPY_OF]->(m) WHERE NOT coalesce(c.historical,false)
})";
pub(super) const WAITING: &str = "m.current_description_id IS NOT NULL
    AND coalesce(m.analyzed_description_id, '') <> m.current_description_id";
/// The one eligibility rule: a video's current pair must describe its current
/// verified rendition and carry frame-linked observations.
pub(super) const DESCRIBED: &str = "m.current_description_id IS NOT NULL AND (m.kind = 'photo'
    OR (m.described_input = m.photo_input AND EXISTS {
        MATCH (title:AGRGeneratedText {id: m.current_title_id, source_digest: m.photo_input})-[:AGR_TEXT_OF]->(m),
              (d:AGRGeneratedText {id: m.current_description_id, source_digest: m.photo_input})-[:AGR_TEXT_OF]->(m)
        WHERE d.frames > 0 AND d.frames = COUNT {
            MATCH (d)-[:AGR_OBSERVES]->(:AGRVideoFrame {media_id: m.id, rendition: m.photo_input})
        }
    }))";
pub(super) const REVISION: &str = "coalesce(m.photo_input, m.digest, '')";
const PAGE: usize = 64;

pub(super) fn freeze(transaction: &Transaction<'_>, job: &mut Job) -> Result<(), Failure> {
    let Payload::Analyze {
        account_id, all, ..
    } = &job.payload
    else {
        return Ok(());
    };
    if job.analysis.is_some() {
        return Ok(());
    }
    let items = follow_up::described(job.origin.as_ref());
    let parent = job.origin.as_ref().map(|origin| &origin.job_id);
    let rows = transaction.run(
        &format!("{items} WHERE {SCOPE} AND {DESCRIBED}
            AND ($all OR ({WAITING}))
            CREATE (:AGRAnalysisWork {{job_id: $job, item: m.id, position: m.id, revision: {REVISION},
                description: m.current_description_id, title: coalesce(m.current_title_id, ''), state: 'pending'}})
            RETURN count(m)"),
        json!({"job": job.id, "account": account_id, "all": all, "parent": parent}),
    )?;
    let total = number(&rows)?;
    transaction.run(
        "MATCH (j:AGRJob {id: $job})
         SET j.analysis_total = $total, j.analysis_cursor = ''",
        json!({"job": job.id, "total": total}),
    )?;
    job.analysis = Some(AnalysisProgress {
        total,
        ..AnalysisProgress::default()
    });
    Ok(())
}

/// The accounts that setup offers as a scope.
pub(super) fn accounts(store: &super::neo4j::Store<'_>) -> Result<Value, Failure> {
    let rows = store.select(
        "MATCH (a:AGRAccount) WHERE EXISTS { MATCH (:AGRCopy {account_id: a.id}) }
         RETURN a.id, a.address ORDER BY a.address, a.id",
        json!({}),
    )?;
    Ok(rows
        .into_iter()
        .map(|row| json!({"id": row[0], "address": row[1]}))
        .collect())
}

fn number(rows: &[Vec<Value>]) -> Result<u64, Failure> {
    rows.first()
        .and_then(|row| row.first()?.as_u64())
        .ok_or(Failure::Protocol)
}

impl Jobs {
    pub fn analysis_estimate(&self, account: Option<&str>) -> Result<Value, Failure> {
        let store = self.0.store();
        let rows = store.select(
            &format!(
                "MATCH (m:AGRMedia) WHERE {SCOPE}
              RETURN count(m), sum(CASE WHEN {DESCRIBED} THEN 1 ELSE 0 END),
                     sum(CASE WHEN {DESCRIBED} AND {WAITING} THEN 1 ELSE 0 END)"
            ),
            json!({"account": account}),
        )?;
        let row = rows.first().ok_or(Failure::Protocol)?;
        Ok(json!({"photos": row[0], "all": row[1], "waiting": row[2],
            "accounts": accounts(&store)?,
            "metered": self.0.ai.as_ref().and_then(|service| service.analysis_metered())}))
    }

    pub fn analysis_request(
        &self,
        account_id: Option<String>,
        all: bool,
        id: String,
        limit: u32,
    ) -> Result<agr_domain::jobs::Request, StoreError> {
        use agr_domain::{import::Account, jobs::Request};
        // Recover a committed start even if its account or eligibility changed.
        if let Some(job) = self.job(&id)? {
            if job.payload.kind() != Kind::Analyze {
                return Err(StoreError::Rejected);
            }
            return Ok(Request {
                id,
                account: job.account,
                payload: job.payload,
                limit,
            });
        }
        let account = match &account_id {
            Some(id) => {
                let rows = self.0.store().select(
                    "MATCH (a:AGRAccount {id: $id}) RETURN a.address",
                    json!({"id": id}),
                )?;
                let address = rows
                    .first()
                    .and_then(|row| row[0].as_str())
                    .ok_or(StoreError::Rejected)?;
                Account::new(address).map_err(|_| StoreError::Rejected)?
            }
            None => Account {
                key: String::new(),
                address: String::new(),
            },
        };
        let estimate = self.0.store().select(
            &format!(
                "MATCH (m:AGRMedia) WHERE {SCOPE} AND {DESCRIBED} AND ($all OR ({WAITING}))
                RETURN count(m)"
            ),
            json!({"account": account_id, "all": all}),
        )?;
        Ok(Request {
            id,
            account,
            payload: Payload::Analyze {
                account_id,
                all,
                estimated_items: number(&estimate)?,
                follow_up: None,
            },
            limit,
        })
    }

    pub fn finish_analysis(&self, claim: &Claim) -> Result<(), StoreError> {
        while self.write(|tx| Ok(web::sweep(tx, jobs::now_ms(), 500)?))? == 500 {}
        let profile = self.0.follow_up_profile(&claim.job_id)?;
        let store = self.0.store();
        let tx = store.lock(&self.0.library_id)?;
        let before = jobs::load(&tx, &claim.job_id)?.ok_or(StoreError::Rejected)?;
        let mut job = before.clone();
        if !job.analysis.is_some_and(|p| p.settled() == p.total) {
            return Err(Failure::Protocol.into());
        }
        job.apply(claim.generation, &Event::Finish, None, jobs::now_ms())?;
        follow_up::enroll(&tx, &mut job, profile)?;
        jobs::save(&tx, &job)?;
        self.commit(tx, Some(&before), job)?;
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn analysis_input(&self, lease: &Lease) -> Result<Option<Input>, StoreError> {
        let store = self.0.store();
        let tx = store.lock(&self.0.library_id)?;
        Ok(input(&tx, lease)?)
    }
}

/// Plan the next bounded page only after the last page's runnable work has
/// been leased. Parked tasks stay available to the next run.
pub(super) fn plan_page(tx: &Transaction<'_>, claim: &Claim) -> Result<(), Failure> {
    tx.run(
        "MATCH (j:AGRJob {id: $job})
         WHERE NOT EXISTS {
             MATCH (t:AGRTask {job_id: $job})
             WHERE t.state = 'ready' OR (t.state = 'leased' AND t.lease <> $generation)
         }
         MATCH (w:AGRAnalysisWork {job_id: $job}) WHERE w.position > j.analysis_cursor
         WITH j, w ORDER BY w.position LIMIT $page
         WITH j, collect(w) AS page
         SET j.analysis_cursor = last(page).position
         WITH page UNWIND page AS w
         WITH w WHERE w.state = 'pending'
         MERGE (t:AGRTask {key: $job + '|' + w.item + '|build_triples'})
         ON CREATE SET t.job_id = $job, t.item = w.item, t.category = 'build_triples',
                       t.state = 'ready', t.attempts = 0, t.analysis_revision = w.description",
        json!({"job": claim.job_id, "generation": claim.generation, "page": PAGE}),
    )?;
    Ok(())
}

pub(super) fn current(tx: &Transaction<'_>, lease: &Lease) -> Result<bool, Failure> {
    let rows = tx.run(
        &format!("MATCH (j:AGRJob {{id: $job}}), (w:AGRAnalysisWork {{job_id: $job, item: $item, state: 'pending'}}),
              (m:AGRMedia {{id: $item}})
         WHERE w.revision = {REVISION} AND w.description = m.current_description_id
           AND w.title = coalesce(m.current_title_id, '') AND {DESCRIBED} AND (j.analysis_all OR ({WAITING}))
           AND NOT coalesce(m.historical, false)
           AND NOT EXISTS {{ MATCH (:AGRCopy {{key: m.id + ':' + j.analysis_account, historical: true}}) }}
           AND NOT EXISTS {{ MATCH (:AGRTask {{key: $key, analysis_obsolete: true}}) }}
         RETURN m.id"),
        params(lease),
    )?;
    Ok(!rows.is_empty())
}

pub struct Input {
    pub fields: Vec<Evidence>,
    pub signature: String,
    pub profile: String,
    /// The rejected reply and its problems, or the saved web step, kept out of
    /// `signature`.
    pub feedback: Option<Value>,
    /// The job may search the web.
    pub web: bool,
    /// A web step was saved for other texts.
    stale: bool,
}

fn input(tx: &Transaction<'_>, lease: &Lease) -> Result<Option<Input>, Failure> {
    if !current(tx, lease)? {
        return Ok(None);
    }
    let Some((fields, row)) = gather(tx, params(lease), &lease.task.item)? else {
        return Ok(None);
    };
    let profile = row[7].as_str().unwrap_or_default().to_owned();
    let web = row[12] == true;
    // This job replaces a nearby photo's findings while web steps are saved, and
    // nothing can cite them. A job without the web keeps its older signature.
    let content = fields
        .iter()
        .filter(|field| !web || field.field != "candidate")
        .map(|e| json!([e.media, e.version, e.field, e.text, e.offset]))
        .collect::<Vec<_>>();
    let mut signed = json!([
        analysis::PROMPT.version,
        analysis::SCHEMA_VERSION,
        profile,
        content,
        row[11]
    ]);
    if let Some(signed) = signed.as_array_mut().filter(|_| web) {
        signed.push(json!([
            analysis::web::PROMPT.version,
            analysis::web::SCHEMA_VERSION
        ]));
    }
    let signature = Digest::of(signed.to_string().as_bytes()).to_string();
    let saved = row[9]
        .as_str()
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let stale = saved.as_ref().is_some_and(|saved| {
        saved["step"].is_string() && saved["signature"].as_str() != Some(signature.as_str())
    });
    let feedback =
        saved.filter(|feedback| feedback["signature"].as_str() == Some(signature.as_str()));
    Ok(Some(Input {
        fields,
        signature,
        profile,
        feedback,
        web,
        stale,
    }))
}

/// The saved texts, dates and nearby photos that describe an item.
pub(super) fn saved_fields(
    tx: &Transaction<'_>,
    job: &str,
    item: &str,
) -> Result<Option<Vec<Evidence>>, Failure> {
    let args = json!({"job": job, "item": item, "key": null});
    Ok(gather(tx, args, item)?.map(|(fields, _)| fields))
}

type Gathered = (Vec<Evidence>, Vec<Value>);

/// The fields of `primary`, with the row they came from.
fn gather(tx: &Transaction<'_>, args: Value, primary: &str) -> Result<Option<Gathered>, Failure> {
    let rows = tx.run(
        "MATCH (j:AGRJob {id: $job}), (m:AGRMedia {id: $item}),
               (d:AGRGeneratedText {id: m.current_description_id})
         OPTIONAL MATCH (t:AGRGeneratedText {id: m.current_title_id})
         OPTIONAL MATCH (o:AGRObservation {key: d.source_key + ':embedded'})-[:AGR_OBSERVED_IN]->(s:AGRSource)
         WHERE s.digest = d.source_digest AND (s)-[:AGR_SOURCE_OF]->(m)
         OPTIONAL MATCH (task:AGRTask {key: $key})
         RETURN d.id, d.text, t.id, substring(t.text, 0, 160),
                d.original_capture_date, o.key, o.local_time, j.analysis_profile,
                COLLECT {
                    MATCH (n:AGRMedia)
                    WHERE m.kind = 'photo' AND n.kind = 'photo' AND n.id <> m.id
                      AND n.capture_ms >= m.capture_ms - 3600000 AND n.capture_ms <= m.capture_ms + 3600000
                      AND n.current_description_id IS NOT NULL AND NOT coalesce(n.historical,false)
                    WITH n ORDER BY abs(n.capture_ms - m.capture_ms), n.id LIMIT 3
                    MATCH (other:AGRGeneratedText {id: n.current_description_id})
                    RETURN [n.id, other.id, substring(other.text, 0, 1000),
                        COLLECT {
                            MATCH (n)<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(value:AGRClaimValue {shared: true})
                            WHERE c.origin <> 'owner' AND NOT coalesce(c.rejected, false)
                              AND (c.job_id IS NULL OR c.job_id <> $job)
                              // This request may go to a backend that can act on web text.
                              AND NOT EXISTS { (c)-[:AGR_CITES_WEB]->() }
                            WITH c, value ORDER BY c.id LIMIT 2
                            RETURN [c.id, value.text]
                        }]
                }, task.analysis_feedback, m.kind,
                COLLECT {
                    MATCH (d)-[seen:AGR_OBSERVES]->(f:AGRVideoFrame {media_id: m.id, rendition: m.photo_input})
                    RETURN [seen.start, seen.end, f.key, f.ordinal, f.offset_value, f.offset_timescale]
                    ORDER BY seen.start, f.key
                }, j.analysis_web",
        args,
    )?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(None);
    };
    let mut fields = Vec::new();
    let mut add = |media: &str, version: &Value, field, text: &Value, offset: usize| {
        if let (Some(version), Some(text)) = (version.as_str(), text.as_str())
            && !text.trim().is_empty()
        {
            fields.push(Evidence {
                media: media.into(),
                version: version.into(),
                field,
                text: text[..text.floor_char_boundary(match field {
                    "description" | "observation" => 4000,
                    "nearby_description" => 1000,
                    _ => 640,
                })]
                    .into(),
                offset,
            });
        }
    };
    if row[10] == "video" {
        // Each frame's observation is its own citable input, and the title is context.
        let description = row[1].as_str().ok_or(Failure::Protocol)?;
        for span in row[11].as_array().ok_or(Failure::Protocol)? {
            let bound = |index: usize| {
                span[index]
                    .as_u64()
                    .and_then(|value| usize::try_from(value).ok())
            };
            let (Some(start), Some(end)) = (bound(0), bound(1)) else {
                return Err(Failure::Protocol);
            };
            let Some(text) = description.get(start..end) else {
                return Ok(None);
            };
            add(primary, &row[0], "observation", &json!(text), start);
        }
        add(primary, &row[2], "video_title", &row[3], 0);
    } else {
        add(primary, &row[0], "description", &row[1], 0);
        add(primary, &row[2], "title", &row[3], 0);
    }
    if let Some(date) = row[4].as_str().filter(|s| valid_date(s)) {
        add(primary, &row[0], "capture_date", &json!(date), 0);
    } else if let Some(date) = row[6]
        .as_str()
        .and_then(|s| s.get(..10))
        .filter(|s| valid_date(s))
    {
        add(primary, &row[5], "capture_date", &json!(date), 0);
    }
    for nearby in row[8].as_array().ok_or(Failure::Protocol)? {
        let media = nearby[0].as_str().ok_or(Failure::Protocol)?;
        add(media, &nearby[1], "nearby_description", &nearby[2], 0);
    }
    for nearby in row[8].as_array().ok_or(Failure::Protocol)? {
        let media = nearby[0].as_str().ok_or(Failure::Protocol)?;
        for candidate in nearby[3].as_array().ok_or(Failure::Protocol)? {
            add(media, &candidate[0], "candidate", &candidate[1], 0);
        }
    }
    if fields.first().is_none_or(|field| field.media != primary) {
        return Ok(None);
    }
    Ok(Some((fields, row)))
}

fn valid_date(date: &str) -> bool {
    date.len() == 10 && quicktime_capture(date).1.as_deref() == Some(date)
}

fn params(lease: &Lease) -> Value {
    json!({"key": lease.task.key(), "job": lease.task.job_id, "item": lease.task.item,
           "generation": lease.generation, "description": lease.revision})
}

pub(super) fn skip(tx: &Transaction<'_>, lease: &Lease) -> Result<(), Failure> {
    tx.run(
        "MATCH (j:AGRJob {id: $job}), (w:AGRAnalysisWork {job_id: $job, item: $item, state: 'pending'})
         SET w.state = 'skipped', j.analysis_skipped = coalesce(j.analysis_skipped, 0) + 1",
        params(lease),
    )?;
    retire_task(tx, lease, "done")
}

/// Send the task again with the rejected reply and why, so the model can repair it.
/// The work stays pending, and the attempt bound still ends the repairs. The
/// attempt keeps its inputs, so a purge can find feedback that quotes them.
fn request_repair(tx: &Transaction<'_>, lease: &Lease, feedback: &str) -> Result<(), Failure> {
    let mut args = params(lease);
    args["feedback"] = json!(feedback);
    tx.run(
        "MATCH (t:AGRTask {key: $key})
         SET t.state = 'ready', t.analysis_feedback = $feedback REMOVE t.lease, t.wait
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
        args,
    )?;
    Ok(())
}

fn retire_task(tx: &Transaction<'_>, lease: &Lease, state: &str) -> Result<(), Failure> {
    let mut args = params(lease);
    args["state"] = json!(state);
    tx.run(
        "MATCH (t:AGRTask {key: $key}) SET t.state = $state REMOVE t.lease, t.wait, t.analysis_feedback
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result, a.analysis_inputs",
        args,
    )?;
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum FailureCause {
    InputUnavailable,
    ImageUnavailable,
    InputChanged,
    InvalidResponse,
    EvidenceRejected,
    RequestFailed,
}

impl FailureCause {
    pub(super) fn codes(self) -> (&'static str, &'static str) {
        match self {
            Self::InputUnavailable => ("input", "input_unavailable"),
            Self::ImageUnavailable => ("input", "image_unavailable"),
            Self::InputChanged => ("input", "input_changed"),
            Self::InvalidResponse => ("response", "invalid_response"),
            Self::EvidenceRejected => ("evidence", "evidence_rejected"),
            Self::RequestFailed => ("request", "request_failed"),
        }
    }

    pub(super) fn trace(self, jobs: &Jobs, call_id: Option<u64>) {
        if let Some(log) = jobs.0.log.upgrade() {
            let (stage, reason) = self.codes();
            log.record_analysis_trace("item_failed", stage, reason, call_id);
        }
    }
}

/// Diagnostics from one evaluated reply, delivered only after settlement commits.
pub(super) struct ResponseTrace {
    event: &'static str,
    reason: &'static str,
    action: &'static str,
    details: String,
    captured: Value,
    media: Vec<String>,
}

impl ResponseTrace {
    fn new(
        answer: &Value,
        reply: &str,
        input: &Input,
        checked: &Result<analysis::Checked, analysis::Rejection>,
    ) -> Self {
        let source = match answer["reply_source"].as_str() {
            Some("structured") => "structured",
            Some("structured_missing") => "structured_missing",
            Some("text") => "text",
            _ => "unknown",
        };
        let received_bytes = answer["reply_bytes"].as_u64().unwrap_or(reply.len() as u64);
        let oversized = received_bytes > analysis::MAX_REPLY_BYTES as u64;
        let mut details = format!(
            "source={source} received_bytes={received_bytes} retained_bytes={} reply_limit={} oversized={oversized} inputs={} repair={}",
            reply.len(),
            analysis::MAX_REPLY_BYTES,
            input.fields.len(),
            input.feedback.is_some()
        );
        let (event, reason) = match checked {
            Ok(checked) => {
                details.push_str(&format!(
                    " verified={} mismatches={}",
                    checked.findings.len(),
                    checked.mismatches.len()
                ));
                for rejection in &checked.repair_rejections {
                    details.push_str(&format!(" repair_rule={}", rejection.rule));
                    if let Some(claim) = rejection.claim {
                        details.push_str(&format!(" repair_claim={claim}"));
                    }
                    if let Some(citation) = rejection.citation {
                        details.push_str(&format!(" repair_citation={citation}"));
                    }
                }
                ("response_validated", "checked")
            }
            Err(rejection) => {
                if let Some(claim) = rejection.claim {
                    details.push_str(&format!(" claim={claim}"));
                }
                if let Some(citation) = rejection.citation {
                    details.push_str(&format!(" citation={citation}"));
                }
                if !rejection.details.trim().is_empty() {
                    details.push(' ');
                    details.push_str(rejection.details.trim());
                }
                let rule = if oversized && reply.is_empty() {
                    "reply_too_large"
                } else {
                    rejection.rule
                };
                ("response_rejected", rule)
            }
        };
        let validation = match checked {
            Ok(checked) => json!({"findings":checked.findings,"mismatches":checked.mismatches,
                "rejections":checked.repair_rejections.iter().map(|r|json!({"rule":r.rule,"claim":r.claim,"citation":r.citation,"details":r.details})).collect::<Vec<_>>()}),
            Err(rejection) => {
                json!({"rule":rejection.rule,"claim":rejection.claim,"citation":rejection.citation,"details":rejection.details})
            }
        };
        Self {
            event,
            reason,
            action: "published",
            details,
            captured: json!({"signature":input.signature,"validation":validation,"repair":input.feedback,
                "evidence":input.fields.iter().map(|f|json!({"media":f.media,"version":f.version,"field":f.field,"text":f.text,"offset":f.offset})).collect::<Vec<_>>() }),
            media: input.fields.iter().map(|f| f.media.clone()).collect(),
        }
    }

    pub(super) fn trace(self, jobs: &Jobs, lease: &Lease, attempt_id: &str, call_id: Option<u64>) {
        if let Some(sink) = &jobs.0.exchanges {
            let context = agr_domain::exchanges::Context {
                library: jobs.0.library_id.clone(),
                run: lease.task.key(),
                attempt: Some(attempt_id.into()),
                stage: "analyze_validation".into(),
                job: Some(lease.task.job_id.clone()),
                item: Some(lease.task.item.clone()),
                media: self.media,
                binding: json!({"revision":lease.revision,"generation":lease.generation}),
            };
            sink.event(&context,&format!("validation:{attempt_id}"),"validation",&json!({
                "event":self.event,"reason":self.reason,"action":self.action,"details":self.details,"result":self.captured
            }));
        }
        if let Some(log) = jobs.0.log.upgrade() {
            log.record_analysis_response(
                self.event,
                self.reason,
                call_id,
                &format!("action={} {}", self.action, self.details),
            );
        }
    }
}

fn fail(
    tx: &Transaction<'_>,
    lease: &Lease,
    cause: FailureCause,
    failure: &mut Option<FailureCause>,
) -> Result<(), Failure> {
    if !current(tx, lease)? {
        return skip(tx, lease);
    }
    let mut args = params(lease);
    args["cause"] = json!(cause.codes().1);
    let rows = tx.run(
        "MATCH (j:AGRJob {id: $job}), (w:AGRAnalysisWork {job_id: $job, item: $item, state: 'pending'})
         OPTIONAL MATCH (:AGRMedia {id: w.item})<-[:AGR_TEXT_OF]-(title:AGRGeneratedText {id: w.title})
         SET w.state = 'failed', j.calls_failed = coalesce(j.calls_failed, 0) + 1
         MERGE (i:AGRIssue {key: $key})
         SET i.code = 'analysis_failed', i.import_id = $job, i.media_id = $item,
             i.position = j.calls_failed, i.analysis_cause = $cause, i.analysis_title = title.text
         RETURN i.key",
        args,
    )?;
    if !rows.is_empty() {
        *failure = Some(cause);
    }
    retire_task(tx, lease, "failed")
}

/// A repair can finish at the provider without returning a reply to validate.
pub(super) fn dispatch_failed(
    tx: &Transaction<'_>,
    lease: &Lease,
    cause: FailureCause,
    failure: &mut Option<FailureCause>,
) -> Result<(), Failure> {
    if let Some(input) = input(tx, lease)? {
        if input.stale {
            return steps::restart(tx, lease);
        }
        if let Some(state) = steps::saved(&input).filter(|state| state["step"] == "search") {
            return steps::refused(tx, lease, state);
        }
        if publish_saved(tx, lease, &input)? {
            return Ok(());
        }
    }
    fail(tx, lease, cause, failure)
}

/// Publish the findings that an earlier reply left, if there is one.
fn publish_saved(tx: &Transaction<'_>, lease: &Lease, input: &Input) -> Result<bool, Failure> {
    let Some((producing_attempt, answer, checked)) = verified_fallback(input) else {
        return Ok(false);
    };
    let mut args = params(lease);
    args["receipt"] = tx
        .run(
            "MATCH (t:AGRTask {key: $key}) RETURN t.key + '#' + toString(coalesce(t.attempt_serial,t.attempts))",
            args.clone(),
        )?
        .first()
        .and_then(|row| row.first())
        .cloned()
        .ok_or(Failure::Protocol)?;
    publish_findings(tx, lease, input, producing_attempt, answer, checked, args)?;
    Ok(true)
}

fn verified_fallback(input: &Input) -> Option<(&str, &Value, analysis::Checked)> {
    let feedback = input.feedback.as_ref()?;
    let saved = &feedback["fallback"];
    let answer = &saved["answer"];
    let attempt = saved["attempt"].as_str()?;
    let checked =
        analysis::validate_with(answer["reply"].as_str()?, &input.fields, input.web).ok()?;
    // Before a web step the reply was accepted, even without findings.
    (!checked.findings.is_empty() || feedback["step"].is_string())
        .then_some((attempt, answer, checked))
}

pub(super) fn retain(
    tx: &Transaction<'_>,
    attempt: &Attempt,
    result: &str,
) -> Result<bool, Failure> {
    let args = json!({"key": attempt.task, "id": attempt.id});
    let rows = tx.run("MATCH (t:AGRTask {key: $key}) RETURN t.item", args.clone())?;
    let Some(item) = rows.first().and_then(|row| row[0].as_str()) else {
        return Ok(false);
    };
    let lease = Lease {
        task: AiTask {
            job_id: attempt.job_id.clone(),
            item: item.into(),
            category: Task::BuildTriples,
            state: TaskState::Ready,
            attempts: 0,
            frame: None,
        },
        generation: 0,
        revision: attempt.revision.clone(),
        held: None,
        search: false,
    };
    let answer: Value = serde_json::from_str(result).unwrap_or(Value::Null);
    if let Some(input) = input(tx, &lease)?
        && answer["signature"].as_str() == Some(&input.signature)
    {
        let media: Vec<_> = input.fields.iter().map(|field| &field.media).collect();
        tx.run(
            "MATCH (a:AGRAttempt {id: $id}) SET a.analysis_inputs = $media",
            json!({"id": attempt.id, "media": media}),
        )?;
        return Ok(true);
    }
    tx.run(
        "MATCH (t:AGRTask {key: $key}) SET t.analysis_obsolete = true",
        args,
    )?;
    Ok(false)
}

pub(super) fn receipt(tx: &Transaction<'_>, lease: &Lease, attempt: &str) -> Result<bool, Failure> {
    let mut args = params(lease);
    args["attempt"] = json!(attempt);
    Ok(!tx.run(
        "MATCH (w:AGRAnalysisWork {job_id: $job, item: $item, receipt: $attempt}) RETURN w.state",
        args,
    )?.is_empty())
}

pub(super) fn publish(
    tx: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
    failure: &mut Option<FailureCause>,
    response: &mut Option<ResponseTrace>,
) -> Result<bool, Failure> {
    if attempt.task != lease.task.key()
        || attempt.job_id != job.id
        || attempt.revision != lease.revision
        || attempt.settled != Some(Settlement::Used)
    {
        return Ok(false);
    }
    let mut args = params(lease);
    args["attempt"] = json!(attempt.id);
    if attempt.result.is_none() {
        skip(tx, lease)?;
        record_receipt(tx, &args)?;
        return Ok(true);
    }
    if !fence(job, lease, Some(&lease.revision), attempt) {
        return Ok(false);
    }
    let Some(input) = input(tx, lease)? else {
        if current(tx, lease)? {
            fail(tx, lease, FailureCause::InputUnavailable, failure)?;
        } else {
            skip(tx, lease)?;
        }
        record_receipt(tx, &args)?;
        return Ok(true);
    };
    let answer: Value =
        serde_json::from_str(attempt.result.as_deref().unwrap_or_default()).unwrap_or(Value::Null);
    if answer["signature"].as_str() != Some(input.signature.as_str()) {
        skip(tx, lease)?;
        record_receipt(tx, &args)?;
        return Ok(true);
    }
    if let Some(state) = steps::saved(&input) {
        args["receipt"] = json!(attempt.id);
        if state["step"] == "search" {
            steps::searched(tx, lease, state, &answer)?;
        } else {
            let read = steps::read(
                tx,
                lease,
                &input,
                &state,
                &attempt.id,
                &answer,
                args.clone(),
            )?;
            *response = Some(read);
        }
        record_receipt(tx, &args)?;
        return Ok(true);
    }
    let reply = answer["reply"].as_str().unwrap_or_default();
    let checked = analysis::validate_with(reply, &input.fields, input.web);
    let mut trace = ResponseTrace::new(&answer, reply, &input, &checked);
    let invalid = checked.is_err();
    let checked = checked.ok();
    let fallback = verified_fallback(&input);
    let needs_repair = checked
        .as_ref()
        .is_some_and(|result| !result.mismatches.is_empty());
    let use_fallback = fallback.as_ref().is_some_and(|(_, _, previous)| {
        checked.as_ref().is_none_or(|current| {
            current.findings.is_empty()
                || (needs_repair && current.findings.len() < previous.findings.len())
        })
    });
    if let Some(result) = checked.as_ref().filter(|_| needs_repair) {
        // `reserve` counted this attempt, so the task's count includes it.
        let rows = tx.run(
            "MATCH (t:AGRTask {key: $key}) RETURN t.attempts",
            args.clone(),
        )?;
        let attempts = rows
            .first()
            .and_then(|row| row[0].as_u64())
            .ok_or(Failure::Protocol)?;
        if attempts < u64::from(ATTEMPTS) {
            let fallback = if use_fallback {
                input
                    .feedback
                    .as_ref()
                    .map(|feedback| feedback["fallback"].clone())
            } else if !result.findings.is_empty() {
                Some(json!({"attempt": attempt.id, "answer": answer}))
            } else {
                None
            };
            let feedback = json!({
                "signature": input.signature, "reply": serde_json::from_str::<Value>(reply).ok(),
                "problems": result.mismatches, "fallback": fallback
            })
            .to_string();
            request_repair(tx, lease, &feedback)?;
            record_receipt(tx, &args)?;
            trace.action = "repair";
            *response = Some(trace);
            return Ok(true);
        }
    }
    let published = fallback.filter(|_| use_fallback).or_else(|| {
        // A valid empty repair can retire stale findings when the first reply
        // contained only unsupported claims. Keep any verified fallback above.
        let checked =
            checked.filter(|result| !result.findings.is_empty() || result.mismatches.is_empty())?;
        Some((attempt.id.as_str(), &answer, checked))
    });
    let Some((producing_attempt, answer, checked)) = published else {
        let cause = if invalid {
            FailureCause::InvalidResponse
        } else {
            FailureCause::EvidenceRejected
        };
        fail(tx, lease, cause, failure)?;
        record_receipt(tx, &args)?;
        trace.action = if failure.is_some() {
            "failed"
        } else {
            "skipped"
        };
        *response = Some(trace);
        return Ok(true);
    };
    if steps::begin(tx, lease, &input, producing_attempt, answer)? {
        record_receipt(tx, &args)?;
        trace.action = "searching";
        *response = Some(trace);
        return Ok(true);
    }
    args["receipt"] = json!(attempt.id);
    trace.captured["published_findings"] = json!(checked.findings);
    trace.captured["producing_attempt"] = json!(producing_attempt);
    publish_findings(tx, lease, &input, producing_attempt, answer, checked, args)?;
    if producing_attempt != attempt.id {
        trace.action = "fallback";
    }
    *response = Some(trace);
    Ok(true)
}

/// The value node of a finding: shared by corroborated concepts, and otherwise
/// its own under the claim's ID.
pub(super) fn value_key(finding: &Value, id: &str) -> String {
    if finding["shared"] != true {
        return id.to_owned();
    }
    let mut value = json!([
        finding["kind"],
        finding["value"].as_str().unwrap_or_default().to_lowercase()
    ]);
    if !finding["identity_context"].is_null() {
        // A provisional person value is scoped to its corroborating photos.
        value = json!([
            value,
            finding["identity_context"],
            finding["identity_media"]
        ]);
    }
    Digest::of(value.to_string().as_bytes()).to_string()
}

fn publish_findings(
    tx: &Transaction<'_>,
    lease: &Lease,
    input: &Input,
    producing_attempt: &str,
    answer: &Value,
    checked: analysis::Checked,
    mut args: Value,
) -> Result<(), Failure> {
    let mut findings: Vec<_> = checked
        .findings
        .into_iter()
        .enumerate()
        .map(|(i, mut claim)| {
            // A web finding names the reply that read its excerpt.
            let attempt = claim["attempt"].as_str().unwrap_or(producing_attempt);
            let attempt = attempt.to_owned();
            claim["id"] = json!(format!("{attempt}:{i}"));
            claim["attempt"] = json!(attempt);
            claim["value_key"] = json!(value_key(&claim, claim["id"].as_str().unwrap_or_default()));
            claim
        })
        .collect();
    let events: std::collections::HashMap<_, _> = findings
        .iter()
        .filter(|claim| claim["predicate"] == "taken_during")
        .map(|claim| {
            (
                claim["value"].as_str().unwrap_or_default().to_owned(),
                claim["value_key"].clone(),
            )
        })
        .collect();
    for i in 0..findings.len() {
        let known = findings[i]["subject_finding"]
            .as_u64()
            .and_then(|known| usize::try_from(known).ok());
        let key = match (known, findings[i]["subject"].as_str()) {
            (Some(known), _) => Some(findings[known]["value_key"].clone()),
            (None, Some(subject)) => events.get(subject).cloned(),
            _ => None,
        };
        if let Some(key) = key {
            findings[i]["subject_key"] = key;
        }
    }
    let mut attempts = vec![json!(producing_attempt)];
    attempts.extend(findings.iter().map(|finding| finding["attempt"].clone()));
    attempts.dedup();
    args["attempts"] = json!(attempts);
    super::corrections::slots::reconcile(tx, &args["item"], &mut findings)?;
    args["findings"] = json!(findings);
    args["revision"] = tx
        .run(
            &format!("MATCH (m:AGRMedia {{id: $item}}) RETURN {REVISION}"),
            args.clone(),
        )?
        .first()
        .and_then(|row| row.first())
        .cloned()
        .ok_or(Failure::Protocol)?;
    args["backend"] = answer["backend"].clone();
    args["model"] = answer["model"].clone();
    args["provider_version"] = answer["provider_version"].clone();
    args["connector_version"] = answer["connector_version"].clone();
    args["profile_digest"] = json!(Digest::of(input.profile.as_bytes()).to_string());
    args["now"] = json!(jobs::now_ms());
    args["prompt_version"] = json!(analysis::PROMPT.version);
    args["schema_version"] = json!(analysis::SCHEMA_VERSION);
    tx.run(
        "MATCH (m:AGRMedia {id: $item})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})
         WHERE c.origin = 'ai' OR (c.origin = 'review'
             AND (coalesce(c.description, '') <> $description OR coalesce(c.source_revision, '') <> $revision))
         SET c.effective = false",
        args.clone(),
    )?;
    tx.run(
        "MATCH (m:AGRMedia {id: $item})
         UNWIND $findings AS f
         MERGE (value:AGRClaimValue {key: f.value_key})
         ON CREATE SET value.kind = f.kind, value.text = f.value,
                       value.label = normalize(toLower(f.value)), value.shared = f.shared,
                       value.identity_context = f.identity_context
         CREATE (c:AGRClaim {id: f.id, media_id: $item, description: $description,
                 predicate: f.predicate, slot: f.slot, provisional: f.provisional, source_revision: $revision,
                 origin: 'ai', effective: size(coalesce(f.unresolved, [])) = 0, job_id: $job, created_ms: $now, attempt: f.attempt, backend: $backend, model: $model,
                 provider_version: $provider_version, connector_version: $connector_version, profile_digest: $profile_digest,
                 prompt_version: coalesce(f.prompt_version, $prompt_version),
                 schema_version: coalesce(f.schema_version, $schema_version)})
         CREATE (c)-[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_VALUE]->(value)
         WITH c, f UNWIND f.evidence AS e
         MATCH (source:AGRMedia {id: e.media})
         CREATE (c)-[:AGR_CITES {version: e.version, field: e.field, start: e.start, end: e.end, quote: e.quote}]->(source)
         WITH c, e
         OPTIONAL MATCH (text:AGRGeneratedText {id: e.version})
         FOREACH (_ IN CASE WHEN text IS NULL THEN [] ELSE [1] END |
             MERGE (c)-[:AGR_FROM_TEXT]->(text))",
        args.clone(),
    )?;
    steps::cite(tx, &args)?;
    // Rust resolves each observation citation to its saved frame, checking
    // the frame's owner and rendition again.
    tx.run(
        "MATCH (m:AGRMedia {id: $item})<-[:AGR_CLAIM_OF]-(c:AGRClaim) WHERE c.attempt IN $attempts
         MATCH (c)-[cite:AGR_CITES {field: 'observation'}]->(m)
         MATCH (:AGRGeneratedText {id: cite.version})-[o:AGR_OBSERVES]->
               (f:AGRVideoFrame {media_id: m.id, rendition: $revision})
         WHERE o.start <= cite.start AND cite.end <= o.end
         MERGE (c)-[:AGR_SUPPORTED_BY]->(f)",
        args.clone(),
    )?;
    tx.run(
        "MATCH (m:AGRMedia {id: $item})<-[:AGR_CLAIM_OF]-(c:AGRClaim) WHERE c.attempt IN $attempts
         UNWIND $findings AS f WITH m, c, f WHERE f.id = c.id
         OPTIONAL MATCH (subject:AGRClaimValue {key: f.subject_key})
         FOREACH (_ IN CASE WHEN subject IS NULL THEN [] ELSE [1] END |
             CREATE (c)-[:AGR_CLAIM_SUBJECT]->(subject))
         WITH m, c
         OPTIONAL MATCH (m)<-[:AGR_CLAIM_OF]-(older:AGRClaim {slot: c.slot})
         WHERE older.origin = 'ai' AND NOT older.attempt IN $attempts
         WITH m, c, older ORDER BY older.created_ms DESC, older.id DESC
         WITH m, c, head(collect(older)) AS predecessor
         FOREACH (_ IN CASE WHEN predecessor IS NULL THEN [] ELSE [1] END |
             CREATE (c)-[:AGR_SUPERSEDES]->(predecessor))
         WITH m, c
         MATCH (c)-[:AGR_CLAIM_VALUE]->(value)
         MATCH (m)<-[:AGR_CLAIM_OF]-(fix:AGRClaim {slot: c.slot, effective: true})
         WHERE fix.origin IN ['owner', 'review']
         SET c.effective = false
         WITH c, value, fix
         WHERE coalesce(fix.rejected, false) OR NOT EXISTS {
             MATCH (fix)-[:AGR_CLAIM_VALUE]->(fixed:AGRClaimValue)
             WHERE fixed.kind = value.kind AND
                 (fixed.key = value.key OR NOT coalesce(fix.separated,false) AND
                  toLower(coalesce(fixed.owner_name, fixed.text)) = toLower(value.text))
         }
         CREATE (c)-[:AGR_COMPETES_WITH]->(fix)",
        args.clone(),
    )?;
    tx.run(
        "UNWIND $findings AS finding UNWIND coalesce(finding.unresolved, []) AS slot
         MATCH (derived:AGRClaim {id:finding.id})-[:AGR_CLAIM_OF]->(m:AGRMedia {id:$item})
         MATCH (m)<-[:AGR_CLAIM_OF]-(owner:AGRClaim {slot:slot, effective:true})
         WHERE owner.origin IN ['owner', 'review']
         MERGE (derived)-[:AGR_UNRESOLVED_WITH]->(owner)",
        args.clone(),
    )?;
    // Each analysis gives an event and a capture place a new value. A held
    // location follows its subject there by name, unless a fix holds the subject
    // too. Owner corrections do not, except where the owner undid a review.
    tx.run(
        "MATCH (m:AGRMedia {id: $item})<-[:AGR_CLAIM_OF]-(held:AGRClaim {effective: true})
               -[link:AGR_CLAIM_SUBJECT]->(old:AGRClaimValue)
         WHERE (held.origin = 'review' OR held.restores IS NOT NULL)
         WITH m, held, link, old, CASE held.predicate WHEN 'took_place_at' THEN 'taken_during'
             WHEN 'located_in' THEN 'taken_at' END AS named
         WHERE NOT EXISTS {
             MATCH (m)<-[:AGR_CLAIM_OF]-(shown:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(old)
             WHERE shown.predicate IN [named, 'depicts'] }
         MATCH (m)<-[:AGR_CLAIM_OF]-(subject:AGRClaim {effective: true, predicate: named})-[:AGR_CLAIM_VALUE]->(new:AGRClaimValue)
         WHERE toLower(new.text) = toLower(old.text)
         WITH held, link, new ORDER BY subject.id
         WITH held, link, head(collect(new)) AS new
         DELETE link CREATE (held)-[:AGR_CLAIM_SUBJECT]->(new)",
        args.clone(),
    )?;
    let item = args["item"].as_str().unwrap_or_default().to_owned();
    web::retire_links(tx, &[&item], None)?;
    tx.run(
        "MATCH (j:AGRJob {id: $job}), (w:AGRAnalysisWork {job_id: $job, item: $item}), (m:AGRMedia {id: $item})
         SET w.state = 'done', w.receipt = $receipt, m.analyzed_description_id = $description,
             m.analysis_task = $key, j.analysis_succeeded = coalesce(j.analysis_succeeded, 0) + 1,
             j.analysis_triples = coalesce(j.analysis_triples, 0) + COUNT {
                 MATCH (m)<-[:AGR_CLAIM_OF]-(claim:AGRClaim {effective: true})
                       -[:AGR_CLAIM_VALUE]->(value:AGRClaimValue) WHERE claim.attempt IN $attempts
                 OPTIONAL MATCH (claim)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                 RETURN DISTINCT subject.key, claim.predicate, value.key
             }
         REMOVE m.reviewed_description_id, m.reviewed_analysis_task, m.review_task",
        args,
    )?;
    retire_task(tx, lease, "done")?;
    writes::advance_visible(tx)?;
    Ok(())
}

fn record_receipt(tx: &Transaction<'_>, args: &Value) -> Result<(), Failure> {
    tx.run(
        "MATCH (w:AGRAnalysisWork {job_id: $job, item: $item}) SET w.receipt = $attempt",
        args.clone(),
    )?;
    Ok(())
}

/// Invalidate claims backed by a photo whose description changed.
pub(super) fn invalidate(tx: &Transaction<'_>, media: &str) -> Result<(), Failure> {
    let rows = tx.run(
        "MATCH (source:AGRMedia {id: $media})<-[:AGR_CITES]-(c:AGRClaim {effective: true})
               -[:AGR_CLAIM_OF]->(m:AGRMedia)
         WHERE c.origin <> 'owner'
         OPTIONAL MATCH (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {kind: 'event'})
               <-[:AGR_CLAIM_SUBJECT]-(related:AGRClaim {effective: true})
         WHERE related.origin <> 'owner'
         SET c.effective = false, related.effective = false
         REMOVE m.analyzed_description_id
         RETURN DISTINCT m.id",
        json!({"media": media}),
    )?;
    let items: Vec<_> = rows.iter().filter_map(|row| row[0].as_str()).collect();
    web::retire_links(tx, &items, None)
}

/// Transfer matching frozen work to the canonical photo while fencing its old lease.
pub(super) fn transfer(tx: &Transaction<'_>, from: &str, keep: &str) -> Result<(), Failure> {
    tx.run(
        &format!("MATCH (w:AGRAnalysisWork {{item: $from, state: 'pending'}}), (m:AGRMedia {{id: $keep}})
         WHERE w.revision = {REVISION} AND w.description = m.current_description_id
           AND w.title = coalesce(m.current_title_id, '')
           AND NOT EXISTS {{ MATCH (:AGRAnalysisWork {{job_id: w.job_id, item: $keep}}) }}
         SET w.item = $keep
         WITH w
         MATCH (old:AGRTask {{key: w.job_id + '|' + $from + '|build_triples'}})
         MERGE (t:AGRTask {{key: w.job_id + '|' + $keep + '|build_triples'}})
         ON CREATE SET t.job_id = w.job_id, t.item = $keep, t.category = 'build_triples',
             t.state = 'ready', t.analysis_revision = w.description,
             t.attempts = CASE WHEN old.analysis_feedback CONTAINS '\"step\":\"' THEN 0 ELSE old.attempts END"),
        json!({"from": from, "keep": keep}),
    )?;
    web::transfer(tx, from, keep)?;
    super::review::transfer(tx, from, keep)
}

/// Purge private material while preserving job totals and unrelated claims.
pub(super) fn purge(tx: &Transaction<'_>, media: &str) -> Result<(), Failure> {
    invalidate(tx, media)?;
    super::review::purge(tx, media)?;
    web::forget(tx, media)?;
    let args = json!({"media": media});
    tx.run(
        "MATCH (a:AGRAttempt) WHERE $media IN a.analysis_inputs
         OPTIONAL MATCH (t:AGRTask {key: a.task})
         FOREACH (_ IN CASE WHEN a.result IS NOT NULL THEN [1] ELSE [] END |
             SET t.analysis_obsolete = true)
         REMOVE t.analysis_feedback, a.result, a.analysis_inputs",
        args.clone(),
    )?;
    tx.run(
        "MATCH (w:AGRAnalysisWork {item: $media})
         MATCH (j:AGRJob {id: w.job_id})
         SET j.analysis_skipped = coalesce(j.analysis_skipped, 0) + CASE w.state WHEN 'pending' THEN 1 ELSE 0 END
         DELETE w",
        args.clone(),
    )?;
    tx.run(
        "MATCH (t:AGRTask {item: $media}) WHERE t.category IN ['build_triples', 'review_triples']
         OPTIONAL MATCH (a:AGRAttempt {task: t.key})
         SET a.revision = '' REMOVE a.result, a.analysis_inputs DELETE t",
        args.clone(),
    )?;
    tx.run(
        "MATCH (source:AGRMedia {id: $media})
         MATCH (c:AGRClaim)-[:AGR_CITES|AGR_CLAIM_OF]->(source)
         OPTIONAL MATCH (c)-[:AGR_CLAIM_VALUE]->(subject:AGRClaimValue)<-[:AGR_CLAIM_SUBJECT]-(related:AGRClaim)
             WHERE related.origin <> 'owner' AND (subject.kind = 'event' OR
                 // Items share things, so only this item's links go, and only
                 // with the last claim here that shows the subject.
                 related.media_id = c.media_id AND NOT EXISTS {
                     MATCH (subject)<-[:AGR_CLAIM_VALUE]-(shown:AGRClaim {media_id: c.media_id})
                     WHERE shown.predicate IN ['depicts', 'taken_at']
                       AND NOT EXISTS { MATCH (shown)-[:AGR_CITES|AGR_CLAIM_OF]->(source) }
                 })
         UNWIND [c, related] AS removed
         WITH DISTINCT removed WHERE removed IS NOT NULL
         OPTIONAL MATCH (removed)-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT|AGR_CITES_WEB|AGR_WEB_NOTE]->(value)
         WITH removed, collect(DISTINCT value) AS claim_values
         DETACH DELETE removed
         WITH collect(claim_values) AS value_groups
         UNWIND value_groups AS value_group UNWIND value_group AS value
         WITH DISTINCT value
         WHERE NOT EXISTS {
             MATCH ()-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT|AGR_CITES_WEB|AGR_WEB_NOTE|AGR_WEB_RESULT]->(value)
         }
         DELETE value",
        args,
    )?;
    Ok(())
}
