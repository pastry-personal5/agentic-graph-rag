//! Atomic viewer step commits in the shared library.

use super::{
    Failure, Fault, ImportError, Writable, interrupt, jobs, native, neo4j::Transaction, removal,
    writes,
};
use agr_domain::media::{Media, MediaDecoder, extension};
use agr_domain::{
    browse::Row,
    import::{Digest, Summary},
    jobs::{Job, UpdateCheckpoint, UpdateReason},
    update::{
        self, Details, Image, PreparedStep, Request, Stop, SuppressionHint, UpdateStore,
        VerifiedItem,
    },
    viewer::Kind,
};
use serde_json::{Value, json};
use std::io::Write;

#[derive(Clone)]
pub struct ViewerIssue {
    pub key: String,
    pub position: i64,
    pub code: String,
    pub item: Row,
}

impl Writable {
    pub fn viewer_issues(
        &self,
        job: &str,
        failed: bool,
        after: Option<(i64, &str)>,
        limit: usize,
    ) -> Result<Vec<ViewerIssue>, Failure> {
        use super::browse::{read_row, row_fields};
        let (position, key) = after.unwrap_or((-1, ""));
        self.store().select(&format!(
            "MATCH (j:AGRJob|AGRUpdateSession {{id: $job, kind: 'update'}}), (i:AGRIssue {{import_id: j.id}})
             WHERE (i.position > $position OR (i.position = $position AND i.key > $key))
               AND (i.code IN ['item_unreadable', 'image_unavailable', 'photo_description_failed']) = $failed AND NOT coalesce(i.resolved, false)
             MATCH (m:AGRMedia {{id: i.media_id}})
             WITH i, m ORDER BY i.position, i.key LIMIT $limit RETURN i.key, i.position, i.code, {}", row_fields()),
            json!({"job": job, "position": position, "key": key, "failed": failed, "limit": limit.clamp(1, 100)}),
        )?.iter().map(|row| Ok(ViewerIssue {
            key: row[0].as_str().ok_or(Failure::Protocol)?.into(),
            position: row[1].as_i64().ok_or(Failure::Protocol)?,
            code: row[2].as_str().ok_or(Failure::Protocol)?.into(),
            item: read_row(&row[3])?,
        })).collect()
    }
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Storage => Self::Storage,
            Failure::Busy => UpdateReason::LibraryBusy.into(),
            Failure::ImportIncomplete => UpdateReason::ImportIncomplete.into(),
            _ => Self::LibraryLost,
        }
    }
}

const KNOWN_SOURCE: &str = "MATCH (:AGRSource {key: $key})-[:AGR_SOURCE_OF]->(m:AGRMedia)
    RETURN m.id, m.thumbnail";
const EXACT_ID: &str =
    "MATCH (s:AGRSource {account_id: $account, viewer_item: $item})-[:AGR_SOURCE_OF]->(m:AGRMedia)
    WHERE coalesce(s.kind, 'takeout') = 'takeout' RETURN DISTINCT m.id, m.thumbnail LIMIT 2";
const CORROBORATED: &str = "CALL () {
        MATCH (s:AGRSource {match_utc: $utc}) RETURN s
        UNION
        MATCH (s:AGRSource {match_local: $local}) RETURN s
    }
    WITH s WHERE s.account_id = $account AND coalesce(s.kind, 'takeout') = 'takeout'
    MATCH (s)-[:AGR_SOURCE_OF]->(m:AGRMedia)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: $account, viewer_count: 0})
    RETURN DISTINCT m.id, m.thumbnail LIMIT 2";

enum Matched {
    Existing {
        id: String,
        thumbnail: Option<String>,
    },
    New {
        ambiguous: bool,
    },
}

fn matching(
    mut query: impl FnMut(&str, Value) -> Result<Vec<Vec<Value>>, Failure>,
    item: &VerifiedItem,
    details: Option<&Details>,
    key: &str,
) -> Result<Matched, Failure> {
    let mut rows = query(KNOWN_SOURCE, json!({"key": key}))?;
    if rows.is_empty() {
        rows = query(
            EXACT_ID,
            json!({"account": item.account_id, "item": item.item_id}),
        )?;
    }
    if rows.is_empty() {
        let keys = match_keys(item, details);
        if keys.utc.is_some() || keys.local.is_some() {
            rows = query(
                CORROBORATED,
                json!({
                    "account": item.account_id,
                    "utc": keys.utc.map(|key| key.to_string()),
                    "local": keys.local.map(|key| key.to_string()),
                }),
            )?;
        }
    }
    match rows.as_slice() {
        [row] => Ok(Matched::Existing {
            id: row[0].as_str().ok_or(Failure::Protocol)?.into(),
            thumbnail: row[1].as_str().map(str::to_owned),
        }),
        _ => Ok(Matched::New {
            ambiguous: rows.len() > 1,
        }),
    }
}

