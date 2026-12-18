//! AI tasks and attempts in Neo4j. Each change runs behind the library's write
//! lock and goes through the core's settlement and fence rules.

use super::{
    Failure, analysis,
    jobs::{self, Jobs},
    neo4j::Transaction,
    writes,
};
use agentic_graph_rag_core::{
    ai::Task,
    jobs::{
        Claim, Job, Reason, State, StoreError,
        tasks::{AiTask, Attempt, Lease, Settlement, TaskState, TaskStore, Wait, abandon, fence},
    },
};
use serde_json::{Value, json};

const TASK: &str = "t.job_id, t.item, t.category, t.state, t.lease, t.wait, t.attempts";
const ATTEMPT: &str = "a.id, a.task, a.job_id, a.metered, a.revision, a.settled, a.result";

fn task(row: &[Value]) -> Option<AiTask> {
    let text = |index: usize| row.get(index)?.as_str();
    let state = match text(3)? {
        "ready" => TaskState::Ready,
        "leased" => TaskState::Leased(row.get(4)?.as_u64()?),
        "waiting" => TaskState::Waiting(match Reason::from_code(text(5)?)? {
            Reason::CallLimit => Wait::CallLimit,
            Reason::Wait(reason) => Wait::Reason(reason),
            _ => return None,
        }),
        "done" => TaskState::Done,
        "failed" => TaskState::Failed,
        _ => return None,
    };
    Some(AiTask {
        job_id: text(0)?.into(),
        item: text(1)?.into(),
        category: Task::parse(text(2)?)?,
        state,
        attempts: u32::try_from(row.get(6)?.as_u64()?).ok()?,
    })
}

fn attempt(row: &[Value]) -> Option<Attempt> {
    let text = |index: usize| row.get(index)?.as_str().map(str::to_owned);
    Some(Attempt {
        id: text(0)?,
        task: text(1)?,
        job_id: text(2)?,
        metered: row.get(3)?.as_bool()?,
        revision: text(4)?,
        settled: match row.get(5)? {
            Value::Null => None,
            code => Some(Settlement::from_code(code.as_str()?)?),
        },
        result: text(6),
    })
}

fn load_attempt(transaction: &Transaction<'_>, id: &str) -> Result<Attempt, StoreError> {
    let rows = transaction.run(
        &format!("MATCH (a:AGRAttempt {{id: $id}}) RETURN {ATTEMPT}"),
        json!({"id": id}),
    )?;
    let row = rows.first().ok_or(StoreError::Rejected)?;
    Ok(attempt(row).ok_or(Failure::Protocol)?)
}

fn save_attempt(transaction: &Transaction<'_>, attempt: &Attempt) -> Result<(), Failure> {
    transaction.run(
        "MERGE (a:AGRAttempt {id: $id})
         SET a.task = $task, a.job_id = $job, a.metered = $metered, a.revision = $revision,
             a.settled = $settled, a.result = $result",
        json!({
            "id": attempt.id, "task": attempt.task, "job": attempt.job_id,
            "metered": attempt.metered, "revision": attempt.revision,
            "settled": attempt.settled.map(Settlement::code), "result": attempt.result,
        }),
    )?;
    Ok(())
}

/// Jobs and update sessions keep their counts on their own node.
fn save_job(transaction: &Transaction<'_>, job: &Job) -> Result<(), Failure> {
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) SET j += $properties",
        json!({"id": job.id, "properties": jobs::properties(job)}),
    )?;
    Ok(())
}

fn load_job(transaction: &Transaction<'_>, id: &str) -> Result<Job, StoreError> {
    jobs::load(transaction, id)?.ok_or(StoreError::Rejected)
}

/// The job's run that this claim or lease names, if it is still running.
fn running(transaction: &Transaction<'_>, id: &str, generation: u64) -> Result<Job, StoreError> {
    let job = load_job(transaction, id)?;
    if job.state != State::Running || job.generation != generation {
        return Err(StoreError::Rejected);
    }
    Ok(job)
}

