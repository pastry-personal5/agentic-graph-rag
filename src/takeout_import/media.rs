//! Recognizes staged media with Image I/O and AVFoundation.

use agentic_graph_rag_core::ai::Kind;
use agentic_graph_rag_core::import::{
    Issue, Observation, Origin, Place, exif_time, iso6709, quicktime_capture,
};
use agentic_graph_rag_core::jobs::tasks::OriginalPhotoMetadata;
use serde_json::Value;
use std::{
    borrow::Cow,
    ffi::{CString, c_char, c_int},
    fs::File,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::Path,
};

/// Changes when the same media would produce a different thumbnail.
pub const THUMBNAIL_RECIPE: u64 = 1;
pub const THUMBNAIL_SIDE: c_int = 512;
pub const THUMBNAIL_BYTES: usize = 1 << 20;
const MAX_PIXELS: u64 = 250_000_000;
const MAX_FRAMES: usize = 10_000;
const MAX_SECONDS: f64 = 24.0 * 3600.0;

unsafe extern "C" {
    fn takeout_read_media(
        path: *const c_char,
        video: bool,
        max_pixels: u64,
        max_frames: usize,
        max_seconds: f64,
        side: c_int,
        json: *mut u8,
        json_capacity: usize,
        json_length: *mut usize,
        thumbnail: *mut u8,
        thumbnail_capacity: usize,
        thumbnail_length: *mut usize,
    ) -> c_int;
    fn takeout_render_original(
        path: *const c_char,
        formats: u8,
        allow_original: bool,
        max_side: usize,
        preserve_below: usize,
        format: *mut u8,
        reused_original: *mut bool,
        max_pixels: u64,
        output: *mut u8,
        capacity: usize,
        resize_capacity: usize,
        length: *mut usize,
        dimensions: *mut usize,
        metadata: *mut u8,
        metadata_capacity: usize,
        metadata_length: *mut usize,
    ) -> bool;
    fn takeout_compose(
        text: *const u8,
        length: usize,
        output: *mut u8,
        capacity: usize,
        output_length: *mut usize,
    ) -> bool;
}

/// The flags and preference order match the native encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum PhotoFormat {
    Webp = 1,
    Png = 2,
    Jpeg = 4,
}

impl PhotoFormat {
    pub(crate) const ALL: [Self; 3] = [Self::Webp, Self::Png, Self::Jpeg];

