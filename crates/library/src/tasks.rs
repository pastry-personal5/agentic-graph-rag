//! AI tasks and attempts in Neo4j. Each change runs behind the library's write
//! lock and goes through the core's settlement and fence rules.

use super::{
    Failure,
    analysis::{self, FailureCause},
    concepts::job as concepts,
    describe::{describe_problem, photo_superseded, retire_photo, stage_frame, stage_photo},
    jobs::{self, Jobs},
    neo4j::Transaction,
    review,
};
use agr_domain::{
    ai::{Task, WaitReason},
    jobs::{
        Claim, Job, Kind, Reason, State, StoreError,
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
        frame: None,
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
pub(super) fn save_job(transaction: &Transaction<'_>, job: &Job) -> Result<(), Failure> {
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
pub(super) fn running(
    transaction: &Transaction<'_>,
    id: &str,
    generation: u64,
) -> Result<Job, StoreError> {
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

impl Jobs {
    pub(super) fn write<T>(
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

impl Jobs {
    pub fn task_profile(
        &self,
        claim: &Claim,
        category: Task,
        profile: Option<&str>,
    ) -> Result<Option<String>, StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let property = match category {
                Task::PhotoDescription => "photo_description_profile",
                Task::VideoDescription => "video_description_profile",
                Task::BuildTriples => "analysis_profile",
                Task::ReviewTriples => "review_profile",
                Task::PlaceConcepts => "concepts_profile",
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
            let mut failures = vec![];
            let (leases, skipped) = self.write(|transaction| {
                let job = running(transaction, &claim.job_id, claim.generation)?;
                let reviewing = job.payload.kind() == Kind::Review;
                let placing = job.payload.kind() == Kind::Concepts;
                let mut planned = false;
                if placing {
                    concepts::plan_page(transaction, claim)?;
                } else if reviewing {
                    planned = review::plan_page(transaction, claim, &mut failures)?;
                } else if job.analysis.is_some() {
                    analysis::plan_page(transaction, claim)?;
                } else {
                transaction.run(
                "MATCH (t:AGRTask {job_id: $job})
                 WHERE t.photo_revision IS NOT NULL AND t.state IN ['ready','waiting','leased','sampling','framed']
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
                     WHERE (t.state = 'ready' OR (t.state = 'leased' AND t.lease <> $generation))
                       // One frame of a video at a time, in elapsed order.
                       AND (t.parent IS NULL OR NOT EXISTS {{
                           MATCH (s:AGRTask {{parent: t.parent}})
                           WHERE s.frame < t.frame AND s.state IN ['ready', 'leased', 'waiting']
                       }})
                     WITH t ORDER BY t.photo_position, t.key LIMIT $limit
                     SET t.state = 'leased', t.lease = $generation
                     WITH t OPTIONAL MATCH (m:AGRMedia {{id: t.item}})
                     RETURN {TASK}, coalesce(t.analysis_revision, t.photo_revision, m.digest, ''),
                         head(COLLECT {{ MATCH (a:AGRAttempt {{task: t.key}})
                             WHERE a.result IS NOT NULL RETURN a.id ORDER BY a.id }}), t.frame,
                         // Saved text escapes its quotes, so only the state matches.
                         coalesce(t.analysis_feedback CONTAINS '\"step\":\"search\"', false)"
                ),
                json!({"job": claim.job_id, "generation": claim.generation, "limit": limit}),
            )?;
                let leases = rows.iter()
                .map(|row| {
                    Some(Lease {
                        task: AiTask {
                            frame: match row.get(9)? {
                                Value::Null => None,
                                ordinal => Some(u32::try_from(ordinal.as_u64()?).ok()?),
                            },
                            ..task(row)?
                        },
                        generation: claim.generation,
                        revision: row.get(7)?.as_str()?.into(),
                        held: row.get(8)?.as_str().map(str::to_owned),
                        search: row.get(10)?.as_bool()?,
                    })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(Failure::Protocol)?;
                if job.analysis.is_none() || placing || leases.is_empty() {
                    return Ok((leases, planned));
                }
                let mut ready = Vec::with_capacity(leases.len());
                for lease in leases {
                    if reviewing {
                        let item = &lease.task.item;
                        if review::freshness(transaction, &claim.job_id, item)?
                            == review::Freshness::Current
                        {
                            ready.push(lease);
                        } else {
                            failures.extend(review::changed(transaction, &lease)?);
                        }
                    } else if analysis::current(transaction, &lease)? {
                        ready.push(lease);
                    } else {
                        analysis::skip(transaction, &lease)?;
                    }
                }
                Ok((ready, true))
            })?;
            for cause in failures {
                cause.trace(self, None);
            }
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
            if lease.task.category == Task::ReviewTriples
                && review::freshness(transaction, &lease.task.job_id, &lease.task.item)?
                    != review::Freshness::Current
            {
                review::changed(transaction, lease)?;
                return Ok(Err(StoreError::Rejected));
            }
            if lease.task.category == Task::PlaceConcepts && !concepts::current(transaction, lease)? {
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
                "MATCH (t:AGRTask {key: $key}) SET t.attempt_serial=coalesce(t.attempt_serial,t.attempts)+1, t.attempts = t.attempts + 1 RETURN t.attempt_serial",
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
        self.release_with_capture(attempt_id, false)
    }

    fn release_capture(&self, attempt_id: &str) -> Result<(), StoreError> {
        self.release_with_capture(attempt_id, true)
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
                keep = match job.payload.kind() {
                    Kind::Review => review::retain(transaction, &attempt, result)?,
                    Kind::Concepts => concepts::retain(transaction, &attempt, result)?,
                    _ => analysis::retain(transaction, &attempt, result)?,
                };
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
        self.publish_traced(lease, attempt_id, None)
    }

    fn publish_traced(
        &self,
        lease: &Lease,
        attempt_id: &str,
        call_id: Option<u64>,
    ) -> Result<bool, StoreError> {
        let mut failure = None;
        let mut response = None;
        let mut described = None;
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
                return Ok(analysis::publish(transaction, &job, lease, &attempt, &mut failure, &mut response)?);
            }
            let placing = lease.task.category == Task::PlaceConcepts;
            if placing || lease.task.category == Task::ReviewTriples {
                let receipt = if placing { concepts::receipt } else { review::receipt };
                if receipt(transaction, lease, attempt_id)? {
                    return Ok(true);
                }
                if job.state != State::Running || job.generation != lease.generation
                    || !holds(transaction, lease)?
                {
                    return Ok(false);
                }
                let attempt = load_attempt(transaction, attempt_id)?;
                let publish = if placing { concepts::publish } else { review::publish };
                return Ok(publish(transaction, &job, lease, &attempt, &mut failure)?);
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
            if lease.task.frame.is_some() {
                described=stage_frame(transaction, &job, lease, &attempt)?;
                return Ok(true);
            }
            if photo.is_some() {
                described=stage_photo(transaction, &job, lease, &attempt)?;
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
        let published = if published.is_err()
            && matches!(
                lease.task.category,
                Task::BuildTriples | Task::ReviewTriples | Task::PlaceConcepts
            ) {
            let store = self.0.store();
            let transaction = store.lock(&self.0.library_id)?;
            let receipt = match lease.task.category {
                Task::ReviewTriples => review::receipt,
                Task::PlaceConcepts => concepts::receipt,
                _ => analysis::receipt,
            };
            if receipt(&transaction, lease, attempt_id)? {
                Ok(true)
            } else {
                published
            }
        } else {
            published
        }?;
        if let Some(cause) = failure {
            cause.trace(self, call_id);
        }
        if let Some(response) = response {
            response.trace(self, lease, attempt_id, call_id);
        }
        if let Some(result) = described
            && let Some(sink) = &self.0.exchanges
        {
            let context = agr_domain::exchanges::Context {
                library: self.0.library_id.clone(),
                run: lease.task.key(),
                attempt: Some(attempt_id.into()),
                stage: lease.task.category.id().into(),
                job: Some(lease.task.job_id.clone()),
                item: Some(lease.task.item.clone()),
                media: Vec::new(),
                binding: json!({"source_attempts":result["source_attempts"],"revision":lease.revision}),
            };
            sink.event(
                &context,
                &format!("described:{attempt_id}"),
                "description_published",
                &result,
            );
        }
        Ok(published)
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
                 SET t.state = 'waiting', t.wait = $code, t.lease = null,
                     // The next run asks the search services again.
                     t.attempts = CASE WHEN $again THEN 0 ELSE t.attempts END",
                json!({"key": lease.task.key(), "generation": lease.generation, "code": code,
                    "again": wait == Wait::Reason(WaitReason::WebSearch)}),
            )?;
            Ok(())
        })
    }

    fn fail(&self, lease: &Lease) -> Result<(), StoreError> {
        self.fail_traced(lease, None)
    }

    fn fail_traced(&self, lease: &Lease, call_id: Option<u64>) -> Result<(), StoreError> {
        self.fail_task(lease, FailureCause::RequestFailed, call_id)
    }

    fn fail_preparation(&self, lease: &Lease) -> Result<(), StoreError> {
        self.fail_task(lease, FailureCause::InputUnavailable, None)
    }
}

impl Jobs {
    fn release_with_capture(
        &self,
        attempt_id: &str,
        failed_capture: bool,
    ) -> Result<(), StoreError> {
        self.write(|transaction| {
            let mut attempt = load_attempt(transaction, attempt_id)?;
            if attempt.settled.is_some() {
                return Ok(());
            }
            if failed_capture {
                transaction.run(
                    "MATCH (t:AGRTask {key:$key}) WHERE t.attempts>0 SET t.attempts=t.attempts-1",
                    json!({"key":attempt.task}),
                )?;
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

    fn fail_task(
        &self,
        lease: &Lease,
        cause: FailureCause,
        call_id: Option<u64>,
    ) -> Result<(), StoreError> {
        let mut failure = None;
        self.write(|transaction| {
            let mut job = running(transaction, &lease.task.job_id, lease.generation)?;
            if lease.task.category == Task::BuildTriples && job.analysis.is_some() {
                if holds(transaction, lease)? {
                    analysis::dispatch_failed(transaction, lease, cause, &mut failure)?;
                }
                return Ok(());
            }
            if lease.task.category == Task::ReviewTriples {
                if holds(transaction, lease)? {
                    failure = review::dispatch_failed(transaction, lease, cause)?;
                }
                return Ok(());
            }
            if lease.task.category == Task::PlaceConcepts {
                if holds(transaction, lease)? {
                    concepts::fail(transaction, lease, cause)?;
                    failure = Some(cause);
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
                    // A failed frame retires its siblings and fails the video once.
                    retire_photo(transaction, lease, "failed")?;
                    describe_problem(
                        transaction,
                        &lease.task.job_id,
                        &lease.task.item,
                        lease.task.category,
                        row[1].as_u64().unwrap_or_default(),
                    )?;
                }
                job.calls.failed += 1;
                save_job(transaction, &job)?;
            }
            Ok(())
        })?;
        if let Some(cause) = failure {
            cause.trace(self, call_id);
        }
        Ok(())
    }
}
