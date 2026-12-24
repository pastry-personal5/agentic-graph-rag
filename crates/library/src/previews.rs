//! Small previews of sampled video frames, kept so that Review can check a
//! video after its original is gone. Files share the thumbnail store. A task
//! names its preview until the description publishes, then the frame does.
use super::{
    Failure, Writable,
    browse::{ThumbnailFailure, verified_thumbnail},
    describe::{PlannedFrame, frames},
    imports::{ImportError, Session},
    jobs::{self, Jobs},
    neo4j::Transaction,
    tasks::running,
};
use agr_domain::{
    ai::Task,
    browse::ThumbnailRef,
    import::Digest,
    jobs::{Claim, StoreError, tasks},
    media::THUMBNAIL_RECIPE,
    similarity::Input,
};
use serde_json::{Value, json};
use std::collections::HashSet;

/// A rendered preview of one planned frame.
pub struct FramePreview {
    pub ordinal: u32,
    pub jpeg: Vec<u8>,
}

/// A described video whose saved frames lack a preview.
pub struct MissingPreviews {
    pub media: String,
    pub locator: String,
    /// The verified rendition that the frames came from.
    pub revision: String,
    pub preparation_version: u64,
    pub sampling_version: u32,
    pub frames: Vec<PlannedFrame>,
}

impl Jobs {
    /// Save previews beside the manifest of a video that awaits its texts.
    pub fn save_frame_previews(
        &self,
        claim: &Claim,
        item: &str,
        previews: &[FramePreview],
    ) -> Result<(), StoreError> {
        let parent = tasks::key(&claim.job_id, item, Task::VideoDescription);
        let _files = self.0.lock_files().map_err(|_| StoreError::Unavailable)?;
        let rows = publish(&self.0, previews).map_err(|_| StoreError::Unavailable)?;
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            transaction.run(
                "UNWIND $rows AS row MATCH (t:AGRTask {parent: $parent, frame: row.frame, item: $item})
                 SET t.preview = row.digest, t.preview_bytes = row.bytes",
                json!({"parent": parent, "item": item, "rows": rows}),
            )?;
            Ok(())
        })
    }
}

/// Write the files before the graph names them. Hold the file lock.
fn publish(library: &Writable, previews: &[FramePreview]) -> Result<Vec<Value>, Failure> {
    previews
        .iter()
        .map(|preview| {
            let digest = Digest::of(&preview.jpeg).to_string();
            library.publish_thumbnail(&digest, &preview.jpeg)?;
            Ok(json!({"frame": preview.ordinal, "digest": digest, "bytes": preview.jpeg.len()}))
        })
        .collect()
}

impl Writable {
    /// Described videos after `after` that this export can give previews.
    pub fn missing_previews(
        &self,
        session: &Session,
        after: &str,
    ) -> Result<Vec<MissingPreviews>, Failure> {
        self.store()
            .select(
                "MATCH (s:AGRSource {account_id: $account, fingerprint: $fingerprint})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'video'})
                 WHERE m.id > $after AND m.described_input = m.photo_input AND s.digest = m.described_input
                 WITH m, min(s.locator) AS locator
                 MATCH (d:AGRGeneratedText {id: m.current_description_id})
                 WHERE EXISTS { MATCH (d)-[:AGR_OBSERVES]->(f:AGRVideoFrame {media_id: m.id}) WHERE f.preview IS NULL }
                 RETURN m.id, locator, m.described_input, d.preparation_version, d.sampling_version, COLLECT {
                     MATCH (d)-[o:AGR_OBSERVES]->(f:AGRVideoFrame {media_id: m.id}) WITH f, o ORDER BY f.ordinal
                     RETURN {frame: f.ordinal, value: f.offset_value, timescale: f.offset_timescale,
                         digest: o.image_digest, width: o.width, height: o.height}
                 } ORDER BY m.id LIMIT 100",
                json!({"account": session.account_id, "fingerprint": session.fingerprint, "after": after}),
            )?
            .iter()
            .map(|row| {
                Some(MissingPreviews {
                    media: row[0].as_str()?.to_owned(),
                    locator: row[1].as_str()?.to_owned(),
                    revision: row[2].as_str()?.to_owned(),
                    preparation_version: row[3].as_u64()?,
                    sampling_version: u32::try_from(row[4].as_u64()?).ok()?,
                    frames: frames(&row[5])?,
                })
            })
            .collect::<Option<_>>()
            .ok_or(Failure::Protocol)
    }

