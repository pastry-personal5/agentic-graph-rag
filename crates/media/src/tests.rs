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

    // Android cameras write the user-data `©xyz` location instead.
    let clip = decode(include_bytes!("../../../tests/fixtures/xyz.mov")).unwrap();
    assert_eq!(
        clip.observation.camera_place,
        Place::new(35.6812, 139.7671, None)
    );
}

#[test]
fn prefers_the_metadata_location_over_user_data() {
    let found = serde_json::json!({"iso6709": "+33.5+126.5/", "udta_iso6709": "+35.0+139.0/"});
    assert_eq!(camera_place(&found), Place::new(33.5, 126.5, None));
    let found = serde_json::json!({"iso6709": "invalid", "udta_iso6709": "+35.0+139.0/"});
    assert_eq!(camera_place(&found), Place::new(35.0, 139.0, None));
    assert_eq!(
        camera_place(&serde_json::json!({"udta_iso6709": "+95.0+139.0/"})),
        None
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
    let bounded =
        render_photo(path, &formats, PHOTO_BYTES, 320, PHOTO_MAX_PIXELS, &accept).unwrap();
    assert_eq!(bounded.dimensions, [320, 240]);
    let budget = bounded.bytes.len() / 2;
    let resized = render_photo(path, &formats, budget, 320, PHOTO_MAX_PIXELS, &accept).unwrap();
    assert_eq!(resized.format, PhotoFormat::Jpeg);
    assert!(resized.bytes.len() <= budget);
    let [width, height] = resized.dimensions;
    assert!(width < 320);
    assert!(width.abs_diff(height * 4 / 3) <= 1);
}

#[test]
fn describe_uses_the_same_long_edge_across_backends_and_preserves_the_omlx_budget() {
    let directory = TempDirectory::new();
    let source = directory.0.join("wide.bmp");
    let formats = [PhotoFormat::Png];
    for (width, height) in [
        (2179, 96),
        (2180, 96),
        (2181, 96),
        (4360, 2180),
        (2180, 4360),
        (3000, 3000),
        (4360, 1),
    ] {
        fs::write(&source, noisy_bitmap(width, height)).unwrap();
        let photo = render(&source, &formats, Kind::Omlx).unwrap();
        let longest = width.max(height) as usize;
        let scaled = |side: u32| {
            let scale = longest.min(PHOTO_SIDE) as f64 / longest as f64;
            ((f64::from(side) * scale).round() as usize).max(1)
        };
        assert_eq!(photo.dimensions, [scaled(width), scaled(height)]);
        assert!(photo.bytes.len() <= OMLX_PHOTO_BYTES);
        let ordinary = render(&source, &formats, Kind::Ollama).unwrap();
        assert!(ordinary.dimensions.into_iter().max().unwrap() <= longest.min(PHOTO_SIDE));
        assert!(ordinary.bytes.len() <= PHOTO_BYTES);
    }
}

#[test]
fn describe_keeps_the_displayed_shape_of_non_square_pixels() {
    let directory = TempDirectory::new();
    let source = directory.0.join("fax.bmp");
    let mut bitmap = noisy_bitmap(3000, 2000);
    // Pixels per meter: 204 by 98 dots per inch, as in a fax.
    bitmap[38..42].copy_from_slice(&8031u32.to_le_bytes());
    bitmap[42..46].copy_from_slice(&3858u32.to_le_bytes());
    fs::write(&source, bitmap).unwrap();
    let photo = render(&source, &[PhotoFormat::Jpeg], Kind::Omlx).unwrap();
    let [width, height] = photo.dimensions;
    assert_eq!(height, PHOTO_SIDE);
    assert!((1569..=1573).contains(&width), "{width}");
}

#[test]
fn describe_turns_a_mirrored_photo_the_right_way_round() {
    let directory = TempDirectory::new();
    let source = directory.0.join("mirrored.tiff");
    let row: Vec<u8> = (0..8).flat_map(|x| [x * 30, 255 - x * 30, 0]).collect();
    let mirrored: Vec<u8> = row.chunks(3).rev().flatten().copied().collect();
    let rendered = |pixels: &[u8], orientation| {
        fs::write(&source, tiff_row(pixels, orientation)).unwrap();
        render(&source, &[PhotoFormat::Png], Kind::Omlx).unwrap()
    };
    let upright = rendered(&row, 1);
    assert_eq!(upright.dimensions, [8, 1]);
    assert_ne!(rendered(&mirrored, 1).bytes, upright.bytes);
    assert_eq!(rendered(&mirrored, 2).bytes, upright.bytes);
}

/// An uncompressed RGB TIFF with one row of pixels.
fn tiff_row(pixels: &[u8], orientation: u32) -> Vec<u8> {
    let length = pixels.len() as u32;
    let tags = [
        (256u16, 4u16, 1u32, length / 3), // Width
        (257, 4, 1, 1),                   // Height
        (258, 3, 3, 134),                 // Bits per sample, stored after the tags
        (259, 3, 1, 1),                   // No compression
        (262, 3, 1, 2),                   // RGB
        (273, 4, 1, 140),                 // Pixel offset
        (274, 3, 1, orientation),
        (277, 3, 1, 3), // Samples per pixel
        (278, 4, 1, 1), // Rows per strip
        (279, 4, 1, length),
    ];
    let mut file = b"II*\0\x08\0\0\0".to_vec();
    file.extend((tags.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in tags {
        file.extend(tag.to_le_bytes());
        file.extend(kind.to_le_bytes());
        file.extend(count.to_le_bytes());
        file.extend(value.to_le_bytes());
    }
    file.extend([0; 4]);
    file.extend([8, 0, 8, 0, 8, 0]);
    assert_eq!(file.len(), 140);
    file.extend(pixels);
    file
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
        for recipe in [1, agr_domain::video_text::PREPARATION_VERSION] {
            assert_eq!(
                recorded.sample_frames(&path, recipe, &|| false, &|_| true),
                NativeMedia.sample_frames(&path, recipe, &|| false, &|_| true),
                "input {index}, recipe {recipe}"
            );
        }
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

fn sample(
    name: &str,
    stopped: &(dyn Fn() -> bool + Sync),
    accept: &dyn Fn(&[u8]) -> bool,
) -> Sampled {
    let path = Path::new(&fixture(&format!("frames/{name}"))).to_path_buf();
    NativeMedia.sample_frames(
        &path,
        agr_domain::video_text::PREPARATION_VERSION,
        stopped,
        accept,
    )
}

#[test]
fn frame_preparation_versions_preserve_orientation_and_bound_the_long_edge() {
    for (file, current, legacy) in [
        ("wide.mp4", [2180, 1090], [1536, 768]),
        ("wide-rotated.mov", [1090, 2180], [768, 1536]),
    ] {
        let path = fixture(&format!("frames/{file}"));
        for (recipe, expected) in [
            (1, legacy),
            (agr_domain::video_text::PREPARATION_VERSION, current),
        ] {
            let Sampled::Frames(frames) =
                NativeMedia.sample_frames(Path::new(&path), recipe, &|| false, &|_| true)
            else {
                panic!("cannot sample {file}")
            };
            assert_eq!(frames.len(), 2);
            for frame in frames {
                assert_eq!(frame.dimensions, expected);
                let decoded = decode(&frame.png).unwrap();
                assert_eq!([decoded.width as usize, decoded.height as usize], expected);
            }
        }
    }
}

fn offsets(sampled: &Sampled) -> Vec<(u32, String)> {
    let Sampled::Frames(frames) = sampled else {
        panic!("expected frames, got {sampled:?}")
    };
    frames
        .iter()
        .map(|frame| (frame.ordinal, frame.offset.label()))
        .collect()
}

#[test]
fn samples_the_first_usable_frame_of_each_opening_window() {
    let labels = |pairs: &[(u32, &str)]| -> Vec<(u32, String)> {
        pairs
            .iter()
            .map(|(ordinal, label)| (*ordinal, label.to_string()))
            .collect()
    };
    let all = |ordinals: std::ops::Range<u32>| -> Vec<(u32, String)> {
        ordinals
            .map(|ordinal| (ordinal, format!("0:0{ordinal}")))
            .collect()
    };
    // Eight windows; the footage after the eighth is never sampled.
    assert_eq!(
        offsets(&sample("opening.mp4", &|| false, &|_| true)),
        all(0..8)
    );
    assert_eq!(
        offsets(&sample("short.mp4", &|| false, &|_| true)),
        all(0..3)
    );
    // A frame every two seconds leaves odd windows empty.
    assert_eq!(
        offsets(&sample("lowrate.mp4", &|| false, &|_| true)),
        labels(&[(0, "0:00"), (2, "0:02"), (4, "0:04"), (6, "0:06")])
    );
    // Variable frame times keep each window's first frame at its exact offset.
    assert_eq!(
        offsets(&sample("variable.mp4", &|| false, &|_| true)),
        labels(&[
            (0, "0:00"),
            (1, "0:01.400"),
            (2, "0:02"),
            (3, "0:03.600"),
            (4, "0:04.600"),
            (5, "0:05.600"),
            (6, "0:06.800")
        ])
    );
    // An edit list delays the track by a second and a half.
    assert_eq!(
        offsets(&sample("delayed.mov", &|| false, &|_| true))[..2],
        labels(&[(1, "0:01.500"), (2, "0:02")])
    );
    // A partially blank opening starts at its first usable frame; a dark
    // scene with detail stays usable.
    assert_eq!(
        offsets(&sample("blank-start.mp4", &|| false, &|_| true))[0],
        (2, "0:02.500".into())
    );
    assert_eq!(
        offsets(&sample("dark.mp4", &|| false, &|_| true)),
        all(0..2)
    );
    assert_eq!(sample("blank.mp4", &|| false, &|_| true), Sampled::Unusable);
    let Sampled::Frames(turned) = sample("rotated.mov", &|| false, &|_| true) else {
        panic!("rotated clip")
    };
    assert!(turned.iter().all(|frame| frame.dimensions == [120, 160]));
}

#[test]
fn shrinks_frames_to_the_budget_and_stops_on_request() {
    let Sampled::Frames(frames) = sample("opening.mp4", &|| false, &|png| png.len() < 1500) else {
        panic!("frames fit when smaller")
    };
    assert_eq!(frames.len(), 8);
    assert!(
        frames
            .iter()
            .all(|frame| frame.png.len() < 1500 && frame.dimensions[0] < 160)
    );
    assert_eq!(
        sample("opening.mp4", &|| false, &|_| false),
        Sampled::Unusable
    );
    assert_eq!(sample("opening.mp4", &|| true, &|_| true), Sampled::Stopped);
    let accepted = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering::SeqCst;
    assert_eq!(
        sample("opening.mp4", &|| accepted.load(SeqCst), &|_| {
            accepted.store(true, SeqCst);
            true
        }),
        Sampled::Stopped
    );
    assert!(accepted.load(SeqCst));
}