/// Whether the lease still holds its task.
fn holds(transaction: &Transaction<'_>, lease: &Lease) -> Result<bool, Failure> {
    let rows = transaction.run(
        "MATCH (t:AGRTask {key: $key, state: 'leased', lease: $generation}) RETURN t.key",
        json!({"key": lease.task.key(), "generation": lease.generation}),
    )?;
    Ok(!rows.is_empty())
}

/// Settle every attempt still dispatching when the app first opens the
/// library, and count each metered one as used.
pub(super) fn abandon_dispatching(transaction: &Transaction<'_>) -> Result<(), StoreError> {
    let rows = transaction.run(
        &format!("MATCH (a:AGRAttempt) WHERE a.settled IS NULL RETURN {ATTEMPT}"),
        json!({}),
    )?;
    for row in rows {
        let mut attempt = attempt(&row).ok_or(Failure::Protocol)?;
        let mut job = load_job(transaction, &attempt.job_id)?;
        abandon(&mut attempt, &mut job.calls);
        save_attempt(transaction, &attempt)?;
        save_job(transaction, &job)?;
    }
    Ok(())
}

/// Libraries from before the combined request can hold separate title tasks.
/// Remove them, and send again an unfinished photo whose description waits
/// staged for its title. A kept description-only result could not publish, so
/// it is dropped too. Replays find nothing left to change.
// shortcut: scans every task and attempt on each app start; drop once no such library remains.
pub(super) fn retire_title_tasks(transaction: &Transaction<'_>) -> Result<(), StoreError> {
    transaction.run(
        "MATCH (t:AGRTask {category: 'photo_description', state: 'done'}) WHERE t.photo_stage IS NOT NULL
         OPTIONAL MATCH (a:AGRAttempt {id: t.photo_stage})
         SET t.state = 'ready' REMOVE t.photo_stage, a.result",
        json!({}),
    )?;
    transaction.run(
        "MATCH (a:AGRAttempt) WHERE a.task ENDS WITH '|photo_description'
             AND a.result IS NOT NULL AND NOT a.result CONTAINS '\"title\"'
         REMOVE a.result",
        json!({}),
    )?;
    transaction.run(
        "MATCH (t:AGRTask) WHERE t.category IN ['photo_title', 'video_title']
         OPTIONAL MATCH (a:AGRAttempt {task: t.key})
         REMOVE a.result
         WITH DISTINCT t DETACH DELETE t",
        json!({}),
    )?;
    Ok(())
}

impl Jobs {
    fn write<T>(
        &self,
        change: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        let value = change(&transaction)?;
        transaction.commit()?;
        Ok(value)
    }
}

/// Bind the combined photo text task to the verified original at the source commit.
pub(super) fn plan_photos(
    transaction: &Transaction<'_>,
    claim: &Claim,
    photos: &[Value],
) -> Result<(), Failure> {
    if photos.is_empty() {
        return Ok(());
    }
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (src:AGRSource {key: photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'photo'})
         WITH m, photo ORDER BY photo.position
         WITH m, head(collect(photo)) AS photo
         FOREACH (_ IN CASE WHEN m.capture_place_revision IS NOT NULL AND m.capture_place_revision <> photo.digest THEN [1] ELSE [] END |
             REMOVE m.capture_place, m.capture_place_level, m.capture_place_attribution, m.capture_place_feature,
                 m.capture_place_revision, m.capture_place_source, m.capture_place_lookup_ms,
                 m.capture_place_policy
         )
         FOREACH (_ IN CASE WHEN m.capture_place_revision IS NULL AND m.capture_place_cache IS NOT NULL THEN [1] ELSE [] END |
             MERGE (:AGRPlaceCacheRemoval {key:m.capture_place_cache})
             REMOVE m.capture_place_cache
         )
         SET m.photo_input = photo.digest
         WITH m, photo
         WHERE (m.described_input IS NULL OR m.described_input <> photo.digest)
         MERGE (t:AGRTask {key: $job + '|' + m.id + '|photo_description'})
         ON CREATE SET t.job_id = $job, t.item = m.id, t.category = 'photo_description', t.state = 'ready',
             t.attempts = 0, t.photo_revision = photo.digest, t.photo_source = photo.source,
             t.photo_position = photo.position",
        json!({"job": claim.job_id, "photos": photos}),
    )?;
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (:AGRSource {key:photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         MATCH (w:AGRPlaceWork {item:m.id}) WHERE w.revision<>m.photo_input
         DETACH DELETE w",
        json!({"photos":photos}),
    )?;
    Ok(())
}