    /// Attach previews that were sampled again from the same rendition.
    pub fn restore_previews(
        &self,
        claim: &Claim,
        video: &MissingPreviews,
        previews: &[FramePreview],
    ) -> Result<(), ImportError> {
        let _files = self.lock_files()?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        jobs::require_running(&transaction, claim)?;
        let rows = publish(self, previews)?;
        transaction.run(
            "MATCH (m:AGRMedia {id: $media, described_input: $revision})
             MATCH (d:AGRGeneratedText {id: m.current_description_id})
             UNWIND $rows AS row
             MATCH (d)-[:AGR_OBSERVES]->(f:AGRVideoFrame {media_id: m.id, ordinal: row.frame})
             SET f.preview = row.digest, f.preview_bytes = row.bytes",
            json!({"media": video.media, "revision": video.revision, "rows": rows}),
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Add every frame preview in use, and forget those whose file is missing
    /// or damaged so that an import restores them. One that cannot be read now
    /// stays, as a photo's thumbnail does. Previews of unpublished
    /// descriptions are left out: resuming their job samples them again.
    pub(super) fn recover_previews(&self, referenced: &mut HashSet<String>) -> Result<(), Failure> {
        let store = self.store();
        let mut after = String::new();
        let mut broken = vec![];
        loop {
            let rows = store.select(
                "MATCH (f:AGRVideoFrame) WHERE f.key > $after AND f.preview IS NOT NULL
                 RETURN f.key, f.preview, f.preview_bytes ORDER BY f.key LIMIT 5000",
                json!({"after": after}),
            )?;
            let Some(last) = rows.last() else { break };
            after = last[0].as_str().ok_or(Failure::Protocol)?.to_owned();
            for row in &rows {
                let digest = row[1].as_str().ok_or(Failure::Protocol)?;
                let thumbnail = ThumbnailRef {
                    digest: digest.to_owned(),
                    recipe: THUMBNAIL_RECIPE,
                    bytes: row[2].as_u64().ok_or(Failure::Protocol)?,
                };
                let lost = !referenced.contains(digest)
                    && Input::new(thumbnail).is_none_or(|input| {
                        matches!(
                            verified_thumbnail(self.root(), &input),
                            Err(ThumbnailFailure::Missing | ThumbnailFailure::Damaged)
                        )
                    });
                if lost {
                    broken.push(row[0].clone());
                } else {
                    referenced.insert(digest.to_owned());
                }
            }
        }
        for keys in broken.chunks(500) {
            let transaction = store.lock(&self.library_id)?;
            transaction.run(
                "UNWIND $keys AS key MATCH (f:AGRVideoFrame {key: key})
                 REMOVE f.preview, f.preview_bytes",
                json!({"keys": keys}),
            )?;
            transaction.commit()?;
        }
        Ok(())
    }
}

/// The preview digests of an item's frames and unpublished frame tasks.
pub(super) fn of_item(transaction: &Transaction<'_>, item: &str) -> Result<Vec<String>, Failure> {
    let rows = transaction.run(
        "MATCH (f:AGRVideoFrame {media_id: $item}) WHERE f.preview IS NOT NULL RETURN f.preview AS digest
         UNION MATCH (t:AGRTask {item: $item}) WHERE t.preview IS NOT NULL RETURN t.preview AS digest",
        json!({"item": item}),
    )?;
    rows.iter()
        .map(|row| row[0].as_str().map(str::to_owned).ok_or(Failure::Protocol))
        .collect()
}

/// The files among `digests` that no remaining record names.
pub(super) fn unused(
    transaction: &Transaction<'_>,
    digests: &[String],
) -> Result<Vec<String>, Failure> {
    let rows = transaction.run(
        "UNWIND $digests AS digest WITH DISTINCT digest
         WHERE NOT EXISTS { MATCH (:AGRMedia {thumbnail: digest}) }
           AND NOT EXISTS { MATCH (:AGRVideoFrame {preview: digest}) }
           AND NOT EXISTS { MATCH (:AGRTask {preview: digest}) }
         RETURN digest",
        json!({"digests": digests}),
    )?;
    rows.iter()
        .map(|row| row[0].as_str().map(str::to_owned).ok_or(Failure::Protocol))
        .collect()
}
