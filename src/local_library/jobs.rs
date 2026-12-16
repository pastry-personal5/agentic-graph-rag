//! Job records in Neo4j. Each change runs behind the library's write lock and
//! goes through the core's transition rules.

use super::{Failure, Fault, imports::receipt, interrupt, neo4j::Transaction, writable::Writable};
use agentic_graph_rag_core::{
    import::{Account, Interruption, Issue},
    jobs::{
        Claim, Event, Job, JobStore, Kind, Payload, Progress, Queued, Reason, Request, Selection,
        State, StoreError, UpdateCheckpoint,
    },
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, LazyLock},
    time::{SystemTime, UNIX_EPOCH},
};

/// Returns each job with its import session, if the export was checked.
// shortcut: counting failed entries reads every issue of the import, about
// half a second for 120,000. Store the count on the session if that grows.
static FIELDS: LazyLock<String> = LazyLock::new(|| {
    let failed = Issue::FAILED
        .map(|issue| format!("'{}'", issue.code()))
        .join(", ");
    format!(
        "OPTIONAL MATCH (i:AGRImport {{request_id: j.id}})
         RETURN j.id, j.address, j.folder, j.paths, j.state, j.reason, j.sequence, j.generation,
             j.created_ms, j.started_ms, j.settled_ms,
             i.cursor, i.created, i.reused, i.skipped, i.issues, i.total,
             COUNT {{ MATCH (x:AGRIssue {{import_id: i.id}}) WHERE x.code IN [{failed}] }},
             j.kind, j.update_account, j.update_start, j.update_step, j.update_anchor,
             j.update_occurrence, j.update_added, j.update_matched, j.update_failed, i.suppressed, j.update_suppressed"
    )
});

// shortcut: one page holds the whole Jobs list, add paging when an owner can
// have more than 100 unfinished jobs.
const ACTIVE: &str = "MATCH (j:AGRJob) WHERE j.state IN ['running', 'queued', 'stopped']
    WITH j, CASE j.state WHEN 'running' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END AS place
    ORDER BY place, CASE place WHEN 1 THEN j.sequence ELSE -j.settled_ms END, j.id LIMIT 100 WITH j, place";