impl Jobs {
    #[cfg(test)]
    pub(crate) fn fixture_plan_photos(
        &self,
        claim: &Claim,
        photos: &[Value],
    ) -> Result<(), StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            plan_photos(transaction, claim, photos)?;
            Ok(())
        })
    }

    pub(crate) fn photo_position(&self, lease: &Lease) -> Result<Option<u64>, StoreError> {
        self.write(|transaction| {
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key, lease: $generation, state: 'leased'})
                 RETURN t.photo_position",
                json!({"key": lease.task.key(), "generation": lease.generation}),
            )?;
            Ok(rows.first().and_then(|row| row[0].as_u64()))
        })
    }

    pub(crate) fn pending_photos(&self, claim: &Claim) -> Result<bool, StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let rows = transaction.run(
                "MATCH (t:AGRTask {job_id: $job}) WHERE t.photo_revision IS NOT NULL
                 AND t.state IN ['ready','waiting','leased'] RETURN t.key LIMIT 1",
                json!({"job": claim.job_id}),
            )?;
            Ok(!rows.is_empty())
        })
    }

    pub(crate) fn photo_profile(
        &self,
        claim: &Claim,
        category: Task,
        profile: Option<&str>,
    ) -> Result<Option<String>, StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let property = match category {
                Task::PhotoDescription => "photo_description_profile",
                Task::BuildTriples => "analysis_profile",
                _ => return Err(StoreError::Rejected),
            };
            let rows = transaction.run(
                &format!(
                    "MATCH (j:AGRJob|AGRUpdateSession {{id: $job}})
                    SET j.{property} = coalesce(j.{property}, $profile)
                    RETURN j.{property}"
                ),
                json!({"job": claim.job_id, "profile": profile}),
            )?;
            Ok(rows
                .first()
                .and_then(|row| row[0].as_str())
                .map(str::to_owned))
        })
    }
}

