//! Only assets registered by the active Browse window can reach the provider.

use crate::{local_library::browse::thumbnail_bytes, takeout_import::media::THUMBNAIL_SIDE};
use agentic_graph_rag_core::browse::ThumbnailRef;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

#[cxx::bridge(namespace = "agr")]
mod ffi {
    unsafe extern "C++" {
        include!("browse_images.h");
        #[namespace = ""]
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        fn install_browse_images(engine: Pin<&mut QQmlApplicationEngine>);
        fn reset_browse_images(epoch: u64);
    }

    extern "Rust" {
        fn browse_thumbnail_max_side() -> i32;
        fn browse_thumbnail_registered(epoch: u64, version: &str) -> bool;
        fn browse_thumbnail(epoch: u64, version: &str) -> Vec<u8>;
    }
}

pub use ffi::install_browse_images;

struct Assets {
    epoch: u64,
    root: PathBuf,
    versions: HashMap<String, ThumbnailRef>,
}

static ASSETS: Mutex<Option<Assets>> = Mutex::new(None);

pub fn version(asset: &ThumbnailRef) -> String {
    format!("{}/{}/{}", asset.digest, asset.recipe, asset.bytes)
}

pub fn source(epoch: u64, asset: Option<&ThumbnailRef>) -> String {
    asset.map_or_else(String::new, |asset| {
        format!("image://browse/{epoch}/{}", version(asset))
    })
}

pub fn register<'a>(
    epoch: u64,
    root: Option<&Path>,
    assets: impl Iterator<Item = &'a ThumbnailRef>,
) {
    *ASSETS.lock().unwrap_or_else(PoisonError::into_inner) = root.map(|root| Assets {
        epoch,
        root: root.to_owned(),
        versions: assets
            .map(|asset| (version(asset), asset.clone()))
            .collect(),
    });
}

pub fn reset(epoch: u64) {
    register(epoch, None, std::iter::empty());
    ffi::reset_browse_images(epoch);
}

fn browse_thumbnail(epoch: u64, version: &str) -> Vec<u8> {
    let asset = {
        let held = ASSETS.lock().unwrap_or_else(PoisonError::into_inner);
        held.as_ref()
            .filter(|assets| assets.epoch == epoch)
            .and_then(|assets| Some((assets.root.clone(), assets.versions.get(version)?.clone())))
    };
    asset
        .and_then(|(root, asset)| thumbnail_bytes(&root, &asset))
        .unwrap_or_default()
}

fn browse_thumbnail_max_side() -> i32 {
    THUMBNAIL_SIDE
}

fn browse_thumbnail_registered(epoch: u64, version: &str) -> bool {
    ASSETS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|assets| assets.epoch == epoch && assets.versions.contains_key(version))
}

#[cfg(test)]
pub(crate) fn verify_provider() {
    use crate::{
        local_library::Writable,
        takeout_import::{
            THUMBNAIL_RECIPE,
            fixtures::{OFFSET_JPEG, TempDirectory},
            media::THUMBNAIL_BYTES,
        },
    };
    use agentic_graph_rag_core::import::Digest;
    use std::{ffi::CString, fs, os::unix::fs::PermissionsExt};

    unsafe extern "C" {
        fn browse_fixture_image_bytes(id: *const std::ffi::c_char, side: i32) -> isize;
        fn browse_fixture_cache_cost() -> isize;
    }

    let root = TempDirectory::new();
    let store = |bytes: &[u8]| {
        let asset = ThumbnailRef {
            digest: Digest::of(bytes).to_string(),
            recipe: THUMBNAIL_RECIPE,
            bytes: bytes.len() as u64,
        };
        let file = root.0.join(Writable::thumbnail_reference(&asset.digest));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, bytes).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        (asset, file)
    };
    let image_bytes = |epoch, asset: &ThumbnailRef, side| {
        let id = CString::new(format!("{epoch}/{}", version(asset))).unwrap();
        // The fixture reads the NUL-terminated ID before returning.
        unsafe { browse_fixture_image_bytes(id.as_ptr(), side) }
    };

    let (valid, file) = store(OFFSET_JPEG);
    let (corrupt, _) = store(b"These bytes match the checksum and do not decode");
    let (oversized, _) = store(&vec![0u8; THUMBNAIL_BYTES + 1]);
    let mut large = OFFSET_JPEG.to_vec();
    let frame = large
        .windows(2)
        .position(|marker| matches!(marker, [0xff, 0xc0 | 0xc2]))
        .unwrap();
    large[frame + 5..frame + 7].copy_from_slice(&1024u16.to_be_bytes());
    let (large, _) = store(&large);

    reset(100);
    register(
        100,
        Some(&root.0),
        [&valid, &corrupt, &oversized, &large].into_iter(),
    );
    assert!(image_bytes(100, &valid, 64) > 0);
    for rejected in [&corrupt, &oversized, &large] {
        assert_eq!(image_bytes(100, rejected, 64), 0);
    }
    fs::remove_file(&file).unwrap();
    reset(101);
    register(101, Some(&root.0), [&valid].into_iter());
    assert_eq!(image_bytes(100, &valid, 64), 0);
    assert_eq!(image_bytes(101, &valid, 64), 0);
    store(OFFSET_JPEG);
    assert!(image_bytes(101, &valid, 64) > 0);
    register(101, Some(&root.0), std::iter::empty());
    assert_eq!(image_bytes(101, &valid, 64), 0);

    reset(102);
    let square = include_bytes!("../qml/preview/harbor.jpg");
    let fixtures: Vec<_> = (0u8..24)
        .map(|suffix| {
            let mut bytes = square.to_vec();
            bytes.push(suffix);
            store(&bytes)
        })
        .collect();
    register(102, Some(&root.0), fixtures.iter().map(|(asset, _)| asset));
    let mut decoded = 0;
    for (asset, _) in &fixtures {
        let size = image_bytes(102, asset, THUMBNAIL_SIDE);
        assert!(size > 0);
        decoded += size;
        // The fixture reads the same cache accounting used by the provider.
        assert!(unsafe { browse_fixture_cache_cost() } <= 16 * 1024 * 1024);
    }
    assert!(decoded > 16 * 1024 * 1024);
    let (oldest, path) = &fixtures[0];
    fs::remove_file(path).unwrap();
    assert_eq!(image_bytes(102, oldest, THUMBNAIL_SIDE), 0);
    reset(103);
}
