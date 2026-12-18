//! Owner-only local file and directory operations shared by the adapters.
use crate::{Error, native};
use serde_json::Value;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
};

pub fn write_private(directory: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let id = native::new_id().map_err(|_| std::io::ErrorKind::Other)?;
    let temporary = directory.join(format!(".{id}.tmp"));
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, directory.join(name))?;
        File::open(directory)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

/// Recognize an abandoned file from `write_private`.
pub fn is_private_write_temp(name: &str) -> bool {
    let Some(id) = name
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix(".tmp"))
    else {
        return false;
    };
    id.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && id
            .bytes()
            .all(|byte| matches!(byte, b'-' | b'0'..=b'9' | b'a'..=b'f'))
}

/// Create an owner-only directory, or verify one that exists.
pub fn private_directory(directory: &Path) -> Result<(), Error> {
    let parent = directory.parent().ok_or(Error::Settings)?;
    verify_path(parent, false).map_err(|_| Error::Settings)?;
    match DirBuilder::new().mode(0o700).create(directory) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(Error::Settings),
    }
    verify_path(directory, true).map_err(|_| Error::Settings)?;
    let metadata = directory.metadata().map_err(|_| Error::Settings)?;
    if !metadata.is_dir() || metadata.uid() != native::uid() || metadata.mode() & 0o077 != 0 {
        return Err(Error::Settings);
    }
    Ok(())
}

pub fn document(path: &Path) -> Result<Option<Value>, Error> {
    private_bytes(path)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| Error::Settings))
        .transpose()
}

/// Read an owner-only file, or nothing if it does not exist.
pub fn private_bytes(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Error::Settings),
    }
    if !private_file(path) {
        return Err(Error::Settings);
    }
    read(path).map(Some).map_err(|_| Error::Settings)
}

/// Whether the path is a single regular file that only the owner can open.
pub fn private_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file()
            && metadata.uid() == native::uid()
            && metadata.mode() & 0o077 == 0
            && metadata.nlink() == 1
    }) && native::no_allow_acl(path)
}

pub fn lock_file(path: &Path) -> Result<File, Error> {
    // macOS O_NOFOLLOW ensures an existing link cannot redirect the lock.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(0x0100)
        .mode(0o600)
        .open(path)
        .map_err(|_| Error::Settings)?;
    let metadata = lock.metadata().map_err(|_| Error::Settings)?;
    if !metadata.is_file()
        || metadata.uid() != native::uid()
        || metadata.mode() & 0o077 != 0
        || metadata.nlink() != 1
        || !native::no_allow_acl(path)
    {
        return Err(Error::Settings);
    }
    native::lock(lock.as_raw_fd())
        .then_some(lock)
        .ok_or(Error::Busy)
}

pub fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(64 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 64 * 1024 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

pub fn verify_path(path: &Path, private: bool) -> Result<(), Error> {
    if !path.is_absolute() {
        return Err(Error::Permissions);
    }
    let uid = native::uid();
    let mut current = PathBuf::new();
    let mut guarded = false;
    for component in path.components() {
        if !matches!(
            component,
            std::path::Component::RootDir | std::path::Component::Normal(_)
        ) {
            return Err(Error::Permissions);
        }
        current.push(component);
        let metadata = current.symlink_metadata().map_err(|_| Error::Permissions)?;
        let mode = metadata.mode();
        let owner = metadata.uid();
        let sticky_root = metadata.is_dir() && owner == 0 && mode & 0o1000 != 0;
        if (!metadata.is_dir() && !metadata.is_file())
            || (!metadata.is_dir() && metadata.nlink() != 1)
            || (owner != uid && owner != 0)
            || (!guarded && mode & 0o022 != 0 && !sticky_root)
            || !native::no_allow_acl(&current)
        {
            return Err(Error::Permissions);
        }
        guarded |= owner == uid
            && if metadata.is_dir() {
                mode & 0o011 == 0
            } else {
                mode & 0o044 == 0
            };
    }
    if private && !guarded {
        return Err(Error::Permissions);
    }
    Ok(())
}

pub fn verify_tree(path: &Path) -> Result<(), Error> {
    verify_path(path, true)?;
    let mut directories = vec![path.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in directory.read_dir().map_err(|_| Error::Permissions)? {
            let entry = entry.map_err(|_| Error::Permissions)?;
            let metadata = entry
                .path()
                .symlink_metadata()
                .map_err(|_| Error::Permissions)?;
            if metadata.uid() != native::uid() || !native::no_allow_acl(&entry.path()) {
                return Err(Error::Permissions);
            }
            if metadata.is_dir() {
                directories.push(entry.path());
            } else if !metadata.is_file() || metadata.nlink() != 1 {
                return Err(Error::Permissions);
            }
        }
    }
    Ok(())
}