fn job(row: &[Value]) -> Result<Job, Failure> {
    let parsed = (|| {
        let text = |index: usize| row.get(index)?.as_str().map(str::to_owned);
        let kind = match row.get(18)? {
            Value::Null => "import",
            value => value.as_str()?,
        };
        let payload = match kind {
            "update" => Payload::Update {
                account_id: text(19)?,
                start_item: text(20)?,
            },
            "import" => {
                let paths = row[3]
                    .as_array()?
                    .iter()
                    .map(|path| path.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()?;
                let selection = if row[2].as_bool()? {
                    Selection::Folder(paths.into_iter().next()?)
                } else {
                    Selection::Archives(paths)
                };
                Payload::Import(selection)
            }
            _ => return None,
        };
        let reason = match &row[5] {
            Value::Null => None,
            code => Some(Reason::from_code(code.as_str()?)?),
        };
        let progress = match &row[16] {
            Value::Null => None,
            total => {
                let mut receipt = receipt(&row[11..16])?;
                receipt.totals.suppressed = row.get(27)?.as_u64().unwrap_or_default();
                Some(Progress {
                    cursor: receipt.cursor,
                    total: total.as_u64()?,
                    totals: receipt.totals,
                    failed: row.get(17)?.as_u64()?,
                })
            }
        };
        let checkpoint = match row.get(21)? {
            Value::Null => None,
            step if payload.kind() == Kind::Update => Some(Box::new(UpdateCheckpoint {
                step: step.as_u64()?,
                anchor: text(22)?,
                occurrence: text(23),
                added: row.get(24)?.as_u64()?,
                matched: row.get(25)?.as_u64()?,
                failed: row.get(26)?.as_u64()?,
                suppressed: row.get(28)?.as_u64().unwrap_or_default(),
            })),
            _ => return None,
        };
        Some(Job {
            id: text(0)?,
            account: Account::new(row[1].as_str()?).ok()?,
            payload,
            state: State::from_code(row[4].as_str()?)?,
            reason,
            sequence: row[6].as_i64()?,
            generation: row[7].as_u64()?,
            created_ms: row[8].as_u64()?,
            started_ms: row[9].as_u64(),
            settled_ms: row[10].as_u64(),
            progress,
            checkpoint,
        })
    })();
    parsed.ok_or(Failure::Protocol)
}

fn jobs(rows: &[Vec<Value>]) -> Result<Vec<Job>, Failure> {
    rows.iter().map(|row| job(row)).collect()
}

fn load(transaction: &Transaction<'_>, id: &str) -> Result<Option<Job>, Failure> {
    let rows = transaction.run(
        &format!("MATCH (j:AGRJob|AGRUpdateSession {{id: $id}}) {}", *FIELDS),
        json!({ "id": id }),
    )?;
    Ok(jobs(&rows)?.pop())
}

fn queued(transaction: &Transaction<'_>) -> Result<Queued, Failure> {
    let rows = transaction.run(
        "MATCH (j:AGRJob {state: 'queued'}) RETURN min(j.sequence), max(j.sequence)",
        json!({}),
    )?;
    let row = rows.first().ok_or(Failure::Protocol)?;
    Ok(row[0].as_i64().zip(row[1].as_i64()))
}

fn save(transaction: &Transaction<'_>, job: &Job) -> Result<(), Failure> {
    let properties = properties(job);
    transaction
        .run(
            "MERGE (j:AGRJob {id: $id}) SET j += $properties",
            json!({"id": job.id, "properties": properties}),
        )
        .map(|_| ())
}

fn properties(job: &Job) -> Value {
    let (folder, paths, account, start) = match &job.payload {
        Payload::Import(Selection::Folder(path)) => {
            (Some(true), Some(std::slice::from_ref(path)), None, None)
        }
        Payload::Import(Selection::Archives(paths)) => {
            (Some(false), Some(paths.as_slice()), None, None)
        }
        Payload::Update {
            account_id,
            start_item,
        } => (None, None, Some(account_id), Some(start_item)),
    };
    json!({
        "kind": job.payload.kind().code(), "address": job.account.address, "account_key": job.account.key,
        "folder": folder, "paths": paths, "update_account": account, "update_start": start,
        "state": job.state.code(), "reason": job.reason.map(Reason::code),
        "sequence": job.sequence, "generation": job.generation,
        "created_ms": job.created_ms, "started_ms": job.started_ms, "settled_ms": job.settled_ms,
    })
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Reject a write from a run that was stopped, canceled or replaced. Every
/// batch asks, so leave out the issue count that `load` makes.
pub(super) fn require_running(
    transaction: &Transaction<'_>,
    claim: &Claim,
) -> Result<(), super::ImportError> {
    let rows = transaction.run(
        "MATCH (j:AGRJob {id: $id, state: $state, generation: $generation})
         WHERE coalesce(j.kind, 'import') = 'import' RETURN j.id",
        json!({
            "id": claim.job_id, "state": State::Running.code(), "generation": claim.generation,
        }),
    )?;
    match rows.is_empty() {
        true => Err(Interruption::NotRunning.into()),
        false => Ok(()),
    }
}

/// Mark the job Done in the transaction that finishes its import.
pub(super) fn finish(
    transaction: &Transaction<'_>,
    claim: &Claim,
) -> Result<(), super::ImportError> {
    let mut job = load(transaction, &claim.job_id)?.ok_or(Interruption::NotRunning)?;
    job.apply(claim.generation, &Event::Finish, None, now_ms())
        .map_err(|_| Interruption::NotRunning)?;
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) SET j += $properties RETURN j.id",
        json!({"id": job.id, "properties": properties(&job)}),
    )?;
    Ok(())
}

/// The job store of an open library.
pub struct Jobs(pub Arc<Writable>);

impl Jobs {
    /// Migrate legacy update records in place so their references keep the same ID.
    pub fn recover_updates(&self, pending: Option<&(Claim, Reason)>) -> Result<(), Failure> {
        let _owner = self.0.lock_playback()?;
        let _files = self.0.lock_files()?;
        let store = self.0.store();
        store.prepare_update_sessions()?;
        let transaction = store.lock(&self.0.library_id)?;
        transaction.run(
            "MATCH (j:AGRJob {kind: 'update'})
             SET j:AGRUpdateSession, j.interval_seconds = coalesce(j.interval_seconds, $seconds)
             REMOVE j:AGRJob",
            json!({"seconds": agentic_graph_rag_core::update::DEFAULT_INTERVAL_SECONDS}),
        )?;
        transaction.run(
            "MATCH (j:AGRUpdateSession) WHERE j.state IN ['running', 'queued']
             SET j.state = 'stopped',
                 j.reason = CASE WHEN j.id = $job AND j.generation = $generation
                                 THEN $reason ELSE 'app_closed' END,
                 j.settled_ms = $now,
                 j.generation = j.generation + 1",
            json!({
                "now": now_ms(),
                "job": pending.map(|(claim, _)| &claim.job_id),
                "generation": pending.map(|(claim, _)| claim.generation),
                "reason": pending.map(|(_, reason)| reason.code()),
            }),
        )?;
        transaction.commit()
    }