    pub(crate) fn mime(self) -> &'static str {
        match self {
            Self::Webp => "image/webp",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    // Only forward original containers whose extra fields are used to render pixels.
    // The connector has already checked the container structure before this runs.
    fn can_reuse(self, bytes: &[u8]) -> bool {
        match self {
            Self::Webp => true, // Part::webp accepts only a single VP8/VP8L chunk.
            Self::Png => {
                let mut chunks = &bytes[8..];
                while let Some((header, rest)) = chunks.split_first_chunk::<8>() {
                    let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
                    if !matches!(
                        &header[4..],
                        b"IHDR"
                            | b"PLTE"
                            | b"IDAT"
                            | b"IEND"
                            | b"tRNS"
                            | b"iCCP"
                            | b"sRGB"
                            | b"gAMA"
                            | b"cHRM"
                            | b"pHYs"
                            | b"sBIT"
                            | b"bKGD"
                    ) {
                        return false;
                    }
                    chunks = &rest[length + 4..];
                }
                true
            }
            Self::Jpeg => {
                let mut segments = &bytes[2..];
                while let Some(offset) = segments.iter().position(|byte| *byte == 0xff) {
                    let markers = &segments[offset..];
                    let Some(code) = markers.iter().position(|byte| *byte != 0xff) else {
                        return false;
                    };
                    let (marker, rest) = markers[code..].split_first().unwrap();
                    match marker {
                        0x00 | 0xd0..=0xd7 => segments = rest, // Escaped or restart bytes within a scan.
                        0xd9 => return true,
                        _ => {
                            let length = u16::from_be_bytes(rest[..2].try_into().unwrap()) as usize;
                            let (segment, next) = rest.split_at(length);
                            let payload = &segment[2..];
                            match marker {
                                0xe0 if payload.len() == 14 && payload.starts_with(b"JFIF\0") => {}
                                0xe2 if payload.starts_with(b"ICC_PROFILE\0") => {}
                                0xee if payload.len() == 12 && payload.starts_with(b"Adobe") => {}
                                0xe0..=0xef | 0xfe => return false,
                                _ => {}
                            }
                            segments = next;
                        }
                    }
                }
                false
            }
        }
    }

    fn part(self, bytes: Vec<u8>) -> Result<alt_ai::Part, alt_ai::Error> {
        match self {
            Self::Webp => alt_ai::Part::webp(bytes),
            Self::Png => alt_ai::Part::png(bytes),
            Self::Jpeg => alt_ai::Part::jpeg(bytes),
        }
    }
}

/// Leave room for base64 framing and the prompt in the connector's 4 MiB limit.
pub(crate) const PHOTO_BYTES: usize = 3 * 1024 * 1024 - 8192;
const PHOTO_SIDE: usize = 4096;
const PHOTO_MAX_PIXELS: u64 = 64_000_000;
pub(crate) const OMLX_PHOTO_REQUEST_BYTES: usize = 32 * 1024 * 1024;
const OMLX_PHOTO_BYTES: usize = OMLX_PHOTO_REQUEST_BYTES / 4 * 3 - 8192;
const OMLX_PRESERVE_BELOW: usize = 8192;

pub(crate) struct PreparedPhoto {
    pub(crate) bytes: Vec<u8>,
    pub(crate) dimensions: [usize; 2],
    pub(crate) metadata: OriginalPhotoMetadata,
    pub(crate) format: PhotoFormat,
}

pub(crate) fn render_original(
    path: &Path,
    formats: &[PhotoFormat],
    backend: Kind,
) -> Option<PreparedPhoto> {
    let (capacity, preserve_below) = if backend == Kind::Omlx {
        (OMLX_PHOTO_BYTES, OMLX_PRESERVE_BELOW)
    } else {
        (PHOTO_BYTES, 0)
    };
    render_photo(path, formats, capacity, PHOTO_SIDE, preserve_below)
}

fn render_photo(
    path: &Path,
    formats: &[PhotoFormat],
    capacity: usize,
    max_side: usize,
    preserve_below: usize,
) -> Option<PreparedPhoto> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let flags = formats
        .iter()
        .fold(0, |flags, format| flags | *format as u8);
    let mut dimensions = [0; 2];
    let mut metadata = [0; 4096];
    let max_pixels = PHOTO_MAX_PIXELS.max((preserve_below as u64).pow(2));
    for allow_original in [true, false] {
        let mut output = vec![0; capacity];
        let mut length = 0;
        let mut format = 0;
        let mut reused_original = false;
        let mut metadata_length = 0;
        // The adapter receives an owned path and only writes within the supplied buffers.
        let rendered = unsafe {
            takeout_render_original(
                path.as_ptr(),
                flags,
                allow_original,
                max_side,
                preserve_below,
                &mut format,
                &mut reused_original,
                max_pixels,
                output.as_mut_ptr(),
                output.len(),
                PHOTO_BYTES,
                &mut length,
                dimensions.as_mut_ptr(),
                metadata.as_mut_ptr(),
                metadata.len(),
                &mut metadata_length,
            )
        };
        if !rendered || length == 0 || length > capacity {
            return None;
        }
        let format = PhotoFormat::ALL.into_iter().find(|f| *f as u8 == format)?;
        output.truncate(length);
        // The connector accepts only some containers, such as opaque still WebP.
        // Normalize an incompatible original locally before reserving a call.
        if let Ok(alt_ai::Part::Image { bytes, .. }) = format.part(output)
            && (!reused_original || format.can_reuse(&bytes))
        {
            return Some(PreparedPhoto {
                bytes,
                dimensions,
                metadata: original_metadata(metadata.get(..metadata_length).unwrap_or_default()),
                format,
            });
        }
    }
    None
}

fn original_metadata(bytes: &[u8]) -> OriginalPhotoMetadata {
    let Ok(found) = serde_json::from_slice::<Value>(bytes) else {
        return OriginalPhotoMetadata::default();
    };
    let text = |key| found.get(key).and_then(Value::as_str);
    let time = text("time").unwrap_or_default();
    let (capture_ms, capture_local_time) = exif_time(time, text("fraction"), text("offset"));
    // Normalize the camera's local date without converting it to UTC.
    let (_, local) = exif_time(time, None, None);
    OriginalPhotoMetadata {
        format: text("format").map(str::to_owned),
        capture_date: local.and_then(|value| value.get(..10).map(str::to_owned)),
        capture_ms,
        capture_local_time,
        camera_place: camera_place(&found),
    }
}