fn match_keys(item: &VerifiedItem, details: Option<&Details>) -> update::MatchKeys {
    match details {
        Some(Details {
            filename: Some(filename),
            dimensions: Some(dimensions),
            instant_ms,
            local_time,
            ..
        }) => item.kind.map_or_else(update::MatchKeys::default, |kind| {
            update::match_keys(
                filename,
                kind,
                *dimensions,
                *instant_ms,
                local_time.as_deref().filter(|_| instant_ms.is_none()),
            )
        }),
        _ => update::MatchKeys::default(),
    }
}

struct PreparedImage {
    rendition: Digest,
    thumbnail: Digest,
    media: Media,
}

fn prepare_image(
    library: &Writable,
    media: &dyn MediaDecoder,
    image: &Image,
) -> Result<Option<PreparedImage>, Failure> {
    let bytes = match image {
        Image::Bytes(bytes) => bytes.as_slice(),
        Image::StoredPhoto(bytes) => bytes.as_slice(),
        Image::Unavailable | Image::Retained => return Ok(None),
    };
    if extension(&bytes[..bytes.len().min(12)]) != "image" {
        return Ok(None);
    }
    let mut staged = library.stage("image")?;
    staged.write_all(bytes).map_err(|_| Failure::Storage)?;
    let Some(media) = media
        .read(staged.path())
        .ok()
        .filter(|media| media.thumbnail.is_some())
    else {
        return Ok(None);
    };
    let thumbnail = Digest::of(&media.thumbnail.as_ref().ok_or(Failure::Protocol)?.jpeg);
    Ok(Some(PreparedImage {
        rendition: Digest::of(bytes),
        thumbnail,
        media,
    }))
}

const RECEIPT: &str = "MATCH (r:AGRReceipt {key: $key})
    RETURN r.step, r.occurrence, r.added, r.matched, r.failed, coalesce(r.suppressed, 0)";

fn receipt(
    transaction: &Transaction<'_>,
    key: &str,
    request: &Request<'_>,
    item: &VerifiedItem,
) -> Result<Option<UpdateCheckpoint>, Stop> {
    let rows = transaction.run(RECEIPT, json!({"key": key}))?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let number = |index: usize| row[index].as_u64().ok_or(Failure::Protocol);
    let step = number(0)?;
    if step != request.step {
        return Err(UpdateReason::RepeatedItem.into());
    }
    Ok(Some(UpdateCheckpoint {
        step,
        anchor: item.item_id.clone(),
        occurrence: row[1].as_str().map(str::to_owned),
        added: number(2)?,
        matched: number(3)?,
        failed: number(4)?,
        suppressed: number(5)?,
    }))
}

fn require_checkpoint(
    transaction: &Transaction<'_>,
    request: &Request<'_>,
    previous: Option<&UpdateCheckpoint>,
) -> Result<Option<String>, Stop> {
    request.check()?;
    let rows = transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $job, kind: 'update', state: 'running', generation: $generation})
         WHERE coalesce(j.update_step, 0) = $step AND coalesce(j.update_anchor, '') = $anchor
         RETURN j.update_occurrence",
        json!({
            "job": request.claim.job_id, "generation": request.claim.generation,
            "step": previous.map_or(0, |checkpoint| checkpoint.step),
            "anchor": previous.map_or("", |checkpoint| &checkpoint.anchor),
        }),
    )?;
    let [row] = rows.as_slice() else {
        return Err(Stop::NotRunning);
    };
    Ok(row[0].as_str().map(str::to_owned))
}

/// The Update library writer: the library and the decoder for viewer images.
pub struct UpdateWriter<'a> {
    pub library: &'a Writable,
    pub media: &'a dyn MediaDecoder,
}

