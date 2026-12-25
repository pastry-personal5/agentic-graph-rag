//! Import records in Neo4j. Each write runs behind the library's write lock
//! and leaves a receipt that proves whether it committed.

pub mod item;

use super::{
    Failure, Fault, browse, interrupt, jobs, native, neo4j::Transaction, removal,
    writable::Writable, writes,
};
use agr_domain::import::{AttachedSidecar, PlaceOrigin};
use agr_domain::media::Media;
use agr_domain::{
    import::{
        Account, AccountConflictDetails, Counts, Digest, INVENTORY_VERSION, Interruption, Issue,
        Observation, Place, Receipt, Resolver, Summary,
    },
    jobs::{Claim, Kind},
    update, viewer,
};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

/// One item of an import: a photo or video, and the text saved for it.
#[derive(Default)]
pub struct ImportActivity {
    pub photo: Option<agr_domain::browse::Row>,
    pub text: Option<ImportText>,
    /// The `AGRSource` the item came from.
    pub source_key: Option<String>,
}

pub struct ImportText {
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// The session keeps its last committed cursor.
    Interrupted(Interruption),
    AccountConflict(AccountConflictDetails),
    Library(Failure),
    /// A commit may have succeeded. Repeat the same request to resolve it.
    Unresolved,
    SuppressionChanged,
}

impl From<agr_platform::Error> for ImportError {
    fn from(error: agr_platform::Error) -> Self {
        Self::Library(error.into())
    }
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
    pub takeout: Option<agr_domain::import::TakeoutScan>,
    pub finished: bool,
    pub progress: Receipt,
    reimport_through: Option<u64>,
    pub look_up_capture_places: bool,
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
    /// The qualified viewer ID of the attached sidecar. It stays available
    /// when a known media entry fails decoding, so suppression can resolve
    /// the entry's alias without depending on the decode outcome.
    pub viewer_item: Option<String>,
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
    pub suppression_revision: u64,
    /// When work on the batch began.
    pub started: Instant,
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
    pub analysis_cause: Option<String>,
}

const SESSION: &str = "MATCH (a:AGRAccount {id: i.account_id})
    OPTIONAL MATCH (j:AGRJob {id: i.request_id})
    RETURN i.id, i.account_id, a.key, i.kind, i.fingerprint, i.inventory_version, i.total, i.state = 'finished', i.cursor, i.created, i.reused, i.skipped, i.issues,
    i.suppressed, coalesce(i.failed, COUNT { MATCH (x:AGRIssue {import_id: i.id}) WHERE x.code IN $failed_codes }),
    i.reimport_through, coalesce(j.look_up_capture_places, true) AND NOT coalesce(j.capture_places_skipped, false),
    i.inventory_photos, i.inventory_videos, i.inventory_other, i.inventory_scanned_ms";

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
            takeout: match (number(17), number(18), number(19), number(20)) {
                (Some(photos), Some(videos), Some(other), Some(scanned_ms)) => {
                    Some(agr_domain::import::TakeoutScan {
                        counts: agr_domain::import::TakeoutFileCounts {
                            photos,
                            videos,
                            other,
                        },
                        scanned_ms,
                    })
                }
                _ => None,
            },
            finished: row[7].as_bool()?,
            progress: receipt(&row[8..])?,
            reimport_through: number(15),
            look_up_capture_places: row.get(16)?.as_bool()?,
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
            suppressed: number(5).unwrap_or_default(),
        },
        failed: number(6).unwrap_or_default(),
    })
}