fn camera_place(found: &Value) -> Option<Place> {
    let number = |name| found.get(name).and_then(Value::as_f64);
    match (number("latitude"), number("longitude")) {
        (Some(latitude), Some(longitude)) => Place::new(latitude, longitude, number("altitude")),
        _ => found
            .get("iso6709")
            .and_then(Value::as_str)
            .and_then(iso6709),
    }
}

/// Compose a name, because some file systems return it decomposed.
pub(super) fn composed(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        return name.into();
    }
    // Composing can make UTF-8 text at most three times as long.
    let mut output = vec![0; name.len() * 3];
    let mut length = 0;
    // The adapter reads `name` and writes at most the buffer's capacity.
    let done = unsafe {
        takeout_compose(
            name.as_ptr(),
            name.len(),
            output.as_mut_ptr(),
            output.len(),
            &mut length,
        )
    };
    if !done || length > output.len() || output[..length] == *name.as_bytes() {
        return name.into();
    }
    output.truncate(length);
    String::from_utf8(output).map_or(Cow::Borrowed(name), Cow::Owned)
}

#[derive(Clone, Debug)]
pub struct Thumbnail {
    pub jpeg: Vec<u8>,
    /// Presentation offset of the frame used for a video.
    pub frame_ms: Option<i64>,
}

#[derive(Clone, Debug)]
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

/// The video format from the file's leading bytes, or `None` for anything that
/// Image I/O should try.
fn video_format(head: &[u8]) -> Option<&'static str> {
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

/// The staging extension AVFoundation needs to select its reader.
pub fn extension(head: &[u8]) -> &'static str {
    match video_format(head) {
        Some("public.mpeg-4") => "mp4",
        Some(_) => "mov",
        None => "image",
    }
}

pub fn read(path: &Path) -> Result<Media, Issue> {
    let mut head = vec![];
    File::open(path)
        .and_then(|file| file.take(12).read_to_end(&mut head))
        .map_err(|_| Issue::UnsupportedMedia)?;
    let video = video_format(&head);
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| Issue::UnsupportedMedia)?;
    let mut json = vec![0; 256 << 10];
    let mut jpeg = vec![0; THUMBNAIL_BYTES];
    let (mut json_length, mut jpeg_length) = (0, 0);
    // The adapter reads the path and writes at most each buffer's capacity.
    let status = unsafe {
        takeout_read_media(
            path.as_ptr(),
            video.is_some(),
            MAX_PIXELS,
            MAX_FRAMES,
            MAX_SECONDS,
            THUMBNAIL_SIDE,
            json.as_mut_ptr(),
            json.len(),
            &mut json_length,
            jpeg.as_mut_ptr(),
            jpeg.len(),
            &mut jpeg_length,
        )
    };
    match status {
        0 => {}
        2 => return Err(Issue::MediaTooLarge),
        _ => return Err(Issue::UnsupportedMedia),
    }
    let found: Value =
        serde_json::from_slice(&json[..json_length]).map_err(|_| Issue::UnsupportedMedia)?;
    let text = |name| found.get(name).and_then(Value::as_str);
    let mut observation = Observation::new(Origin::Embedded);
    if let Some(time) = text("time") {
        (observation.instant_ms, observation.local_time) =
            exif_time(time, text("fraction"), text("offset"));
    } else if let Some(time) = text("quicktime_time") {
        (observation.instant_ms, observation.local_time) = quicktime_capture(time);
    }
    observation.camera_place = camera_place(&found);
    observation.caption = text("caption")
        .filter(|caption| !caption.trim().is_empty())
        .map(str::to_owned);
    let size = |name| found.get(name).and_then(Value::as_u64);
    jpeg.truncate(jpeg_length);
    Ok(Media {
        kind: if video.is_some() { "video" } else { "photo" },
        format: video
            .or(text("format"))
            .ok_or(Issue::UnsupportedMedia)?
            .into(),
        width: size("width").ok_or(Issue::UnsupportedMedia)?,
        height: size("height").ok_or(Issue::UnsupportedMedia)?,
        duration_ms: found.get("duration_ms").and_then(Value::as_i64),
        observation,
        gps_accuracy: found["gps_accuracy"]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= 0.0),
        thumbnail: (!jpeg.is_empty()).then(|| Thumbnail {
            jpeg,
            frame_ms: found.get("frame_ms").and_then(Value::as_i64),
        }),
    })
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