impl UpdateStore for UpdateWriter<'_> {
    fn suppression_hint(&self, item: &VerifiedItem) -> Result<SuppressionHint, Stop> {
        let key = update::source_key(&item.account_id, &item.item_id);
        let rows = self.library.store().select(
            "MATCH (l:AGRLibrary {key: 'library', id: $library})
             OPTIONAL MATCH (marker:AGRRemovalMarker {key: $key, account_id: $account})
             RETURN l.suppression_revision, marker IS NOT NULL",
            json!({"library": self.library.library_id, "key": key, "account": item.account_id}),
        )?;
        let [row] = rows.as_slice() else {
            return Err(Failure::WrongLibrary.into());
        };
        Ok(SuppressionHint {
            marked: row[1].as_bool().ok_or(Failure::Protocol)?,
            revision: row[0].as_u64().ok_or(Failure::WrongLibrary)?,
        })
    }
    fn require_import(&self, job: &Job, account: &str) -> Result<(), Stop> {
        let rows = self.library.store().select(
            "MATCH (a:AGRAccount {id: $account, key: $key, imported: true}) RETURN a.id",
            json!({"account": account, "key": job.account.key}),
        )?;
        if rows.is_empty() {
            Err(UpdateReason::ImportIncomplete.into())
        } else {
            Ok(())
        }
    }

    fn needs_image(&self, item: &VerifiedItem, details: Option<&Details>) -> Result<bool, Stop> {
        let key = update::source_key(&item.account_id, &item.item_id);
        let store = self.library.store();
        let found = matching(
            |statement, parameters| store.select(statement, parameters),
            item,
            details,
            &key,
        )?;
        Ok(match found {
            Matched::Existing {
                thumbnail: Some(digest),
                ..
            } => !self.library.thumbnail_intact(&digest),
            _ => true,
        })
    }

    fn commit(
        &self,
        request: &Request<'_>,
        step: PreparedStep<'_>,
    ) -> Result<UpdateCheckpoint, Stop> {
        request.check()?;
        let item = step.item;
        let source = update::source_key(&item.account_id, &item.item_id);
        let receipt_key = format!("update:{}:{source}", request.claim.job_id);
        let requires_stored_photo = matches!(step.image, Image::StoredPhoto(_));
        // Keep the expensive decode outside the graph lock, but let the receipt
        // and marker decisions settle first: a marked slide suppresses even
        // when its bytes never decode.
        let prepared = prepare_image(self.library, self.media, &step.image);
        let _files = self.library.lock_files()?;
        let store = self.library.store();
        let transaction = store.lock(&self.library.library_id)?;
        if let Some(saved) = receipt(&transaction, &receipt_key, request, item)? {
            return Ok(saved);
        }
        let previous = require_checkpoint(&transaction, request, step.previous)?;
        let bound = transaction.run(
            "MATCH (j:AGRJob|AGRUpdateSession {id: $job, update_account: $account})
             WHERE $step > 1 OR j.update_start = $item RETURN j.id",
            json!({"job": request.claim.job_id, "account": item.account_id, "step": request.step, "item": item.item_id}),
        )?;
        if bound.is_empty() || request.step != step.previous.map_or(1, |saved| saved.step + 1) {
            return Err(Stop::NotRunning);
        }
        let marked = !removal::marked(&transaction, &item.account_id, &[&source])?.is_empty();
        let mut result = UpdateCheckpoint {
            step: request.step,
            anchor: item.item_id.clone(),
            occurrence: None,
            added: step.previous.map_or(0, |saved| saved.added),
            matched: step.previous.map_or(0, |saved| saved.matched),
            failed: step.previous.map_or(0, |saved| saved.failed),
            suppressed: step.previous.map_or(0, |saved| saved.suppressed),
        };
        if marked {
            if let Some(previous) = previous {
                retire_outgoing(&transaction, &previous, jobs::now_ms())?;
                writes::advance_visible(&transaction)?;
            }
            result.suppressed += 1;
            write_receipt(&transaction, request, &receipt_key, &result, None, &[])?;
            return settle_step(
                self.library,
                transaction,
                request,
                &receipt_key,
                item,
                result,
            );
        }
        // The acquisition hint found a marker that is no longer current, so
        // retry the same verified slide under the current revision instead of
        // committing it as ordinary work.
        if step.suppression_only {
            return Err(Stop::SuppressionChanged);
        }
        // A verified download can be unreadable even when its source is
        // available. Describe reports that per photo and preserves any pair.
        let image = prepared?;
        let unreadable_original = requires_stored_photo && image.is_none();
        if unreadable_original && self.library.ai.is_none() {
            return Err(UpdateReason::PhotoDownloadUnavailable.into());
        }
        if writes::suppression(&transaction, &self.library.library_id)? != step.suppression_revision
        {
            return Err(Stop::SuppressionChanged);
        }
        let found = matching(
            |statement, parameters| transaction.run(statement, parameters),
            item,
            step.details.as_ref(),
            &source,
        )?;
        let (id, intact, added, ambiguous) = match found {
            Matched::Existing { id, thumbnail } => (
                id,
                thumbnail.is_some_and(|digest| self.library.thumbnail_intact(&digest)),
                false,
                false,
            ),
            Matched::New { ambiguous } => (
                native::new_id().map_err(Failure::from)?,
                false,
                true,
                ambiguous,
            ),
        };
        let camera_place = image
            .as_ref()
            .and_then(|image| image.media.observation.camera_place);
        let gps_accuracy = image.as_ref().and_then(|image| image.media.gps_accuracy);
        let stored_photo = image
            .as_ref()
            .filter(|_| requires_stored_photo)
            .map(|image| {
                json!({
                    "stored_photo_digest": image.rendition.to_string(),
                    "stored_photo_format": image.media.format,
                    "stored_photo_width": image.media.width,
                    "stored_photo_height": image.media.height,
                })
            });
        let image = image.filter(|_| !intact);
        if let Some(image) = &image {
            let thumbnail = image.media.thumbnail.as_ref().ok_or(Failure::Protocol)?;
            self.library
                .publish_thumbnail(&image.thumbnail.to_string(), &thumbnail.jpeg)?;
            interrupt(Fault::ThumbnailsPublished)?;
        }
        let failed_details = step.details.is_none();
        let observed_account = step
            .details
            .as_ref()
            .and_then(|details| details.instant_ms)
            .map(|_| item.account_id.as_str());
        let failed_image = !intact && image.is_none() && !unreadable_original;
        let now = jobs::now_ms();
        write_occurrence(
            &transaction,
            item,
            &source,
            &id,
            step.details,
            image.as_ref(),
            (
                now,
                format!("{source}:viewer:{}:{}", request.claim.job_id, request.step),
            ),
        )?;
        if let Some(properties) = stored_photo {
            if self.library.ai.is_some() {
                let photos = [json!({
                    "source": source, "digest": properties["stored_photo_digest"],
                    "position": request.step,
                    "latitude": camera_place.map(|point| point.latitude),
                    "longitude": camera_place.map(|point| point.longitude),
                    "accuracy": gps_accuracy,
                })];
                super::places::bind(&transaction, &photos)?;
                super::describe::plan_photos(&transaction, request.claim, &photos)?;
                if self.library.places.is_some() {
                    super::places::plan(&transaction, request.claim, &photos)?;
                }
            }
            transaction.run(
                "MATCH (s:AGRSource {key: $source}) SET s += $properties",
                json!({"source": source, "properties": properties}),
            )?;
        }
        refresh_capture(&transaction, &[id.as_str()], observed_account)?;
        if let Some(previous) = previous {
            observe_link(
                &transaction,
                request,
                &item.account_id,
                &previous,
                &source,
                now,
            )?;
        } else {
            reconsider(&transaction, &item.account_id, false, now)?;
        }
        let issues: Vec<_> = [
            (failed_details, "item_unreadable"),
            (failed_image, "image_unavailable"),
            (unreadable_original, "photo_description_failed"),
            (ambiguous, "ambiguous_media"),
        ]
        .into_iter()
        .filter_map(|(present, code)| present.then_some(code))
        .collect();
        result.added += u64::from(added);
        result.matched += u64::from(!added);
        result.failed += u64::from(failed_details || failed_image);
        result.occurrence = Some(source);
        write_receipt(
            &transaction,
            request,
            &receipt_key,
            &result,
            Some(&id),
            &issues,
        )?;
        writes::advance_visible(&transaction)?;
        settle_step(
            self.library,
            transaction,
            request,
            &receipt_key,
            item,
            result,
        )
    }

    fn finish(&self, request: &Request<'_>, checkpoint: &UpdateCheckpoint) -> Result<(), Stop> {
        request.check()?;
        let profile = self
            .library
            .follow_up_profile(agr_domain::jobs::Kind::Update);
        let _files = self.library.lock_files()?;
        let store = self.library.store();
        let transaction = store.lock(&self.library.library_id)?;
        let occurrence = require_checkpoint(&transaction, request, Some(checkpoint))?;
        if let Some(occurrence) = occurrence {
            retire_outgoing(&transaction, &occurrence, jobs::now_ms())?;
            writes::advance_visible(&transaction)?;
        }
        jobs::finish(&transaction, request.claim, profile).map_err(|failure| match failure {
            ImportError::Interrupted(_) => Stop::NotRunning,
            ImportError::AccountConflict(_) => Stop::NotRunning,
            ImportError::Library(failure) => failure.into(),
            ImportError::Unresolved | ImportError::SuppressionChanged => Stop::LibraryLost,
        })?;
        interrupt(Fault::BeforeCommit)?;
        if transaction
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost))
            .is_err()
        {
            let settled = store.lock(&self.library.library_id)?;
            let rows = settled.run(
                "MATCH (j:AGRJob|AGRUpdateSession {id: $job, state: 'done', generation: $generation,
                                  update_step: $step, update_anchor: $anchor}) RETURN j.id",
                json!({"job": request.claim.job_id, "generation": request.claim.generation + 1,
                    "step": checkpoint.step, "anchor": checkpoint.anchor}),
            )?;
            if rows.is_empty() {
                return Err(Stop::LibraryLost);
            }
        }
        Ok(())
    }
}

