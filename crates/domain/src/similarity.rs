//! The versioned local photo encoder contract.

use crate::{browse::ThumbnailRef, import::Digest, media::THUMBNAIL_RECIPE};

pub const DISPLAY_CUTOFF: f64 = 0.268864;

pub const DIMENSIONS: usize = 384;
pub const PROFILE: &str = "dinov2-small-coreml-cpu-gpu-v1";
pub const UPSTREAM_REVISION: &str = "ed25f3a31f01632728cabb09d1542f84ab7b0056";
pub const ARTIFACT_DIGEST: &str =
    "b8eee45bc2ad013391306cbda476af1b557777fd44dd679a20db1897a26241ce";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Input {
    thumbnail: ThumbnailRef,
}

impl Input {
    pub fn thumbnail(&self) -> &ThumbnailRef {
        &self.thumbnail
    }

    pub fn new(thumbnail: ThumbnailRef) -> Option<Self> {
        (thumbnail.recipe == THUMBNAIL_RECIPE
            && (1..=crate::media::THUMBNAIL_BYTES as u64).contains(&thumbnail.bytes)
            && thumbnail.digest.len() == 64
            && thumbnail
                .digest
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
        .then_some(Self { thumbnail })
    }
}

/// Unit-length output from the current profile. Use f64 for the norm to
/// handle very small and very large finite f32 inputs without underflow.
#[derive(Clone, PartialEq)]
pub struct Embedding([f32; DIMENSIONS]);

impl Embedding {
    pub fn normalize(mut values: [f32; DIMENSIONS]) -> Option<Self> {
        let norm = norm(&values)?;
        for value in &mut values {
            *value = (f64::from(*value) / norm) as f32;
        }
        Some(Self(values))
    }

    /// Validate persisted coordinates without changing their ranking.
    pub fn from_stored(values: [f32; DIMENSIONS]) -> Option<Self> {
        ((norm(&values)? - 1.0).abs() <= 1e-5).then_some(Self(values))
    }

    pub fn values(&self) -> &[f32; DIMENSIONS] {
        &self.0
    }
}

fn norm(values: &[f32; DIMENSIONS]) -> Option<f64> {
    let norm = values
        .iter()
        .map(|&value| f64::from(value).powi(2))
        .sum::<f64>()
        .sqrt();
    (norm.is_finite() && norm > 0.0).then_some(norm)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    ModelUnavailable,
    InvalidThumbnail,
    Inference,
}

/// The runner supplies verified retained JPEG bytes. The adapter owns decode,
/// preprocessing and inference. The caller checks interruption around encoding.
pub trait PhotoEncoder: Send + Sync {
    fn prepare(&self) -> Result<(), EncodeError>;
    fn encode(&self, thumbnail: &[u8]) -> Result<Embedding, EncodeError>;
}

pub fn matches_verified_thumbnail(input: &Input, bytes: &[u8]) -> bool {
    bytes.len() as u64 == input.thumbnail.bytes
        && Digest::of(bytes).to_string() == input.thumbnail.digest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_extreme_finite_inputs_without_admitting_invalid_vectors() {
        for value in [f32::MAX, f32::from_bits(1)] {
            let embedding = Embedding::normalize([value; DIMENSIONS]).unwrap();
            assert!(Embedding::from_stored(*embedding.values()).is_some());
        }
        for value in [0.0, f32::NAN, f32::INFINITY] {
            assert!(Embedding::normalize([value; DIMENSIONS]).is_none());
        }
        assert!(Embedding::from_stored([1.0; DIMENSIONS]).is_none());
    }
}

/// A raw cosine threshold, independent of the persisted encoder profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cutoff(f64);

impl Cutoff {
    pub fn new(raw_cosine: f64) -> Option<Self> {
        ((-1.0..=1.0).contains(&raw_cosine)).then_some(Self(raw_cosine))
    }

    pub fn neo4j(self) -> f64 {
        (1.0 + self.0) / 2.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub media_id: String,
    pub score: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ranking {
    Exact,
    Approximate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unavailable {
    AnchorMissing,
    AnchorUnindexed,
    IndexPopulating,
    IndexUnavailable,
}

/// A cursor carries a bounded ranking kept by its Search or Traverse consumer.
#[derive(Clone, Debug)]
pub struct Continuation {
    pub snapshot: std::sync::Arc<RankedSnapshot>,
    pub offset: usize,
}

impl PartialEq for Continuation {
    fn eq(&self, other: &Self) -> bool {
        self.offset == other.offset && std::sync::Arc::ptr_eq(&self.snapshot, &other.snapshot)
    }
}
impl Eq for Continuation {}

#[derive(Debug)]
pub struct RankedSnapshot {
    pub anchor: String,
    pub account: Option<String>,
    pub cutoff: Cutoff,
    pub page_size: usize,
    pub session: u64,
    pub revision: u64,
    pub index_epoch: u64,
    pub ranking: Ranking,
    pub has_more_matches: bool,
    pub rows: Vec<Match>,
}
