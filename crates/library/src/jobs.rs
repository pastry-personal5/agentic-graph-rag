//! Job records in Neo4j. Each change runs behind the library's write lock and
//! goes through the core's transition rules.

use super::{Failure, Fault, imports::receipt, interrupt, neo4j::Transaction, writable::Writable};
use agr_domain::{
    import::{Account, Hasher, Interruption, Issue},
    jobs::{
        AnalysisProgress, Calls, Claim, Event, Job, JobStore, Kind, Origin, Payload, Progress,
        Queued, Reason, Request, ReviewScope, Selection, State, StoreError, UpdateCheckpoint,
    },
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{Arc, LazyLock},
    time::{SystemTime, UNIX_EPOCH},
};

/// Returns each job with its import session, if the export was checked.
// shortcut: counting failed entries reads every issue of the import, about
// half a second for 120,000. Store the count on the session if that grows.
static FIELDS: LazyLock<String> = LazyLock::new(|| {
    let waiting = super::analysis::WAITING;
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
             j.update_occurrence, j.update_added, j.update_matched, j.update_failed, i.suppressed, j.update_suppressed,
             j.calls_limit, j.calls_used, j.calls_reserved, j.calls_failed, j.calls_described,
             CASE WHEN j.state = 'done' AND j.calls_described > 0 THEN COUNT {{
                 MATCH (t:AGRTask {{job_id: j.id, state: 'done'}})
                 WHERE t.category IN ['photo_description', 'video_description'] AND t.parent IS NULL
                 MATCH (:AGRGeneratedText {{id: t.key}})-[:AGR_TEXT_OF]->(m:AGRMedia)
                 WHERE {waiting}
                 RETURN DISTINCT m.id
             }} ELSE 0 END,
             j.analysis_account, j.analysis_all, j.analysis_total, j.analysis_succeeded,
             j.analysis_skipped, j.analysis_triples, j.analysis_estimate, j.remove_summary, j.reimport_through,
             j.look_up_capture_places, j.index_account, j.index_failed, j.reason_detail,
             j.review_from, j.review_to, j.review_zone, j.review_selected, j.review_calls, j.review_kept, j.review_checked,
             j.analysis_web_reason, j.follow_up_limit, j.follow_up_items, j.follow_up_of, j.follow_up_of_kind"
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
        let follow_up = row
            .get(56)?
            .as_u64()
            .and_then(|limit| u32::try_from(limit).ok());
        let payload = match kind {
            "index" => Payload::Index {
                account_id: text(45),
            },
            "analyze" => Payload::Analyze {
                account_id: text(35),
                all: row[36].as_bool()?,
                estimated_items: row[41].as_u64()?,
                follow_up,
            },
            "review" => Payload::Review {
                scope: if row.get(51)?.as_bool()? {
                    ReviewScope::Selected(vec![])
                } else {
                    ReviewScope::Filter {
                        account_id: text(35),
                        all: row[36].as_bool()?,
                        from: text(48),
                        to: text(49),
                        zone: text(50)?,
                    }
                },
                estimated_items: row[41].as_u64()?,
                estimated_calls: row.get(52)?.as_u64()?,
            },
            "concepts" => Payload::Concepts {
                all: row[36].as_bool()?,
                estimated_labels: row[41].as_u64()?,
                estimated_calls: row.get(52)?.as_u64()?,
            },
            "remove" => Payload::Remove {
                summary: text(42)?,
                media_ids: vec![],
            },
            "update" => Payload::Update {
                account_id: text(19)?,
                start_item: text(20)?,
                follow_up,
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
                Payload::Import {
                    selection,
                    reimport: row.get(43)?.as_u64().is_some(),
                    look_up_capture_places: row.get(44)?.as_bool().unwrap_or(true),
                    follow_up,
                }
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
            // A review that an analysis added keeps that run's account, if any.
            account: if matches!(
                payload,
                Payload::Analyze {
                    account_id: None,
                    ..
                } | Payload::Index { account_id: None }
                    | Payload::Remove { .. }
                    | Payload::Concepts { .. }
                    | Payload::Review {
                        scope: ReviewScope::Filter {
                            account_id: None,
                            ..
                        },
                        ..
                    }
            ) || (matches!(
                payload,
                Payload::Review {
                    scope: ReviewScope::Selected(_),
                    ..
                }
            ) && row[1].as_str().is_none_or(str::is_empty))
            {
                Account {
                    key: String::new(),
                    address: String::new(),
                }
            } else {
                Account::new(row[1].as_str()?).ok()?
            },
            payload,
            state: State::from_code(row[4].as_str()?)?,
            reason,
            reason_detail: row.get(47).and_then(Value::as_str).map(str::to_owned),
            sequence: row[6].as_i64()?,
            generation: row[7].as_u64()?,
            created_ms: row[8].as_u64()?,
            started_ms: row[9].as_u64(),
            settled_ms: row[10].as_u64(),
            progress,
            checkpoint,
            analysis: row[37].as_u64().map(|total| AnalysisProgress {
                total,
                succeeded: row[38].as_u64().unwrap_or_default(),
                skipped: row[39].as_u64().unwrap_or_default(),
                failed: row[46]
                    .as_u64()
                    .or_else(|| row[32].as_u64())
                    .unwrap_or_default(),
                triples: row[40].as_u64().unwrap_or_default(),
                kept: row[53].as_u64().unwrap_or_default(),
                checked: row[54].as_u64().unwrap_or_default(),
            }),
            web_reason: text(55),
            follow_up_items: row.get(57)?.as_u64(),
            origin: match text(58) {
                Some(job_id) => Some(Origin {
                    job_id,
                    kind: [Kind::Import, Kind::Update, Kind::Analyze]
                        .into_iter()
                        .find(|kind| Some(kind.code()) == row[59].as_str())?,
                }),
                None => None,
            },
            // Jobs from schema 7 have no counts.
            calls: Calls {
                limit: row
                    .get(29)?
                    .as_u64()
                    .and_then(|limit| u32::try_from(limit).ok()),
                used: row.get(30)?.as_u64().unwrap_or_default(),
                reserved: row.get(31)?.as_u64().unwrap_or_default(),
                failed: row.get(32)?.as_u64().unwrap_or_default(),
                described: row.get(33)?.as_u64().unwrap_or_default(),
                waiting_analysis: row.get(34)?.as_u64().unwrap_or_default(),
            },
        })
    })();
    parsed.ok_or(Failure::Protocol)
}