fn write_receipt(
    transaction: &Transaction<'_>,
    request: &Request<'_>,
    key: &str,
    result: &UpdateCheckpoint,
    media: Option<&str>,
    issues: &[&str],
) -> Result<(), Failure> {
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $job})
         SET j.update_step = $step, j.update_anchor = $item, j.update_occurrence = $source,
             j.update_added = $added, j.update_matched = $matched, j.update_failed = $failed,
             j.update_suppressed = $suppressed
         CREATE (:AGRReceipt {key: $receipt, operation: 'viewer_step', job_id: $job,
             step: $step, occurrence: $source, added: $added, matched: $matched, failed: $failed, suppressed: $suppressed})
         FOREACH (_ IN CASE WHEN 'photo_description_failed' IN $issues THEN [1] ELSE [] END |
             SET j.calls_failed = coalesce(j.calls_failed, 0) + 1)
         FOREACH (code IN $issues | CREATE (:AGRIssue {key: $receipt + ':' + code,
             import_id: $job, position: $step, media_id: $media, code: code, resolved: false}))",
        json!({"job": request.claim.job_id, "step": result.step, "item": result.anchor,
            "source": result.occurrence, "added": result.added, "matched": result.matched,
            "failed": result.failed, "suppressed": result.suppressed, "receipt": key,
            "issues": issues, "media": media}),
    )?;
    Ok(())
}

