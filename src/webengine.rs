//! Qt WebEngine startup. Everything here runs before the application object exists.

use crate::local_library::{Failure, lock_file, private_directory};
use std::{
    ffi::OsStr,
    fs::File,
    path::{Path, PathBuf},
};

#[cxx::bridge(namespace = "QtWebEngineQuick")]
mod ffi {
    unsafe extern "C++" {
        include!("QtWebEngineQuick/qtwebenginequickglobal.h");
        fn initialize();
    }
}

/// Each of these can open a debugging port, weaken the sandbox or replace the helper.
const OVERRIDES: [&str; 4] = [
    "QTWEBENGINE_REMOTE_DEBUGGING",
    "QTWEBENGINE_CHROMIUM_FLAGS",
    "QTWEBENGINE_DISABLE_SANDBOX",
    "QTWEBENGINEPROCESS_PATH",
];

/// Call first in `main`, while the process has one thread.
pub fn clear_overrides() {
    for name in OVERRIDES {
        // No other thread exists yet, so nothing can read the environment.
        unsafe { std::env::remove_var(name) };
    }
}

/// Qt passes everything after `--webEngineArgs` to Chromium.
pub fn passes_engine_arguments(arguments: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    arguments.into_iter().any(|argument| {
        argument
            .as_ref()
            .to_string_lossy()
            .trim_start_matches('-')
            .to_ascii_lowercase()
            .starts_with("webengineargs")
    })
}

pub use ffi::initialize;

/// The browser's owner-only directories. The lock keeps a second app copy out
/// of the same Chromium profile.
pub struct BrowserHome {
    pub profile: PathBuf,
    pub cache: PathBuf,
    pub downloads: PathBuf,
    _lock: File,
}

impl BrowserHome {
    pub fn open(settings: &Path) -> Result<Self, Failure> {
        let root = settings.join("browser");
        private_directory(settings)?;
        private_directory(&root)?;
        let lock = lock_file(&root.join("browser.lock"))?;
        let home = Self {
            profile: root.join("profile"),
            cache: root.join("cache"),
            downloads: root.join("update-downloads"),
            _lock: lock,
        };
        private_directory(&home.profile)?;
        private_directory(&home.cache)?;
        private_directory(&home.downloads)?;
        // The browser profile lock is already held. Remove abandoned app-owned transfers.
        for entry in std::fs::read_dir(&home.downloads).map_err(|_| Failure::Storage)? {
            let entry = entry.map_err(|_| Failure::Storage)?;
            let name = entry.file_name();
            if name.to_str().is_some_and(|name| {
                name.len() == 36
                    && name.bytes().enumerate().all(|(index, byte)| match index {
                        8 | 13 | 18 | 23 => byte == b'-',
                        _ => byte.is_ascii_hexdigit(),
                    })
            }) && entry.file_type().map_err(|_| Failure::Storage)?.is_dir()
            {
                std::fs::remove_dir_all(entry.path()).map_err(|_| Failure::Storage)?;
            }
        }
        Ok(home)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::takeout_import::fixtures::TempDirectory;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    };

    #[test]
    fn refuses_arguments_that_reach_chromium() {
        for refused in ["--webEngineArgs", "-webengineargs", "--webEngineArgs=x"] {
            assert!(passes_engine_arguments(["app", refused]), "{refused}");
        }
        assert!(!passes_engine_arguments(["app", "--search-preview"]));
    }

    #[test]
    fn browser_directories_are_private_and_used_by_one_app() {
        let settings = TempDirectory::new();
        let home = BrowserHome::open(&settings.0).unwrap();
        for directory in [&home.profile, &home.cache, &home.downloads] {
            assert_eq!(directory.metadata().unwrap().mode() & 0o777, 0o700);
        }
        assert!(matches!(BrowserHome::open(&settings.0), Err(Failure::Busy)));
        let profile = home.profile.clone();
        let abandoned = home.downloads.join("00000000-0000-4000-8000-000000000001");
        fs::create_dir(&abandoned).unwrap();
        fs::write(abandoned.join("photo"), b"partial bytes").unwrap();
        let other = home.downloads.join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        fs::create_dir(&other).unwrap();
        drop(home);
        drop(BrowserHome::open(&settings.0).unwrap());
        assert!(!abandoned.exists());
        assert!(other.is_dir());
        fs::set_permissions(&profile, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(BrowserHome::open(&settings.0).is_err());
        fs::remove_dir(&profile).unwrap();
        symlink(&settings.0, &profile).unwrap();
        assert!(BrowserHome::open(&settings.0).is_err());
    }
}
