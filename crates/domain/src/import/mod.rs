//! Queue-independent rules for importing one Google Photos Takeout export.

mod identity;
mod metadata;
mod sidecar;

pub use identity::{Account, Digest, Hasher, Original, PartName, check_parts, fingerprint};
pub use metadata::{
    AccountValues, Candidate, Effective, Observation, Origin, Place, Resolution, Resolver, Summary,
    account_values, exif_time, iso6709, quicktime_capture, quicktime_time,
};
pub use sidecar::{Attachment, Problem, Sidecar, associate, parse_sidecar};

/// Inputs and normalized keys from an extracted Takeout account mismatch.
/// QML reads the stored detail directly, so the wire keys are camelCase.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountConflictDetails {
    pub gui_input: String,
    pub account_yaml_input: String,
    pub gui_match: String,
    pub account_yaml_match: String,
}

/// File entries found in the selected Takeout inventory before ingestion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TakeoutFileCounts {
    pub photos: u64,
    pub videos: u64,
    pub other: u64,
}

/// A recorded inventory observation, independent of retained library items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TakeoutScan {
    pub counts: TakeoutFileCounts,
    pub scanned_ms: u64,
}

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
    AccountFileMissing,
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
    pub const ALL: [Self; 18] = [
        Self::AccountConflict,
        Self::AccountFileMissing,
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
            Self::AccountFileMissing => "account_file_missing",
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

/// Which location a capture place lookup uses for a verified Takeout file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceOrigin {
    /// The sidecar `geoData`, which Google Photos may have estimated or the
    /// owner edited.
    SidecarGeoData,
    /// The location embedded in the verified file.
    Embedded,
    /// The sidecar `geoDataExif`.
    SidecarGeoDataExif,
}

impl PlaceOrigin {
    pub fn code(self) -> &'static str {
        match self {
            Self::SidecarGeoData => "sidecar_geo_data",
            Self::Embedded => "embedded",
            Self::SidecarGeoDataExif => "sidecar_geo_data_exif",
        }
    }
}

impl AttachedSidecar {
    /// The lookup location in the owner's order: sidecar `geoData`, the
    /// verified file's own location, then sidecar `geoDataExif`.
    pub fn lookup_place(
        sidecar: Option<&Self>,
        embedded: Option<Place>,
    ) -> Option<(Place, PlaceOrigin)> {
        let observed = sidecar.map(|sidecar| &sidecar.observation);
        observed
            .and_then(|observed| observed.place)
            .map(|place| (place, PlaceOrigin::SidecarGeoData))
            .or(embedded.map(|place| (place, PlaceOrigin::Embedded)))
            .or(observed
                .and_then(|observed| observed.camera_place)
                .map(|place| (place, PlaceOrigin::SidecarGeoDataExif)))
    }

    /// The place input revision. Embedded or absent locations keep the media
    /// digest that earlier libraries and **Update library** use, so a changed
    /// sidecar supersedes only a place it supplied.
    pub fn place_revision(
        sidecar: Option<&Self>,
        digest: &Digest,
        origin: Option<PlaceOrigin>,
    ) -> String {
        match (origin, sidecar) {
            (
                Some(origin @ (PlaceOrigin::SidecarGeoData | PlaceOrigin::SidecarGeoDataExif)),
                Some(sidecar),
            ) => {
                format!("{digest}|{}|{}", origin.code(), sidecar.digest)
            }
            _ => digest.to_string(),
        }
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;

    fn sidecar(place: Option<Place>, camera_place: Option<Place>) -> AttachedSidecar {
        let mut observation = Observation::new(Origin::Sidecar);
        observation.place = place;
        observation.camera_place = camera_place;
        AttachedSidecar {
            locator: "a.json".into(),
            digest: Digest::of(b"sidecar"),
            title: "a.jpg".into(),
            viewer_item: None,
            observation,
        }
    }

    #[test]
    fn chooses_geo_data_then_embedded_then_geo_data_exif() {
        let [geo, embedded, exif] = [1.0, 2.0, 3.0].map(|value| Place::new(value, value, None));
        let digest = Digest::of(b"media");
        let all = sidecar(geo, exif);
        let exif_only = sidecar(None, exif);
        let cases = [
            (Some(&all), embedded, geo, Some(PlaceOrigin::SidecarGeoData)),
            (
                Some(&exif_only),
                embedded,
                embedded,
                Some(PlaceOrigin::Embedded),
            ),
            (
                Some(&exif_only),
                None,
                exif,
                Some(PlaceOrigin::SidecarGeoDataExif),
            ),
            (None, embedded, embedded, Some(PlaceOrigin::Embedded)),
            (Some(&sidecar(None, None)), None, None, None),
        ];
        for (sidecar, embedded, place, origin) in cases {
            let chosen = AttachedSidecar::lookup_place(sidecar, embedded);
            assert_eq!(chosen.map(|(place, _)| place), place);
            assert_eq!(chosen.map(|(_, origin)| origin), origin);
        }
        assert_eq!(
            AttachedSidecar::place_revision(Some(&all), &digest, Some(PlaceOrigin::Embedded)),
            digest.to_string()
        );
        assert_eq!(
            AttachedSidecar::place_revision(Some(&all), &digest, None),
            digest.to_string()
        );
        assert_eq!(
            AttachedSidecar::place_revision(Some(&all), &digest, Some(PlaceOrigin::SidecarGeoData)),
            format!("{digest}|sidecar_geo_data|{}", all.digest)
        );
    }
}
