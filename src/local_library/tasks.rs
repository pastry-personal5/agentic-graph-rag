//! AI tasks and attempts in Neo4j. Each change runs behind the library's write
//! lock and goes through the core's settlement and fence rules.

use super::{
    Failure,
    jobs::{self, Jobs},
    neo4j::Transaction,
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
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let rows = transaction.run(
                &format!(
                    "MATCH (t:AGRTask {{job_id: $job}})
                     WHERE t.state = 'ready' OR (t.state = 'leased' AND t.lease <> $generation)
                     WITH t ORDER BY t.key LIMIT $limit
                     SET t.state = 'leased', t.lease = $generation
                     WITH t OPTIONAL MATCH (m:AGRMedia {{id: t.item}})
                     RETURN {TASK}, coalesce(m.digest, ''),
                         head(COLLECT {{ MATCH (a:AGRAttempt {{task: t.key}})
                             WHERE a.result IS NOT NULL RETURN a.id ORDER BY a.id }})"
                ),
                json!({"job": claim.job_id, "generation": claim.generation, "limit": limit}),
            )?;
            rows.iter()
                .map(|row| {
                    Some(Lease {
                        task: task(row)?,
                        generation: claim.generation,
                        revision: row.get(7)?.as_str()?.into(),
                        held: row.get(8)?.as_str().map(str::to_owned),
                    })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(Failure::Protocol.into())
        })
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
            if metered {
                let room = job.calls.reserve(default_limit);
                // A default limit saved here persists even at capacity.
                save_job(transaction, &job)?;
                if !room {
                    return Ok(None);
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
            Ok(Some(attempt))
        })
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
            let mut job = load_job(transaction, &attempt.job_id)?;
            // A removed item failed its task. Its reply recreates nothing.
            let live = transaction.run(
                "MATCH (t:AGRTask {key: $key}) WHERE t.state <> 'failed' RETURN t.key",
                json!({"key": attempt.task}),
            )?;
            let keep = job.state != State::Canceled && !live.is_empty();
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
        self.write(|transaction| {
            let job = load_job(transaction, &lease.task.job_id)?;
            let attempt = load_attempt(transaction, attempt_id)?;
            let rows = transaction.run(
                // Viewer-only media have no digest, and `lease` reads that as ''.
                "MATCH (m:AGRMedia {id: $item}) RETURN coalesce(m.digest, '')",
                json!({"item": lease.task.item}),
            )?;
            let current = rows.first().and_then(|row| row[0].as_str());
            if !(fence(&job, lease, current, &attempt) && holds(transaction, lease)?) {
                if current != Some(attempt.revision.as_str()) {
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
            // P1-M14 writes the result into the library here, under the fence.
            transaction.run(
                "MATCH (t:AGRTask {key: $key}) SET t.state = 'done', t.lease = null
                 WITH t MATCH (a:AGRAttempt {id: $id}) SET a.result = null",
                json!({"key": lease.task.key(), "id": attempt_id}),
            )?;
            Ok(true)
        })
    }

    fn park(&self, lease: &Lease, wait: Wait) -> Result<(), StoreError> {
        let code = match wait {
            Wait::CallLimit => Reason::CallLimit.code(),
            Wait::Reason(reason) => Reason::Wait(reason).code(),
        };
        self.write(|transaction| {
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
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key, state: 'leased', lease: $generation})
                 SET t.state = 'failed', t.lease = null RETURN t.key",
                json!({"key": lease.task.key(), "generation": lease.generation}),
            )?;
            if !rows.is_empty() {
                let mut job = load_job(transaction, &lease.task.job_id)?;
                job.calls.failed += 1;
                save_job(transaction, &job)?;
            }
            Ok(())
        })
    }
}
