//! Queue-independent rules for importing one Google Photos Takeout export.

mod identity;
mod metadata;
mod sidecar;

pub use identity::{Account, Digest, Hasher, PartName, check_parts, fingerprint};
pub use metadata::{
    Candidate, Effective, Observation, Origin, Place, Resolution, Resolver, Summary, exif_time,
    iso6709, quicktime_time,
};
pub use sidecar::{Attachment, Problem, Sidecar, associate, parse_sidecar};

/// Changes whenever parsing, matching or work ordering changes. An unfinished
/// session made by another version cannot resume.
pub const INVENTORY_VERSION: u64 = 1;

/// Conditions recorded in the library. They never contain private values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Issue {
    AmbiguousMedia,
    CompletenessUnknown,
    DamagedEntry,
    DuplicatePath,
    LockedFolderSkipped,
    MediaTooLarge,
    ObservationConflict,
    SidecarAmbiguous,
    SidecarMalformed,
    SidecarMissing,
    SidecarUnmatched,
    ThumbnailFailed,
    ThumbnailMissing,
    TrashSkipped,
    UnsafeEntry,
    UnsupportedMedia,
}

impl Issue {
    pub fn code(self) -> &'static str {
        match self {
            Self::AmbiguousMedia => "ambiguous_media",
            Self::CompletenessUnknown => "completeness_unknown",
            Self::DamagedEntry => "damaged_entry",
            Self::DuplicatePath => "duplicate_path",
            Self::LockedFolderSkipped => "locked_folder_skipped",
            Self::MediaTooLarge => "media_too_large",
            Self::ObservationConflict => "observation_conflict",
            Self::SidecarAmbiguous => "sidecar_ambiguous",
            Self::SidecarMalformed => "sidecar_malformed",
            Self::SidecarMissing => "sidecar_missing",
            Self::SidecarUnmatched => "sidecar_unmatched",
            Self::ThumbnailFailed => "thumbnail_failed",
            Self::ThumbnailMissing => "thumbnail_missing",
            Self::TrashSkipped => "trash_skipped",
            Self::UnsafeEntry => "unsafe_entry",
            Self::UnsupportedMedia => "unsupported_media",
        }
    }
}

/// Why an import cannot start, continue or finish. Committed work stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interruption {
    AccountConflict,
    BatchKeyConflict,
    InvalidAccount,
    LimitExceeded,
    MissingPart,
    MixedExport,
    RepeatedPart,
    RequestConflict,
    SourceChanged,
    SourceDamaged,
    SourceUnavailable,
    StaleCursor,
    UnknownSession,
    UnsupportedInventory,
    UnsupportedSource,
    WrongAccount,
}

/// Each media entry adds one to `created`, `reused` or `skipped`. Issues are
/// counted separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub created: u64,
    pub reused: u64,
    pub skipped: u64,
    pub issues: u64,
}

impl Counts {
    pub fn add(&mut self, other: Self) {
        self.created += other.created;
        self.reused += other.reused;
        self.skipped += other.skipped;
        self.issues += other.issues;
    }

    pub fn usable(&self) -> u64 {
        self.created + self.reused
    }
}

/// The durable result of one batch or of finalization, with session totals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub cursor: u64,
    pub totals: Counts,
}