fn settle_step(
    library: &Writable,
    transaction: Transaction<'_>,
    request: &Request<'_>,
    key: &str,
    item: &VerifiedItem,
    result: UpdateCheckpoint,
) -> Result<UpdateCheckpoint, Stop> {
    #[cfg(any(test, feature = "test-support"))]
    testing::before_step_commit();
    interrupt(Fault::BeforeCommit)?;
    if transaction
        .commit()
        .and_then(|()| interrupt(Fault::CommitReplyLost))
        .is_err()
    {
        let store = library.store();
        let settled = store.lock(&library.library_id)?;
        return receipt(&settled, key, request, item)?.ok_or(Stop::LibraryLost);
    }
    Ok(result)
}

fn write_occurrence(
    transaction: &Transaction<'_>,
    item: &VerifiedItem,
    source: &str,
    id: &str,
    details: Option<Details>,
    image: Option<&PreparedImage>,
    (now, observation): (u64, String),
) -> Result<(), Failure> {
    let keys = match_keys(item, details.as_ref());
    let readable = details.is_some();
    let details = details.unwrap_or_default();
    let kind = match item.kind {
        Some(Kind::Video) => "video",
        _ => "photo",
    };
    let place = details.place;
    let observed = json!({"filename": details.filename, "caption": details.caption,
        "width": details.dimensions.map(|(width, _)| width), "height": details.dimensions.map(|(_, height)| height),
        "instant_ms": details.instant_ms, "local_time": details.local_time,
        "latitude": place.map(|p| p.latitude), "longitude": place.map(|p| p.longitude),
        "altitude": place.and_then(|p| p.altitude)});
    let mut thumbnail = image.map_or_else(
        || json!({}),
        |image| writes::thumbnail_properties(&image.media, &image.thumbnail.to_string()),
    );
    if let Some(image) = image {
        thumbnail["rendition_digest"] = json!(image.rendition.to_string());
    }
    // A partial Info read can change the current observation without supplying
    // a new instant. Keep the last timed observation and its read time separately.
    transaction.run(
        "MERGE (m:AGRMedia {id: $id})
         ON CREATE SET m.filename = coalesce($observed.filename, 'Google Photos item'), m.kind = $kind,
                       m.summary = $summary, m.capture_unknown = true,
                       m.width = $observed.width, m.height = $observed.height
         SET m += $thumbnail
         FOREACH (_ IN CASE WHEN m.digest IS NULL THEN [1] ELSE [] END |
             SET m.filename = coalesce($observed.filename, m.filename),
                 m.kind = CASE WHEN $verified_kind THEN $kind ELSE m.kind END,
                 m.width = coalesce($observed.width, m.width), m.height = coalesce($observed.height, m.height))
         MERGE (c:AGRCopy {key: $id + ':' + $account})
         ON CREATE SET c.account_id = $account, c.media_id = $id, c.viewer_count = 0
         MERGE (c)-[:AGR_COPY_OF]->(m)
         MERGE (s:AGRSource {key: $source})
         ON CREATE SET s.kind = 'viewer', s.account_id = $account, s.viewer_item = $item,
                       s.viewer_unverified = true, c.viewer_count = c.viewer_count + 1
         MERGE (s)-[:AGR_SOURCE_OF]->(m)
         SET s.match_utc = coalesce($utc, s.match_utc), s.match_local = coalesce($local, s.match_local)
         WITH m, s
         OPTIONAL MATCH (current:AGRObservation {key: s.viewer_observation})
         FOREACH (_ IN CASE WHEN current.instant_ms IS NOT NULL THEN [1] ELSE [] END |
             SET s.viewer_instant = current.key)
         WITH m, s, current, $readable AND (current IS NULL OR any(key IN keys($observed)
              WHERE NOT ((current[key] IS NULL AND $observed[key] IS NULL) OR
                         coalesce(current[key] = $observed[key], false)))) AS changed
         FOREACH (_ IN CASE WHEN changed THEN [1] ELSE [] END |
             CREATE (o:AGRObservation {key: $observation, origin: 'viewer', observed_ms: $now})
             SET o += $observed, s.viewer_observation = o.key
             CREATE (o)-[:AGR_OBSERVED_IN]->(s))
         FOREACH (_ IN CASE WHEN $observed.instant_ms IS NOT NULL THEN [1] ELSE [] END |
             SET s.viewer_instant = s.viewer_observation, s.viewer_read_ms = $now)
         FOREACH (_ IN CASE WHEN $observed.local_time IS NOT NULL AND m.owner_capture IS NULL
             AND (m.local_time IS NULL OR EXISTS {
                 MATCH (s)<-[:AGR_OBSERVED_IN]-(:AGRObservation {key: m.viewer_local})
             }) THEN [1] ELSE [] END |
             SET m.local_time = $observed.local_time, m.viewer_local = s.viewer_observation)
         SET m.caption = coalesce(m.caption, $observed.caption)
         FOREACH (_ IN CASE WHEN m.latitude IS NULL AND $observed.latitude IS NOT NULL THEN [1] ELSE [] END |
             SET m.latitude = $observed.latitude, m.longitude = $observed.longitude,
                 m.altitude = $observed.altitude, m.viewer_location = true)
         WITH m MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy)
         SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
        json!({"id": id, "source": source, "item": item.item_id, "account": item.account_id, "kind": kind,
            "verified_kind": item.kind.is_some(), "readable": readable,
            "summary": Summary::default().to_json(), "observation": observation,
            "observed": observed, "now": now, "thumbnail": thumbnail,
            "utc": keys.utc.map(|key| key.to_string()), "local": keys.local.map(|key| key.to_string())}),
    )?;
    super::similarity::invalidate(transaction, vec![json!(id)])?;
    super::transfers::settle(transaction, &[id.to_owned()].into())
}

