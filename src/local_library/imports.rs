//! Import records in Neo4j. Each write runs behind the library's write lock
//! and leaves a receipt that proves whether it committed.

use super::{Failure, Fault, interrupt, jobs, native, neo4j::Transaction, writable::Writable};
use crate::takeout_import::{THUMBNAIL_RECIPE, media::Media, source::AttachedSidecar};
use agentic_graph_rag_core::{
    import::{
        Account, Counts, Digest, INVENTORY_VERSION, Interruption, Issue, Observation, Origin,
        Place, Receipt, Resolver, Summary,
    },
    jobs::Claim,
};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// The session keeps its last committed cursor.
    Interrupted(Interruption),
    Library(Failure),
    /// A commit may have succeeded. Repeat the same request to resolve it.
    Unresolved,
}

impl From<Failure> for ImportError {
    fn from(reason: Failure) -> Self {
        Self::Library(reason)
    }
}

impl From<Interruption> for ImportError {
    fn from(reason: Interruption) -> Self {
        Self::Interrupted(reason)
    }
}

/// The persisted binding and progress of one import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub account_id: String,
    pub account_key: String,
    pub kind: String,
    pub fingerprint: String,
    pub inventory_version: u64,
    pub total: u64,
    pub finished: bool,
    pub progress: Receipt,
}

/// One verified work position, ready to commit.
pub struct Prepared {
    pub position: u64,
    pub locator: String,
    pub path: String,
    pub source_key: String,
    pub bytes: u64,
    pub outcome: Outcome,
    pub issues: Vec<Issue>,
}

pub enum Outcome {
    Usable {
        digest: Digest,
        sidecar: Option<Box<AttachedSidecar>>,
        media: Box<Media>,
        thumbnail: Option<String>,
    },
    Rejected,
    Notice,
}

pub struct Batch<'a> {
    pub claim: &'a Claim,
    pub session: &'a Session,
    pub key: &'a str,
    pub from: u64,
    pub to: u64,
    pub work: Digest,
    pub items: &'a [Prepared],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueRow {
    /// Pass this to the next page request.
    pub key: String,
    /// `-1` applies to the whole import.
    pub position: i64,
    pub code: String,
    /// Private. Show it to the owner and keep it out of logs.
    pub path: Option<String>,
}

const SESSION: &str = "MATCH (a:AGRAccount {id: i.account_id}) RETURN i.id, i.account_id, a.key, i.kind, i.fingerprint, i.inventory_version, i.total, i.state = 'finished', i.cursor, i.created, i.reused, i.skipped, i.issues";

fn session(rows: &[Vec<Value>]) -> Result<Option<Session>, Failure> {
    let [row] = rows else {
        return if rows.is_empty() {
            Ok(None)
        } else {
            Err(Failure::Protocol)
        };
    };
    let text = |index: usize| row[index].as_str().map(str::to_owned);
    let number = |index: usize| row[index].as_u64();
    (|| {
        Some(Session {
            id: text(0)?,
            account_id: text(1)?,
            account_key: text(2)?,
            kind: text(3)?,
            fingerprint: text(4)?,
            inventory_version: number(5)?,
            total: number(6)?,
            finished: row[7].as_bool()?,
            progress: receipt(&row[8..])?,
        })
    })()
    .map(Some)
    .ok_or(Failure::Protocol)
}

pub(super) fn receipt(row: &[Value]) -> Option<Receipt> {
    let number = |index: usize| row.get(index)?.as_u64();
    Some(Receipt {
        cursor: number(0)?,
        totals: Counts {
            created: number(1)?,
            reused: number(2)?,
            skipped: number(3)?,
            issues: number(4)?,
        },
    })
}

fn find_session(
    transaction: &Transaction<'_>,
    property: &'static str,
    value: &str,
) -> Result<Option<Session>, Failure> {
    session(&transaction.run(
        &format!("MATCH (i:AGRImport {{{property}: $value}}) {SESSION}"),
        json!({ "value": value }),
    )?)
}

/// The operation that a receipt key is bound to.
struct Command<'a> {
    import_id: &'a str,
    key: &'a str,
    operation: &'static str,
    from: u64,
    work: Digest,
}

