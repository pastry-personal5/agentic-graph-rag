//! Recognized media, prepared AI photo inputs and the decoder port. The
//! native decoder lives in its own adapter; workflows and storage depend only
//! on this contract.

use crate::{
    ai::{Kind, Task},
    import::{Issue, Observation},
    jobs::tasks::OriginalPhotoMetadata,
};
use std::path::Path;

#[cfg(feature = "test-support")]
pub mod testing;

/// Changes when the same media would produce a different thumbnail.
pub const THUMBNAIL_RECIPE: u64 = 1;
pub const THUMBNAIL_SIDE: i32 = 512;
pub const THUMBNAIL_BYTES: usize = 1 << 20;

/// Leave room for base64 framing and the prompt in the connector's 4 MiB limit.
pub const PHOTO_BYTES: usize = 3 * 1024 * 1024 - 8192;
pub const OMLX_PHOTO_REQUEST_BYTES: usize = 32 * 1024 * 1024;

/// Conservative serialized request bound, including JSON-escaped prompt and
/// schema, image base64 expansion, and room for connector-specific framing.
pub fn describe_request_fits(
    kind: Kind,
    task: Task,
    bytes: usize,
    prompt: &str,
    schema: Option<&serde_json::Value>,
) -> bool {
    let limit = if kind == Kind::Omlx && task == Task::PhotoDescription {
        OMLX_PHOTO_REQUEST_BYTES
    } else {
        4 * 1024 * 1024
    };
    let overhead = serde_json::to_string(prompt)
        .map_or(usize::MAX, |text| text.len())
        .saturating_add(schema.map_or(0, |value| value.to_string().len()))
        .saturating_add(4096);
    bytes.div_ceil(3).saturating_mul(4).saturating_add(overhead) <= limit
}

/// The flags and preference order match the native encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PhotoFormat {
    Webp = 1,
    Png = 2,
    Jpeg = 4,
}

impl PhotoFormat {
    pub const ALL: [Self; 3] = [Self::Webp, Self::Png, Self::Jpeg];

