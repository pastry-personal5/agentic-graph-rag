//! Removal markers and erasure of a shared media record.

use super::{Failure, Fault, Writable, interrupt, jobs, neo4j::Transaction, updates, writes};
use agr_domain::{
    import::{Hasher, Interruption},
    jobs::{Cancel, Claim, Event, Job, Outcome, Phase, Report},
    removal::{Account, AllowReimport, Position, Problem, RemovalStore, Remove, Removed},
    update,
};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::WrongLibrary => Self::WrongLibrary,
            _ => Self::Unavailable,
        }
    }
}

fn receipt(
    transaction: &Transaction<'_>,
    key: &str,
    binding: &str,
) -> Result<Option<Position>, Problem> {
    let rows = transaction.run(
        "MATCH (r:AGRReceipt {key: $key}) RETURN r.binding, r.group_id, r.removed_ms",
        json!({"key": key}),
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    if row[0] != binding {
        return Err(Problem::Stale);
    }
    Ok(Some(Position {
        group_id: row[1].as_str().ok_or(Failure::Protocol)?.into(),
        removed_ms: row[2].as_u64().ok_or(Failure::Protocol)?,
    }))
}

fn settle(
    library: &Writable,
    transaction: Transaction<'_>,
    key: &str,
    binding: &str,
) -> Result<(), Problem> {
    interrupt(Fault::BeforeCommit)?;
    if transaction
        .commit()
        .and_then(|()| interrupt(Fault::CommitReplyLost))
        .is_err()
    {
        let store = library.store();
        let transaction = store.lock(&library.library_id)?;
        receipt(&transaction, key, binding)?.ok_or(Problem::Unavailable)?;
    }
    Ok(())
}

pub(super) fn marked(
    transaction: &Transaction<'_>,
    account: &str,
    keys: &[&str],
) -> Result<HashMap<String, u64>, Failure> {
    transaction
        .run(
            "UNWIND $keys AS key MATCH (m:AGRRemovalMarker {key: key, account_id: $account})
         RETURN m.key, coalesce(m.revision, 0)",
            json!({"keys": keys, "account": account}),
        )?
        .iter()
        .map(|row| {
            let key = row[0].as_str().ok_or(Failure::Protocol)?;
            let revision = row[1].as_u64().ok_or(Failure::Protocol)?;
            Ok((key.to_owned(), revision))
        })
        .collect()
}

impl RemovalStore for Writable {
    fn remove(&self, request: &Remove) -> Result<Position, Problem> {
        if self.library_id != request.library_id {
            return Err(Problem::WrongLibrary);
        }
        let key = format!("remove:{}", request.command_id);
        let binding = Hasher::new("agr-remove-v1")
            .field(request.library_id.as_bytes())
            .field(request.media_id.as_bytes())
            .field(&request.revision.to_be_bytes())
            .finish()
            .to_string();
        let _files = self.lock_files()?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        if let Some(position) = receipt(&transaction, &key, &binding)? {
            drop(transaction);
            let _ = self.reconcile_exchange_removals();
            return Ok(position);
        }
        let rows = transaction.run(
            "MATCH (l:AGRLibrary {key: 'library'})
             OPTIONAL MATCH (m:AGRMedia {id: $media})
             RETURN l.revision, m.id, m.thumbnail, [(m)<-[:AGR_COPY_OF]-(c:AGRCopy) | c.account_id], coalesce(m.exchange_aliases,[])",
            json!({"media": request.media_id}),
        )?;
        let row = rows.first().ok_or(Failure::Protocol)?;
        if row[0] != request.revision {
            return Err(Problem::Stale);
        }
        if row[1].is_null() {
            return Err(Problem::Missing);
        }
        let thumbnail = row[2].as_str();
        let mut assets = super::previews::of_item(&transaction, &request.media_id)?;
        assets.extend(thumbnail.map(str::to_owned));
        let accounts = row[3].as_array().ok_or(Failure::Protocol)?;
        let mut removed_ids = row[4].as_array().ok_or(Failure::Protocol)?.clone();
        removed_ids.push(json!(request.media_id));
        let sources = transaction.run(
            "MATCH (m:AGRMedia {id: $media})<-[:AGR_SOURCE_OF]-(s:AGRSource)
             OPTIONAL MATCH (i:AGRImport {id: s.import_id})
             RETURN s.key, s.account_id, coalesce(s.kind, 'takeout'), s.viewer_item,
                s.viewer_item IS NOT NULL AND NOT EXISTS {
                    MATCH (same:AGRSource {account_id: s.account_id, viewer_item: s.viewer_item})-[:AGR_SOURCE_OF]->(other:AGRMedia)
                    WHERE other <> m
                }, CASE WHEN m.kind = 'photo' THEN i.reimport_through END",
            json!({"media": request.media_id}),
        )?;
        let mut markers = BTreeMap::new();
        let mut source_keys = Vec::with_capacity(sources.len());
        for row in &sources {
            let source = row[0].as_str().ok_or(Failure::Protocol)?;
            source_keys.push(source);
            let Some(account) = row[1].as_str() else {
                continue;
            };
            let kind = row[2].as_str().ok_or(Failure::Protocol)?;
            let cutoff = row[5].as_u64();
            markers.insert(source.to_owned(), (account, kind, cutoff));
            if kind == "takeout"
                && row[4] == true
                && let Some(viewer) = row[3].as_str()
            {
                markers
                    .entry(update::source_key(account, viewer))
                    .and_modify(|marker| marker.2 = marker.2.max(cutoff))
                    .or_insert((account, "viewer", cutoff));
            }
        }
        let markers: Vec<_> = markers
            .into_iter()
            .map(|(key, (account, kind, cutoff))| json!({"key": key, "account": account, "kind": kind, "cutoff": cutoff}))
            .collect();
        let position = Position {
            group_id: request.command_id.clone(),
            removed_ms: jobs::now_ms(),
        };
        // A marker bypassed by a previous reimport now belongs to this removal.
        // Conflicting viewer aliases keep their original group ownership.
        transaction.run(
            "MATCH (l:AGRLibrary {key: 'library'})
             CREATE (g:AGRRemoval {id: $group, removed_ms: $now, accounts: $accounts})
             CREATE (:AGRReceipt {key: $receipt, operation: 'remove', binding: $binding, group_id: $group, removed_ms: $now, exchange_media: $removed_ids})
             WITH g, l.suppression_revision + 1 AS revision UNWIND $markers AS row
             MERGE (m:AGRRemovalMarker {key: row.key})
             ON CREATE SET m.account_id = row.account, m.kind = row.kind
             WITH g, m, row, revision
             OPTIONAL MATCH (m)-[previous:AGR_MARKED_IN]->(:AGRRemoval)
             WHERE row.cutoff >= coalesce(m.revision, 0)
             DELETE previous
             SET m.revision = revision
             WITH g, m WHERE NOT EXISTS { (m)-[:AGR_MARKED_IN]->(:AGRRemoval) }
             CREATE (m)-[:AGR_MARKED_IN]->(g)",
            json!({"group": position.group_id, "now": position.removed_ms, "accounts": accounts,
                "receipt": key, "binding": binding, "markers": markers, "removed_ids":removed_ids}),
        )?;
        let labels = super::concepts::labels(&transaction, &request.media_id)?;
        super::corrections::purge(&transaction, &request.media_id)?;
        super::analysis::purge(&transaction, &request.media_id)?;
        super::concepts::forget(&transaction, &labels)?;
        super::similarity::skip_retired_work(&transaction, &json!(request.media_id))?;
        super::transfers::forget(&transaction, &request.media_id)?;
        let boundaries = cut_boundaries(&transaction, &source_keys)?;
        for statement in [
            "MATCH (m:AGRMedia {id:$media}) WHERE m.capture_place_cache IS NOT NULL
             MERGE (:AGRPlaceCacheRemoval {key:m.capture_place_cache})",
            "UNWIND $keys AS key MATCH (w:AGRPlaceWork {source:key}) DETACH DELETE w",
            "UNWIND $keys AS key MATCH (j:AGRJob|AGRUpdateSession {update_occurrence: key}) REMOVE j.update_occurrence",
            "UNWIND $keys AS key MATCH (r:AGRReceipt {occurrence: key}) REMOVE r.occurrence",
            "UNWIND $keys AS key MATCH (:AGRSource {key: key})<-[:AGR_OBSERVED_IN]-(o:AGRObservation) DETACH DELETE o",
            "UNWIND $keys AS key MATCH (s:AGRSource {key: key}) DETACH DELETE s",
            "MATCH (i:AGRIssue {media_id: $media}) DETACH DELETE i",
            "MATCH (:AGRMedia {id: $media})<-[:AGR_COPY_OF]-(c:AGRCopy) DETACH DELETE c",
            "MATCH (:AGRMedia {id: $media})<-[:AGR_TEXT_OF]-(g:AGRGeneratedText) DETACH DELETE g",
            "MATCH (f:AGRVideoFrame {media_id: $media}) DETACH DELETE f",
            "MATCH (e:AGRPhotoEmbeddingDinov2 {media_id: $media}) DETACH DELETE e",
            "MATCH (m:AGRMedia {id: $media}) DETACH DELETE m",
            // Fence the item's tasks. A later reply settles its attempt only.
            "MATCH (t:AGRTask {item: $media}) WHERE t.state <> 'done'
             SET t.state = 'failed', t.lease = null, t.wait = null",
            "MATCH (t:AGRTask {item: $media})
             REMOVE t.photo_source, t.photo_stage, t.photo_revision, t.photo_position, t.analysis_feedback,
                 t.preview, t.preview_bytes
             WITH t MATCH (a:AGRAttempt {task: t.key}) SET a.revision = '' REMOVE a.result",
        ] {
            transaction.run(
                statement,
                json!({"keys": source_keys, "media": request.media_id}),
            )?;
        }
        let boundaries: Vec<_> = boundaries.iter().map(String::as_str).collect();
        updates::positions(&transaction, &boundaries, position.removed_ms)?;
        // The file lock prevents a new reference between this check and unlink.
        // Decide before commit so a failed graph read cannot mask a committed removal.
        let orphans = super::previews::unused(&transaction, &assets)?;
        writes::advance_suppression(&transaction)?;
        settle(self, transaction, &key, &binding)?;
        if let Some(sink) = &self.exchanges {
            for item in removed_ids.iter().filter_map(|item| item.as_str()) {
                sink.remove(&self.library_id, item, position.removed_ms);
            }
        }
        // Recovery retries orphan cleanup on reopen, including failed unlinks.
        if interrupt(Fault::StoppedAfterCommit).is_ok() {
            for digest in &orphans {
                let _ = self.unlink_thumbnail(digest);
            }
        }
        drop(_files);
        let _ = self.clean_place_cache();
        Ok(position)
    }

    fn allow_reimport(&self, request: &AllowReimport) -> Result<(), Problem> {
        if self.library_id != request.library_id {
            return Err(Problem::WrongLibrary);
        }
        let key = format!("allow-reimport:{}", request.command_id);
        let binding = Hasher::new("agr-allow-reimport-v1")
            .field(request.library_id.as_bytes())
            .field(request.group_id.as_bytes())
            .finish()
            .to_string();
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        if receipt(&transaction, &key, &binding)?.is_some() {
            return Ok(());
        }
        let rows = transaction.run(
            "MATCH (g:AGRRemoval {id: $group}) RETURN g.removed_ms",
            json!({"group": request.group_id}),
        )?;
        let removed_ms = rows.first().ok_or(Problem::Missing)?[0]
            .as_u64()
            .ok_or(Failure::Protocol)?;
        transaction.run(
            "MATCH (g:AGRRemoval {id: $group})
             OPTIONAL MATCH (m:AGRRemovalMarker)-[:AGR_MARKED_IN]->(g) DETACH DELETE m",
            json!({"group": request.group_id}),
        )?;
        transaction.run(
            "MATCH (g:AGRRemoval {id: $group}) DETACH DELETE g
             CREATE (:AGRReceipt {key: $receipt, operation: 'allow_reimport', binding: $binding,
                                  group_id: $group, removed_ms: $removed_ms})",
            json!({"group": request.group_id, "receipt": key, "binding": binding, "removed_ms": removed_ms}),
        )?;
        writes::advance_suppression(&transaction)?;
        settle(self, transaction, &key, &binding)
    }

    fn removed(&self, after: Option<&Position>, limit: usize) -> Result<Vec<Removed>, Problem> {
        let rows = self.store().select(
            "MATCH (:AGRLibrary {key: 'library', id: $library})
             MATCH (g:AGRRemoval) WHERE g.removed_ms < $before OR (g.removed_ms = $before AND g.id < $id)
             WITH g ORDER BY g.removed_ms DESC, g.id DESC LIMIT $limit
             RETURN g.id, g.removed_ms, COLLECT {
                 UNWIND g.accounts AS account_id MATCH (a:AGRAccount {id: account_id})
                 RETURN a {.address, takeout: EXISTS { (:AGRRemovalMarker {account_id: account_id, kind: 'takeout'})-[:AGR_MARKED_IN]->(g) },
                    viewer: EXISTS { (:AGRRemovalMarker {account_id: account_id, kind: 'viewer'})-[:AGR_MARKED_IN]->(g) }} AS account
                 ORDER BY account.address
             }",
            json!({"library": self.library_id, "before": after.map_or(i64::MAX as u64, |cursor| cursor.removed_ms),
                "id": after.map_or("", |cursor| &cursor.group_id), "limit": limit.clamp(1, 100)}),
        )?;
        rows.iter()
            .map(|row| {
                let accounts = row[2]
                    .as_array()
                    .ok_or(Failure::Protocol)?
                    .iter()
                    .map(|account| {
                        Some(Account {
                            address: account["address"].as_str()?.into(),
                            takeout: account["takeout"].as_bool()?,
                            viewer: account["viewer"].as_bool()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or(Failure::Protocol)?;
                Ok(Removed {
                    position: Position {
                        group_id: row[0].as_str().ok_or(Failure::Protocol)?.into(),
                        removed_ms: row[1].as_u64().ok_or(Failure::Protocol)?,
                    },
                    accounts,
                })
            })
            .collect()
    }
}

fn cut_boundaries(transaction: &Transaction<'_>, sources: &[&str]) -> Result<Vec<String>, Failure> {
    let rows = transaction.run(
        "UNWIND $sources AS key MATCH (s:AGRSource {key: key})
         OPTIONAL MATCH (before)-[:AGR_NEXT]->(s)
         OPTIONAL MATCH (s)-[:AGR_NEXT]->(after)
         RETURN before.key, after.key",
        json!({"sources": sources}),
    )?;
    let before: Vec<_> = rows.iter().filter_map(|row| row[0].as_str()).collect();
    let after: Vec<_> = rows.iter().filter_map(|row| row[1].as_str()).collect();
    let mut affected: Vec<String> = before
        .iter()
        .chain(&after)
        .map(|key| (*key).into())
        .collect();
    for (statement, endpoints) in [
        (
            "UNWIND $keys AS key MATCH (:AGRSource {key: key})-[p:AGR_NEXT_PENDING]->() DELETE p",
            before,
        ),
        (
            "UNWIND $keys AS key MATCH (a)-[p:AGR_NEXT_PENDING]->(:AGRSource {key: key}) DELETE p RETURN a.key",
            after,
        ),
    ] {
        let changed = transaction.run(statement, json!({"keys": endpoints}))?;
        affected.extend(
            changed
                .iter()
                .filter_map(|row| row[0].as_str().map(str::to_owned)),
        );
    }
    // Clearing the incident edges will also remove pending flags on other sources.
    let pending = transaction.run(
        "UNWIND $keys AS key MATCH (a)-[:AGR_NEXT_PENDING]->(:AGRSource {key: key}) RETURN DISTINCT a.key",
        json!({"keys": sources}),
    )?;
    affected.extend(
        pending
            .iter()
            .filter_map(|row| row[0].as_str().map(str::to_owned)),
    );
    Ok(affected)
}

/// How many times one item may meet another writer's change in a row.
const STALE_RETRIES: u32 = 3;

impl Writable {
    /// Remove a Remove job's frozen items one at a time. Each item stores the
    /// revision it uses before its removal, because the removal receipt binds
    /// that revision: a retry after a lost reply must send the same one.
    pub fn run_removal(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
        let claim = job.claim();
        let lost = |failure: Failure| match failure {
            Failure::Storage => Outcome::Storage,
            _ => Outcome::LibraryLost,
        };
        let mut stale = 0;
        report(Phase::Removing, None);
        loop {
            if cancel.is_set() {
                return Outcome::Interrupted(Interruption::NotRunning);
            }
            let next = match self.next_removal(&claim) {
                Ok(Next::Item(media, revision, task)) => (media, revision, task),
                Ok(Next::Done) => return self.finish_removal(&claim).unwrap_or_else(lost),
                Ok(Next::NotRunning) => return Outcome::Interrupted(Interruption::NotRunning),
                Err(failure) => return lost(failure),
            };
            let (media_id, revision, task) = next;
            let request = Remove {
                command_id: format!("{}:{media_id}", claim.job_id),
                library_id: self.library_id.clone(),
                media_id,
                revision,
            };
            let removed = match self.remove(&request) {
                Ok(_) => true,
                Err(Problem::Missing) => false,
                Err(Problem::Stale) => {
                    stale += 1;
                    if stale >= STALE_RETRIES {
                        return Outcome::LibraryChanged;
                    }
                    match self.settle_removal(&claim, &task, None) {
                        Ok(true) => continue,
                        Ok(false) => return Outcome::Interrupted(Interruption::NotRunning),
                        Err(failure) => return lost(failure),
                    }
                }
                Err(Problem::WrongLibrary | Problem::Unavailable) => return Outcome::LibraryLost,
            };
            stale = 0;
            match self.settle_removal(&claim, &task, Some(removed)) {
                Ok(true) => report(Phase::Removing, None),
                Ok(false) => return Outcome::Interrupted(Interruption::NotRunning),
                Err(failure) => return lost(failure),
            }
        }
    }

    pub(crate) fn next_removal(&self, claim: &Claim) -> Result<Next, Failure> {
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let running = transaction.run(RUNNING, claim_params(claim))?;
        if running.is_empty() {
            return Ok(Next::NotRunning);
        }
        let rows = transaction.run(
            "MATCH (j:AGRJob {id: $job})-[:AGR_REMOVES]->(t:AGRRemoveTask)
             WITH t LIMIT 1
             MATCH (l:AGRLibrary {key: 'library'})
             SET t.revision = coalesce(t.revision, l.revision)
             RETURN t.media_id, t.revision, elementId(t)",
            claim_params(claim),
        )?;
        let next = match rows.first() {
            None => Next::Done,
            Some(row) => Next::Item(
                row[0].as_str().ok_or(Failure::Protocol)?.to_owned(),
                row[1].as_u64().ok_or(Failure::Protocol)?,
                row[2].as_str().ok_or(Failure::Protocol)?.to_owned(),
            ),
        };
        transaction.commit()?;
        Ok(next)
    }

    /// Count a settled item and drop its task, or with `None` forget its
    /// revision so the next attempt binds the current one. False when the
    /// run was stopped or replaced.
    pub(crate) fn settle_removal(
        &self,
        claim: &Claim,
        task: &str,
        removed: Option<bool>,
    ) -> Result<bool, Failure> {
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let mut params = claim_params(claim);
        params["removed"] = json!(removed);
        params["task"] = json!(task);
        // Seek the task by element ID: matching on media_id from the job would
        // scan every remaining task for each item.
        let rows = transaction.run(
            &format!(
                "MATCH (t:AGRRemoveTask) WHERE elementId(t) = $task
                 {RUNNING_MATCH}-[:AGR_REMOVES]->(t)
                 FOREACH (_ IN CASE WHEN $removed IS NULL THEN [1] ELSE [] END | REMOVE t.revision)
                 FOREACH (_ IN CASE WHEN $removed IS NULL THEN [] ELSE [1] END |
                     SET j.analysis_succeeded = j.analysis_succeeded + CASE WHEN $removed THEN 1 ELSE 0 END,
                         j.analysis_skipped = j.analysis_skipped + CASE WHEN $removed THEN 0 ELSE 1 END
                     DETACH DELETE t)
                 RETURN j.id"
            ),
            params,
        )?;
        if rows.is_empty() {
            return Ok(false);
        }
        transaction.commit()?;
        Ok(true)
    }

    fn finish_removal(&self, claim: &Claim) -> Result<Outcome, Failure> {
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let Some(mut job) = jobs::load(&transaction, &claim.job_id)? else {
            return Ok(Outcome::Interrupted(Interruption::NotRunning));
        };
        if job
            .apply(claim.generation, &Event::Finish, None, jobs::now_ms())
            .is_err()
        {
            return Ok(Outcome::Interrupted(Interruption::NotRunning));
        }
        jobs::save(&transaction, &job)?;
        transaction.commit()?;
        Ok(Outcome::Finished)
    }
}

pub enum Next {
    /// Media ID, bound revision and the task's element ID.
    Item(String, u64, String),
    Done,
    NotRunning,
}

const RUNNING_MATCH: &str =
    "MATCH (j:AGRJob {id: $job, state: 'running', generation: $generation, kind: 'remove'})";
const RUNNING: &str = "MATCH (j:AGRJob {id: $job, state: 'running', generation: $generation, kind: 'remove'}) RETURN j.id";

fn claim_params(claim: &Claim) -> serde_json::Value {
    json!({"job": claim.job_id, "generation": claim.generation})
}

impl Writable {
    /// Reapply durable removal notifications before retained payloads are read.
    pub fn reconcile_exchange_removals(&self) -> Result<(), Failure> {
        self.with_exchange_removals(|| ())
    }

    pub fn with_exchange_removals<T>(&self, read: impl FnOnce() -> T) -> Result<T, Failure> {
        let Some(sink) = &self.exchanges else {
            return Ok(read());
        };
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        let rows = tx.run("MATCH (r:AGRReceipt {operation:'remove'}) WHERE r.exchange_media IS NOT NULL UNWIND r.exchange_media AS item RETURN item,r.removed_ms",json!({}))?;
        for row in rows {
            let item = row[0].as_str().ok_or(Failure::Protocol)?;
            let time = row[1].as_u64().ok_or(Failure::Protocol)?;
            if !sink.remove(&self.library_id, item, time) {
                return Err(Failure::Storage);
            }
        }
        let pending = sink.pending(&self.library_id);
        if !pending.is_empty() {
            let rows = tx.run(
                "UNWIND $ids AS id OPTIONAL MATCH (a:AGRAttempt {id:id})
                OPTIONAL MATCH (q:AGRQuestionAttempt {id:id})
                OPTIONAL MATCH (w:AGRAnalysisWork {receipt:id})
                WITH id,coalesce(a.settled,q.state) AS state,
                    CASE WHEN w.state IS NOT NULL THEN w.state
                    WHEN EXISTS { MATCH (:AGRGeneratedText {attempt_id:id}) } THEN 'description_published'
                    WHEN EXISTS { MATCH (:AGRGeneratedText)-[:AGR_OBSERVES {attempt_id:id}]->(:AGRVideoFrame) } THEN 'video_published'
                    WHEN EXISTS { MATCH (:AGRTask {photo_stage:id}) } THEN 'description_staged' END AS publication
                WHERE state IS NOT NULL AND state<>'dispatching' RETURN id,state,publication",
                json!({"ids":pending}),
            )?;
            for row in rows {
                sink.settled(
                    &self.library_id,
                    row[0].as_str().ok_or(Failure::Protocol)?,
                    row[1].as_str().ok_or(Failure::Protocol)?,
                    row[2].as_str(),
                );
            }
        }
        Ok(read())
    }
}