/// Re-evaluate visible capture time using the retained Takeout winner and viewer evidence.
pub(super) fn refresh_capture(
    transaction: &Transaction<'_>,
    ids: &[&str],
    observed_account: Option<&str>,
) -> Result<(), Failure> {
    if ids.is_empty() {
        return Ok(());
    }
    let rows = transaction.run(
        "UNWIND $ids AS id WITH DISTINCT id MATCH (m:AGRMedia {id: id})
         WHERE EXISTS { (m)<-[:AGR_SOURCE_OF]-(:AGRSource {kind: 'viewer'}) }
         RETURN m.id, m.summary",
        json!({"ids": ids}),
    )?;
    let mut inputs = Vec::with_capacity(rows.len());
    for row in &rows {
        let summary = row[1]
            .as_str()
            .and_then(Summary::from_json)
            .ok_or(Failure::Protocol)?;
        let winner = summary.capture_origin(true);
        inputs.push(json!({"id": row[0], "source": winner.map(|(key, _)| key),
            "observation": winner.map(|(key, origin)| format!("{key}:{}", origin.code()))}));
    }
    if inputs.is_empty() {
        return Ok(());
    }
    transaction.run(
        "UNWIND $inputs AS input MATCH (m:AGRMedia {id: input.id})
         OPTIONAL MATCH (a:AGRSource {key: input.source})<-[:AGR_OBSERVED_IN]-(t:AGRObservation {key: input.observation})
         CALL (m, a, t) {
             OPTIONAL MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource {kind: 'viewer'})<-[:AGR_OBSERVED_IN]-(v:AGRObservation)
             WHERE v.key = coalesce(s.viewer_instant, s.viewer_observation) AND v.instant_ms IS NOT NULL
               AND (t.instant_ms IS NULL OR s.account_id = a.account_id)
             RETURN v ORDER BY coalesce(s.viewer_read_ms, v.observed_ms) DESC, s.key ASC LIMIT 1
         }
         WITH m, input, t, v, v IS NOT NULL AND (t.instant_ms IS NULL OR (
             floor(toFloat(t.instant_ms) / 60000) <> floor(toFloat(v.instant_ms) / 60000)
             AND (coalesce(a.account_id = $observed_account, false) OR (m.capture_takeout_source IS NOT NULL AND
                  (m.viewer_capture IS NOT NULL OR m.capture_takeout_source <> input.source OR m.capture_takeout_ms <> t.instant_ms)))
         )) AS use_viewer
         SET m.capture_ms = CASE WHEN m.owner_capture IS NOT NULL THEN m.capture_ms
                                     WHEN use_viewer THEN v.instant_ms ELSE t.instant_ms END,
             m.viewer_capture = CASE WHEN use_viewer THEN v.key END,
             m.capture_unknown = CASE WHEN m.owner_capture IS NOT NULL THEN m.capture_unknown
                                      WHEN NOT use_viewer AND t.instant_ms IS NULL THEN true END,
             m.capture_takeout_source = input.source, m.capture_takeout_ms = t.instant_ms
         WITH m MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy)
         SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
        json!({"inputs": inputs, "observed_account": observed_account}),
    )?;
    Ok(())
}

