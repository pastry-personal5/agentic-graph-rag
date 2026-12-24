//! Native media recognition with Image I/O and AVFoundation, and photo
//! encoding with Qt Gui. Implements the domain `MediaDecoder` port.

pub mod photo_encoder;

use agr_domain::ai::Kind;
use agr_domain::import::{
    Issue, Observation, Origin, Place, exif_time, iso6709, quicktime_capture,
};
use agr_domain::jobs::tasks::OriginalPhotoMetadata;
use agr_domain::media::{
    AcceptPhoto, FRAME_BYTES, FRAME_SET_BYTES, FRAME_SIDE, FRAME_WINDOWS, Frame, Media,
    MediaDecoder, Offset, PHOTO_BYTES, PhotoFormat, PreparedPhoto, SAMPLING_SECONDS, Sampled,
    THUMBNAIL_BYTES, THUMBNAIL_SIDE, Thumbnail, video_format,
};
use serde_json::Value;
use std::{
    ffi::{CString, c_char, c_int, c_void},
    fs::File,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::Path,
};

const MAX_PIXELS: u64 = 250_000_000;
const MAX_FRAMES: usize = 10_000;
const MAX_SECONDS: f64 = 24.0 * 3600.0;

unsafe extern "C" {
    fn media_read(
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
    fn media_sample_frames(
        path: *const c_char,
        windows: u32,
        max_side: usize,
        exact_dimensions: bool,
        capacity: usize,
        seconds: f64,
        context: *mut c_void,
        sink: unsafe extern "C" fn(
            *mut c_void,
            u32,
            i64,
            i32,
            *const u8,
            usize,
            usize,
            usize,
        ) -> bool,
        stop: unsafe extern "C" fn(*mut c_void) -> bool,
    ) -> c_int;
    fn media_render_original(
        path: *const c_char,
        formats: u8,
        allow_original: bool,
        max_side: usize,
        format: *mut u8,
        reused_original: *mut bool,
        max_pixels: u64,
        output: *mut u8,
        capacity: usize,
        length: *mut usize,
        dimensions: *mut usize,
        metadata: *mut u8,
        metadata_capacity: usize,
        metadata_length: *mut usize,
    ) -> bool;
}

// Only forward original containers whose extra fields are used to render pixels.
// The connector has already checked the container structure before this runs.
fn can_reuse(format: PhotoFormat, bytes: &[u8]) -> bool {
    match format {
        PhotoFormat::Webp => true, // Part::webp accepts only a single VP8/VP8L chunk.
        PhotoFormat::Png => {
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
        PhotoFormat::Jpeg => {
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

const PHOTO_SIDE: usize = agr_domain::media::DESCRIBE_SIDE;
const PHOTO_MAX_PIXELS: u64 = 64_000_000;
const OMLX_PHOTO_BYTES: usize = agr_domain::media::OMLX_PHOTO_REQUEST_BYTES / 4 * 3 - 8192;
const OMLX_MAX_PIXELS: u64 = 8192 * 8192;

/// The native decoder.
pub struct NativeMedia;

impl MediaDecoder for NativeMedia {
    fn read(&self, path: &Path) -> Result<Media, Issue> {
        read(path)
    }

    fn render_original(
        &self,
        path: &Path,
        formats: &[PhotoFormat],
        backend: Kind,
        accept: AcceptPhoto<'_>,
    ) -> Option<PreparedPhoto> {
        render_original(path, formats, backend, accept)
    }

    fn sample_frames(
        &self,
        path: &Path,
        preparation_version: u64,
        stopped: &(dyn Fn() -> bool + Sync),
        accept: &dyn Fn(&[u8]) -> bool,
    ) -> Sampled {
        sample_frames(path, preparation_version, stopped, accept)
    }
}

struct Sink<'a> {
    stopped: &'a (dyn Fn() -> bool + Sync),
    accept: &'a dyn Fn(&[u8]) -> bool,
    frames: Vec<Frame>,
    bytes: usize,
}

unsafe extern "C" fn take_frame(
    context: *mut c_void,
    ordinal: u32,
    value: i64,
    timescale: i32,
    bytes: *const u8,
    length: usize,
    width: usize,
    height: usize,
) -> bool {
    // The adapter passes the sink it was given and a buffer valid for this call.
    let sink = unsafe { &mut *context.cast::<Sink<'_>>() };
    let png = unsafe { std::slice::from_raw_parts(bytes, length) };
    let Some(offset) = Offset::new(value, timescale) else {
        return false;
    };
    if length > FRAME_BYTES || sink.bytes + length > FRAME_SET_BYTES || !(sink.accept)(png) {
        return false;
    }
    sink.bytes += length;
    sink.frames.push(Frame {
        ordinal,
        offset,
        png: png.to_vec(),
        dimensions: [width, height],
    });
    true
}

unsafe extern "C" fn stop_requested(context: *mut c_void) -> bool {
    // The adapter passes the sink it was given.
    let sink = unsafe { &*context.cast::<Sink<'_>>() };
    (sink.stopped)()
}

fn sample_frames(
    path: &Path,
    preparation_version: u64,
    stopped: &(dyn Fn() -> bool + Sync),
    accept: &dyn Fn(&[u8]) -> bool,
) -> Sampled {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return Sampled::Unusable;
    };
    let max_side = match preparation_version {
        1 => agr_domain::media::LEGACY_FRAME_SIDE,
        agr_domain::video_text::PREPARATION_VERSION => FRAME_SIDE,
        _ => return Sampled::Unusable,
    };
    let mut sink = Sink {
        stopped,
        accept,
        frames: vec![],
        bytes: 0,
    };
    // The adapter calls back on this thread only, before it returns.
    let status = unsafe {
        media_sample_frames(
            path.as_ptr(),
            FRAME_WINDOWS,
            max_side,
            preparation_version != 1,
            FRAME_BYTES,
            SAMPLING_SECONDS,
            (&raw mut sink).cast(),
            take_frame,
            stop_requested,
        )
    };
    match status {
        0 if !sink.frames.is_empty() => Sampled::Frames(sink.frames),
        2 if stopped() => Sampled::Stopped,
        // A deadline is permanent for this input.
        _ => Sampled::Unusable,
    }
}

fn render_original(
    path: &Path,
    formats: &[PhotoFormat],
    backend: Kind,
    accept: AcceptPhoto<'_>,
) -> Option<PreparedPhoto> {
    let (capacity, max_pixels) = if backend == Kind::Omlx {
        (OMLX_PHOTO_BYTES, OMLX_MAX_PIXELS)
    } else {
        (PHOTO_BYTES, PHOTO_MAX_PIXELS)
    };
    render_photo(path, formats, capacity, PHOTO_SIDE, max_pixels, accept)
}

/// Allows a photo of the most pixels to be encoded without shrinking it.
const DISPLAY_BYTES: usize = 128 << 20;

/// Render a photo upright for the screen, as a JPEG with at most `max_side`
/// pixels on its longest side.
pub fn render_display(path: &Path, max_side: usize) -> Option<PreparedPhoto> {
    render_photo(
        path,
        &[PhotoFormat::Jpeg],
        DISPLAY_BYTES,
        max_side,
        OMLX_MAX_PIXELS,
        &|_, bytes| Some(bytes),
    )
}

fn render_photo(
    path: &Path,
    formats: &[PhotoFormat],
    capacity: usize,
    max_side: usize,
    max_pixels: u64,
    accept: AcceptPhoto<'_>,
) -> Option<PreparedPhoto> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let flags = formats
        .iter()
        .fold(0, |flags, format| flags | *format as u8);
    let mut dimensions = [0; 2];
    let mut metadata = [0; 4096];
    for allow_original in [true, false] {
        let mut output = vec![0; capacity];
        let mut length = 0;
        let mut format = 0;
        let mut reused_original = false;
        let mut metadata_length = 0;
        // The adapter receives an owned path and only writes within the supplied buffers.
        let rendered = unsafe {
            media_render_original(
                path.as_ptr(),
                flags,
                allow_original,
                max_side,
                &mut format,
                &mut reused_original,
                max_pixels,
                output.as_mut_ptr(),
                output.len(),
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
        if let Some(bytes) = accept(format, output)
            && (!reused_original || can_reuse(format, &bytes))
        {
            return Some(PreparedPhoto {
                bytes,
                dimensions,
                metadata: original_metadata(metadata.get(..metadata_length).unwrap_or_default()),
                format,
                reused_original,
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
        // The metadata key wins over the user-data `©xyz` value.
        _ => ["iso6709", "udta_iso6709"]
            .into_iter()
            .find_map(|key| found.get(key).and_then(Value::as_str).and_then(iso6709)),
    }
}

fn read(path: &Path) -> Result<Media, Issue> {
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
        media_read(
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
    let original_capture_date = text("quicktime_time")
        .filter(|_| observation.instant_ms.is_some() || observation.local_time.is_some())
        .and_then(|time| time.trim().get(..10))
        .map(str::to_owned);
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
        original_capture_date,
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
mod tests;
