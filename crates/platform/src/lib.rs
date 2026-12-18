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

    /// A clip with a valid description and destroyed frames.
    pub fn broken_video() -> Vec<u8> {
        let mut bytes = CLIP_MP4.to_vec();
        let start = bytes.windows(4).position(|name| name == b"mdat").unwrap();
        // AVAssetWriter stores the size in 64 bits after the name.
        let size = u64::from_be_bytes(bytes[start + 4..start + 12].try_into().unwrap()) as usize;
        bytes[start + 12..start - 4 + size].fill(0);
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