    pub fn begin_update(
        &self,
        request: Request,
        resume: Option<&str>,
        seconds: u32,
    ) -> Result<(Job, u32), Failure> {
        let Payload::Update {
            account_id,
            start_item,
        } = &request.payload
        else {
            return Err(Failure::Protocol);
        };
        let _files = self.0.lock_files()?;
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        if transaction
            .run(
                "MATCH (a:AGRAccount {id: $id, key: $key, imported: true}) RETURN a.id",
                json!({"id": account_id, "key": request.account.key}),
            )?
            .is_empty()
        {
            return Err(Failure::ImportIncomplete);
        }
        let (mut job, seconds) = match resume {
            Some(id) => {
                let mut saved = load(&transaction, id)?.ok_or(Failure::Protocol)?;
                let Payload::Update {
                    account_id: saved_account,
                    start_item: saved_start,
                } = &saved.payload
                else {
                    return Err(Failure::Protocol);
                };
                let anchor = saved
                    .checkpoint
                    .as_ref()
                    .map_or(saved_start, |step| &step.anchor);
                if saved.state != State::Stopped
                    || saved_account != account_id
                    || anchor != start_item
                {
                    return Err(Failure::Protocol);
                }
                let rows = transaction.run(
                    "MATCH (j:AGRUpdateSession {id: $id}) RETURN j.interval_seconds",
                    json!({"id": id}),
                )?;
                let [row] = rows.as_slice() else {
                    return Err(Failure::Protocol);
                };
                let seconds = row[0]
                    .as_u64()
                    .and_then(|seconds| u32::try_from(seconds).ok())
                    .filter(|seconds| *seconds > 0)
                    .unwrap_or(agentic_graph_rag_core::update::DEFAULT_INTERVAL_SECONDS);
                saved
                    .apply(saved.generation, &Event::Resume, None, now_ms())
                    .map_err(|_| Failure::Protocol)?;
                (saved, seconds)
            }
            None => {
                if seconds == 0 || load(&transaction, &request.id)?.is_some() {
                    return Err(Failure::Protocol);
                }
                (Job::new(request, None, now_ms()), seconds)
            }
        };
        job.apply(job.generation, &Event::Claim, None, now_ms())
            .map_err(|_| Failure::Protocol)?;
        transaction.run(
            "MERGE (j:AGRUpdateSession {id: $id})
             SET j += $properties, j.interval_seconds = $seconds",
            json!({"id": job.id, "properties": properties(&job), "seconds": seconds}),
        )?;
        let expected_generation = job.generation;
        let job = self.commit(transaction, None, job)?;
        if job.state != State::Running || job.generation != expected_generation {
            return Err(Failure::Protocol);
        }
        Ok((job, seconds))
    }

    pub fn interrupt_update(&self, job: &Job, reason: Reason) -> Result<(), Failure> {
        let _files = self.0.lock_files()?;
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        transaction.run(
            "MATCH (j:AGRUpdateSession {id: $id, state: 'running', generation: $generation})
             SET j.state = 'stopped', j.reason = $reason, j.generation = j.generation + 1,
                 j.settled_ms = $now",
            json!({"id": job.id, "generation": job.generation, "reason": reason.code(), "now": now_ms()}),
        )?;
        transaction.commit()
    }

    /// Commit, then settle a lost reply by reading the job again. Another
    /// command can follow ours before that read, so return what it finds.
    fn commit(
        &self,
        transaction: Transaction<'_>,
        before: Option<&Job>,
        job: Job,
    ) -> Result<Job, Failure> {
        interrupt(Fault::BeforeCommit)?;
        let sent = transaction
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost));
        interrupt(Fault::StoppedAfterCommit)?;
        if let Err(reason) = sent {
            let store = self.0.store();
            let found = load(&store.lock(&self.0.library_id)?, &job.id)?;
            return found.filter(|found| Some(found) != before).ok_or(reason);
        }
        Ok(job)
    }

    fn read(&self, query: &str, parameters: Value) -> Result<Vec<Job>, StoreError> {
        let rows = self
            .0
            .store()
            .select(&format!("{query} {}", *FIELDS), parameters)?;
        Ok(jobs(&rows)?)
    }
}

impl From<Failure> for StoreError {
    fn from(_: Failure) -> Self {
        Self::Unavailable
    }
}

