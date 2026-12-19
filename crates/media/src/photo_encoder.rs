//! Local DINOv2 inference with one lazily loaded Core ML model.

use agr_domain::{
    import::Digest,
    media::THUMBNAIL_BYTES,
    similarity::{ARTIFACT_DIGEST, DIMENSIONS, Embedding, EncodeError, PhotoEncoder},
};
use std::{
    ffi::{CString, c_char, c_int, c_void},
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    ptr::NonNull,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

const PACKAGE_FILES: [(&str, usize); 3] = [
    ("Data/com.apple.CoreML/model.mlmodel", 131_238),
    ("Data/com.apple.CoreML/weights/weight.bin", 43_271_872),
    ("Manifest.json", 617),
];

unsafe extern "C" {
    fn agr_photo_encoder_open(package: *const c_char) -> *mut c_void;
    fn agr_photo_encoder_close(model: *mut c_void);
    fn agr_photo_encoder_run(
        model: *mut c_void,
        jpeg: *const u8,
        len: usize,
        buffer: *mut f32,
    ) -> c_int;
}

pub struct Dinov2 {
    package: PathBuf,
    model: Mutex<Option<Model>>,
}

impl Dinov2 {
    pub fn new(package: PathBuf) -> Self {
        Self {
            package,
            model: Mutex::new(None),
        }
    }
}

impl PhotoEncoder for Dinov2 {
    fn prepare(&self) -> Result<(), EncodeError> {
        let mut model = self
            .model
            .lock()
            .map_err(|_| EncodeError::ModelUnavailable)?;
        if model.is_none() {
            *model = Some(Model::open(&self.package).ok_or(EncodeError::ModelUnavailable)?);
        }
        Ok(())
    }

    fn encode(&self, thumbnail: &[u8]) -> Result<Embedding, EncodeError> {
        if thumbnail.is_empty() || thumbnail.len() > THUMBNAIL_BYTES {
            return Err(EncodeError::InvalidThumbnail);
        }
        self.prepare()?;
        let model = self
            .model
            .lock()
            .map_err(|_| EncodeError::ModelUnavailable)?;
        let model = model.as_ref().ok_or(EncodeError::ModelUnavailable)?;
        let mut values = [0.0; DIMENSIONS];
        // The model stays live under the mutex and both buffers cover their full
        // native input and output ranges.
        let result = unsafe {
            agr_photo_encoder_run(
                model.0.as_ptr(),
                thumbnail.as_ptr(),
                thumbnail.len(),
                values.as_mut_ptr(),
            )
        };
        match result {
            0 => Embedding::normalize(values).ok_or(EncodeError::Inference),
            1 => Err(EncodeError::InvalidThumbnail),
            _ => Err(EncodeError::Inference),
        }
    }
}

struct Model(NonNull<c_void>);

// The native model is opened once and every access is serialized by Dinov2.
unsafe impl Send for Model {}

impl Model {
    fn open(source: &Path) -> Option<Self> {
        let staging = Staging::new()?;
        let package = staging.0.join("dinov2.mlpackage");
        copy_verified_package(source, &package).ok()?;
        let path = CString::new(package.as_os_str().as_bytes()).ok()?;
        NonNull::new(unsafe { agr_photo_encoder_open(path.as_ptr()) }).map(Self)
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // Model owns the single native handle.
        unsafe { agr_photo_encoder_close(self.0.as_ptr()) };
    }
}

/// Compile a private copy containing precisely the authenticated package
/// files, so compilation cannot see source changes or extra files.
fn copy_verified_package(source: &Path, destination: &Path) -> std::io::Result<()> {
    let mut manifest = Vec::new();
    for (relative, size) in PACKAGE_FILES {
        let mut bytes = Vec::with_capacity(size);
        let source = source.join(relative);
        File::options()
            .read(true)
            .custom_flags(0x0100)
            .open(&source)?
            .take(size as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() != size {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        manifest.extend(relative.as_bytes());
        manifest.push(0);
        manifest.extend(Digest::of(&bytes).0);
        let output = destination.join(relative);
        fs::create_dir_all(output.parent().expect("package file has a parent"))?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(output)?
            .write_all(&bytes)?;
    }
    if Digest::of(&manifest).to_string() != ARTIFACT_DIGEST {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

struct Staging(PathBuf);

impl Staging {
    fn new() -> Option<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir();
        for _ in 0..32 {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("agr-photo-encoder-{}-{serial}", std::process::id()));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Some(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        None
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