fn jobs(rows: &[Vec<Value>]) -> Result<Vec<Job>, Failure> {
    rows.iter().map(|row| job(row)).collect()
}

pub(super) fn load(transaction: &Transaction<'_>, id: &str) -> Result<Option<Job>, Failure> {
    let rows = transaction.run(
        &format!("MATCH (j:AGRJob|AGRUpdateSession {{id: $id}}) {}", *FIELDS),
        json!({ "id": id }),
    )?;
    Ok(jobs(&rows)?.pop())
}

pub(super) fn queued(transaction: &Transaction<'_>) -> Result<Queued, Failure> {
    let rows = transaction.run(
        "MATCH (j:AGRJob {state: 'queued'}) RETURN min(j.sequence), max(j.sequence)",
        json!({}),
    )?;
    let row = rows.first().ok_or(Failure::Protocol)?;
    Ok(row[0].as_i64().zip(row[1].as_i64()))
}

pub(super) fn save(transaction: &Transaction<'_>, job: &Job) -> Result<(), Failure> {
    let properties = properties(job);
    transaction
        .run(
            "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) SET j += $properties",
            json!({"id": job.id, "properties": properties}),
        )
        .map(|_| ())
}

pub(super) fn create(transaction: &Transaction<'_>, job: &Job) -> Result<(), Failure> {
    transaction.run(
        "MATCH (l:AGRLibrary {key: 'library'})
         CREATE (j:AGRJob {id: $id})
         SET j.reimport_through = CASE WHEN $reimport THEN l.suppression_revision END",
        json!({"id": job.id, "reimport": job.payload.reimports_removed_photos()}),
    )?;
    save(transaction, job)?;
    if let Payload::Analyze {
        account_id,
        all,
        estimated_items,
        ..
    } = &job.payload
    {
        transaction.run(
            "MATCH (j:AGRJob {id: $id}) SET j.analysis_account = $account, j.analysis_all = $all, j.analysis_estimate = $estimate",
            json!({"id": job.id, "account": account_id, "all": all, "estimate": estimated_items}),
        )?;
    }
    super::review::create(transaction, job)?;
    if let Payload::Concepts {
        all,
        estimated_labels,
        estimated_calls,
    } = &job.payload
    {
        transaction.run(
            "MATCH (j:AGRJob {id: $id})
             SET j.analysis_all = $all, j.analysis_estimate = $labels, j.review_calls = $calls",
            json!({"id": job.id, "all": all, "labels": estimated_labels, "calls": estimated_calls}),
        )?;
    }
    if let Payload::Index { account_id } = &job.payload {
        transaction.run(
            "MATCH (j:AGRJob {id:$id}) SET j.index_account = $account",
            json!({"id":job.id, "account":account_id}),
        )?;
    }
    // Removal progress reuses the analysis counts: succeeded items were
    // removed and skipped ones were already gone.
    if let Payload::Remove { summary, media_ids } = &job.payload {
        transaction.run(
            "MATCH (j:AGRJob {id: $id})
             SET j.remove_summary = $summary, j.analysis_total = size($ids),
                 j.analysis_succeeded = 0, j.analysis_skipped = 0
             WITH j UNWIND $ids AS media
             CREATE (j)-[:AGR_REMOVES]->(:AGRRemoveTask {media_id: media})",
            json!({"id": job.id, "summary": summary, "ids": media_ids}),
        )?;
    }
    Ok(())
}