fn stage_photo(
    transaction: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
) -> Result<(), Failure> {
    transaction.run(
        "MATCH (t:AGRTask {key: $key})
         SET t.state = 'done', t.lease = null, t.photo_stage = $attempt",
        json!({"key": lease.task.key(), "attempt": attempt.id}),
    )?;
    let rows = transaction.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, state: 'done', photo_revision: $digest})
         MATCH (a:AGRAttempt {id: t.photo_stage, task: t.key, revision: $digest, settled: 'used'})
         WHERE a.result IS NOT NULL RETURN t.key, a.result, a.id, t.photo_source",
        json!({"job": job.id, "item": lease.task.item, "digest": lease.revision}),
    )?;
    let [row] = rows.as_slice() else {
        return Ok(());
    };
    let key = row[0].as_str().ok_or(Failure::Protocol)?;
    let value: Value = serde_json::from_str(row[1].as_str().ok_or(Failure::Protocol)?)
        .map_err(|_| Failure::Protocol)?;
    let mut value = value.as_object().cloned().ok_or(Failure::Protocol)?;
    let title = value.remove("title").ok_or(Failure::Protocol)?;
    let description = value.remove("description").ok_or(Failure::Protocol)?;
    value.insert("attempt_id".into(), row[2].clone());
    value.insert("source_key".into(), row[3].clone());
    value.insert("job_id".into(), json!(job.id));
    value.insert("source_digest".into(), json!(lease.revision));
    value.insert("created_ms".into(), json!(jobs::now_ms()));
    // The description keeps the task key as its ID, and the title the key the
    // separate title task had.
    let title_id = format!("{}|{}|photo_title", job.id, lease.task.item);
    let texts = [
        (title_id.as_str(), "photo_title", title),
        (key, "photo_description", description),
    ]
    .map(|(id, kind, text)| {
        let mut value = value.clone();
        value.extend([
            ("id".into(), json!(id)),
            ("kind".into(), json!(kind)),
            ("text".into(), text),
        ]);
        value
    });
    analysis::invalidate(transaction, &lease.task.item)?;
    transaction.run(
        "MATCH (m:AGRMedia {id: $item})
         UNWIND $texts AS text
         MERGE (g:AGRGeneratedText {id: text.id})
         ON CREATE SET g += text
         MERGE (g)-[:AGR_TEXT_OF]->(m)
         WITH m, collect(g) AS texts
         SET m.current_title_id = head([g IN texts WHERE g.kind = 'photo_title' | g.id]),
             m.current_description_id = head([g IN texts WHERE g.kind = 'photo_description' | g.id]),
             m.described_input = $digest
         WITH m
         MATCH (t:AGRTask {job_id: $job, item: m.id}) MATCH (a:AGRAttempt {id: t.photo_stage})
         REMOVE a.result, t.photo_stage",
        json!({"item": lease.task.item, "digest": lease.revision, "job": job.id, "texts": texts}),
    )?;
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $job})
         SET j.calls_described = coalesce(j.calls_described, 0) + 1",
        json!({"job": job.id}),
    )?;
    writes::advance_visible(transaction)?;
    Ok(())
}

