//! Recognized media, prepared AI photo inputs and the decoder port. The
//! native decoder lives in its own adapter; workflows and storage depend only
//! on this contract.

use crate::{
    ai::Kind,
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
    pub observation: Observation,
    pub gps_accuracy: Option<f64>,
    pub thumbnail: Option<Thumbnail>,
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
