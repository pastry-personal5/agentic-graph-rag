//! macOS platform services shared by the adapters. Owns owner-only file and
//! directory checks, locks, identifiers, private configuration keys and the
//! application log. It has no knowledge of the library, sources or AI.

pub mod app_log;
#[cfg(target_os = "macos")]
pub mod config;
#[cfg(target_os = "macos")]
pub mod files;
#[cfg(target_os = "macos")]
mod native;

#[cfg(target_os = "macos")]
pub use native::{lock, new_id, no_allow_acl, uid};

/// Why a private file operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file or its contents are not usable as private settings.
    Settings,
    /// A path component is not owned or protected as required.
    Permissions,
    /// Another process holds the lock.
    Busy,
}

/// Helpers for tests in this and dependent crates.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    /// Synthetic media samples shared by the decoder and import tests.
    pub const OFFSET_JPEG: &[u8] = include_bytes!("../../../tests/fixtures/offset.jpg");
    pub const LOCAL_HEIC: &[u8] = include_bytes!("../../../tests/fixtures/local.heic");
    pub const CLIP_MP4: &[u8] = include_bytes!("../../../tests/fixtures/clip.mp4");
    pub const CLIP_MOV: &[u8] = include_bytes!("../../../tests/fixtures/clip.mov");

    /// Every sample whose decoding `agr_domain::media::testing` records, by
    /// fixture name. Inputs that extend one of these decode the same way.
    pub fn media_fixtures() -> Vec<(&'static str, Vec<u8>)> {
        macro_rules! fixture {
            ($name:literal) => {
                (
                    $name,
                    include_bytes!(concat!("../../../tests/fixtures/", $name)).to_vec(),
                )
            };
        }
        vec![
            fixture!("offset.jpg"),
            fixture!("local.heic"),
            fixture!("clip.mp4"),
            fixture!("clip.mov"),
            ("broken.mp4", broken_video()),
            ("invalid-gps.jpg", invalid_gps_jpeg()),
            fixture!("gps-zero.heic"),
            fixture!("no-gps.jpg"),
            fixture!("pixel.webp"),
            fixture!("readable-brand.jpg"),
            fixture!("blurred-brand.jpg"),
            fixture!("xyz.mov"),
            fixture!("frames/opening.mp4"),
            fixture!("frames/short.mp4"),
            fixture!("frames/lowrate.mp4"),
            fixture!("frames/variable.mp4"),
            fixture!("frames/delayed.mov"),
            fixture!("frames/rotated.mov"),
            fixture!("frames/dark.mp4"),
            fixture!("frames/blank-start.mp4"),
            fixture!("frames/blank.mp4"),
            fixture!("frames/wide.mp4"),
            fixture!("frames/wide-rotated.mov"),
        ]
    }

    /// A clip with a valid description and destroyed frames.
    pub fn broken_video() -> Vec<u8> {
        let mut bytes = CLIP_MP4.to_vec();
        let start = bytes.windows(4).position(|name| name == b"mdat").unwrap();
        // AVAssetWriter stores the size in 64 bits after the name.
        let size = u64::from_be_bytes(bytes[start + 4..start + 12].try_into().unwrap()) as usize;
        bytes[start + 12..start - 4 + size].fill(0);
        bytes
    }

    /// `offset.jpg` with an out-of-range EXIF latitude and an intact image.
    pub fn invalid_gps_jpeg() -> Vec<u8> {
        // The fixture stores latitude as 33 degrees and 30 minutes in EXIF rationals.
        let latitude = [0, 0, 0, 33, 0, 0, 0, 1, 0, 0, 0, 30, 0, 0, 0, 1];
        let mut bytes = OFFSET_JPEG.to_vec();
        let offset = bytes
            .windows(latitude.len())
            .position(|window| window == latitude)
            .unwrap();
        bytes[offset + 3] = 100;
        bytes
    }

    /// A private temporary directory removed on drop.
    pub struct TempDirectory(pub PathBuf);

    impl TempDirectory {
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "agr-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
