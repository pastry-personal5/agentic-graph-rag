//! Synthetic exports for tests.

use flate2::{Compression, write::GzEncoder};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};
use zip::{ZipWriter, write::SimpleFileOptions};

pub use agr_platform::testing::{
    CLIP_MOV, CLIP_MP4, LOCAL_HEIC, OFFSET_JPEG, TempDirectory, broken_video,
};
pub const KOREAN: &str = "Takeout/Google 포토";
pub const ENGLISH: &str = "Takeout/Google Photos";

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