impl Command<'_> {
    fn receipt_key(&self) -> String {
        format!("{}:{}", self.import_id, self.key)
    }

    fn find(&self, transaction: &Transaction<'_>) -> Result<Option<Receipt>, ImportError> {
        self.matching(&transaction.run(Self::FIND, json!({ "key": self.receipt_key() }))?)
    }

    const FIND: &'static str = "MATCH (r:AGRReceipt {key: $key}) RETURN r.operation, r.from, r.work, r.cursor, r.created, r.reused, r.skipped, r.issues";

    fn matching(&self, rows: &[Vec<Value>]) -> Result<Option<Receipt>, ImportError> {
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        if row[0] != self.operation || row[1] != self.from || row[2] != self.work.to_string() {
            return Err(Interruption::BatchKeyConflict.into());
        }
        Ok(Some(receipt(&row[3..]).ok_or(Failure::Protocol)?))
    }

    fn write(&self, transaction: &Transaction<'_>, result: Receipt) -> Result<(), Failure> {
        let Counts {
            created,
            reused,
            skipped,
            issues,
        } = result.totals;
        transaction
            .run(
                "CREATE (r:AGRReceipt {key: $key, import_id: $import, operation: $operation, from: $from, work: $work}) SET r += $result",
                json!({
                    "key": self.receipt_key(),
                    "import": self.import_id,
                    "operation": self.operation,
                    "from": self.from,
                    "work": self.work.to_string(),
                    "result": {
                        "cursor": result.cursor, "created": created, "reused": reused,
                        "skipped": skipped, "issues": issues,
                    },
                }),
            )
            .map(|_| ())
    }

    /// Commit, then settle a lost reply behind the same graph lock.
    fn commit(
        &self,
        writable: &Writable,
        transaction: Transaction<'_>,
        result: Receipt,
    ) -> Result<Receipt, ImportError> {
        interrupt(Fault::BeforeCommit)?;
        let sent = transaction
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost));
        interrupt(Fault::StoppedAfterCommit)?;
        let Err(reason) = sent else {
            return Ok(result);
        };
        let store = writable.store();
        let resolved = store
            .lock(&writable.library_id)
            .map_err(|_| ImportError::Unresolved)
            .and_then(|transaction| {
                self.find(&transaction).map_err(|error| match error {
                    ImportError::Library(_) => ImportError::Unresolved,
                    other => other,
                })
            })?;
        resolved.ok_or(ImportError::Library(reason))
    }
}