    pub fn mime(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

pub struct PreparedPhoto {
    pub bytes: Vec<u8>,
    pub dimensions: [usize; 2],
    pub metadata: OriginalPhotoMetadata,
    pub format: PhotoFormat,
    /// The bytes are the original file's, unchanged.
    pub reused_original: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thumbnail {
    pub jpeg: Vec<u8>,
    /// Presentation offset of the frame used for a video.
    pub frame_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub kind: &'static str,
    pub format: String,
    pub width: u64,
    pub height: u64,
    pub duration_ms: Option<i64>,
    /// Calendar date from a verified embedded video creation timestamp.
    pub original_capture_date: Option<String>,
    pub observation: Observation,
    pub gps_accuracy: Option<f64>,
    pub thumbnail: Option<Thumbnail>,
}

/// The opening-frame sampling rule. Changes when the same video would sample
/// different frames, including the blank-frame rule.
pub const SAMPLING_VERSION: u32 = 1;
/// One-second windows from elapsed `0:00`.
pub const FRAME_WINDOWS: u32 = 8;
pub const DESCRIBE_SIDE: usize = 2180;
pub const LEGACY_FRAME_SIDE: usize = 1536;
pub const FRAME_SIDE: usize = DESCRIBE_SIDE;
/// Encoded PNG ceiling per frame. Eight fit the 16 MiB set ceiling, and one
/// fits the pinned connector's 4 MiB oMLX request after base64 expansion, the
/// prompt and JSON framing, which is lower than the app's photo budget.
pub const FRAME_BYTES: usize = 2 << 20;
pub const FRAME_SET_BYTES: usize = 16 << 20;
/// Native sampling budget per video, including track readiness.
pub const SAMPLING_SECONDS: f64 = 30.0;

/// An exact elapsed presentation offset, normalized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Offset {
    pub value: i64,
    pub timescale: i32,
}

impl Offset {
    pub fn new(value: i64, timescale: i32) -> Option<Self> {
        if timescale <= 0 || value < 0 {
            return None;
        }
        let (mut a, mut b) = (value, i64::from(timescale));
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let divisor = a.max(1);
        Some(Self {
            value: value / divisor,
            timescale: i32::try_from(i64::from(timescale) / divisor).ok()?,
        })
    }

    /// Whole milliseconds, rounded to nearest.
    pub fn millis(self) -> i64 {
        let scale = i128::from(self.timescale);
        ((i128::from(self.value) * 1000 * 2 + scale) / (scale * 2)) as i64
    }

    /// `0:02`, or `0:02.340` when the offset is not a whole second.
    pub fn label(self) -> String {
        let millis = self.millis();
        let (minutes, seconds, rest) = (millis / 60_000, millis / 1000 % 60, millis % 1000);
        if rest == 0 {
            format!("{minutes}:{seconds:02}")
        } else {
            format!("{minutes}:{seconds:02}.{rest:03}")
        }
    }
}

/// One sampled frame, rendered upright as PNG without image metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The window, counted from 0.
    pub ordinal: u32,
    pub offset: Offset,
    pub png: Vec<u8>,
    pub dimensions: [usize; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sampled {
    /// Usable frames in elapsed order, at most one per window.
    Frames(Vec<Frame>),
    /// The opening has no usable frame, cannot be read, ran past its deadline
    /// or cannot fit the request budget.
    Unusable,
    Stopped,
}

/// Normalizes an encoded photo for the selected connector, or rejects it.
pub type AcceptPhoto<'a> = &'a dyn Fn(PhotoFormat, Vec<u8>) -> Option<Vec<u8>>;

/// Decodes staged media files. Implemented by the native media adapter.
pub trait MediaDecoder: Send + Sync {
    /// Recognize a staged photo or video and render its thumbnail.
    fn read(&self, path: &Path) -> Result<Media, Issue>;
    /// Encode the primary still for `backend` in the first accepted format.
    fn render_original(
        &self,
        path: &Path,
        formats: &[PhotoFormat],
        backend: Kind,
        accept: AcceptPhoto<'_>,
    ) -> Option<PreparedPhoto>;
    /// Sample the opening of a staged video whose rendition the caller has
    /// verified. `accept` checks each PNG against the request budget, and a
    /// rejected frame is rendered smaller.
    fn sample_frames(
        &self,
        path: &Path,
        preparation_version: u64,
        stopped: &(dyn Fn() -> bool + Sync),
        accept: &dyn Fn(&[u8]) -> bool,
    ) -> Sampled;
}

/// The video format from the file's leading bytes, or `None` for anything that
/// the image decoder should try.
pub fn video_format(head: &[u8]) -> Option<&'static str> {
    match (head.get(4..8)?, head.get(8..12)) {
        (b"ftyp", Some(b"qt  ")) | (b"moov" | b"mdat" | b"wide" | b"free" | b"skip", _) => {
            Some("com.apple.quicktime-movie")
        }
        (
            b"ftyp",
            Some(
                b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
                | b"avif" | b"avis" | b"crx ",
            ),
        ) => None,
        (b"ftyp", Some(_)) => Some("public.mpeg-4"),
        _ => None,
    }
}

/// The staging extension the native video reader needs to select its reader.
pub fn extension(head: &[u8]) -> &'static str {
    match video_format(head) {
        Some("public.mpeg-4") => "mp4",
        Some(_) => "mov",
        None => "image",
    }
}

#[cfg(test)]
mod offset_tests {
    use super::Offset;

    #[test]
    fn normalizes_and_labels_offsets() {
        assert_eq!(
            Offset::new(2340, 1000),
            Some(Offset {
                value: 117,
                timescale: 50
            })
        );
        assert_eq!(
            Offset::new(0, 600),
            Some(Offset {
                value: 0,
                timescale: 1
            })
        );
        assert_eq!(Offset::new(1, 0), None);
        assert_eq!(Offset::new(-1, 600), None);
        assert_eq!(Offset::new(2340, 1000).unwrap().label(), "0:02.340");
        assert_eq!(Offset::new(7, 1).unwrap().label(), "0:07");
        assert_eq!(Offset::new(1001, 30000).unwrap().label(), "0:00.033");
        assert_eq!(Offset::new(61, 1).unwrap().label(), "1:01");
    }
}
