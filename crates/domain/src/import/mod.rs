//! Queue-independent rules for importing one Google Photos Takeout export.

mod identity;
mod metadata;
mod sidecar;

pub use identity::{Account, Digest, Hasher, PartName, check_parts, fingerprint};
pub use metadata::{
    AccountValues, Candidate, Effective, Observation, Origin, Place, Resolution, Resolver, Summary,
    account_values, exif_time, iso6709, quicktime_capture, quicktime_time,
};
pub use sidecar::{Attachment, Problem, Sidecar, associate, parse_sidecar};

/// Inventory format used for new sessions. An unfinished session must resume
/// with the same parsing, matching and work ordering rules it started with.
pub const INVENTORY_VERSION: u64 = 3;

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
    /// Issues that mean a file could not be imported. The rest are notices.
    pub const FAILED: [Self; 4] = [
        Self::DamagedEntry,
        Self::MediaTooLarge,
        Self::UnsafeEntry,
        Self::UnsupportedMedia,
    ];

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
    /// The job was stopped, canceled or replaced while this work was running.
    NotRunning,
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

impl Interruption {
    pub const ALL: [Self; 17] = [
        Self::AccountConflict,
        Self::BatchKeyConflict,
        Self::InvalidAccount,
        Self::LimitExceeded,
        Self::MissingPart,
        Self::MixedExport,
        Self::NotRunning,
        Self::RepeatedPart,
        Self::RequestConflict,
        Self::SourceChanged,
        Self::SourceDamaged,
        Self::SourceUnavailable,
        Self::StaleCursor,
        Self::UnknownSession,
        Self::UnsupportedInventory,
        Self::UnsupportedSource,
        Self::WrongAccount,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::AccountConflict => "account_conflict",
            Self::BatchKeyConflict => "batch_key_conflict",
            Self::InvalidAccount => "invalid_account",
            Self::LimitExceeded => "limit_exceeded",
            Self::MissingPart => "missing_part",
            Self::MixedExport => "mixed_export",
            Self::NotRunning => "not_running",
            Self::RepeatedPart => "repeated_part",
            Self::RequestConflict => "request_conflict",
            Self::SourceChanged => "source_changed",
            Self::SourceDamaged => "source_damaged",
            Self::SourceUnavailable => "source_unavailable",
            Self::StaleCursor => "stale_cursor",
            Self::UnknownSession => "unknown_session",
            Self::UnsupportedInventory => "unsupported_inventory",
            Self::UnsupportedSource => "unsupported_source",
            Self::WrongAccount => "wrong_account",
        }
    }
}

/// Each media entry adds one to `created`, `reused` or `skipped`. Issues are
/// counted separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub created: u64,
    pub reused: u64,
    pub skipped: u64,
    pub suppressed: u64,
    pub issues: u64,
}

impl Counts {
    pub fn add(&mut self, other: Self) {
        self.created += other.created;
        self.reused += other.reused;
        self.skipped += other.skipped;
        self.suppressed += other.suppressed;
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
    pub failed: u64,
}

/// A sidecar matched to its media item in a Takeout export.
#[derive(Clone, Debug)]
pub struct AttachedSidecar {
    pub locator: String,
    pub digest: Digest,
    pub title: String,
    pub viewer_item: Option<String>,
    pub observation: Observation,
}