impl Writable {
    /// Create the session for a job, or return the one it already made.
    pub fn start_import(
        &self,
        claim: &Claim,
        account: &Account,
        kind: &str,
        fingerprint: Digest,
        total: u64,
    ) -> Result<Session, ImportError> {
        let request_id = &claim.job_id;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let fingerprint = fingerprint.to_string();
        let check = |found: Session| {
            let same = found.account_key == account.key
                && found.kind == kind
                && found.fingerprint == fingerprint
                && found.inventory_version == INVENTORY_VERSION;
            same.then_some(found)
                .ok_or(ImportError::Interrupted(Interruption::RequestConflict))
        };
        if let Some(found) = find_session(&transaction, "request_id", request_id)? {
            return check(found);
        }
        jobs::require_running(&transaction, claim)?;
        let id = native::new_id()?;
        transaction.run(
            "MERGE (a:AGRAccount {key: $key})
             ON CREATE SET a.id = $account_id, a.address = $address, a.lookup_version = $lookup, a.imported = false
             CREATE (i:AGRImport {id: $id, request_id: $request, account_id: a.id, kind: $kind, fingerprint: $fingerprint,
                 inventory_version: $version, total: $total, state: 'open', cursor: 0,
                 created: 0, reused: 0, skipped: 0, issues: 1})
             CREATE (:AGRIssue {key: $id + ':session', import_id: $id, position: -1, code: $unknown, resolved: false})",
            json!({
                "key": account.key, "account_id": native::new_id()?, "address": account.address,
                "lookup": Account::LOOKUP_VERSION, "id": id, "request": request_id, "kind": kind,
                "fingerprint": fingerprint, "version": INVENTORY_VERSION, "total": total,
                // No qualified export lists its parts or files.
                "unknown": Issue::CompletenessUnknown.code(),
            }),
        )?;
        let created = find_session(&transaction, "id", &id)?.ok_or(Failure::Protocol)?;
        interrupt(Fault::BeforeCommit)?;
        let sent = transaction
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost));
        interrupt(Fault::StoppedAfterCommit)?;
        if let Err(reason) = sent {
            let resolved = store
                .lock(&self.library_id)
                .and_then(|transaction| find_session(&transaction, "request_id", request_id))
                .map_err(|_| ImportError::Unresolved)?;
            return resolved.map_or(Err(reason.into()), check);
        }
        Ok(created)
    }

    /// Read a job's session after any commit in progress has settled.
    pub fn import_session(&self, job_id: &str) -> Result<Option<Session>, ImportError> {
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        Ok(find_session(&transaction, "request_id", job_id)?)
    }

    /// Look up a batch without preparing its media again.
    pub fn batch_receipt(&self, batch: &Batch<'_>) -> Result<Option<Receipt>, ImportError> {
        let command = batch.command();
        command.matching(
            &self
                .store()
                .select(Command::FIND, json!({ "key": command.receipt_key() }))?,
        )
    }

    /// Commit a batch, its provenance, issues, receipt and cursor together.
    pub fn commit_batch(&self, batch: &Batch<'_>) -> Result<Receipt, ImportError> {
        let _files = self.lock_files()?;
        for item in batch.items {
            if let Outcome::Usable {
                media,
                thumbnail: Some(digest),
                ..
            } = &item.outcome
                && let Some(thumbnail) = &media.thumbnail
            {
                self.publish_thumbnail(digest, &thumbnail.jpeg)?;
            }
        }
        interrupt(Fault::ThumbnailsPublished)?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let command = batch.command();
        if let Some(done) = command.find(&transaction)? {
            return Ok(done);
        }
        jobs::require_running(&transaction, batch.claim)?;
        let session = find_session(&transaction, "id", &batch.session.id)?
            .ok_or(Interruption::UnknownSession)?;
        if session.finished || session.progress.cursor != batch.from {
            return Err(Interruption::StaleCursor.into());
        }
        let (counts, changed) = write_items(&transaction, &session, batch.items)?;
        let mut totals = session.progress.totals;
        totals.add(counts);
        let result = Receipt {
            cursor: batch.to,
            totals,
        };
        transaction.run(
            "MATCH (i:AGRImport {id: $id}) SET i.cursor = $cursor, i.created = $created, i.reused = $reused, i.skipped = $skipped, i.issues = $issues",
            json!({
                "id": session.id, "cursor": result.cursor, "created": totals.created,
                "reused": totals.reused, "skipped": totals.skipped, "issues": totals.issues,
            }),
        )?;
        if changed {
            advance_revision(&transaction)?;
        }
        command.write(&transaction, result)?;
        command.commit(self, transaction, result)
    }

    /// Record successful enumeration and mark the job Done. The caller has
    /// verified the whole source.
    pub fn finish_import(
        &self,
        claim: &Claim,
        session: &Session,
        key: &str,
        end: u64,
    ) -> Result<Receipt, ImportError> {
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let command = Command {
            import_id: &session.id,
            key,
            operation: "finish",
            from: end,
            work: Digest([0; 32]),
        };
        if let Some(done) = command.find(&transaction)? {
            return Ok(done);
        }
        let session =
            find_session(&transaction, "id", &session.id)?.ok_or(Interruption::UnknownSession)?;
        if session.finished || session.progress.cursor != end || session.total != end {
            return Err(Interruption::StaleCursor.into());
        }
        jobs::finish(&transaction, claim)?;
        transaction.run(
            "MATCH (i:AGRImport {id: $id}) SET i.state = 'finished'
             WITH i MATCH (a:AGRAccount {id: i.account_id}) WHERE $usable SET a.imported = true",
            json!({ "id": session.id, "usable": session.progress.totals.usable() > 0 }),
        )?;
        command.write(&transaction, session.progress)?;
        command.commit(self, transaction, session.progress)
    }

    /// Page a job's issues in work order, either the files that could not be
    /// imported or the notices.
    pub fn import_issues(
        &self,
        job_id: &str,
        failed: bool,
        after: Option<&IssueRow>,
        limit: usize,
    ) -> Result<Vec<IssueRow>, Failure> {
        let (position, key) = after.map_or((-2, ""), |row| (row.position, row.key.as_str()));
        issue_rows(&self.store().select(
            "MATCH (s:AGRImport {request_id: $id}) MATCH (i:AGRIssue {import_id: s.id})
             WHERE (i.position > $position OR (i.position = $position AND i.key > $key))
                 AND (i.code IN $codes) = $failed
             RETURN i.key, i.position, i.code, i.path ORDER BY i.position, i.key LIMIT $limit",
            json!({
                "id": job_id, "position": position, "key": key, "limit": limit.clamp(1, 100),
                "failed": failed, "codes": Issue::FAILED.map(Issue::code),
            }),
        )?)
    }

    /// Settle interrupted work after reopening. Removes unused files and
    /// records a repair for each missing or damaged thumbnail.
    pub fn recover(&self) -> Result<u64, Failure> {
        let _files = self.lock_files()?;
        self.clean_staging()?;
        let store = self.store();
        // The lock waits out any commit the server has not finished. Every
        // writer also needs the file lock, so these references then stay put.
        drop(store.lock(&self.library_id)?);
        let mut referenced = HashSet::new();
        let mut broken = vec![];
        let mut after = String::new();
        loop {
            let rows = store.select(
                "MATCH (m:AGRMedia) WHERE m.id > $after RETURN m.id, m.thumbnail ORDER BY m.id LIMIT 5000",
                json!({ "after": after }),
            )?;
            let Some(last) = rows.last() else { break };
            after = last[0].as_str().ok_or(Failure::Protocol)?.to_owned();
            for row in &rows {
                if let Some(digest) = row[1].as_str() {
                    if referenced.contains(digest) || self.thumbnail_intact(digest) {
                        referenced.insert(digest.to_owned());
                    } else {
                        broken.push(row[0].clone());
                    }
                }
            }
        }
        self.remove_orphans(&referenced)?;
        for ids in broken.chunks(500) {
            let transaction = store.lock(&self.library_id)?;
            transaction.run(
                "UNWIND $ids AS id MATCH (m:AGRMedia {id: id})
                 REMOVE m.thumbnail, m.thumbnail_bytes, m.thumbnail_recipe, m.thumbnail_frame_ms
                 MERGE (i:AGRIssue {key: 'thumbnail:' + id})
                 SET i.media_id = id, i.code = $code, i.resolved = false",
                json!({ "ids": ids, "code": Issue::ThumbnailMissing.code() }),
            )?;
            advance_revision(&transaction)?;
            transaction.commit()?;
        }
        Ok(broken.len() as u64)
    }

    /// Locators in this export that can supply missing thumbnails.
    pub fn repairable(&self, session: &Session) -> Result<Vec<(String, String)>, Failure> {
        self.store()
            .select(
                "MATCH (i:AGRIssue {code: $code, resolved: false})
                 MATCH (m:AGRMedia {id: i.media_id})<-[:AGR_SOURCE_OF]-(s:AGRSource {account_id: $account, fingerprint: $fingerprint})
                 RETURN m.id, min(s.locator) LIMIT 500",
                json!({
                    "code": Issue::ThumbnailMissing.code(), "account": session.account_id,
                    "fingerprint": session.fingerprint,
                }),
            )?
            .iter()
            .map(|row| Some((row[0].as_str()?.to_owned(), row[1].as_str()?.to_owned())))
            .collect::<Option<_>>()
            .ok_or(Failure::Protocol)
    }

    /// Restore one thumbnail without changing its media ID.
    pub fn repair_thumbnail(
        &self,
        claim: &Claim,
        media_id: &str,
        media: &Media,
    ) -> Result<(), ImportError> {
        let Some(thumbnail) = &media.thumbnail else {
            return Ok(());
        };
        let digest = Digest::of(&thumbnail.jpeg).to_string();
        let _files = self.lock_files()?;
        self.publish_thumbnail(&digest, &thumbnail.jpeg)?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        jobs::require_running(&transaction, claim)?;
        attach_thumbnails(
            &transaction,
            &[json!({ "id": media_id, "properties": thumbnail_properties(media, &digest) })],
        )?;
        advance_revision(&transaction)?;
        Ok(transaction.commit()?)
    }

    #[cfg(test)]
    pub fn fixture_rows(&self, statement: &str) -> Vec<Vec<Value>> {
        self.store().select(statement, json!({})).unwrap()
    }

    /// Run `meanwhile` while a commit is still open on the server.
    #[cfg(test)]
    pub fn fixture_delayed_commit<T>(&self, statement: &str, meanwhile: impl FnOnce() -> T) -> T {
        let store = self.store();
        let transaction = store.lock(&self.library_id).unwrap();
        transaction.run(statement, json!({})).unwrap();
        let result = meanwhile();
        transaction.commit().unwrap();
        result
    }
}