fn find_session(
    transaction: &Transaction<'_>,
    property: &'static str,
    value: &str,
) -> Result<Option<Session>, Failure> {
    session(&transaction.run(
        &format!("MATCH (i:AGRImport {{{property}: $value}}) {SESSION}"),
        json!({ "value": value, "failed_codes": Issue::FAILED.map(Issue::code) }),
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

    const FIND: &'static str = "MATCH (r:AGRReceipt {key: $key}) RETURN r.operation, r.from, r.work, r.cursor, r.created, r.reused, r.skipped, r.issues, r.suppressed, r.failed";

    fn matching(&self, rows: &[Vec<Value>]) -> Result<Option<Receipt>, ImportError> {
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        if row[0] != self.operation || row[1] != self.from || row[2] != self.work.to_string() {
            return Err(Interruption::BatchKeyConflict.into());
        }
        Ok(Some(receipt(&row[3..]).ok_or(Failure::Protocol)?))
    }

    fn write(
        &self,
        transaction: &Transaction<'_>,
        result: Receipt,
        photos: &[&str],
        took_ms: u64,
    ) -> Result<(), Failure> {
        let Counts {
            created,
            reused,
            skipped,
            issues,
            suppressed,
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
                        "skipped": skipped, "issues": issues, "suppressed": suppressed,
                        "failed": result.failed, "photo_sources": photos,
                        "took_ms": took_ms, "committed_ms": jobs::now_ms(),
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
        file_counts: agr_domain::import::TakeoutFileCounts,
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
        let account_id = native::new_id()?;
        transaction.run(
            "MATCH (j:AGRJob {id: $request}), (l:AGRLibrary {key:'library'})
             MERGE (a:AGRAccount {key: $key})
             ON CREATE SET a.id = $account_id, a.address = $address, a.lookup_version = $lookup, a.imported = false
             CREATE (i:AGRImport {id: $id, request_id: $request, account_id: a.id, kind: $kind, fingerprint: $fingerprint,
                 inventory_version: $version, total: $total, state: 'open', cursor: 0,
                 created: 0, reused: 0, skipped: 0, issues: 1, importing_ms: 0,
                 inventory_photos: $photos, inventory_videos: $videos, inventory_other: $other,
                 inventory_scanned_ms: $scanned, inventory_revision: l.revision + 1})
             SET i.reimport_through = j.reimport_through
             CREATE (:AGRIssue {key: $id + ':session', import_id: $id, position: -1, code: $unknown, resolved: false})",
            json!({
                "key": account.key, "account_id": account_id, "address": account.address,
                "lookup": Account::LOOKUP_VERSION, "id": id, "request": request_id, "kind": kind,
                "photos":file_counts.photos, "videos":file_counts.videos, "other":file_counts.other,
                "scanned":jobs::now_ms(),
                "fingerprint": fingerprint, "version": INVENTORY_VERSION, "total": total,
                // No qualified export lists its parts or files.
                "unknown": Issue::CompletenessUnknown.code(),
            }),
        )?;
        // The new inventory is visible immediately, even for an existing account.
        writes::advance_visible(&transaction)?;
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
        // Exact Takeout keys and the viewer aliases their qualified sidecar
        // IDs derive resolve against the session account's markers before any
        // media matching. An exact key that still binds to a surviving record
        // keeps its ordinary handling even when its alias carries a marker.
        let aliases: Vec<Option<String>> = batch
            .items
            .iter()
            .map(|item| {
                item.viewer_item
                    .as_ref()
                    .map(|item_id| update::source_key(&session.account_id, item_id))
            })
            .collect();
        let mut lookup = Vec::with_capacity(batch.items.len() * 2);
        for (item, alias) in batch.items.iter().zip(&aliases) {
            lookup.push(item.source_key.as_str());
            if let Some(alias) = alias {
                lookup.push(alias.as_str());
            }
        }
        let marked = removal::marked(&transaction, &session.account_id, &lookup)?;
        let blocked = |item: &Prepared, key: &str| {
            marked.get(key).is_some_and(|revision| {
                !matches!(&item.outcome, Outcome::Usable { media, .. }
                    if media.kind == "photo" && session.reimport_through.is_some_and(|cutoff| *revision <= cutoff))
            })
        };
        let candidates: Vec<&str> = batch
            .items
            .iter()
            .zip(&aliases)
            .filter(|(item, alias)| {
                !blocked(item, &item.source_key)
                    && alias.as_ref().is_some_and(|alias| blocked(item, alias))
            })
            .map(|(item, _)| item.source_key.as_str())
            .collect();
        let bound: HashSet<String> = if candidates.is_empty() {
            HashSet::new()
        } else {
            transaction
                .run(
                    "UNWIND $keys AS key
                     MATCH (:AGRSource {key: key})-[:AGR_SOURCE_OF]->(:AGRMedia) RETURN key",
                    json!({ "keys": candidates }),
                )?
                .iter()
                .filter_map(|row| row[0].as_str().map(str::to_owned))
                .collect()
        };
        let items: Vec<_> = batch
            .items
            .iter()
            .zip(&aliases)
            .filter(|(item, alias)| {
                !blocked(item, &item.source_key)
                    && !alias.as_ref().is_some_and(|alias| {
                        blocked(item, alias) && !bound.contains(&item.source_key)
                    })
            })
            .map(|(item, _)| item)
            .collect();
        if !items.is_empty()
            && writes::suppression(&transaction, &self.library_id)? != batch.suppression_revision
        {
            return Err(ImportError::SuppressionChanged);
        }
        for item in &items {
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
        let mut correction_conflict = None;
        let result = write_items(
            &transaction,
            &session,
            &items,
            &batch.claim.job_id,
            &mut correction_conflict,
        );
        if let Some(pending) = correction_conflict {
            drop(transaction);
            super::corrections::merge::record(
                self,
                &batch.claim.job_id,
                Some(batch.claim.generation),
                &pending,
            )?;
            return Err(Failure::CorrectionConflict.into());
        }
        let (mut counts, failed, changed) = result?;
        let mut coverage_changed = false;
        if self.ai.is_some() {
            let verified: Vec<_> = items.iter().filter_map(|item| {
                let Outcome::Usable { digest, media, sidecar, .. } = &item.outcome else { return None };
                let sidecar = sidecar.as_deref();
                let chosen = AttachedSidecar::lookup_place(sidecar, media.observation.camera_place);
                let origin = chosen.map(|(_, origin)| origin);
                Some(json!({
                    "kind": media.kind,
                    "source": item.source_key, "digest": digest.to_string(), "position": item.position,
                    "capture_date": media.original_capture_date,
                    "place": AttachedSidecar::place_revision(sidecar, digest, origin),
                    "origin": origin.map(PlaceOrigin::code),
                    "latitude": chosen.map(|(point, _)| point.latitude),
                    "longitude": chosen.map(|(point, _)| point.longitude),
                    // Sidecar spans are not an accuracy.
                    "accuracy": media.gps_accuracy.filter(|_| origin == Some(PlaceOrigin::Embedded)),
                }))
            }).collect();
            coverage_changed = super::places::bind(&transaction, &verified)?;
            let photos: Vec<_> = verified
                .iter()
                .filter(|item| item["kind"] == "photo")
                .cloned()
                .collect();
            super::describe::plan_photos(&transaction, batch.claim, &photos)?;
            let videos: Vec<_> = verified
                .iter()
                .filter(|item| item["kind"] == "video")
                .cloned()
                .collect();
            super::describe::plan_videos(&transaction, batch.claim, &videos)?;
            if self.places.is_some() && session.look_up_capture_places {
                coverage_changed |= super::places::plan(&transaction, batch.claim, &verified)?;
            } else if !session.look_up_capture_places {
                coverage_changed |= super::places::skip(&transaction, &verified)?;
            }
        }
        counts.suppressed = (batch.items.len() - items.len()) as u64;
        let mut totals = session.progress.totals;
        totals.add(counts);
        let result = Receipt {
            cursor: batch.to,
            totals,
            failed: session.progress.failed + failed,
        };
        // Preserve the order of this run even when a source is reused. The keys
        // are opaque and only resolve while the corresponding sources survive.
        let photos: Vec<_> = items
            .iter()
            .rev()
            .filter_map(|item| match &item.outcome {
                Outcome::Usable { media, .. } if media.kind == "photo" => {
                    Some(item.source_key.as_str())
                }
                _ => None,
            })
            .collect();
        let took_ms = batch.started.elapsed().as_millis() as u64;
        transaction.run(
            "MATCH (i:AGRImport {id: $id}) SET i.cursor = $cursor, i.created = $created, i.reused = $reused,
                i.skipped = $skipped, i.issues = $issues, i.suppressed = $suppressed, i.failed = $failed,
                i.latest_photo_source = coalesce($latest, i.latest_photo_source),
                i.importing_ms = i.importing_ms + $elapsed",
            json!({
                "id": session.id, "cursor": result.cursor, "created": totals.created,
                "reused": totals.reused, "skipped": totals.skipped, "issues": totals.issues,
                "suppressed": totals.suppressed, "failed": result.failed, "latest": photos.first(),
                // An import that began before this was recorded stays without a total.
                "elapsed": took_ms,
            }),
        )?;
        if changed || coverage_changed {
            writes::advance_visible(&transaction)?;
        }
        command.write(&transaction, result, &photos, took_ms)?;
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
        let profile = self.follow_up_profile(Kind::Import);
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
        jobs::finish(&transaction, claim, profile)?;
        let account = transaction.run(
            "MATCH (i:AGRImport {id: $id}) SET i.state = 'finished'
             WITH i MATCH (a:AGRAccount {id: i.account_id})
             WHERE $usable AND NOT coalesce(a.imported, false)
             SET a.imported = true RETURN a.id",
            json!({ "id": session.id, "usable": session.progress.totals.usable() > 0 }),
        )?;
        if !account.is_empty() {
            writes::advance_visible(&transaction)?;
        }
        command.write(&transaction, session.progress, &[], 0)?;
        command.commit(self, transaction, session.progress)
    }

    /// Read the item described last, or the latest imported photo before any
    /// text is saved. One read returns both parts, so they always match.
    pub fn import_activity(&self, job: &str) -> Result<ImportActivity, Failure> {
        let rows = self.store().select(
            &format!(
                "MATCH (j:AGRJob {{id: $job, kind: 'import'}})
                 MATCH (s:AGRImport {{request_id: j.id}})
                 OPTIONAL MATCH (d:AGRGeneratedText {{id: j.latest_description}})-[:AGR_TEXT_OF]->(described:AGRMedia)
                 OPTIONAL CALL (j, described) {{
                    WITH j, described WHERE described IS NULL
                    MATCH (old:AGRGeneratedText {{job_id: j.id}})-[:AGR_TEXT_OF]->(media:AGRMedia)
                    WHERE old.kind IN ['photo_description', 'video_description']
                    RETURN old, media ORDER BY old.created_ms DESC, old.id DESC LIMIT 1
                 }}
                 WITH j, s, coalesce(d, old) AS description, coalesce(described, media) AS subject
                 OPTIONAL MATCH (:AGRSource {{key: s.latest_photo_source}})-[:AGR_SOURCE_OF]->(latest:AGRMedia {{kind: 'photo'}})
                 WHERE subject IS NULL
                 OPTIONAL CALL (s, subject, latest) {{
                    WITH s, subject, latest WHERE subject IS NULL AND latest IS NULL
                    MATCH (r:AGRReceipt {{import_id: s.id, operation: 'batch'}})
                    WHERE size(r.photo_sources) > 0
                    WITH r ORDER BY r.cursor DESC
                    CALL (r) {{
                        UNWIND range(0, size(r.photo_sources) - 1) AS idx
                        MATCH (:AGRSource {{key: r.photo_sources[idx]}})-[:AGR_SOURCE_OF]->(photo:AGRMedia {{kind: 'photo'}})
                        RETURN photo, r.photo_sources[idx] AS source ORDER BY idx LIMIT 1
                    }}
                    RETURN photo AS receipt_photo, source AS receipt_source LIMIT 1
                 }}
                 OPTIONAL CALL (j, s, subject, latest, receipt_photo) {{
                    WITH j, s, subject, latest, receipt_photo
                    WHERE subject IS NULL AND s.latest_photo_source IS NULL AND latest IS NULL AND receipt_photo IS NULL
                    MATCH (t:AGRTask {{job_id: j.id, category: 'photo_description'}})
                    MATCH (:AGRSource {{key: t.photo_source}})-[:AGR_SOURCE_OF]->(photo:AGRMedia {{kind: 'photo'}})
                    RETURN photo AS legacy_photo, t.photo_source AS legacy_source ORDER BY t.photo_position DESC LIMIT 1
                 }}
                 WITH j, description, coalesce(subject, latest, receipt_photo, legacy_photo) AS m,
                     CASE WHEN subject IS NOT NULL THEN description.source_key
                         WHEN latest IS NOT NULL THEN s.latest_photo_source
                         ELSE coalesce(receipt_source, legacy_source) END AS source
                 OPTIONAL MATCH (title:AGRGeneratedText {{id: j.id + '|' + m.id + '|' + m.kind + '_title'}})-[:AGR_TEXT_OF]->(m)
                 RETURN CASE WHEN m IS NULL THEN null ELSE {} END,
                     CASE WHEN title IS NULL OR description IS NULL THEN null ELSE {{
                         id: description.id, title: title.text, description: description.text
                     }} END, source", browse::row_fields()
            ),
            json!({"job": job}),
        )?;
        let Some(row) = rows.first() else {
            return Ok(ImportActivity::default());
        };
        let photo = (!row[0].is_null())
            .then(|| browse::read_row(&row[0]))
            .transpose()?;
        let text = &row[1];
        let field = |key| {
            text[key]
                .as_str()
                .map(str::to_owned)
                .ok_or(Failure::Protocol)
        };
        let text = if text.is_null() {
            None
        } else {
            Some(ImportText {
                id: field("id")?,
                title: field("title")?,
                description: field("description")?,
            })
        };
        Ok(ImportActivity {
            photo,
            text,
            source_key: row[2].as_str().map(str::to_owned),
        })
    }

    /// Record which entries still need text once they are imported. `media`
    /// holds the position and digest of each distinct photo and video left.
    // shortcut: previously removed items count too, filter them by their markers if estimates run high.
    pub fn plan_text(
        &self,
        claim: &Claim,
        session: &Session,
        media: &[(u64, String)],
    ) -> Result<(), ImportError> {
        let store = self.store();
        let mut described = HashSet::new();
        // One reply holds at most 1 MiB.
        for part in media.chunks(5000) {
            for row in store.select(
                "UNWIND $digests AS digest
                 MATCH (m:AGRMedia {digest: digest}) WHERE m.described_input = digest
                     AND (m.kind = 'photo' OR (m.current_title_id IS NOT NULL AND m.current_description_id IS NOT NULL))
                 RETURN DISTINCT digest",
                json!({"digests": part.iter().map(|(_, digest)| digest).collect::<Vec<_>>()}),
            )? {
                described.insert(row[0].as_str().ok_or(Failure::Protocol)?.to_owned());
            }
        }
        let positions: Vec<_> = media
            .iter()
            .filter(|(_, digest)| !described.contains(digest))
            .map(|(position, _)| position)
            .collect();
        let transaction = store.lock(&self.library_id)?;
        jobs::require_running(&transaction, claim)?;
        transaction.run(
            "MATCH (i:AGRImport {id: $id}) SET i.text_positions = $positions",
            json!({"id": session.id, "positions": positions}),
        )?;
        Ok(transaction.commit()?)
    }

    /// The time spent importing entries, if it was recorded from the start, the
    /// photos and videos still waiting for text, and those not yet imported
    /// that will need it, if the running import recorded them.
    pub fn import_effort(&self, job: &str) -> Result<(Option<u64>, u64, Option<u64>), Failure> {
        let rows = self.store().select(
            "MATCH (j:AGRJob {id: $job, kind: 'import'})
             OPTIONAL MATCH (i:AGRImport {request_id: j.id})
             RETURN i.importing_ms, COUNT {
                 MATCH (t:AGRTask {job_id: j.id})
                 WHERE t.state IN ['ready', 'waiting', 'leased', 'sampling', 'framed'] AND t.parent IS NULL
                     AND t.category IN ['photo_description', 'video_description']
             }, size([position IN i.text_positions WHERE position >= i.cursor])",
            json!({"job": job}),
        )?;
        rows.first().map_or(Ok((None, 0, None)), |row| {
            Ok((
                row[0].as_u64(),
                row[1].as_u64().ok_or(Failure::Protocol)?,
                row[2].as_u64(),
            ))
        })
    }

    /// The entries that weren't already in the library, from the batches
    /// committed after each given time, and their share of the time those
    /// batches took. Then the same for the newest batch with such entries.
    /// Batches from before this was recorded are left out.
    pub fn recent_imports(&self, job: &str, since: [u64; 3]) -> Result<[(u64, u64); 4], Failure> {
        let rows = self.store().select(
            "MATCH (i:AGRImport {request_id: $job})
             MATCH (r:AGRReceipt) WHERE r.key STARTS WITH i.id + ':' AND r.cursor > r.from
             WITH r ORDER BY r.cursor
             WITH collect({at: r.committed_ms, all: r.cursor - r.from, reused: r.reused, ms: r.took_ms}) AS batches
             // Receipts hold totals, so each batch reused the difference.
             WITH [n IN range(0, size(batches) - 1) | {at: batches[n].at, all: batches[n].all, ms: batches[n].ms,
                 entries: batches[n].all - batches[n].reused + CASE n WHEN 0 THEN 0 ELSE batches[n - 1].reused END}] AS batches
             WITH [b IN batches WHERE b.ms IS NOT NULL AND b.entries > 0 |
                 {at: b.at, entries: b.entries, ms: b.ms * b.entries / b.all}] AS batches
             UNWIND [since IN $since | [b IN batches WHERE b.at > since]] + [batches[-1..]] AS counted
             RETURN reduce(n = 0, b IN counted | n + b.entries), reduce(ms = 0, b IN counted | ms + b.ms)",
            json!({"job": job, "since": since}),
        )?;
        let mut totals = [(0, 0); 4];
        for (total, row) in totals.iter_mut().zip(&rows) {
            *total = (
                row[0].as_u64().ok_or(Failure::Protocol)?,
                row[1].as_u64().ok_or(Failure::Protocol)?,
            );
        }
        Ok(totals)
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
            "MATCH (j:AGRJob {id: $id})
             OPTIONAL MATCH (s:AGRImport {request_id: $id})
             WITH coalesce(s.id, CASE WHEN j.kind IN ['analyze', 'review', 'concepts'] THEN j.id END) AS report
             MATCH (i:AGRIssue {import_id: report})
             WHERE (i.position > $position OR (i.position = $position AND i.key > $key))
                 AND (i.code IN $codes OR i.code IN ['photo_description_failed', 'video_description_failed', 'analysis_failed', 'review_failed', 'review_merge_limit', 'concepts_failed']) = $failed
             WITH i ORDER BY i.position, i.key LIMIT $limit
             OPTIONAL MATCH (m:AGRMedia {id: i.media_id})
             OPTIONAL MATCH (t:AGRGeneratedText {id: m.current_title_id})
             RETURN i.key, i.position, i.code,
                 CASE WHEN i.code IN ['analysis_failed', 'review_failed', 'review_merge_limit'] THEN coalesce(i.analysis_title, t.text) ELSE i.path END,
                 i.analysis_cause
             ORDER BY i.position, i.key",
            json!({
                "id": job_id, "position": position, "key": key, "limit": limit.clamp(1, 100),
                "failed": failed, "codes": Issue::FAILED.map(Issue::code),
            }),
        )?)
    }

    /// Settle interrupted work after reopening. Removes unused files and
    /// records a repair for each missing or damaged thumbnail.
    pub fn recover(&self) -> Result<u64, Failure> {
        self.clean_place_cache()?;
        let _files = self.lock_files()?;
        self.clean_staging()?;
        let store = self.store();
        // The lock waits out any commit the server has not finished. Every
        // writer also needs the file lock, so these references then stay put.
        drop(store.lock(&self.library_id)?);
        let mut referenced = HashSet::new();
        let mut broken = vec![];
        let mut verified_assets = HashMap::new();
        let mut after = String::new();
        loop {
            let rows = store.select(
                "MATCH (m:AGRMedia) WHERE m.id > $after RETURN m.id, m.thumbnail, m.thumbnail_recipe, m.thumbnail_bytes ORDER BY m.id LIMIT 5000",
                json!({ "after": after }),
            )?;
            let Some(last) = rows.last() else { break };
            after = last[0].as_str().ok_or(Failure::Protocol)?.to_owned();
            for row in &rows {
                if let Some(digest) = row[1].as_str() {
                    referenced.insert(digest.to_owned());
                    let recipe = row[2].as_u64().unwrap_or_default();
                    let bytes = row[3].as_u64().unwrap_or_default();
                    let damaged = verified_assets
                        .entry((digest.to_owned(), recipe, bytes))
                        .or_insert_with(|| {
                            use crate::browse::{ThumbnailFailure, verified_thumbnail};
                            let thumbnail = agr_domain::browse::ThumbnailRef {
                                digest: digest.to_owned(),
                                recipe,
                                bytes,
                            };
                            agr_domain::similarity::Input::new(thumbnail).is_some_and(|input| {
                                matches!(
                                    verified_thumbnail(self.root(), &input),
                                    Err(ThumbnailFailure::Missing | ThumbnailFailure::Damaged)
                                )
                            })
                        });
                    if *damaged {
                        broken.push(row[0].clone());
                    }
                }
            }
        }
        self.recover_previews(&mut referenced)?;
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
            super::similarity::invalidate(&transaction, ids.to_vec())?;
            writes::advance_visible(&transaction)?;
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
                 WHERE NOT EXISTS {
                     MATCH (marker:AGRRemovalMarker {key: s.key, account_id: $account})
                     WHERE m.kind <> 'photo' OR $cutoff IS NULL OR coalesce(marker.revision, 0) > $cutoff
                 }
                 RETURN m.id, min(s.locator) LIMIT 500",
                json!({
                    "code": Issue::ThumbnailMissing.code(), "account": session.account_id,
                    "fingerprint": session.fingerprint,
                    "cutoff": session.reimport_through,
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
        session: &Session,
        media_id: &str,
        locator: &str,
        media: &Media,
        revision: u64,
    ) -> Result<bool, ImportError> {
        let Some(thumbnail) = &media.thumbnail else {
            return Ok(false);
        };
        let digest = Digest::of(&thumbnail.jpeg).to_string();
        let _files = self.lock_files()?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        jobs::require_running(&transaction, claim)?;
        let source = transaction.run(
            "MATCH (m:AGRMedia {id: $id})<-[:AGR_SOURCE_OF]-(s:AGRSource {account_id: $account,
                fingerprint: $fingerprint, locator: $locator}) WHERE m.thumbnail IS NULL RETURN s.key",
            json!({"id": media_id, "account": session.account_id, "fingerprint": session.fingerprint, "locator": locator}),
        )?;
        let Some(key) = source.first().and_then(|row| row[0].as_str()) else {
            return Ok(false);
        };
        let blocked = removal::marked(&transaction, &session.account_id, &[key])?
            .get(key)
            .is_some_and(|removed| {
                media.kind != "photo"
                    || session
                        .reimport_through
                        .is_none_or(|cutoff| *removed > cutoff)
            });
        if blocked || writes::suppression(&transaction, &self.library_id)? != revision {
            return Ok(false);
        }
        self.publish_thumbnail(&digest, &thumbnail.jpeg)?;
        attach_thumbnails(
            &transaction,
            &[
                json!({ "id": media_id, "properties": writes::thumbnail_properties(media, &digest) }),
            ],
        )?;
        writes::advance_visible(&transaction)?;
        transaction.commit()?;
        Ok(true)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_rows(&self, statement: &str) -> Vec<Vec<Value>> {
        self.store().select(statement, json!({})).unwrap()
    }

    /// Run `meanwhile` while a commit is still open on the server.
    #[cfg(any(test, feature = "test-support"))]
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

fn put_place(properties: &mut Map<String, Value>, prefix: &str, place: Option<Place>) {
    if let Some(place) = place {
        properties.insert(format!("{prefix}latitude"), json!(place.latitude));
        properties.insert(format!("{prefix}longitude"), json!(place.longitude));
        properties.insert(format!("{prefix}altitude"), json!(place.altitude));
    }
}

fn observation_row(source_key: &str, seen: &Observation) -> Value {
    let origin = seen.origin.code();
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

struct KnownSource {
    digest: String,
    media_id: String,
    viewer_item: Option<String>,
}

/// Apply items in work order. Returns the counts and whether library data
/// changed.
fn write_items(
    transaction: &Transaction<'_>,
    session: &Session,
    items: &[&Prepared],
    job: &str,
    correction_conflict: &mut Option<super::corrections::merge::Pending>,
) -> Result<(Counts, u64, bool), ImportError> {
    let usable: Vec<_> = items
        .iter()
        .copied()
        .filter_map(|item| match &item.outcome {
            Outcome::Usable { digest, .. } => Some((item, *digest)),
            _ => None,
        })
        .collect();
    let keys: Vec<_> = usable.iter().map(|(item, _)| &item.source_key).collect();
    let mut known = HashMap::new();
    for row in transaction.run(
        "UNWIND $keys AS key MATCH (s:AGRSource {key: key})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN s.key, s.digest, m.id, s.viewer_item",
        json!({ "keys": keys }),
    )? {
        let [
            Value::String(key),
            Value::String(digest),
            Value::String(media),
            viewer,
        ] = row.as_slice()
        else {
            return Err(Failure::Protocol.into());
        };
        known.insert(
            key.clone(),
            KnownSource {
                digest: digest.clone(),
                media_id: media.clone(),
                viewer_item: viewer.as_str().map(str::to_owned),
            },
        );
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
    let mut failed = 0;
    let mut new_media: HashMap<String, (&Prepared, &Media)> = HashMap::new();
    let has_viewer_items = !transaction.run(
        "MATCH (s:AGRSource {account_id: $account, kind: 'viewer'}) WHERE s.viewer_item IS NOT NULL RETURN s.key LIMIT 1",
        json!({"account": session.account_id}),
    )?.is_empty();
    let mut viewer_merges = HashMap::<String, (Digest, String)>::new();
    let (mut sources, mut observations, mut backfill) = (vec![], vec![], vec![]);
    let (mut thumbnails, mut issues) = (vec![], vec![]);
    for &item in items {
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
                let recorded = known.get(&item.source_key);
                let digest_text = digest.to_string();
                if recorded.is_some_and(|source| source.digest != digest_text) {
                    return Err(Interruption::SourceChanged.into());
                }
                let title = sidecar.as_ref().map(|sidecar| sidecar.title.as_str());
                let viewer_item = recorded
                    .and_then(|source| source.viewer_item.as_deref())
                    .or_else(|| {
                        sidecar
                            .as_ref()
                            .and_then(|sidecar| sidecar.viewer_item.as_deref())
                    });
                let matching = title.map_or_else(update::MatchKeys::default, |title| {
                    update::match_keys(
                        title,
                        if media.kind == "video" {
                            viewer::Kind::Video
                        } else {
                            viewer::Kind::Photo
                        },
                        (media.width, media.height),
                        sidecar
                            .as_ref()
                            .and_then(|sidecar| sidecar.observation.instant_ms)
                            .or(media.observation.instant_ms),
                        media.observation.local_time.as_deref(),
                    )
                });
                let utc = matching.utc.map(|key| key.to_string());
                let local = matching.local.map(|key| key.to_string());
                if has_viewer_items {
                    let mut viewers = match viewer_item {
                        Some(viewer_item) => transaction.run(
                            "MATCH (:AGRSource {kind: 'viewer', account_id: $account, viewer_item: $item})
                               -[:AGR_SOURCE_OF]->(m:AGRMedia)
                             RETURN DISTINCT m.id, m.summary, m.digest LIMIT 2",
                            json!({"account": session.account_id, "item": viewer_item}),
                        )?,
                        None => vec![],
                    };
                    if viewers.is_empty() && (utc.is_some() || local.is_some()) {
                        viewers = transaction.run(
                            "CALL () {
                             MATCH (s:AGRSource {match_utc: $utc}) RETURN s
                             UNION MATCH (s:AGRSource {match_local: $local}) RETURN s
                         }
                         WITH s WHERE s.kind = 'viewer' AND s.account_id = $account
                         MATCH (s)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE m.digest IS NULL
                         RETURN DISTINCT m.id, m.summary, m.digest LIMIT 2",
                            json!({"account": session.account_id, "utc": utc, "local": local}),
                        )?;
                    }
                    match viewers.as_slice() {
                        [row] if let Some(original) = row[2].as_str() => {
                            if original != digest_text {
                                found.push(Issue::AmbiguousMedia);
                            }
                        }
                        [row] => {
                            let viewer = row[0].as_str().ok_or(Failure::Protocol)?;
                            if let Some((first_digest, _)) = viewer_merges.get(viewer) {
                                if first_digest != digest {
                                    found.push(Issue::AmbiguousMedia);
                                }
                            } else if let Some(candidate) = resolver.existing(*digest) {
                                viewer_merges.insert(
                                    viewer.to_owned(),
                                    (*digest, candidate.media_id.clone()),
                                );
                            } else {
                                let summary = row[1]
                                    .as_str()
                                    .and_then(Summary::from_json)
                                    .ok_or(Failure::Protocol)?;
                                promote_viewer_media(transaction, viewer, item, media, *digest)?;
                                resolver.add(*digest, viewer.to_owned(), summary);
                            }
                        }
                        [] => {}
                        _ => found.push(Issue::AmbiguousMedia),
                    }
                }
                let id = if let Some(source) = recorded {
                    if title.is_some() {
                        backfill.push(json!({
                            "key": item.source_key, "title": title, "utc": utc, "local": local,
                            "viewer_item": viewer_item,
                        }));
                    }
                    counts.reused += 1;
                    source.media_id.clone()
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
                            "kind": "takeout",
                            "title": title,
                            "viewer_item": viewer_item,
                            "match_utc": utc,
                            "match_local": local,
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
                        json!({ "id": id, "properties": writes::thumbnail_properties(media, digest) }),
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
        failed += found
            .iter()
            .filter(|issue| Issue::FAILED.contains(issue))
            .count() as u64;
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
                properties.insert("viewer_local".into(), Value::Null);
            }
            if let Some(caption) = &changes.caption {
                properties.insert("caption".into(), json!(caption));
            }
            put_place(&mut properties, "", changes.place);
            if changes.place.is_some() {
                properties.insert("viewer_location".into(), Value::Null);
            }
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
            "UNWIND $rows AS row MATCH (m:AGRMedia {id: row.id})
             WITH m, row, m.capture_ms AS instant, m.capture_unknown AS unknown, m.local_time AS local
             SET m += row.properties
             FOREACH (_ IN CASE WHEN m.owner_capture IS NULL THEN [] ELSE [1] END |
                 SET m.capture_ms = instant, m.capture_unknown = unknown, m.local_time = local)",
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
    if !viewer_merges.is_empty() {
        merge_viewer_media(
            transaction,
            &viewer_merges,
            |keep| new_media.contains_key(keep),
            job,
            correction_conflict,
        )?;
    }
    let changed_ids: Vec<_> = held
        .iter()
        .filter_map(|id| id.as_str())
        .chain(viewer_merges.values().map(|(_, id)| id.as_str()))
        .collect();
    super::updates::refresh_capture(transaction, &changed_ids, None)?;
    let mut changed = !sources.is_empty() || !viewer_merges.is_empty();
    if !backfill.is_empty() {
        let rows = transaction.run(
            "UNWIND $rows AS row MATCH (s:AGRSource {key: row.key})
             WHERE s.title IS NULL OR (s.match_utc IS NULL AND row.utc IS NOT NULL)
               OR (s.match_local IS NULL AND row.local IS NOT NULL)
               OR (s.viewer_item IS NULL AND row.viewer_item IS NOT NULL)
             SET s.title = coalesce(s.title, row.title), s.match_utc = coalesce(s.match_utc, row.utc),
                 s.match_local = coalesce(s.match_local, row.local),
                 s.viewer_item = coalesce(s.viewer_item, row.viewer_item) RETURN count(s)",
            json!({"rows": backfill}),
        )?;
        changed |= rows[0][0] != 0;
    }
    if !thumbnails.is_empty() {
        let ids: Vec<_> = thumbnails.iter().map(|row| &row["id"]).collect();
        let missing = transaction.run(
            "UNWIND $ids AS id MATCH (m:AGRMedia {id: id}) WHERE m.thumbnail IS NULL RETURN count(m)",
            json!({ "ids": ids }),
        )?;
        changed |= missing[0][0] != 0;
        attach_thumbnails(transaction, &thumbnails)?;
    }
    Ok((counts, failed, changed))
}

fn promote_viewer_media(
    transaction: &Transaction<'_>,
    id: &str,
    item: &Prepared,
    media: &Media,
    digest: Digest,
) -> Result<(), Failure> {
    transaction.run(
        "MATCH (m:AGRMedia {id: $id}) SET m += $properties",
        json!({"id": id, "properties": {
            "digest": digest.to_string(), "filename": item.path.rsplit('/').next(),
            "kind": media.kind, "format": media.format, "width": media.width, "height": media.height,
            "duration_ms": media.duration_ms, "bytes": item.bytes,
        }}),
    )?;
    Ok(())
}

pub(super) fn merge_viewer_media(
    transaction: &Transaction<'_>,

    merges: &HashMap<String, (Digest, String)>,
    is_new: impl Fn(&str) -> bool,
    job: &str,
    correction_conflict: &mut Option<super::corrections::merge::Pending>,
) -> Result<(), Failure> {
    let mut ordered: Vec<_> = merges.iter().collect();
    ordered.sort_unstable_by_key(|(media, _)| *media);
    let input_revisions = super::corrections::merge::basis(
        transaction,
        ordered
            .iter()
            .flat_map(|(from, (_, keep))| {
                std::iter::once(from.as_str()).chain((!is_new(keep)).then_some(keep.as_str()))
            })
            .collect(),
    )?;
    for (media, (digest, keep)) in &ordered {
        // A new canonical record is rolled back with this batch and receives a
        // different ID on retry. Bind its picker to the verified Takeout digest.
        let target = if is_new(keep) {
            format!("takeout:{digest}")
        } else {
            keep.clone()
        };
        if let Some(pending) = super::corrections::merge::transfer(
            transaction,
            job,
            media,
            keep,
            &target,
            &input_revisions,
        )? {
            *correction_conflict = Some(pending);
            return Err(Failure::CorrectionConflict);
        }
    }
    for (media, (_, keep)) in merges {
        let replaced = transaction.run(
            "MATCH (old:AGRMedia {id: $old}), (keep:AGRMedia {id: $keep})
             WHERE (keep.described_input IS NULL OR keep.described_input <> keep.digest)
               AND old.described_input = keep.digest RETURN keep.id",
            json!({"old": media, "keep": keep}),
        )?;
        if !replaced.is_empty() {
            super::analysis::invalidate(transaction, keep)?;
        }
    }
    let changes: Vec<_> = merges
        .iter()
        .map(|(old, (_, keep))| json!({"from": old, "keep": keep}))
        .collect();
    transaction.run(
        "UNWIND $changes AS row
         MATCH (from:AGRMedia {id: row.from}), (keep:AGRMedia {id: row.keep})
         FOREACH (_ IN CASE WHEN keep.thumbnail IS NULL AND from.thumbnail IS NOT NULL THEN [1] ELSE [] END |
             SET keep.thumbnail = from.thumbnail, keep.thumbnail_bytes = from.thumbnail_bytes,
                 keep.thumbnail_recipe = from.thumbnail_recipe, keep.thumbnail_frame_ms = from.thumbnail_frame_ms,
                 keep.rendition_digest = from.rendition_digest)
         FOREACH (_ IN CASE WHEN keep.owner_capture IS NULL AND keep.capture_ms IS NULL AND from.capture_ms IS NOT NULL THEN [1] ELSE [] END |
             SET keep.capture_ms = from.capture_ms, keep.viewer_capture = from.viewer_capture REMOVE keep.capture_unknown)
         FOREACH (_ IN CASE WHEN keep.owner_capture IS NULL AND keep.local_time IS NULL AND from.local_time IS NOT NULL THEN [1] ELSE [] END |
             SET keep.local_time = from.local_time, keep.viewer_local = from.viewer_local)
         FOREACH (_ IN CASE WHEN keep.latitude IS NULL AND from.latitude IS NOT NULL THEN [1] ELSE [] END |
             SET keep.latitude = from.latitude, keep.longitude = from.longitude, keep.altitude = from.altitude,
                 keep.viewer_location = from.viewer_location)
         SET keep.caption = coalesce(keep.caption, from.caption)
         FOREACH (_ IN CASE WHEN (keep.described_input IS NULL OR keep.described_input <> keep.digest)
                              AND from.described_input = keep.digest THEN [1] ELSE [] END |
             SET keep.current_title_id = from.current_title_id,
                 keep.current_description_id = from.current_description_id,
                 keep.described_input = from.described_input)
         SET keep.photo_input = coalesce(keep.photo_input, keep.digest, from.photo_input),
             keep.place_input = coalesce(keep.place_input, from.place_input)
         FOREACH (_ IN CASE WHEN from.capture_place_revision = keep.place_input
                     AND keep.capture_place_revision IS NULL THEN [1] ELSE [] END |
             SET keep.capture_place_revision = from.capture_place_revision,
                 keep.capture_place = from.capture_place, keep.capture_place_level = from.capture_place_level,
                 keep.capture_place_attribution = from.capture_place_attribution,
                 keep.capture_place_feature = from.capture_place_feature, keep.capture_place_cache = from.capture_place_cache,
                 keep.capture_place_source = from.capture_place_source,
                 keep.capture_place_lookup_ms = from.capture_place_lookup_ms,
                 keep.capture_place_policy = from.capture_place_policy,
                 keep.capture_place_origin = from.capture_place_origin)
         FOREACH (_ IN CASE WHEN from.capture_place_skipped_input = keep.place_input
                     AND keep.capture_place_revision IS NULL THEN [1] ELSE [] END |
             SET keep.capture_place_skipped_input = from.capture_place_skipped_input)
         FOREACH (_ IN CASE WHEN from.capture_place_cache IS NOT NULL
               AND (keep.capture_place_cache IS NULL OR keep.capture_place_cache <> from.capture_place_cache) THEN [1] ELSE [] END |
             MERGE (:AGRPlaceCacheRemoval {key:from.capture_place_cache}))",
        json!({"changes": changes}),
    )?;
    for (media, (_, keep)) in merges {
        super::similarity::merge(transaction, &json!(media), &json!(keep))?;
        super::analysis::transfer(transaction, media, keep)?;
        let labels = super::concepts::labels(transaction, media)?;
        super::analysis::purge(transaction, media)?;
        super::concepts::forget(transaction, &labels)?;
    }
    for statement in [
        "UNWIND $changes AS row MATCH (keep:AGRMedia {id:row.keep}), (old:AGRMedia {id:row.from})
         SET keep.exchange_aliases=coalesce(keep.exchange_aliases,[])+[old.id]+coalesce(old.exchange_aliases,[])",
        "UNWIND $changes AS row MATCH (keep:AGRMedia {id: row.keep}),
             (g:AGRGeneratedText)-[link:AGR_TEXT_OF]->(:AGRMedia {id: row.from})
         MERGE (g)-[:AGR_TEXT_OF]->(keep) DELETE link",
        "UNWIND $changes AS row MATCH (keep:AGRMedia {id: row.keep}),
            (s:AGRSource)-[link:AGR_SOURCE_OF]->(:AGRMedia {id: row.from})
         MERGE (s)-[:AGR_SOURCE_OF]->(keep) DELETE link",
        "UNWIND $changes AS row MATCH (keep:AGRMedia {id:row.keep}), (w:AGRPlaceWork {item:row.from})
         WHERE w.revision=keep.place_input SET w.item=keep.id",
        "UNWIND $changes AS row MATCH (w:AGRPlaceWork {item:row.from}) DETACH DELETE w",
        // Frame evidence follows the texts that cite it.
        "UNWIND $changes AS row MATCH (f:AGRVideoFrame {media_id: row.from}) SET f.media_id = row.keep",
        "UNWIND $changes AS row MATCH (keep:AGRMedia {id: row.keep}),
            (from:AGRMedia {id: row.from})<-[:AGR_COPY_OF]-(old:AGRCopy)
         MERGE (c:AGRCopy {key: row.keep + ':' + old.account_id})
         ON CREATE SET c.account_id = old.account_id, c.media_id = row.keep, c.viewer_count = 0
         MERGE (c)-[:AGR_COPY_OF]->(keep)
         SET c.viewer_count = c.viewer_count + old.viewer_count DETACH DELETE old",
        "UNWIND $changes AS row MATCH (i:AGRIssue {media_id: row.from})
         WHERE i.key <> 'thumbnail:' + row.from SET i.media_id = row.keep",
        "UNWIND $changes AS row MATCH (old:AGRIssue {key: 'thumbnail:' + row.from}), (keep:AGRMedia {id: row.keep})
         MERGE (i:AGRIssue {key: 'thumbnail:' + row.keep})
         SET i.media_id = row.keep, i.code = old.code, i.resolved = keep.thumbnail IS NOT NULL DELETE old",
        "UNWIND $changes AS row MATCH (m:AGRMedia {id: row.keep})<-[:AGR_COPY_OF]-(c:AGRCopy)
         SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
        // Unfinished tasks move to the kept item unless it has the same task. The
        // attempt count carries over so the retry budget still holds.
        // shortcut: video Describe work is fenced rather than moved, so a merged
        // video is described on its next Import encounter; move frame manifests
        // when Update library merges verified videos.
        "UNWIND $changes AS row MATCH (old:AGRTask {item: row.from})
         WHERE (old.state IN ['ready', 'leased', 'waiting'] OR old.photo_stage IS NOT NULL)
           AND old.category <> 'video_description'
         MERGE (t:AGRTask {key: old.job_id + '|' + row.keep + '|' + old.category})
         ON CREATE SET t.job_id = old.job_id, t.item = row.keep, t.category = old.category,
             t.state = 'ready', t.attempts = old.attempts, t.photo_revision = old.photo_revision,
             t.photo_source = old.photo_source, t.photo_position = old.photo_position,
             t.merge_from = old.key
         WITH t, old, row
         WHERE t.merge_from = old.key
         REMOVE t.merge_from
         WITH t, old, row
         MATCH (keep:AGRMedia {id: row.keep}), (a:AGRAttempt {task: old.key})
         WHERE t.photo_revision = keep.photo_input AND a.revision = t.photo_revision
           AND a.settled = 'used' AND a.result IS NOT NULL
         SET a.task = t.key",

        // Then fence the merged item's tasks as removal does. A later reply settles its attempt only.
        "UNWIND $changes AS row MATCH (t:AGRTask {item: row.from}) WHERE t.state <> 'done'
         SET t.state = 'failed', t.lease = null, t.wait = null",
        "UNWIND $changes AS row MATCH (t:AGRTask {item: row.from})
         REMOVE t.photo_stage, t.photo_source, t.analysis_feedback
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
        "UNWIND $changes AS row MATCH (m:AGRMedia {id: row.from}) DETACH DELETE m",
    ] {
        transaction.run(statement, json!({"changes": changes}))?;
    }
    super::transfers::merge(transaction, &changes, jobs::now_ms())
}

#[cfg(any(test, feature = "test-support"))]
impl Writable {
    pub fn fixture_merge_viewer_media(&self, from: &str, keep: &str) -> Result<(), Failure> {
        let _files = self.lock_files()?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        let merges = HashMap::from([(from.to_owned(), (Digest::of(b"fixture"), keep.to_owned()))]);
        let mut conflict = None;
        let result = merge_viewer_media(&transaction, &merges, |_| false, "fixture", &mut conflict);
        if let Some(pending) = conflict {
            drop(transaction);
            super::corrections::merge::record(self, "fixture", None, &pending)?;
            return Err(Failure::CorrectionConflict);
        }
        result?;
        super::writes::advance_visible(&transaction)?;
        transaction.commit()
    }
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
    transaction.run(
        "UNWIND $ids AS id MATCH (m:AGRMedia {id: id})
             MERGE (held:AGRCopy {key: id + ':' + $account})
             ON CREATE SET held.media_id = id, held.account_id = $account, held.viewer_count = 0
             MERGE (held)-[:AGR_COPY_OF]->(m)
             WITH DISTINCT m MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy)
             SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
        json!({ "ids": media_ids, "account": account_id }),
    )?;
    // A record that only hidden copies held is current in this account.
    let media = media_ids.iter().filter_map(|id| id.as_str());
    super::transfers::settle(transaction, &media.map(str::to_owned).collect())
}

fn issue_rows(rows: &[Vec<Value>]) -> Result<Vec<IssueRow>, Failure> {
    rows.iter()
        .map(|row| {
            Some(IssueRow {
                key: row[0].as_str()?.to_owned(),
                position: row[1].as_i64()?,
                code: row[2].as_str()?.to_owned(),
                path: row[3].as_str().map(str::to_owned),
                analysis_cause: row[4].as_str().map(str::to_owned),
            })
        })
        .collect::<Option<_>>()
        .ok_or(Failure::Protocol)
}