fn observe_link(
    transaction: &Transaction<'_>,
    request: &Request<'_>,
    account: &str,
    from: &str,
    to: &str,
    now: u64,
) -> Result<(), Failure> {
    let rows = transaction.run(
        "MATCH (a:AGRSource {key: $from, kind: 'viewer', account_id: $account}),
                (b:AGRSource {key: $to, kind: 'viewer', account_id: $account})
         WHERE a <> b
         OPTIONAL MATCH (a)-[old_next:AGR_NEXT]->(successor)
         OPTIONAL MATCH (predecessor)-[old_previous:AGR_NEXT]->(b)
         FOREACH (_ IN CASE WHEN successor <> b THEN [1] ELSE [] END |
             MERGE (a)-[p:AGR_NEXT_PAST]->(successor) SET p = properties(old_next) DELETE old_next)
         FOREACH (_ IN CASE WHEN predecessor <> a THEN [1] ELSE [] END |
             MERGE (predecessor)-[p:AGR_NEXT_PAST]->(b) SET p = properties(old_previous) DELETE old_previous)
         WITH a, b, successor.key AS successor, predecessor.key AS predecessor
         OPTIONAL MATCH (a)-[out:AGR_NEXT_PENDING]->()
         DELETE out
         WITH DISTINCT a, b, successor, predecessor
         OPTIONAL MATCH (superseded)-[incoming:AGR_NEXT_PENDING]->(b)
         DELETE incoming
         WITH DISTINCT a, b, successor, predecessor, superseded.key AS superseded
         OPTIONAL MATCH cycle = shortestPath((b)-[:AGR_NEXT*]->(a))
         FOREACH (_ IN CASE WHEN cycle IS NULL THEN [1] ELSE [] END |
             MERGE (a)-[edge:AGR_NEXT]->(b) ON CREATE SET edge.job_id = $job, edge.step = $step, edge.seen_ms = $now)
         FOREACH (_ IN CASE WHEN cycle IS NULL THEN [] ELSE [1] END |
             MERGE (a)-[edge:AGR_NEXT_PENDING]->(b) SET edge.job_id = $job, edge.step = $step, edge.seen_ms = $now)
         RETURN successor, predecessor, superseded",
        json!({"from": from, "to": to, "account": account, "job": request.claim.job_id, "step": request.step, "now": now}),
    )?;
    let [neighbors] = rows.as_slice() else {
        return Err(Failure::Protocol);
    };
    let mut affected = vec![from, to];
    affected.extend(neighbors.iter().filter_map(Value::as_str));
    positions(transaction, &affected, now)?;
    let retired = neighbors[0].as_str().is_some_and(|key| key != to)
        || neighbors[1].as_str().is_some_and(|key| key != from);
    reconsider(transaction, account, retired, now)
}

