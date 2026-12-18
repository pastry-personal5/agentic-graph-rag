use super::*;
use agr_domain::media::extension;
use agr_platform::testing::TempDirectory;
use agr_platform::testing::{CLIP_MOV, CLIP_MP4, LOCAL_HEIC, OFFSET_JPEG, broken_video};
use std::fs;

/// The connector's acceptance, as the AI adapter supplies it in production.
fn accept(format: PhotoFormat, bytes: Vec<u8>) -> Option<Vec<u8>> {
    let part = match format {
        PhotoFormat::Webp => alt_ai::Part::webp(bytes),
        PhotoFormat::Png => alt_ai::Part::png(bytes),
        PhotoFormat::Jpeg => alt_ai::Part::jpeg(bytes),
    };
    match part.ok()? {
        alt_ai::Part::Image { bytes, .. } => Some(bytes),
        _ => None,
    }
}

fn render(path: &Path, formats: &[PhotoFormat], backend: Kind) -> Option<PreparedPhoto> {
    render_original(path, formats, backend, &accept)
}

fn fixture(name: &str) -> String {
    format!("{}/../../tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn decode(bytes: &[u8]) -> Result<Media, Issue> {
    let directory = TempDirectory::new();
    let path = directory.0.join("item").with_extension(extension(bytes));
    fs::write(&path, bytes).unwrap();
    read(&path)
}

/// Decode the thumbnail again and return its size.
fn thumbnail_size(media: &Media) -> (u64, u64) {
    let shown = decode(&media.thumbnail.as_ref().unwrap().jpeg).unwrap();
    // The thumbnail carries no capture data from its source.
    assert_eq!(shown.observation, Observation::new(Origin::Embedded));
    (shown.width, shown.height)
}

#[test]
fn reads_photo_observations_and_turns_the_thumbnail_upright() {
    let photo = decode(OFFSET_JPEG).unwrap();
    assert_eq!(
        (photo.kind, photo.format.as_str()),
        ("photo", "public.jpeg")
    );
    // The file stores 64 by 32 pixels with a quarter turn.
    assert_eq!((photo.width, photo.height), (32, 64));
    assert_eq!(thumbnail_size(&photo), (32, 64));
    assert_eq!(photo.observation.instant_ms, Some(1_777_863_600_250));
    assert_eq!(photo.observation.local_time, None);
    assert_eq!(
        photo.observation.caption.as_deref(),
        Some("Synthetic caption")
    );
    let place = photo.observation.camera_place.unwrap();
    assert!((place.latitude + 33.5).abs() < 1e-6 && (place.longitude - 126.5).abs() < 1e-6);

    let photo = decode(LOCAL_HEIC).unwrap();
    assert_eq!(photo.format, "public.heic");
    assert_eq!(photo.observation.instant_ms, None);
    assert_eq!(
        photo.observation.local_time.as_deref(),
        Some("2026-05-04T12:00:00")
    );
    assert!(photo.thumbnail.unwrap().frame_ms.is_none());
}

#[test]
fn sends_canon_raw_photos_to_image_io() {
    assert_eq!(extension(b"\0\0\0\x18ftypcrx "), "image");
    assert_eq!(extension(b"\0\0\0\x18ftypisom"), "mp4");
}

#[test]
fn reads_webp() {
    let photo = decode(include_bytes!("../../../tests/fixtures/pixel.webp")).unwrap();
    assert_eq!(photo.format, "org.webmproject.webp");
    assert_eq!((photo.width, photo.height), (1, 1));
    assert!(photo.thumbnail.is_some());
}

#[test]
fn reads_video_observations_and_records_the_frame_offset() {
    let clip = decode(CLIP_MP4).unwrap();
    assert_eq!(
        (clip.kind, clip.format.as_str()),
        ("video", "public.mpeg-4")
    );
    assert_eq!((clip.width, clip.height), (64, 32));
    assert_eq!(clip.duration_ms, Some(1000));
    assert_eq!(clip.thumbnail.as_ref().unwrap().frame_ms, Some(0));
    assert_eq!(clip.observation, Observation::new(Origin::Embedded));

    let clip = decode(CLIP_MOV).unwrap();
    assert_eq!(clip.format, "com.apple.quicktime-movie");
    assert_eq!((clip.width, clip.height), (32, 64));
    assert_eq!(thumbnail_size(&clip), (32, 64));
    assert_eq!(clip.observation.instant_ms, Some(1_777_863_600_000));
    assert_eq!(
        clip.observation.camera_place,
        Place::new(33.5, 126.5, Some(12.0))
    );
}

#[test]
fn separates_thumbnail_failures_from_unreadable_media() {
    let broken = decode(&broken_video()).unwrap();
    assert_eq!((broken.width, broken.height), (64, 32));
    assert!(broken.thumbnail.is_none());
    for invalid in [
        &b""[..],
        b"not media at all",
        &OFFSET_JPEG[..20],
        &CLIP_MP4[..40],
    ] {
        assert_eq!(decode(invalid).unwrap_err(), Issue::UnsupportedMedia);
    }
}

#[test]
fn renders_original_pixels_without_source_metadata() {
    let directory = TempDirectory::new();
    let original = directory.0.join("original.jpg");
    fs::write(&original, OFFSET_JPEG).unwrap();
    for (target, format) in [
        (PhotoFormat::Jpeg, "public.jpeg"),
        (PhotoFormat::Png, "public.png"),
    ] {
        let photo = render(&original, &[target], Kind::Ollama).unwrap();
        assert_eq!(photo.format, target);
        assert_eq!(photo.dimensions, [32, 64]);
        let metadata = photo.metadata;
        assert_eq!(metadata.format.as_deref(), Some("public.jpeg"));
        assert_eq!(metadata.capture_ms, Some(1_777_863_600_250));
        assert_eq!(metadata.capture_date.as_deref(), Some("2026-05-04"));
        let place = metadata.camera_place.unwrap();
        assert!((place.latitude + 33.5).abs() < 1e-6 && (place.longitude - 126.5).abs() < 1e-6);
        let image = decode(&photo.bytes).unwrap();
        assert_eq!(
            (image.width, image.height, image.format.as_str()),
            (32, 64, format)
        );
        assert_eq!(image.observation, Observation::new(Origin::Embedded));
    }
    fs::write(&original, &OFFSET_JPEG[..20]).unwrap();
    assert!(render(&original, &[PhotoFormat::Jpeg], Kind::Ollama).is_none());

    let mut oversized = OFFSET_JPEG.to_vec();
    let frame = oversized
        .windows(2)
        .position(|bytes| bytes == [0xff, 0xc0])
        .unwrap();
    // The JPEG frame declares 8192 × 8192 pixels, above the original decode bound.
    oversized[frame + 5..frame + 9].copy_from_slice(&[0x20, 0, 0x20, 0]);
    fs::write(&original, oversized).unwrap();
    assert!(render(&original, &[PhotoFormat::Jpeg], Kind::Ollama).is_none());

    fs::copy(fixture("readable-brand.jpg"), &original).unwrap();
    assert_eq!(thumbnail_size(&read(&original).unwrap()), (512, 384));
    assert_eq!(
        render(&original, &[PhotoFormat::Jpeg], Kind::Ollama)
            .unwrap()
            .dimensions,
        [640, 480]
    );
}

#[test]
fn photo_input_keeps_qualified_encodings_and_prefers_webp_for_heic() {
    let directory = TempDirectory::new();
    // Identify by bytes even when the staged file has a generic name.
    let source = directory.0.join("original");
    fs::write(&source, LOCAL_HEIC).unwrap();
    let webp = render(&source, &PhotoFormat::ALL, Kind::Ollama).unwrap();
    assert_eq!(webp.format, PhotoFormat::Webp);
    assert_eq!(webp.dimensions, [64, 32]);
    assert_eq!(webp.metadata.format.as_deref(), Some("public.heic"));
    assert_eq!(
        decode(&webp.bytes).unwrap().observation,
        Observation::new(Origin::Embedded)
    );
    let png = render(
        &source,
        &[PhotoFormat::Png, PhotoFormat::Jpeg],
        Kind::Ollama,
    )
    .unwrap();
    assert_eq!(png.format, PhotoFormat::Png);
    let jpeg = render(&source, &[PhotoFormat::Jpeg], Kind::Ollama).unwrap();
    assert_eq!(jpeg.format, PhotoFormat::Jpeg);
    for original in [webp, png] {
        fs::write(&source, &original.bytes).unwrap();
        let prepared = render(&source, &PhotoFormat::ALL, Kind::Ollama).unwrap();
        assert_eq!(prepared.format, original.format);
        assert_eq!(prepared.bytes, original.bytes);
        assert_eq!(prepared.dimensions, original.dimensions);
    }
    let clean_jpeg = include_bytes!("../../../tests/fixtures/readable-brand.jpg");
    fs::write(&source, clean_jpeg).unwrap();
    let preserved = render(&source, &PhotoFormat::ALL, Kind::Ollama).unwrap();
    assert_eq!(preserved.format, PhotoFormat::Jpeg);
    assert!(
        preserved.bytes == clean_jpeg,
        "metadata-free JPEG should keep its bytes"
    );

    let mut commented_jpeg = clean_jpeg.to_vec();
    commented_jpeg.splice(20..20, *b"\xff\xfe\x00\x09comment");
    fs::write(&source, &commented_jpeg).unwrap();
    let normalized = render(&source, &PhotoFormat::ALL, Kind::Ollama).unwrap();
    assert_eq!(normalized.format, PhotoFormat::Jpeg);
    assert_eq!(normalized.dimensions, preserved.dimensions);
    assert!(!normalized.bytes.windows(7).any(|bytes| bytes == b"comment"));
}

#[test]
fn photo_input_scales_to_dimension_and_payload_limits_in_the_qualified_format() {
    let path = fixture("readable-brand.jpg");
    let path = Path::new(&path);
    let formats = [PhotoFormat::Jpeg];
    let bounded = render_photo(path, &formats, PHOTO_BYTES, 320, 0, &accept).unwrap();
    assert_eq!(bounded.dimensions, [320, 240]);
    let budget = bounded.bytes.len() / 2;
    let resized = render_photo(path, &formats, budget, 320, 0, &accept).unwrap();
    assert_eq!(resized.format, PhotoFormat::Jpeg);
    assert!(resized.bytes.len() <= budget);
    let [width, height] = resized.dimensions;
    assert!(width < 320);
    assert!(width.abs_diff(height * 4 / 3) <= 1);
}

#[test]
fn omlx_preserves_dimensions_and_allows_larger_photo_payloads() {
    let directory = TempDirectory::new();
    let source = directory.0.join("wide.bmp");
    let formats = [PhotoFormat::Png];
    fs::write(&source, noisy_bitmap(8191, 192)).unwrap();

    let preserved = render(&source, &formats, Kind::Omlx).unwrap();
    assert_eq!(preserved.dimensions, [8191, 192]);
    assert!(preserved.bytes.len() > PHOTO_BYTES);
    let resized = render(&source, &formats, Kind::Ollama).unwrap();
    assert_eq!(resized.dimensions[0], PHOTO_SIDE);
    assert!(resized.bytes.len() <= PHOTO_BYTES);
    assert!(
        render_photo(
            &source,
            &formats,
            PHOTO_BYTES,
            PHOTO_SIDE,
            OMLX_PRESERVE_BELOW,
            &accept,
        )
        .is_none()
    );

    let fallback = render_photo(
        &source,
        &[PhotoFormat::Png, PhotoFormat::Jpeg],
        PHOTO_BYTES,
        PHOTO_SIDE,
        OMLX_PRESERVE_BELOW,
        &accept,
    )
    .unwrap();
    assert_eq!(fallback.format, PhotoFormat::Jpeg);
    assert_eq!(fallback.dimensions, [8191, 192]);

    fs::write(&source, noisy_bitmap(8192, 192)).unwrap();
    let at_boundary = render(&source, &formats, Kind::Omlx).unwrap();
    assert_eq!(at_boundary.dimensions, [PHOTO_SIDE, 96]);
}

// A deterministic 24-bit BMP with enough color variation to exceed the standard PNG budget.
fn noisy_bitmap(width: u32, height: u32) -> Vec<u8> {
    let row = (width * 3).next_multiple_of(4);
    let length = 54 + row * height;
    let mut bitmap = vec![0; length as usize];
    bitmap[..2].copy_from_slice(b"BM");
    bitmap[2..6].copy_from_slice(&length.to_le_bytes());
    bitmap[10..14].copy_from_slice(&54u32.to_le_bytes());
    bitmap[14..18].copy_from_slice(&40u32.to_le_bytes());
    bitmap[18..22].copy_from_slice(&width.to_le_bytes());
    bitmap[22..26].copy_from_slice(&height.to_le_bytes());
    bitmap[26..28].copy_from_slice(&1u16.to_le_bytes());
    bitmap[28..30].copy_from_slice(&24u16.to_le_bytes());
    let mut noise = 1u32;
    for byte in &mut bitmap[54..] {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        *byte = noise as u8;
    }
    bitmap
}

/// Workflow tests decode through the recording, so it must give the native
/// output for every fixture, for the extended copies those tests make, and
/// for every format set either backend class can ask for.
#[test]
fn recorded_media_matches_native() {
    use agr_domain::media::{MediaDecoder, testing::RecordedMedia};
    let recorded = RecordedMedia::new(agr_platform::testing::media_fixtures());
    let directory = TempDirectory::new();
    let mut inputs = vec![b"not an image".to_vec()];
    for (_, bytes) in agr_platform::testing::media_fixtures() {
        inputs.push([&bytes[..], &7u64.to_be_bytes()].concat());
        inputs.push([&bytes[..], b"\0\0\0\x08free"].concat());
        inputs.push(bytes);
    }
    let summary = |photo: Option<PreparedPhoto>| {
        photo.map(|photo| (photo.bytes, photo.dimensions, photo.format, photo.metadata))
    };
    for (index, bytes) in inputs.iter().enumerate() {
        let path = directory.0.join(format!("{index}.{}", extension(bytes)));
        fs::write(&path, bytes).unwrap();
        assert_eq!(
            recorded.read(&path),
            NativeMedia.read(&path),
            "input {index}"
        );
        for backend in [Kind::Ollama, Kind::Omlx] {
            for mask in 1..8 {
                let formats: Vec<_> = PhotoFormat::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(bit, _)| mask & (1 << bit) != 0)
                    .map(|(_, format)| format)
                    .collect();
                assert_eq!(
                    summary(recorded.render_original(&path, &formats, backend, &accept)),
                    summary(render(&path, &formats, backend)),
                    "input {index}, {backend:?}, {formats:?}"
                );
            }
        }
    }
}