/// The identity of a submitted import or review survives later edits to its
/// export and limit.
fn import_start_binding(request: &Request) -> Option<String> {
    if let Payload::Review { scope, .. } = &request.payload {
        let identity = json!([super::review::binding(scope), request.limit]);
        return Some(agr_domain::import::Digest::of(identity.to_string().as_bytes()).to_string());
    }
    let selection = match request.payload.export()? {
        Selection::Folder(path) => json!(["folder", path]),
        Selection::Archives(paths) => json!(["archives", paths]),
    };
    let mut identity = json!([
        request.account.address,
        selection,
        request.limit,
        request.payload.reimports_removed_photos(),
        request.payload.capture_place_preference(),
    ]);
    // Bindings saved before the option existed don't mention it.
    if let (Some(limit), Some(fields)) = (request.payload.follow_up(), identity.as_array_mut()) {
        fields.push(json!(limit));
    }
    Some(
        Hasher::new("agr-import-start-v1")
            .field(identity.to_string().as_bytes())
            .finish()
            .to_string(),
    )
}

pub(super) fn seed_photo_profiles(
    transaction: &Transaction<'_>,
    id: &str,
    frozen: Option<Option<String>>,
) -> Result<(), Failure> {
    if let Some(description) = frozen {
        transaction.run(
            "MATCH (j:AGRJob|AGRUpdateSession {id: $id})
             SET j.photo_description_profile = $description",
            json!({"id": id, "description": description}),
        )?;
    }
    Ok(())
}