impl Batch<'_> {
    fn command(&self) -> Command<'_> {
        Command {
            import_id: &self.session.id,
            key: self.key,
            operation: "batch",
            from: self.from,
            work: self.work,
        }
    }
}

fn advance_revision(transaction: &Transaction<'_>) -> Result<(), Failure> {
    transaction
        .run(
            "MATCH (l:AGRLibrary {key: 'library'}) SET l.revision = l.revision + 1",
            json!({}),
        )
        .map(|_| ())
}

fn attach_thumbnails(transaction: &Transaction<'_>, rows: &[Value]) -> Result<(), Failure> {
    transaction
        .run(
            "UNWIND $rows AS row MATCH (m:AGRMedia {id: row.id}) WHERE m.thumbnail IS NULL
             SET m += row.properties
             WITH m MATCH (i:AGRIssue {key: 'thumbnail:' + m.id}) SET i.resolved = true",
            json!({ "rows": rows }),
        )
        .map(|_| ())
}

fn thumbnail_properties(media: &Media, digest: &str) -> Value {
    let thumbnail = media.thumbnail.as_ref();
    json!({
        "thumbnail": digest,
        "thumbnail_bytes": thumbnail.map(|thumbnail| thumbnail.jpeg.len()),
        "thumbnail_recipe": THUMBNAIL_RECIPE,
        "thumbnail_frame_ms": thumbnail.and_then(|thumbnail| thumbnail.frame_ms),
    })
}