impl JobStore for Jobs {
    fn recover(&self, app_closed: bool) -> Result<Vec<Job>, StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        let rows = transaction.run(
            &format!(
                "MATCH (j:AGRJob) WHERE j.state IN ['running', 'queued'] {}",
                *FIELDS
            ),
            json!({}),
        )?;
        let mut changed = vec![];
        for mut job in jobs(&rows)? {
            if let Some(event) = job.leftover(app_closed) {
                job.apply(job.generation, &event, None, now_ms())?;
                save(&transaction, &job)?;
                changed.push(job);
            }
        }
        transaction.commit()?;
        Ok(changed)
    }

    fn add(&self, request: &Request) -> Result<Job, StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        if let Some(job) = load(&transaction, &request.id)? {
            return Ok(job);
        }
        let job = Job::new(request.clone(), queued(&transaction)?, now_ms());
        save(&transaction, &job)?;
        Ok(self.commit(transaction, None, job)?)
    }

    fn apply(&self, id: &str, generation: u64, event: &Event) -> Result<Job, StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        if transaction
            .run("MATCH (j:AGRJob {id: $id}) RETURN j.id", json!({"id": id}))?
            .is_empty()
        {
            return Err(StoreError::Rejected);
        }
        let before = load(&transaction, id)?.ok_or(StoreError::Rejected)?;
        let mut job = before.clone();
        job.apply(generation, event, queued(&transaction)?, now_ms())?;
        if job == before {
            return Ok(job);
        }
        save(&transaction, &job)?;
        Ok(self.commit(transaction, Some(&before), job)?)
    }

    fn claim(&self) -> Result<Option<Job>, StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        let next = transaction.run(
            &format!(
                "MATCH (j:AGRJob {{state: 'queued'}}) WHERE NOT EXISTS {{ MATCH (:AGRJob {{state: 'running'}}) }}
                 WITH j ORDER BY j.sequence LIMIT 1 {}",
                *FIELDS
            ),
            json!({}),
        )?;
        let Some(before) = jobs(&next)?.pop() else {
            return Ok(None);
        };
        let mut job = before.clone();
        job.apply(job.generation, &Event::Claim, None, now_ms())?;
        save(&transaction, &job)?;
        let job = self.commit(transaction, Some(&before), job)?;
        Ok((job.state == State::Running).then_some(job))
    }

    fn job(&self, id: &str) -> Result<Option<Job>, StoreError> {
        Ok(self
            .read(
                "MATCH (j:AGRJob|AGRUpdateSession {id: $id})",
                json!({ "id": id }),
            )?
            .pop())
    }

    fn active(&self) -> Result<Vec<Job>, StoreError> {
        let mut jobs = self.read(ACTIVE, json!({}))?;
        // The optional match does not promise to keep the page's order.
        jobs.sort_by_key(|job| match job.state {
            State::Running => (0, 0),
            State::Queued => (1, job.sequence),
            _ => (2, -(job.settled_ms.unwrap_or_default() as i64)),
        });
        Ok(jobs)
    }

    fn latest(&self) -> Result<Vec<Job>, StoreError> {
        self.read(
            "MATCH (j:AGRJob|AGRUpdateSession)
             WHERE j.state IN ['done', 'failed'] OR (j:AGRUpdateSession AND j.state = 'stopped'
                 AND NOT j.reason IN ['owner', 'app_closed'])
             WITH j ORDER BY j.settled_ms DESC, j.id
             WITH j.account_key AS account, coalesce(j.kind, 'import') AS kind, head(collect(j)) AS j",
            json!({}),
        )
    }

    fn history(
        &self,
        kind: Kind,
        after: Option<(u64, &str)>,
        limit: usize,
    ) -> Result<Vec<Job>, StoreError> {
        let (created, id) = after.unwrap_or((i64::MAX as u64, ""));
        let mut jobs = self.read(
            "MATCH (j:AGRJob|AGRUpdateSession {kind: $kind})
             WHERE j.created_ms < $created OR (j.created_ms = $created AND j.id < $id)
             WITH j ORDER BY j.created_ms DESC, j.id DESC LIMIT $limit",
            json!({ "kind": kind.code(), "created": created, "id": id, "limit": limit }),
        )?;
        jobs.sort_by(|a, b| (b.created_ms, &b.id).cmp(&(a.created_ms, &a.id)));
        Ok(jobs)
    }

    fn missing_thumbnails(&self) -> Result<u64, StoreError> {
        let rows = self.0.store().select(
            "MATCH (i:AGRIssue) WHERE i.key STARTS WITH 'thumbnail:' AND NOT i.resolved RETURN count(i)",
            json!({}),
        )?;
        Ok(rows
            .first()
            .and_then(|row| row[0].as_u64())
            .ok_or(Failure::Protocol)?)
    }
}

#[cfg(test)]
impl Writable {
    /// Give an import test the Running job that its writes require.
    pub fn fixture_claim(&self, job_id: &str) -> Claim {
        let request = Request {
            id: job_id.into(),
            account: Account::new("fixture@example.com").unwrap(),
            payload: Payload::Import(Selection::Folder("/fixture".into())),
        };
        let store = self.store();
        let transaction = store.lock(&self.library_id).unwrap();
        if load(&transaction, job_id).unwrap().is_none() {
            let mut job = Job::new(request, None, 1);
            job.apply(0, &Event::Claim, None, 1).unwrap();
            save(&transaction, &job).unwrap();
            transaction.commit().unwrap();
        }
        Claim {
            job_id: job_id.into(),
            generation: 0,
        }
    }
}