pub(super) fn properties(job: &Job) -> Value {
    let (folder, paths, account, start) = match &job.payload {
        Payload::Import {
            selection: Selection::Folder(path),
            ..
        } => (Some(true), Some(std::slice::from_ref(path)), None, None),
        Payload::Import {
            selection: Selection::Archives(paths),
            ..
        } => (Some(false), Some(paths.as_slice()), None, None),
        Payload::Update {
            account_id,
            start_item,
            ..
        } => (None, None, Some(account_id), Some(start_item)),
        Payload::Analyze { .. }
        | Payload::Index { .. }
        | Payload::Remove { .. }
        | Payload::Concepts { .. }
        | Payload::Review { .. } => (None, None, None, None),
    };
    json!({
        "kind": job.payload.kind().code(), "address": job.account.address, "account_key": job.account.key,
        "folder": folder, "paths": paths, "update_account": account, "update_start": start,
        "look_up_capture_places": job.payload.capture_place_preference(),
        "follow_up_limit": job.payload.follow_up(), "follow_up_items": job.follow_up_items,
        "follow_up_of": job.origin.as_ref().map(|origin| &origin.job_id),
        "follow_up_of_kind": job.origin.as_ref().map(|origin| origin.kind.code()),
        "state": job.state.code(), "reason": job.reason.map(Reason::code),
        "reason_detail": job.reason_detail,
        "sequence": job.sequence, "generation": job.generation,
        "created_ms": job.created_ms, "started_ms": job.started_ms, "settled_ms": job.settled_ms,
        "calls_limit": job.calls.limit, "calls_used": job.calls.used,
        "calls_reserved": job.calls.reserved, "calls_failed": job.calls.failed,
        "calls_described": job.calls.described,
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
    profile: Option<String>,
) -> Result<(), super::ImportError> {
    let pending = transaction.run(
        "MATCH (t:AGRTask {job_id: $job}) WHERE t.photo_revision IS NOT NULL
         AND t.state IN ['ready','waiting','leased'] RETURN t.key LIMIT 1",
        json!({"job": claim.job_id}),
    )?;
    if !pending.is_empty() {
        return Err(Failure::Protocol.into());
    }
    let mut job = load(transaction, &claim.job_id)?.ok_or(Interruption::NotRunning)?;
    job.apply(claim.generation, &Event::Finish, None, now_ms())
        .map_err(|_| Interruption::NotRunning)?;
    super::follow_up::enroll(transaction, &mut job, profile)?;
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) SET j += $properties RETURN j.id",
        json!({"id": job.id, "properties": properties(&job)}),
    )?;
    Ok(())
}

/// The job store of an open library.
pub struct Jobs(pub Arc<Writable>);

impl Jobs {
    /// Distinct addresses from accepted, visible imports in most-recent order.
    pub fn import_accounts(&self) -> Result<Vec<String>, Failure> {
        self.0.store().select(
            "MATCH (j:AGRJob)
             WHERE coalesce(j.kind, 'import') = 'import'
                 AND NOT coalesce(j.import_history_hidden, false)
                 AND NOT coalesce(j.import_recent_hidden, false) AND j.address IS NOT NULL
             WITH j ORDER BY j.created_ms DESC, j.id DESC
             WITH coalesce(j.account_key, toLower(trim(j.address))) AS key, head(collect(j)) AS latest
             RETURN latest.address ORDER BY latest.created_ms DESC, latest.id DESC",
            json!({}),
        )?.iter().map(|row| {
            row.first().and_then(Value::as_str).map(str::to_owned).ok_or(Failure::Protocol)
        }).collect()
    }

