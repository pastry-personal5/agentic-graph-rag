//! A decoder that replays the native adapter's recorded output, so workflow
//! tests run without Qt. `agr-media` checks the recording against the native
//! decoder; regenerate it with `cargo run -p agr-media --example record_media`.

use super::{AcceptPhoto, Frame, Media, MediaDecoder, Offset, PhotoFormat, PreparedPhoto, Sampled};
use crate::{ai::Kind, import::Issue, jobs::tasks::OriginalPhotoMetadata};
use std::path::Path;

mod recorded;

/// The adapter's result for one format.
#[derive(Clone, Copy)]
pub struct Render {
    /// The adapter offers the original file unchanged first.
    pub reuses_original: bool,
    /// What it encodes when the original is not offered or is rejected.
    pub encoded: Option<&'static [u8]>,
}

#[derive(Clone)]
pub struct Recording {
    pub read: Result<Media, Issue>,
    /// Indexed by `[other backends, oMLX]`, then in `PhotoFormat::ALL` order.
    pub renders: [[Render; 3]; 2],
    pub dimensions: [usize; 2],
    pub metadata: OriginalPhotoMetadata,
    /// Sampled opening frames, or `None` when sampling finds none.
    pub frames: Option<Vec<RecordedFrame>>,
    pub legacy_frames: Option<Vec<RecordedFrame>>,
}

#[derive(Clone)]
pub struct RecordedFrame {
    pub ordinal: u32,
    pub value: i64,
    pub timescale: i32,
    pub png: &'static [u8],
    pub dimensions: [usize; 2],
}

/// Recognizes the recorded fixtures, and any input that extends one of them.
pub struct RecordedMedia(Vec<(Vec<u8>, Recording)>);

impl RecordedMedia {
    /// `fixtures` pairs each recorded name with its bytes, as
    /// `agr_platform::testing::media_fixtures` does.
    pub fn new(fixtures: Vec<(&str, Vec<u8>)>) -> Self {
        let mut entries: Vec<_> = fixtures
            .into_iter()
            .map(|(name, bytes)| (bytes, recorded::recording(name)))
            .collect();
        entries.sort_by_key(|(bytes, _)| std::cmp::Reverse(bytes.len()));
        Self(entries)
    }

    fn find(&self, bytes: &[u8]) -> Option<&Recording> {
        let (_, recording) = self
            .0
            .iter()
            .find(|(fixture, _)| bytes.starts_with(fixture))?;
        Some(recording)
    }
}

impl MediaDecoder for RecordedMedia {
    fn sample_frames(
        &self,
        path: &Path,
        preparation_version: u64,
        stopped: &(dyn Fn() -> bool + Sync),
        accept: &dyn Fn(&[u8]) -> bool,
    ) -> Sampled {
        if stopped() {
            return Sampled::Stopped;
        }
        if !matches!(
            preparation_version,
            1 | crate::video_text::PREPARATION_VERSION
        ) {
            return Sampled::Unusable;
        }
        let Some(frames) = std::fs::read(path).ok().and_then(|bytes| {
            let recording = self.find(&bytes)?;
            if preparation_version == 1 {
                recording.legacy_frames.clone()
            } else {
                recording.frames.clone()
            }
        }) else {
            return Sampled::Unusable;
        };
        // shortcut: a rejected frame fails the set instead of rendering smaller, as no
        // recording is near the budget; record smaller renders if a test needs one.
        frames
            .into_iter()
            .map(|frame| {
                if !accept(frame.png) {
                    return None;
                }
                Some(Frame {
                    ordinal: frame.ordinal,
                    offset: Offset::new(frame.value, frame.timescale)?,
                    png: frame.png.to_vec(),
                    dimensions: frame.dimensions,
                })
            })
            .collect::<Option<Vec<_>>>()
            .map_or(Sampled::Unusable, Sampled::Frames)
    }

    fn read(&self, path: &Path) -> Result<Media, Issue> {
        let bytes = std::fs::read(path).map_err(|_| Issue::UnsupportedMedia)?;
        // A sampled frame is read back for its preview. Any stable bytes that
        // differ between frames stand in for the rendered JPEG.
        if bytes.starts_with(b"\x89PNG") && self.find(&bytes).is_none() {
            return Ok(Media {
                kind: "photo",
                format: "public.png".into(),
                width: 1,
                height: 1,
                duration_ms: None,
                original_capture_date: None,
                observation: crate::import::Observation::new(crate::import::Origin::Embedded),
                gps_accuracy: None,
                thumbnail: Some(super::Thumbnail {
                    jpeg: bytes,
                    frame_ms: None,
                }),
            });
        }
        self.find(&bytes)
            .ok_or(Issue::UnsupportedMedia)?
            .read
            .clone()
    }

    fn render_original(
        &self,
        path: &Path,
        formats: &[PhotoFormat],
        backend: Kind,
        accept: AcceptPhoto<'_>,
    ) -> Option<PreparedPhoto> {
        let original = std::fs::read(path).ok()?;
        let recording = self.find(&original)?;
        let renders = &recording.renders[usize::from(backend == Kind::Omlx)];
        // Like the native encoder, try the source's own format first.
        let source = match recording.metadata.format.as_deref() {
            Some("public.jpeg") => Some(PhotoFormat::Jpeg),
            Some("public.png") => Some(PhotoFormat::Png),
            Some("org.webmproject.webp") => Some(PhotoFormat::Webp),
            _ => None,
        };
        let order: Vec<_> = source.into_iter().chain(PhotoFormat::ALL).collect();
        let allowed = || {
            let mut seen = vec![];
            order.iter().filter_map(move |&format| {
                if !formats.contains(&format) || seen.contains(&format) {
                    return None;
                }
                seen.push(format);
                Some((
                    format,
                    renders[PhotoFormat::ALL.iter().position(|&f| f == format)?],
                ))
            })
        };
        // Then reuse the unchanged original before encoding.
        let reused = allowed()
            .filter(|(_, render)| render.reuses_original)
            .map(|(format, _)| (format, original.clone(), true));
        let encoded = allowed()
            .filter_map(|(format, render)| Some((format, render.encoded?.to_vec(), false)));
        // A rejected original gets one fresh encoding, as in the adapter.
        reused
            .take(1)
            .chain(encoded.take(1))
            .find_map(|(format, bytes, reused_original)| {
                Some(PreparedPhoto {
                    bytes: accept(format, bytes)?,
                    dimensions: recording.dimensions,
                    metadata: recording.metadata.clone(),
                    format,
                    reused_original,
                })
            })
    }
}