fn put_place(properties: &mut Map<String, Value>, prefix: &str, place: Option<Place>) {
    if let Some(place) = place {
        properties.insert(format!("{prefix}latitude"), json!(place.latitude));
        properties.insert(format!("{prefix}longitude"), json!(place.longitude));
        properties.insert(format!("{prefix}altitude"), json!(place.altitude));
    }
}

fn observation_row(source_key: &str, seen: &Observation) -> Value {
    let origin = match seen.origin {
        Origin::Sidecar => "sidecar",
        Origin::Embedded => "embedded",
    };
    let mut properties = Map::new();
    properties.insert("key".into(), json!(format!("{source_key}:{origin}")));
    properties.insert("origin".into(), json!(origin));
    properties.insert("instant_ms".into(), json!(seen.instant_ms));
    properties.insert("local_time".into(), json!(seen.local_time));
    properties.insert("caption".into(), json!(seen.caption));
    put_place(&mut properties, "", seen.place);
    put_place(&mut properties, "camera_", seen.camera_place);
    json!({ "source": source_key, "properties": properties })
}

/// Apply items in work order. Returns the counts and whether library data
/// changed.
fn write_items(
    transaction: &Transaction<'_>,
    session: &Session,
    items: &[Prepared],
) -> Result<(Counts, bool), ImportError> {
    let usable: Vec<_> = items
        .iter()
        .filter_map(|item| match &item.outcome {
            Outcome::Usable { digest, .. } => Some((item, *digest)),
            _ => None,
        })
        .collect();
    let keys: Vec<_> = usable.iter().map(|(item, _)| &item.source_key).collect();
    let mut known = HashMap::new();
    for row in transaction.run(
        "UNWIND $keys AS key MATCH (s:AGRSource {key: key})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN s.key, s.digest, m.id",
        json!({ "keys": keys }),
    )? {
        let [Value::String(key), Value::String(digest), Value::String(media)] = row.as_slice()
        else {
            return Err(Failure::Protocol.into());
        };
        known.insert(key.clone(), (digest.clone(), media.clone()));
    }
    let mut by_text: HashMap<String, Digest> = HashMap::new();
    for (_, digest) in &usable {
        by_text.insert(digest.to_string(), *digest);
    }
    let mut resolver = Resolver::default();
    for row in transaction.run(
        "UNWIND $digests AS digest
         CALL (digest) {
             MATCH (m:AGRMedia {digest: digest})
             RETURN m.id AS id, m.summary AS summary ORDER BY id LIMIT 1
         }
         RETURN digest, id, summary",
        json!({ "digests": by_text.keys().collect::<Vec<_>>() }),
    )? {
        let found = (|| {
            Some((
                *by_text.get(row[0].as_str()?)?,
                row[1].as_str()?.to_owned(),
                Summary::from_json(row[2].as_str()?)?,
            ))
        })();
        let (digest, id, summary) = found.ok_or(Failure::Protocol)?;
        resolver.add(digest, id, summary);
    }

    let mut counts = Counts::default();
    let mut new_media: HashMap<String, (&Prepared, &Media)> = HashMap::new();
    let (mut sources, mut observations) = (vec![], vec![]);
    let (mut thumbnails, mut issues) = (vec![], vec![]);
    for item in items {
        let mut found = item.issues.clone();
        let mut media_id = None;
        match &item.outcome {
            Outcome::Notice => {}
            Outcome::Rejected => counts.skipped += 1,
            Outcome::Usable {
                digest,
                sidecar,
                media,
                thumbnail,
            } => {
                let id = if let Some((recorded, id)) = known.get(&item.source_key) {
                    if *recorded != digest.to_string() {
                        return Err(Interruption::SourceChanged.into());
                    }
                    counts.reused += 1;
                    id.clone()
                } else {
                    let mut seen: Vec<_> = sidecar
                        .iter()
                        .map(|sidecar| sidecar.observation.clone())
                        .collect();
                    seen.push(media.observation.clone());
                    let done =
                        resolver.resolve(*digest, &item.source_key, &seen, native::new_id()?);
                    if done.created {
                        counts.created += 1;
                        new_media.insert(done.media_id.clone(), (item, media));
                    } else {
                        counts.reused += 1;
                    }
                    found.extend(done.issue);
                    sources.push(json!({
                        "media": done.media_id,
                        "properties": {
                            "key": item.source_key,
                            "account_id": session.account_id,
                            "fingerprint": session.fingerprint,
                            "import_id": session.id,
                            "locator": item.locator,
                            "path": item.path,
                            "bytes": item.bytes,
                            "digest": digest.to_string(),
                            "sidecar_locator": sidecar.as_ref().map(|sidecar| &sidecar.locator),
                            "sidecar_digest":
                                sidecar.as_ref().map(|sidecar| sidecar.digest.to_string()),
                        },
                    }));
                    observations.extend(
                        seen.iter()
                            .map(|seen| observation_row(&item.source_key, seen)),
                    );
                    done.media_id
                };
                if let Some(digest) = thumbnail {
                    thumbnails.push(
                        json!({ "id": id, "properties": thumbnail_properties(media, digest) }),
                    );
                }
                media_id = Some(id);
            }
        }
        for (index, issue) in found.iter().enumerate() {
            issues.push(json!({
                "key": format!("{}:{}:{index}", session.id, item.position),
                "import_id": session.id,
                "position": item.position,
                "code": issue.code(),
                "locator": item.locator,
                "path": item.path,
                "media_id": media_id,
                "resolved": false,
            }));
        }
        counts.issues += found.len() as u64;
    }

    let (mut created, mut updated) = (vec![], vec![]);
    for candidate in resolver.changed() {
        let mut properties = Map::new();
        properties.insert("summary".into(), json!(candidate.summary.to_json()));
        if let Some(changes) = &candidate.changes {
            if let Some(instant) = changes.instant_ms {
                properties.insert("capture_ms".into(), json!(instant));
                properties.insert("capture_unknown".into(), Value::Null);
            }
            if let Some(local) = &changes.local_time {
                properties.insert("local_time".into(), json!(local));
            }
            if let Some(caption) = &changes.caption {
                properties.insert("caption".into(), json!(caption));
            }
            put_place(&mut properties, "", changes.place);
        }
        if let Some((item, media)) = new_media.get(&candidate.media_id) {
            if !properties.contains_key("capture_ms") {
                properties.insert("capture_unknown".into(), json!(true));
            }
            let Outcome::Usable { digest, .. } = &item.outcome else {
                return Err(Failure::Protocol.into());
            };
            for (name, value) in [
                ("id", json!(candidate.media_id)),
                ("digest", json!(digest.to_string())),
                ("filename", json!(item.path.rsplit('/').next())),
                ("kind", json!(media.kind)),
                ("format", json!(media.format)),
                ("width", json!(media.width)),
                ("height", json!(media.height)),
                ("duration_ms", json!(media.duration_ms)),
                ("bytes", json!(item.bytes)),
                // Takeout says nothing about the order in the viewer.
                ("viewer_position", json!("unverified")),
            ] {
                properties.insert(name.into(), value);
            }
            created.push(Value::Object(properties));
        } else {
            updated.push(json!({ "id": candidate.media_id, "properties": properties }));
        }
    }
    for (statement, rows) in [
        (
            "UNWIND $rows AS row CREATE (m:AGRMedia) SET m = row",
            &created,
        ),
        (
            "UNWIND $rows AS row MATCH (m:AGRMedia {id: row.id}) SET m += row.properties",
            &updated,
        ),
        (
            "UNWIND $rows AS row MATCH (m:AGRMedia {id: row.media})
             CREATE (s:AGRSource)-[:AGR_SOURCE_OF]->(m) SET s = row.properties",
            &sources,
        ),
        (
            "UNWIND $rows AS row MATCH (s:AGRSource {key: row.source})
             CREATE (o:AGRObservation)-[:AGR_OBSERVED_IN]->(s) SET o = row.properties",
            &observations,
        ),
        (
            "UNWIND $rows AS row CREATE (i:AGRIssue) SET i = row",
            &issues,
        ),
    ] {
        if !rows.is_empty() {
            transaction.run(statement, json!({ "rows": rows }))?;
        }
    }
    let held: Vec<_> = sources.iter().map(|row| &row["media"]).collect();
    sync_copies(transaction, &session.account_id, &held)?;
    let mut changed = !sources.is_empty();
    if !thumbnails.is_empty() {
        let ids: Vec<_> = thumbnails.iter().map(|row| &row["id"]).collect();
        let missing = transaction.run(
            "UNWIND $ids AS id MATCH (m:AGRMedia {id: id}) WHERE m.thumbnail IS NULL RETURN count(m)",
            json!({ "ids": ids }),
        )?;
        changed |= missing[0][0] != 0;
        attach_thumbnails(transaction, &thumbnails)?;
    }
    Ok((counts, changed))
}

/// Record that the account holds these items, and give every copy of them the
/// item's current capture time.
fn sync_copies(
    transaction: &Transaction<'_>,
    account_id: &str,
    media_ids: &[&Value],
) -> Result<(), Failure> {
    if media_ids.is_empty() {
        return Ok(());
    }
    transaction
        .run(
            "UNWIND $ids AS id MATCH (m:AGRMedia {id: id})
             MERGE (held:AGRCopy {key: id + ':' + $account})
             ON CREATE SET held.media_id = id, held.account_id = $account
             MERGE (held)-[:AGR_COPY_OF]->(m)
             WITH DISTINCT m MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy)
             SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
            json!({ "ids": media_ids, "account": account_id }),
        )
        .map(|_| ())
}

fn issue_rows(rows: &[Vec<Value>]) -> Result<Vec<IssueRow>, Failure> {
    rows.iter()
        .map(|row| {
            Some(IssueRow {
                key: row[0].as_str()?.to_owned(),
                position: row[1].as_i64()?,
                code: row[2].as_str()?.to_owned(),
                path: row[3].as_str().map(str::to_owned),
            })
        })
        .collect::<Option<_>>()
        .ok_or(Failure::Protocol)
}