impl TaskStore for Jobs {
    fn plan(&self, claim: &Claim, category: Task, items: &[String]) -> Result<(), StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            transaction.run(
                "UNWIND $items AS item
                 MERGE (t:AGRTask {key: $job + '|' + item + '|' + $category})
                 ON CREATE SET t.job_id = $job, t.item = item, t.category = $category,
                     t.state = 'ready', t.attempts = 0",
                json!({"job": claim.job_id, "items": items, "category": category.id()}),
            )?;
            Ok(())
        })
    }

    fn wake(&self, claim: &Claim) -> Result<(), StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            transaction.run(
                "MATCH (t:AGRTask {job_id: $job, state: 'waiting'}) SET t.state = 'ready', t.wait = null",
                json!({"job": claim.job_id}),
            )?;
            Ok(())
        })
    }

    fn lease(&self, claim: &Claim, limit: usize) -> Result<Vec<Lease>, StoreError> {
        loop {
            let (leases, skipped) = self.write(|transaction| {
                let job = running(transaction, &claim.job_id, claim.generation)?;
                if job.analysis.is_some() {
                    analysis::plan_page(transaction, claim)?;
                } else {
                transaction.run(
                "MATCH (t:AGRTask {job_id: $job})
                 WHERE t.photo_revision IS NOT NULL AND t.state IN ['ready','waiting','leased']
                 OPTIONAL MATCH (m:AGRMedia {id: t.item})
                 WITH t, m
                 WHERE m.photo_input IS NULL OR m.photo_input <> t.photo_revision OR m.described_input = t.photo_revision
                 SET t.state = 'done' REMOVE t.lease, t.wait
                 WITH DISTINCT t.job_id AS job, t.item AS item, t.photo_revision AS revision
                 MATCH (s:AGRTask {job_id: job, item: item, photo_revision: revision})
                 REMOVE s.photo_stage
                 WITH s MATCH (a:AGRAttempt {task: s.key}) REMOVE a.result",
                json!({"job": claim.job_id}),
            )?;
                }
                let rows = transaction.run(
                &format!(
                    "MATCH (t:AGRTask {{job_id: $job}})
                     WHERE t.state = 'ready' OR (t.state = 'leased' AND t.lease <> $generation)
                     WITH t ORDER BY t.photo_position, t.key LIMIT $limit
                     SET t.state = 'leased', t.lease = $generation
                     WITH t OPTIONAL MATCH (m:AGRMedia {{id: t.item}})
                     RETURN {TASK}, coalesce(t.analysis_revision, t.photo_revision, m.digest, ''),
                         head(COLLECT {{ MATCH (a:AGRAttempt {{task: t.key}})
                             WHERE a.result IS NOT NULL RETURN a.id ORDER BY a.id }})"
                ),
                json!({"job": claim.job_id, "generation": claim.generation, "limit": limit}),
            )?;
                let leases = rows.iter()
                .map(|row| {
                    Some(Lease {
                        task: task(row)?,
                        generation: claim.generation,
                        revision: row.get(7)?.as_str()?.into(),
                        held: row.get(8)?.as_str().map(str::to_owned),
                    })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(Failure::Protocol)?;
                if job.analysis.is_none() || leases.is_empty() {
                    return Ok((leases, false));
                }
                let mut ready = Vec::with_capacity(leases.len());
                for lease in leases {
                    if analysis::current(transaction, &lease)? {
                        ready.push(lease);
                    } else {
                        analysis::skip(transaction, &lease)?;
                    }
                }
                Ok((ready, true))
            })?;
            if !skipped || !leases.is_empty() {
                return Ok(leases);
            }
        }
    }

    fn reserve(
        &self,
        lease: &Lease,
        metered: bool,
        default_limit: u32,
    ) -> Result<Option<Attempt>, StoreError> {
        self.write(|transaction| {
            let mut job = running(transaction, &lease.task.job_id, lease.generation)?;
            if !holds(transaction, lease)? {
                return Err(StoreError::Rejected);
            }
            if lease.task.category == Task::BuildTriples
                && job.analysis.is_some()
                && !analysis::current(transaction, lease)?
            {
                analysis::skip(transaction, lease)?;
                return Ok(Err(StoreError::Rejected));
            }
            if photo_superseded(transaction, lease)? {
                retire_photo(transaction, lease, "done")?;
                return Ok(Err(StoreError::Rejected));
            }
            if metered {
                let room = job.calls.reserve(default_limit);
                // A default limit saved here persists even at capacity.
                save_job(transaction, &job)?;
                if !room {
                    return Ok(Ok(None));
                }
            }
            let key = lease.task.key();
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key}) SET t.attempts = t.attempts + 1 RETURN t.attempts",
                json!({"key": key}),
            )?;
            let number = rows
                .first()
                .and_then(|row| row[0].as_u64())
                .ok_or(Failure::Protocol)?;
            let attempt = Attempt {
                id: format!("{key}#{number}"),
                task: key,
                job_id: job.id,
                metered,
                revision: lease.revision.clone(),
                settled: None,
                result: None,
            };
            save_attempt(transaction, &attempt)?;
            Ok(Ok(Some(attempt)))
        })?
    }

    fn release(&self, attempt_id: &str) -> Result<(), StoreError> {
        self.write(|transaction| {
            let mut attempt = load_attempt(transaction, attempt_id)?;
            if attempt.settled.is_some() {
                return Ok(());
            }
            attempt.settled = Some(Settlement::Released);
            save_attempt(transaction, &attempt)?;
            if attempt.metered {
                let mut job = load_job(transaction, &attempt.job_id)?;
                job.calls.settle(false);
                save_job(transaction, &job)?;
            }
            Ok(())
        })
    }

    fn settle(&self, attempt_id: &str, result: Option<&str>) -> Result<Attempt, StoreError> {
        self.write(|transaction| {
            let mut attempt = load_attempt(transaction, attempt_id)?;
            if attempt.settled.is_some() {
                return Ok(attempt);
            }
            let mut job = load_job(transaction, &attempt.job_id)?;
            // Preserve replies for stopped runs with current inputs. Superseded
            // work can still settle its call without keeping the response.
            let live = transaction.run(
                "MATCH (t:AGRTask {key: $key}) WHERE t.state <> 'failed'
                 OPTIONAL MATCH (m:AGRMedia {id: t.item})
                 WITH t, m
                 WHERE t.photo_revision IS NULL OR
                    (t.photo_revision = $revision AND m.photo_input = $revision
                     AND (m.described_input IS NULL OR m.described_input <> $revision))
                 RETURN t.key",
                json!({"key": attempt.task, "revision": attempt.revision}),
            )?;
            let mut keep = job.state != State::Canceled && !live.is_empty();
            if keep
                && job.analysis.is_some()
                && !attempt.task.is_empty()
                && let Some(result) = result
            {
                keep = analysis::retain(transaction, &attempt, result)?;
            }
            if attempt.settle(result, keep) {
                save_attempt(transaction, &attempt)?;
                if attempt.metered {
                    job.calls.settle(true);
                    save_job(transaction, &job)?;
                }
            }
            Ok(attempt)
        })
    }

    fn publish(&self, lease: &Lease, attempt_id: &str) -> Result<bool, StoreError> {
        let published = self.write(|transaction| {
            let job = load_job(transaction, &lease.task.job_id)?;
            if job.analysis.is_some() && lease.task.category == Task::BuildTriples {
                if analysis::receipt(transaction, lease, attempt_id)? {
                    return Ok(true);
                }
                if job.state != State::Running || job.generation != lease.generation
                    || !holds(transaction, lease)?
                {
                    return Ok(false);
                }
                let attempt = load_attempt(transaction, attempt_id)?;
                return Ok(analysis::publish(transaction, &job, lease, &attempt)?);
            }
            let attempt = load_attempt(transaction, attempt_id)?;
            let rows = transaction.run(
                // Viewer-only media have no digest, and `lease` reads that as ''.
                "MATCH (t:AGRTask {key: $key}), (m:AGRMedia {id: $item})
                 RETURN CASE WHEN t.photo_revision IS NULL THEN coalesce(m.digest, '') ELSE m.photo_input END,
                     t.photo_revision, m.described_input",
                json!({"item": lease.task.item, "key": lease.task.key()}),
            )?;
            let current = rows.first().and_then(|row| row[0].as_str());
            let photo = rows.first().and_then(|row| row[1].as_str());
            if photo.is_some() && (current != photo || rows[0][2].as_str() == photo) {
                if job.state == State::Running && job.generation == lease.generation
                    && holds(transaction, lease)?
                {
                    retire_photo(transaction, lease, "done")?;
                }
                return Ok(true);
            }
            if !(attempt.task == lease.task.key()
                && attempt.job_id == job.id
                && lease.revision == attempt.revision
                && fence(&job, lease, current, &attempt)
                && holds(transaction, lease)?) {
                if job.state == State::Running && job.generation == lease.generation
                    && current != Some(attempt.revision.as_str())
                {
                    // A changed item goes back to ready, so the run leases it
                    // again with its new revision instead of leaving it leased.
                    transaction.run(
                        "MATCH (a:AGRAttempt {id: $id}) SET a.result = null
                         WITH a OPTIONAL MATCH (t:AGRTask {key: $key, state: 'leased', lease: $generation})
                         SET t.state = 'ready', t.lease = null",
                        json!({"id": attempt_id, "key": lease.task.key(), "generation": lease.generation}),
                    )?;
                }
                return Ok(false);
            }
            if photo.is_some() {
                stage_photo(transaction, &job, lease, &attempt)?;
                return Ok(true);
            }
            transaction.run(
                "MATCH (t:AGRTask {key: $key}) SET t.state = 'done', t.lease = null
                 WITH t MATCH (a:AGRAttempt {id: $id}) SET a.result = null",
                json!({"key": lease.task.key(), "id": attempt_id}),
            )?;
            Ok(true)
        }).and_then(|published| {
            super::interrupt(super::Fault::CommitReplyLost)?;
            Ok(published)
        });
        if published.is_err() && lease.task.category == Task::BuildTriples {
            let store = self.0.store();
            let transaction = store.lock(&self.0.library_id)?;
            if analysis::receipt(&transaction, lease, attempt_id)? {
                return Ok(true);
            }
        }
        published
    }

    fn park(&self, lease: &Lease, wait: Wait) -> Result<(), StoreError> {
        let code = match wait {
            Wait::CallLimit => Reason::CallLimit.code(),
            Wait::Reason(reason) => Reason::Wait(reason).code(),
        };
        self.write(|transaction| {
            running(transaction, &lease.task.job_id, lease.generation)?;
            transaction.run(
                "MATCH (t:AGRTask {key: $key, state: 'leased', lease: $generation})
                 SET t.state = 'waiting', t.wait = $code, t.lease = null",
                json!({"key": lease.task.key(), "generation": lease.generation, "code": code}),
            )?;
            Ok(())
        })
    }

    fn fail(&self, lease: &Lease) -> Result<(), StoreError> {
        self.write(|transaction| {
            let mut job = running(transaction, &lease.task.job_id, lease.generation)?;
            if lease.task.category == Task::BuildTriples && job.analysis.is_some() {
                if holds(transaction, lease)? {
                    analysis::dispatch_failed(transaction, lease)?;
                }
                return Ok(());
            }
            if holds(transaction, lease)? && photo_superseded(transaction, lease)? {
                retire_photo(transaction, lease, "done")?;
                return Ok(());
            }
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key, state: 'leased', lease: $generation})
                 SET t.state = 'failed', t.lease = null RETURN t.photo_revision, t.photo_position",
                json!({"key": lease.task.key(), "generation": lease.generation}),
            )?;
            if let Some(row) = rows.first() {
                if row[0].is_string() {
                    retire_photo(transaction, lease, "failed")?;
                    transaction.run(
                        "OPTIONAL MATCH (session:AGRImport {request_id: $job})
                         MERGE (i:AGRIssue {key: $key})
                         SET i.code = 'photo_description_failed', i.import_id = coalesce(session.id, $job),
                             i.media_id = $item, i.position = $position",
                        json!({"key": format!("describe:{}:{}", lease.task.job_id, lease.task.item),
                          "job": lease.task.job_id, "item": lease.task.item,
                          "position": row[1].as_u64().unwrap_or_default()}),
                    )?;
                }
                job.calls.failed += 1;
                save_job(transaction, &job)?;
            }
            Ok(())
        })
    }
}

fn photo_superseded(transaction: &Transaction<'_>, lease: &Lease) -> Result<bool, Failure> {
    let rows = transaction.run(
        "MATCH (t:AGRTask {key: $key}) WHERE t.photo_revision IS NOT NULL
         OPTIONAL MATCH (m:AGRMedia {id: t.item})
         WITH t, m
         WHERE m.photo_input IS NULL OR m.photo_input <> t.photo_revision
            OR m.described_input = t.photo_revision
         RETURN t.key",
        json!({"key": lease.task.key()}),
    )?;
    Ok(!rows.is_empty())
}

fn retire_photo(transaction: &Transaction<'_>, lease: &Lease, state: &str) -> Result<(), Failure> {
    transaction.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, photo_revision: $revision})
         SET t.state = $state, t.lease = null, t.wait = null
         REMOVE t.photo_stage
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
        json!({"job": lease.task.job_id, "item": lease.task.item, "revision": lease.revision, "state": state}),
    )?;
    Ok(())
}
