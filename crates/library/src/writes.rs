//! Mechanics every library write shares: the library-wide revisions and the
//! thumbnail properties a committed media record carries. Each operation keeps
//! its own receipt, preconditions and commit.

use super::{Failure, Writable, neo4j::Transaction};
use agr_domain::media::{Media, THUMBNAIL_RECIPE};
use serde_json::{Value, json};

/// Bump the visible revision after a change that affects what readers see.
pub(super) fn advance_visible(transaction: &Transaction<'_>) -> Result<(), Failure> {
    transaction
        .run(
            "MATCH (l:AGRLibrary {key: 'library'}) SET l.revision = l.revision + 1
             WITH l MATCH (cache:AGRAnswerCache) DELETE cache",
            json!({}),
        )
        .map(|_| ())
}

/// Bump the visible and suppression revisions together, as Remove and Allow
/// reimport must.
pub(super) fn advance_suppression(transaction: &Transaction<'_>) -> Result<(), Failure> {
    transaction
        .run(
            "MATCH (l:AGRLibrary {key: 'library'})
             SET l.revision = l.revision + 1, l.suppression_revision = l.suppression_revision + 1
             WITH l MATCH (cache:AGRAnswerCache) DELETE cache",
            json!({}),
        )
        .map(|_| ())
}

const SUPPRESSION: &str =
    "MATCH (l:AGRLibrary {key: 'library', id: $library}) RETURN l.suppression_revision";

/// The suppression revision, read under the caller's library lock.
pub(super) fn suppression(transaction: &Transaction<'_>, library: &str) -> Result<u64, Failure> {
    suppression_value(&transaction.run(SUPPRESSION, json!({"library": library}))?)
}

fn suppression_value(rows: &[Vec<Value>]) -> Result<u64, Failure> {
    rows.first()
        .and_then(|row| row[0].as_u64())
        .ok_or(Failure::WrongLibrary)
}

impl Writable {
    /// The suppression revision an ingestion step stamps before it prepares media.
    pub fn suppression_revision(&self) -> Result<u64, Failure> {
        suppression_value(
            &self
                .store()
                .select(SUPPRESSION, json!({"library": self.library_id}))?,
        )
    }
}

pub(super) fn thumbnail_properties(media: &Media, digest: &str) -> Value {
    let thumbnail = media.thumbnail.as_ref();
    json!({
        "thumbnail": digest,
        "thumbnail_bytes": thumbnail.map(|thumbnail| thumbnail.jpeg.len()),
        "thumbnail_recipe": THUMBNAIL_RECIPE,
        "thumbnail_frame_ms": thumbnail.and_then(|thumbnail| thumbnail.frame_ms),
    })
}
