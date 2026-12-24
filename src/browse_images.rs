//! Only assets that an open view registered can reach the provider.

use agr_domain::browse::ThumbnailRef;
use agr_domain::media::THUMBNAIL_SIDE;
use agr_library::browse::thumbnail_bytes;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

#[cxx::bridge(namespace = "agr")]
mod ffi {
    unsafe extern "C++" {
        include!("browse_images.h");
        #[namespace = ""]
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        fn install_browse_images(engine: Pin<&mut QQmlApplicationEngine>);
        fn clear_browse_images();
    }

    extern "Rust" {
        fn browse_thumbnail_max_side() -> i32;
        fn browse_thumbnail_registered(epoch: u64, version: &str) -> bool;
        fn browse_thumbnail(epoch: u64, version: &str) -> Vec<u8>;
        fn import_photo(id: u64) -> Vec<u8>;
    }
}

use crate::import_photos::image_bytes as import_photo;
pub use ffi::install_browse_images;

struct Assets {
    root: PathBuf,
    versions: HashMap<String, ThumbnailRef>,
}

/// Each view registers its rows under an epoch of its own.
static ASSETS: Mutex<BTreeMap<u64, Assets>> = Mutex::new(BTreeMap::new());
static EPOCHS: AtomicU64 = AtomicU64::new(1);

pub fn next_epoch() -> u64 {
    EPOCHS.fetch_add(1, Ordering::Relaxed)
}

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
    let mut held = ASSETS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(root) = root else {
        held.remove(&epoch);
        return;
    };
    let versions = assets
        .map(|asset| (version(asset), asset.clone()))
        .collect();
    held.insert(
        epoch,
        Assets {
            root: root.to_owned(),
            versions,
        },
    );
}

/// Forget a view's assets. Its image sources stop loading.
pub fn release(epoch: u64) {
    register(epoch, None, std::iter::empty());
    ffi::clear_browse_images();
}

fn browse_thumbnail(epoch: u64, version: &str) -> Vec<u8> {
    let asset = {
        let held = ASSETS.lock().unwrap_or_else(PoisonError::into_inner);
        held.get(&epoch)
            .and_then(|assets| Some((assets.root.clone(), assets.versions.get(version)?.clone())))
    };
    asset
        .and_then(|(root, asset)| thumbnail_bytes(&root, &asset))
        .unwrap_or_default()
}

fn browse_thumbnail_max_side() -> i32 {
    THUMBNAIL_SIDE
}

pub(crate) fn browse_thumbnail_registered(epoch: u64, version: &str) -> bool {
    ASSETS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&epoch)
        .is_some_and(|assets| assets.versions.contains_key(version))
}

#[cfg(test)]
pub(crate) fn verify_provider() {
    use agr_domain::import::Digest;
    use agr_domain::media::{THUMBNAIL_BYTES, THUMBNAIL_RECIPE};
    use agr_library::Writable;
    use agr_takeout::testing::{OFFSET_JPEG, TempDirectory};
    use std::{ffi::CString, fs, os::unix::fs::PermissionsExt};

    unsafe extern "C" {
        fn browse_fixture_image_bytes(id: *const std::ffi::c_char, side: i32) -> isize;
        fn browse_fixture_cache_cost() -> isize;
        fn import_fixture_image_width(id: *const std::ffi::c_char) -> i32;
    }

    let photo = crate::import_photos::Image::new(OFFSET_JPEG.to_vec(), [1, 1]);
    let id = photo.source().replace("image://import/", "");
    let width = |id: &str| {
        let id = CString::new(id).unwrap();
        // The fixture reads the NUL-terminated ID before returning.
        unsafe { import_fixture_image_width(id.as_ptr()) }
    };
    assert!(width(&id) > 0);
    drop(photo);
    assert_eq!((width(&id), width("x")), (0, 0));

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

    let first = next_epoch();
    register(
        first,
        Some(&root.0),
        [&valid, &corrupt, &oversized, &large].into_iter(),
    );
    assert!(image_bytes(first, &valid, 64) > 0);
    // Two views can show previews at once.
    let other = next_epoch();
    register(other, Some(&root.0), [&valid].into_iter());
    assert!(image_bytes(other, &valid, 64) > 0);
    assert!(image_bytes(first, &valid, 64) > 0);
    release(other);
    assert_eq!(image_bytes(other, &valid, 64), 0);
    assert!(image_bytes(first, &valid, 64) > 0);
    for rejected in [&corrupt, &oversized, &large] {
        assert_eq!(image_bytes(first, rejected, 64), 0);
    }
    fs::remove_file(&file).unwrap();
    release(first);
    let second = next_epoch();
    register(second, Some(&root.0), [&valid].into_iter());
    assert_eq!(image_bytes(first, &valid, 64), 0);
    assert_eq!(image_bytes(second, &valid, 64), 0);
    store(OFFSET_JPEG);
    assert!(image_bytes(second, &valid, 64) > 0);
    register(second, Some(&root.0), std::iter::empty());
    assert_eq!(image_bytes(second, &valid, 64), 0);

    release(second);
    let third = next_epoch();
    let square = include_bytes!("../qml/preview/harbor.jpg");
    let fixtures: Vec<_> = (0u8..24)
        .map(|suffix| {
            let mut bytes = square.to_vec();
            bytes.push(suffix);
            store(&bytes)
        })
        .collect();
    register(
        third,
        Some(&root.0),
        fixtures.iter().map(|(asset, _)| asset),
    );
    let mut decoded = 0;
    for (asset, _) in &fixtures {
        let size = image_bytes(third, asset, THUMBNAIL_SIDE);
        assert!(size > 0);
        decoded += size;
        // The fixture reads the same cache accounting used by the provider.
        assert!(unsafe { browse_fixture_cache_cost() } <= 16 * 1024 * 1024);
    }
    assert!(decoded > 16 * 1024 * 1024);
    let (oldest, path) = &fixtures[0];
    fs::remove_file(path).unwrap();
    assert_eq!(image_bytes(third, oldest, THUMBNAIL_SIDE), 0);
    release(third);
}