    /// Omit existing import records from account suggestions, independently of history.
    pub fn remove_recent_import_accounts(&self, key: Option<&str>) -> Result<(), StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        transaction.run(
            "MATCH (j:AGRJob)
             WHERE coalesce(j.kind, 'import') = 'import' AND j.address IS NOT NULL
                 AND ($key IS NULL OR coalesce(j.account_key, toLower(trim(j.address))) = $key)
             SET j.import_recent_hidden = true",
            json!({"key": key}),
        )?;
        if transaction.commit().is_err() {
            let remaining = self.import_accounts()?;
            if remaining.iter().any(|address| {
                key.is_none_or(|key| Account::new(address).is_ok_and(|account| account.key == key))
            }) {
                return Err(StoreError::Unavailable);
            }
        }
        Ok(())
    }

    pub fn hidden_import_ids(&self) -> Result<HashSet<String>, Failure> {
        self.0
            .store()
            .select(
                "MATCH (j:AGRJob {import_history_hidden: true}) RETURN j.id",
                json!({}),
            )?
            .iter()
            .map(|row| {
                row.first()
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or(Failure::Protocol)
            })
            .collect()
    }

    pub fn hide_import(&self, id: &str) -> Result<(), StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        let rows = transaction.run(
            "MATCH (j:AGRJob {id: $id})
             WHERE coalesce(j.kind, 'import') = 'import'
             SET j.import_history_hidden = true RETURN j.id",
            json!({"id": id}),
        )?;
        if rows.is_empty() {
            return Err(StoreError::Rejected);
        }
        if transaction.commit().is_err() {
            // The commit may have succeeded before the reply was lost.
            let rows = store.lock(&self.0.library_id)?.run(
                "MATCH (j:AGRJob {id: $id, import_history_hidden: true}) RETURN j.id",
                json!({"id": id}),
            )?;
            if rows.is_empty() {
                return Err(StoreError::Unavailable);
            }
        }
        Ok(())
    }

    /// Commit, then settle a lost reply by reading the job again. Another
    /// command can follow ours before that read, so return what it finds.
    pub(super) fn commit(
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

    fn trace_analysis_transition(&self, job: &Job) {
        if job.payload.kind() != Kind::Analyze {
            return;
        }
        let event = match (job.state, job.reason) {
            (State::Failed, _) => "job_failed",
            (State::Stopped, Some(reason))
                if !matches!(reason, Reason::Owner | Reason::AppClosed) =>
            {
                "job_blocked"
            }
            _ => return,
        };
        if let Some(log) = self.0.log.upgrade() {
            let reason = job.reason.map(Reason::code);
            log.record_analysis_trace(event, "queue", reason.as_deref().unwrap_or("unknown"), None);
        }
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
        // A reconnect in this process keeps them: their calls can still return.
        if app_closed {
            super::tasks::abandon_dispatching(&transaction)?;
            super::describe::retire_title_tasks(&transaction)?;
        }
        let rows = transaction.run(
            &format!(
                "MATCH (j:AGRJob) WHERE j.state IN ['running', 'queued'] {}",
                *FIELDS
            ),
            json!({}),
        )?;
        let mut changed = vec![];
        for mut job in jobs(&rows)? {
            if let Some(mut event) = job.leftover(app_closed) {
                let blocked = transaction.run(
                    "MATCH (w:AGRPlaceWork {job_id:$job}) WHERE w.block IS NOT NULL
                     MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(:AGRMedia {place_input:w.revision})
                     RETURN w.block ORDER BY w.position,w.key LIMIT 1",
                    json!({"job":job.id}),
                )?;
                if let Some(Reason::Place(reason)) = blocked
                    .first()
                    .and_then(|row| row[0].as_str())
                    .and_then(Reason::from_code)
                {
                    event = Event::Interrupt(Reason::Place(reason));
                }
                job.apply(job.generation, &event, None, now_ms())?;
                save(&transaction, &job)?;
                changed.push(job);
            }
        }
        transaction.commit()?;
        for job in &changed {
            self.trace_analysis_transition(job);
        }
        Ok(changed)
    }

    fn add(&self, request: &Request) -> Result<Job, StoreError> {
        let binding = import_start_binding(request);
        let photos = self.0.ai.as_ref();
        let profiles = (request.payload.kind() == Kind::Import)
            .then(|| photos.map(|service| service.describe_snapshot()))
            .flatten();
        let video = (request.payload.kind() == Kind::Import)
            .then(|| photos.and_then(|service| service.video_snapshot()))
            .flatten();
        let extraction = (request.payload.kind() == Kind::Analyze)
            .then(|| photos.and_then(|service| service.analysis_snapshot()))
            .flatten();
        let review = (request.payload.kind() == Kind::Review)
            .then(|| photos.and_then(|service| service.review_snapshot()))
            .flatten();
        let concepts = (request.payload.kind() == Kind::Concepts)
            .then(|| photos.and_then(|service| service.concepts_snapshot()))
            .flatten();
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        if let Some(job) = load(&transaction, &request.id)? {
            let rows = transaction.run(
                "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) RETURN j.import_start_binding",
                json!({"id": request.id}),
            )?;
            let saved = rows.first().and_then(|row| row[0].as_str());
            let same = if let Some(saved) = saved {
                binding.as_deref() == Some(saved)
            } else {
                let same_index_scope = match (&job.payload, &request.payload) {
                    (
                        Payload::Index {
                            account_id: existing,
                        },
                        Payload::Index {
                            account_id: incoming,
                        },
                    ) => existing == incoming,
                    _ => true,
                };
                same_index_scope
                    && job.payload.kind() == request.payload.kind()
                    && job.payload.reimports_removed_photos()
                        == request.payload.reimports_removed_photos()
                    && job.payload.capture_place_preference()
                        == request.payload.capture_place_preference()
            };
            return if same {
                Ok(job)
            } else {
                Err(StoreError::Rejected)
            };
        }
        let job = Job::new(request.clone(), queued(&transaction)?, now_ms());
        create(&transaction, &job)?;
        if let Some(binding) = binding {
            transaction.run(
                "MATCH (j:AGRJob {id: $id}) SET j.import_start_binding = $binding",
                json!({"id": job.id, "binding": binding}),
            )?;
        }
        seed_photo_profiles(&transaction, &job.id, profiles)?;
        if let Some(video) = video {
            transaction.run(
                "MATCH (j:AGRJob {id: $id}) SET j.video_description_profile = $profile",
                json!({"id":job.id,"profile":video}),
            )?;
        }
        if let Some(profile) = extraction {
            transaction.run(
                "MATCH (j:AGRJob {id: $id}) SET j.analysis_profile = $profile",
                json!({"id": job.id, "profile": profile}),
            )?;
        }
        if let Some(profile) = review {
            transaction.run(
                "MATCH (j:AGRJob {id: $id}) SET j.review_profile = $profile",
                json!({"id": job.id, "profile": profile}),
            )?;
        }
        if let Some(profile) = concepts {
            transaction.run(
                "MATCH (j:AGRJob {id: $id}) SET j.concepts_profile = $profile",
                json!({"id": job.id, "profile": profile}),
            )?;
        }
        Ok(self.commit(transaction, None, job)?)
    }

    fn apply(&self, id: &str, generation: u64, event: &Event) -> Result<Job, StoreError> {
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        let rows = transaction.run(
            "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) RETURN j:AGRUpdateSession",
            json!({"id": id}),
        )?;
        let foreground = rows
            .first()
            .and_then(|row| row[0].as_bool())
            .ok_or(StoreError::Rejected)?;
        let before = load(&transaction, id)?.ok_or(StoreError::Rejected)?;
        if foreground && !matches!(event, Event::Limit(_) | Event::Cancel) {
            return Err(StoreError::Rejected);
        }
        let mut job = before.clone();
        job.apply(generation, event, queued(&transaction)?, now_ms())?;
        if job == before {
            return Ok(job);
        }
        if *event == Event::ContinueWithoutCapturePlaces {
            super::places::skip_import_places(&transaction, &before)?;
        }
        save(&transaction, &job)?;
        if *event == Event::Cancel {
            if job.payload.kind() == Kind::Import {
                transaction.run(
                    "MATCH (r:AGRCorrectionMerge {job:$id}) DELETE r",
                    json!({"id":id}),
                )?;
            }
            if job.payload.kind() == Kind::Concepts {
                super::concepts::job::cancel(&transaction, id)?;
            }
            if job.payload.kind() == Kind::Index {
                transaction.run(
                    "MATCH (w:AGRIndexWork {job_id:$id}) WHERE w.state IN ['pending','leased']
                     SET w.state = 'canceled' REMOVE w.lease, w.thumbnail, w.recipe, w.bytes",
                    json!({"id":id}),
                )?;
            }
            let removed_places = transaction.run(
                "MATCH (w:AGRPlaceWork {job_id:$id}) DETACH DELETE w RETURN count(*)",
                json!({"id":id}),
            )?;
            if removed_places
                .first()
                .and_then(|row| row[0].as_u64())
                .unwrap_or(0)
                > 0
            {
                super::writes::advance_visible(&transaction)?;
            }
            // A canceled removal keeps nothing of the items it did not remove.
            transaction.run(
                "MATCH (:AGRJob {id: $id})-[:AGR_REMOVES]->(t:AGRRemoveTask) DETACH DELETE t",
                json!({"id": id}),
            )?;
            // Keep settlements, never the content of results.
            transaction.run(
                "MATCH (a:AGRAttempt {job_id: $id}) REMOVE a.result, a.analysis_inputs",
                json!({"id": id}),
            )?;
            transaction.run(
                "MATCH (t:AGRTask {job_id: $id}) REMOVE t.analysis_feedback, t.concept_media",
                json!({"id": id}),
            )?;
            transaction.run(
                "MATCH (t:AGRTask {job_id: $id}) WHERE t.photo_revision IS NOT NULL
                 REMOVE t.photo_stage, t.photo_source",
                json!({"id": id}),
            )?;
        }
        let transition = (job.state, job.reason, job.generation);
        let saved = self.commit(transaction, Some(&before), job)?;
        if saved.state != before.state
            && (saved.state, saved.reason, saved.generation) == transition
        {
            self.trace_analysis_transition(&saved);
        }
        Ok(saved)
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
        super::analysis::freeze(&transaction, &mut job)?;
        super::review::freeze(&transaction, &mut job)?;
        super::similarity::freeze(&transaction, &mut job)?;
        super::concepts::job::freeze(&store, &transaction, &mut job)?;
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
             WHERE NOT coalesce(j.import_history_hidden, false)
                 AND (j.created_ms < $created OR (j.created_ms = $created AND j.id < $id))
             WITH j ORDER BY j.created_ms DESC, j.id DESC LIMIT $limit",
            json!({ "kind": kind.code(), "created": created, "id": id, "limit": limit }),
        )?;
        jobs.sort_by(|a, b| (b.created_ms, &b.id).cmp(&(a.created_ms, &a.id)));
        Ok(jobs)
    }

    fn index_failures(&self) -> Result<Vec<(Option<Job>, u64)>, StoreError> {
        let rows = self.0.store().select(
            "MATCH (i:AGRIssue {code:'index_failed', resolved:false})
             RETURN i.job_id, count(i) ORDER BY i.job_id",
            json!({}),
        )?;
        rows.iter()
            .map(|row| {
                let job = match row[0].as_str() {
                    Some(id) => self.job(id)?,
                    None => None,
                };
                Ok((job, row[1].as_u64().ok_or(StoreError::Unavailable)?))
            })
            .collect()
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

#[cfg(any(test, feature = "test-support"))]
impl Writable {
    /// Give an import test the Running job that its writes require.
    pub fn fixture_claim(&self, job_id: &str) -> Claim {
        let request = Request {
            id: job_id.into(),
            account: Account::new("fixture@example.com").unwrap(),
            payload: Payload::import(Selection::Folder("/fixture".into())),
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        };
        let store = self.store();
        let transaction = store.lock(&self.library_id).unwrap();
        if load(&transaction, job_id).unwrap().is_none() {
            let mut job = Job::new(request, None, 1);
            job.apply(0, &Event::Claim, None, 1).unwrap();
            create(&transaction, &job).unwrap();
            transaction.commit().unwrap();
        }
        Claim {
            job_id: job_id.into(),
            generation: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_without_a_follow_up_keeps_its_earlier_binding() {
        let mut request = Request {
            id: "one".into(),
            account: Account::new("one@example.invalid").unwrap(),
            payload: Payload::import(Selection::Folder("/synthetic".into())),
            limit: 10,
        };
        // The fields that a binding held before the option existed.
        let earlier = json!([
            "one@example.invalid",
            ["folder", "/synthetic"],
            10,
            false,
            true
        ]);
        let earlier = Hasher::new("agr-import-start-v1")
            .field(earlier.to_string().as_bytes())
            .finish()
            .to_string();
        assert_eq!(import_start_binding(&request), Some(earlier.clone()));
        request.payload = request.payload.with_follow_up(Some(7));
        let asked = import_start_binding(&request);
        assert_ne!(asked, Some(earlier));
        request.payload = request.payload.with_follow_up(Some(8));
        assert_ne!(import_start_binding(&request), asked);
    }
}
