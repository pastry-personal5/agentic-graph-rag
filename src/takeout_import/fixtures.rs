//! Synthetic exports for tests.

use flate2::{Compression, write::GzEncoder};
use std::{
    fs,
    io::{Cursor, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use zip::{ZipWriter, write::SimpleFileOptions};

pub const OFFSET_JPEG: &[u8] = include_bytes!("../../tests/fixtures/offset.jpg");
pub const LOCAL_HEIC: &[u8] = include_bytes!("../../tests/fixtures/local.heic");
pub const CLIP_MP4: &[u8] = include_bytes!("../../tests/fixtures/clip.mp4");
pub const CLIP_MOV: &[u8] = include_bytes!("../../tests/fixtures/clip.mov");
pub const KOREAN: &str = "Takeout/Google 포토";
pub const ENGLISH: &str = "Takeout/Google Photos";

pub struct TempDirectory(pub PathBuf);

impl TempDirectory {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "agr-takeout-{}-{}",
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

/// A clip with a valid description and destroyed frames.
pub fn broken_video() -> Vec<u8> {
    let mut bytes = CLIP_MP4.to_vec();
    let start = bytes.windows(4).position(|name| name == b"mdat").unwrap();
    // AVAssetWriter stores the size in 64 bits after the name.
    let size = u64::from_be_bytes(bytes[start + 4..start + 12].try_into().unwrap()) as usize;
    bytes[start + 12..start - 4 + size].fill(0);
    bytes
}

/// A decodable JPEG whose bytes differ for each number.
pub fn jpeg(number: u64) -> Vec<u8> {
    let mut bytes = OFFSET_JPEG.to_vec();
    bytes.extend(number.to_be_bytes());
    bytes
}

pub fn sidecar(title: &str, seconds: i64, extra: &str) -> Vec<u8> {
    format!(
        r#"{{"title":"{title}","photoTakenTime":{{"timestamp":"{seconds}","formatted":"-"}}{extra}}}"#
    )
    .into_bytes()
}

pub type Files = Vec<(String, Vec<u8>)>;

pub fn file(files: &mut Files, path: String, bytes: Vec<u8>) {
    files.push((path, bytes));
}

/// Media with its standard sidecar. The time matches `offset.jpg`.
pub fn pair(files: &mut Files, directory: &str, name: &str, bytes: Vec<u8>) {
    file(files, format!("{directory}/{name}"), bytes);
    file(
        files,
        format!("{directory}/{name}.supplemental-metadata.json"),
        sidecar(name, 1_777_863_600, ""),
    );
}

pub fn write_folder(root: &Path, files: &Files) {
    for (path, bytes) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

pub fn write_zip(path: &Path, files: &Files) {
    let mut writer = ZipWriter::new(Cursor::new(vec![]));
    for (name, bytes) in files {
        writer
            .start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    fs::write(path, writer.finish().unwrap().into_inner()).unwrap();
}

pub fn tar_header(size: usize, kind: tar::EntryType) -> tar::Header {
    let mut header = tar::Header::new_gnu();
    header.set_size(size as u64);
    header.set_mode(0o644);
    header.set_entry_type(kind);
    header
}

pub fn tar_bytes(files: &Files) -> Vec<u8> {
    let mut builder = tar::Builder::new(vec![]);
    for (name, bytes) in files {
        let mut header = tar_header(bytes.len(), tar::EntryType::Regular);
        builder
            .append_data(&mut header, name, bytes.as_slice())
            .unwrap();
    }
    builder.into_inner().unwrap()
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(vec![], Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

pub fn write_tgz(path: &Path, files: &Files) {
    fs::write(path, gzip(&tar_bytes(files))).unwrap();
}
