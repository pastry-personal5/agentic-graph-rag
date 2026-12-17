use super::*;
use crate::takeout_import::fixtures::{
    CLIP_MOV, CLIP_MP4, LOCAL_HEIC, OFFSET_JPEG, TempDirectory, broken_video,
};
use std::fs;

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
    let photo = decode(include_bytes!("../../tests/fixtures/pixel.webp")).unwrap();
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
    for (png, format) in [(false, "public.jpeg"), (true, "public.png")] {
        let (bytes, size, metadata) = render_original(&original, png).unwrap();
        assert_eq!(size, [32, 64]);
        assert_eq!(metadata.format.as_deref(), Some("public.jpeg"));
        assert_eq!(metadata.capture_ms, Some(1_777_863_600_250));
        assert_eq!(metadata.capture_date.as_deref(), Some("2026-05-04"));
        let place = metadata.camera_place.unwrap();
        assert!((place.latitude + 33.5).abs() < 1e-6 && (place.longitude - 126.5).abs() < 1e-6);
        let image = decode(&bytes).unwrap();
        assert_eq!(
            (image.width, image.height, image.format.as_str()),
            (32, 64, format)
        );
        assert_eq!(image.observation, Observation::new(Origin::Embedded));
    }
    fs::write(&original, &OFFSET_JPEG[..20]).unwrap();
    assert!(render_original(&original, false).is_none());

    let mut oversized = OFFSET_JPEG.to_vec();
    let frame = oversized
        .windows(2)
        .position(|bytes| bytes == [0xff, 0xc0])
        .unwrap();
    // The JPEG frame declares 8192 × 8192 pixels, above the original decode bound.
    oversized[frame + 5..frame + 9].copy_from_slice(&[0x20, 0, 0x20, 0]);
    fs::write(&original, oversized).unwrap();
    assert!(render_original(&original, false).is_none());

    fs::copy("tests/fixtures/readable-brand.jpg", &original).unwrap();
    assert_eq!(thumbnail_size(&read(&original).unwrap()), (512, 384));
    assert_eq!(render_original(&original, false).unwrap().1, [640, 480]);
}