fn retire_outgoing(
    transaction: &Transaction<'_>,
    occurrence: &str,
    now: u64,
) -> Result<(), Failure> {
    let rows = transaction.run(
        "MATCH (a:AGRSource {key: $key})
         OPTIONAL MATCH (a)-[old:AGR_NEXT]->(b)
         FOREACH (_ IN CASE WHEN b IS NULL THEN [] ELSE [1] END |
             MERGE (a)-[p:AGR_NEXT_PAST]->(b) SET p = properties(old) DELETE old)
         WITH a, b.key AS successor
         OPTIONAL MATCH (a)-[pending:AGR_NEXT_PENDING]->()
         DELETE pending RETURN DISTINCT successor, a.account_id",
        json!({"key": occurrence}),
    )?;
    let Some(row) = rows.first() else {
        return Ok(());
    };
    let mut affected = vec![occurrence];
    let successor = row[0].as_str();
    affected.extend(successor);
    positions(transaction, &affected, now)?;
    reconsider(
        transaction,
        row[1].as_str().ok_or(Failure::Protocol)?,
        successor.is_some(),
        now,
    )
}

pub(super) fn positions(
    transaction: &Transaction<'_>,
    keys: &[&str],
    now: u64,
) -> Result<(), Failure> {
    transaction.run(
        "UNWIND $keys AS key WITH DISTINCT key MATCH (s:AGRSource {key: key, kind: 'viewer'})
         WITH s, EXISTS { (s)-[:AGR_NEXT]->() } AS has_next, EXISTS { (s)<-[:AGR_NEXT]-() } AS has_previous
         SET s.viewer_head = CASE WHEN has_next AND NOT has_previous THEN coalesce(s.viewer_head, $now) END,
             s.viewer_unverified = CASE WHEN NOT has_next AND NOT has_previous THEN true END,
             s.viewer_pending = CASE WHEN EXISTS { (s)-[:AGR_NEXT_PENDING]->() } THEN true END",
        json!({"keys": keys, "now": now}),
    )?;
    Ok(())
}

fn reconsider(
    transaction: &Transaction<'_>,
    account: &str,
    retired: bool,
    now: u64,
) -> Result<(), Failure> {
    const LIMIT: usize = 16;
    let schedule = transaction.run(
        "MATCH (a:AGRAccount {id: $account}) WHERE $retired OR a.pending_after IS NOT NULL
         RETURN a.pending_after, coalesce(a.pending_rescan, false)",
        json!({"account": account, "retired": retired}),
    )?;
    let Some(schedule) = schedule.first() else {
        return Ok(());
    };
    let after = schedule[0].as_str();
    let rescan = schedule[1].as_bool().ok_or(Failure::Protocol)? || (retired && after.is_some());
    let rows = transaction.run(
        "MATCH (s:AGRSource {account_id: $account, viewer_pending: true})
         WHERE s.key > $after
         RETURN s.key ORDER BY s.key LIMIT $limit",
        json!({"account": account, "after": after.unwrap_or(""), "limit": LIMIT + 1}),
    )?;
    for row in rows.iter().take(LIMIT) {
        let from = row[0].as_str().ok_or(Failure::Protocol)?;
        let changed = transaction.run(
            "MATCH (a:AGRSource {key: $from, account_id: $account})-[p:AGR_NEXT_PENDING]->(b:AGRSource {account_id: $account})
             WHERE NOT (a)-[:AGR_NEXT]->() AND NOT ()-[:AGR_NEXT]->(b)
             OPTIONAL MATCH cycle = shortestPath((b)-[:AGR_NEXT*]->(a))
             WITH a, p, b WHERE cycle IS NULL
             MERGE (a)-[edge:AGR_NEXT]->(b) SET edge = properties(p) DELETE p
             RETURN b.key",
            json!({"from": from, "account": account}),
        )?;
        if let Some(row) = changed.first() {
            positions(
                transaction,
                &[from, row[0].as_str().ok_or(Failure::Protocol)?],
                now,
            )?;
        }
    }
    let (after, rescan) = if rows.len() > LIMIT {
        (rows[LIMIT - 1][0].as_str(), rescan)
    } else if rescan {
        (Some(""), false)
    } else {
        (None, false)
    };
    transaction.run(
        "MATCH (a:AGRAccount {id: $account}) SET a.pending_after = $after, a.pending_rescan = $rescan",
        json!({"account": account, "after": after, "rescan": rescan.then_some(true)}),
    )?;
    Ok(())
}

/// Lets a test hold an Update step at the moment before it commits.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    thread_local! {
        pub static STEP_COMMIT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
            std::cell::RefCell::new(None);
    }

    pub(super) fn before_step_commit() {
        if let Some(hook) = STEP_COMMIT.with(|hook| hook.take()) {
            hook();
        }
    }
}
