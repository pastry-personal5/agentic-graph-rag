//! A verified library that accepts imports, with its private file storage.

use super::{
    Connection, Failure, Fault, interrupt, merge,
    native::{self, Password, Transport},
    neo4j::{self, Store},
    settings::{self, LocalState, Saved, Target},
};
use agr_domain::{
    import::Digest,
    library::{Decision, Library, SCHEMA_VERSION},
};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
};

const THUMBNAILS: &str = "thumbnails";
const STAGING: &str = "staging";
const UPGRADE: &str = "upgrade.json";
const QUEUE: &str = "queue.lock";

pub struct Writable {
    target: Target,
    transport: Transport,
    password: Password,
    database_id: String,
    pub library_id: String,
    root: PathBuf,
    pub log: std::sync::Weak<agr_platform::app_log::AppLog>,
    pub places: Option<std::sync::Arc<agr_places::Service>>,
    /// Profile snapshots frozen into new work; `None` when AI is off.
    pub ai: Option<std::sync::Arc<dyn agr_domain::ai::ProfileSnapshots>>,
    pub exchanges: Option<std::sync::Arc<dyn agr_domain::exchanges::Sink>>,
}

impl Connection {
    /// Open the bound library for writing after every P1-M4 check passes.
    pub fn open_writable(&self) -> Result<Writable, Failure> {
        let (writable, library) = self.attach(true)?;
        if library.upgrade_required || writable.upgrade_intent()?.is_some() {
            return Err(Failure::UpgradeRequired);
        }
        for name in [THUMBNAILS, STAGING] {
            settings::private_directory(&writable.root.join(name))?;
        }
        let _ = writable.reconcile_exchange_removals();
        Ok(writable)
    }

    /// Upgrade an earlier library. `backup` is the dump that the owner made with
    /// the service stopped.
    pub fn upgrade(&self, backup: &Path) -> Result<(), Failure> {
        let (writable, _) = self.attach(true)?;
        let _queue = writable.lock_queue()?;
        let _lock = writable.lock_files()?;
        let store = writable.store();
        let id = &writable.library_id;
        if store.identify()? != writable.database_id {
            return Err(Failure::WrongLibrary);
        }
        let upgraded = || {
            store
                .inspect()?
                .decide(Some(id), None)
                .map(|decision| {
                    matches!(decision, Decision::Open(library) if !library.upgrade_required)
                })
                .map_err(Failure::from)
        };
        let intent = writable.upgrade_intent()?;
        // The version can already be published when the reply was lost.
        if !upgraded()? {
            let from = store.inspect()?.check_upgrade(id, intent.is_some())?;
            if intent
                .as_ref()
                .is_some_and(|intent| intent["from"] != from && intent["to"] != from)
            {
                return Err(Failure::Settings);
            }
            let resumed = if let Some(mut intent) = intent {
                if intent["to"] == SCHEMA_VERSION {
                    None
                } else {
                    intent["from"] = json!(from);
                    intent["to"] = json!(SCHEMA_VERSION);
                    Some(intent)
                }
            } else {
                let (digest, bytes) = verify_backup(backup)?;
                Some(json!({
                    "database_id": writable.database_id,
                    "library_id": id,
                    "from": from,
                    "to": SCHEMA_VERSION,
                    "backup_sha256": digest.to_string(),
                    "backup_bytes": bytes,
                }))
            };
            if let Some(intent) = resumed {
                settings::write_private(&writable.root, UPGRADE, intent.to_string().as_bytes())
                    .map_err(|_| Failure::Storage)?;
            }
            store.install_upgrade(id)?;
            if from < 4 {
                store.backfill_capture_unknown(id, from)?;
            }
            if from < 5 {
                merge::merge_duplicates(&store, id, from)?;
            }
            if from < 6 {
                store.backfill_viewer_count(id, from)?;
            }
            if from < 12 {
                store.backfill_place_input(id, from)?;
            }
            if from < 19 {
                store.backfill_labels(id, from)?;
            }
            store.publish_upgrade(id, from)?;
            interrupt(Fault::SchemaPublished)?;
            if !upgraded()? {
                return Err(Failure::RequiredIndex);
            }
        }
        // The vector index is optional. Its failure must leave the upgraded library usable.
        let _ = store.ensure_photo_vector_index(false);
        match fs::remove_file(writable.root.join(UPGRADE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(Failure::Storage),
            _ => Ok(()),
        }
    }

    pub(super) fn attach(&self, create_storage: bool) -> Result<(Writable, Library), Failure> {
        let local = LocalState::open(&self.directory)?;
        let (target, password) = settings::configured(&self.config)?;
        let Saved::Bound(binding) = local.saved()? else {
            return Err(Failure::WrongLibrary);
        };
        if binding.endpoint != target.endpoint() || binding.database != target.database {
            return Err(Failure::WrongLibrary);
        }
        let transport = Transport::connect(&target)?;
        neo4j::verify_authentication(&target, &transport)?;
        let store = Store::new(&target, &transport, &password);
        if store.identify()? != binding.database_id {
            return Err(Failure::WrongLibrary);
        }
        let Decision::Open(library) = store.inspect()?.decide(Some(&binding.library_id), None)?
        else {
            return Err(Failure::WrongLibrary);
        };
        let libraries = self.libraries.as_ref().ok_or(Failure::Storage)?;
        let root = libraries.join(&binding.library_id);
        if create_storage {
            settings::private_directory(libraries)?;
            settings::private_directory(&root)?;
        }
        Ok((
            Writable {
                target,
                transport,
                password,
                database_id: binding.database_id,
                library_id: binding.library_id,
                root,
                ai: None,
                exchanges: self.exchanges.clone(),
                places: None,
                log: std::sync::Weak::new(),
            },
            library,
        ))
    }
}

/// Check that the dump is private and looks like one from `neo4j-admin`. Only
/// the owner can confirm that it came from this library.
fn verify_backup(path: &Path) -> Result<(Digest, u64), Failure> {
    let required = |_| Failure::BackupRequired;
    settings::verify_path(path, true).map_err(required)?;
    let mut file = File::open(path).map_err(|_| Failure::BackupRequired)?;
    let mut magic = [0; 4];
    file.read_exact(&mut magic)
        .map_err(|_| Failure::BackupRequired)?;
    if !matches!(&magic, b"DZV1" | b"DGV1") {
        return Err(Failure::BackupRequired);
    }
    let mut hasher = Sha256::new_with_prefix(magic);
    let mut buffer = vec![0; 1 << 20];
    let mut bytes = 4;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| Failure::BackupRequired)?;
        if read == 0 {
            return Ok((Digest(hasher.finalize().into()), bytes));
        }
        hasher.update(&buffer[..read]);
        bytes += read as u64;
    }
}

impl Writable {
    /// The folder where Neo4j keeps this library's database.
    pub(super) fn database_folder(&self) -> PathBuf {
        self.target
            .data
            .join("databases")
            .join(&self.target.database)
    }

    pub(super) fn store(&self) -> Store<'_> {
        Store::new(&self.target, &self.transport, &self.password)
    }

    /// Become the only process that runs this library's jobs. Hold the file for
    /// as long as the library is open for jobs.
    pub fn lock_queue(&self) -> Result<File, Failure> {
        settings::lock_file(&self.root.join(QUEUE)).map_err(|reason| match reason {
            agr_platform::Error::Busy => Failure::InUse,
            other => other.into(),
        })
    }

    pub fn lock_playback(&self) -> Result<File, Failure> {
        Ok(settings::lock_file(
            &self.root.join("update-playback.lock"),
        )?)
    }

    pub fn check_update_writer(&self) -> Result<(), Failure> {
        self.lock_files().map(drop)
    }

    /// Take this before the graph lock whenever both are needed.
    pub(crate) fn lock_files(&self) -> Result<File, Failure> {
        self.target.lock_library()
    }

    pub(super) fn upgrade_intent(&self) -> Result<Option<Value>, Failure> {
        let intent = settings::document(&self.root.join(UPGRADE))?;
        let matches = intent.as_ref().is_none_or(|intent| {
            intent["database_id"] == self.database_id
                && intent["library_id"] == self.library_id
                // Earlier app versions recorded upgrades to 3 and 4.
                && intent["to"].as_u64().is_some_and(|to| {
                    (3..=SCHEMA_VERSION).contains(&to)
                        && intent["from"].as_u64().is_some_and(|from| (1..to).contains(&from))
                })
        });
        matches.then_some(intent).ok_or(Failure::Settings)
    }

    pub fn browse_assets(&self) -> &Path {
        &self.root
    }

    pub(super) fn database_id(&self) -> &str {
        &self.database_id
    }

    pub fn stage(&self, extension: &str) -> Result<Staged, Failure> {
        stage(&self.root, extension)
    }

    /// Remove files left by a stopped process. Active files stay locked.
    pub(super) fn clean_staging(&self) -> Result<(), Failure> {
        for path in files(&self.root.join(STAGING))? {
            let file = File::open(&path).map_err(|_| Failure::Storage)?;
            if native::lock(file.as_raw_fd()) {
                fs::remove_file(path).map_err(|_| Failure::Storage)?;
            }
        }
        Ok(())
    }

    /// Where a thumbnail lives relative to the library's private root. The name
    /// is its content digest, so a retry finds the same file.
    pub fn thumbnail_reference(digest: &str) -> String {
        format!("{THUMBNAILS}/{}/{digest}.jpg", &digest[..2])
    }

    /// Persist a thumbnail before the graph refers to it. Hold the file lock.
    pub(crate) fn publish_thumbnail(&self, digest: &str, jpeg: &[u8]) -> Result<(), Failure> {
        if self.thumbnail_intact(digest) {
            return Ok(());
        }
        let reference = self.root.join(Self::thumbnail_reference(digest));
        let directory = reference.parent().ok_or(Failure::Storage)?;
        if !directory.exists() {
            settings::private_directory(directory)?;
            File::open(self.root.join(THUMBNAILS))
                .and_then(|parent| parent.sync_all())
                .map_err(|_| Failure::Storage)?;
        }
        settings::write_private(directory, &format!("{digest}.jpg"), jpeg)
            .map_err(|_| Failure::Storage)
    }

    pub fn thumbnail_intact(&self, digest: &str) -> bool {
        let path = self.root.join(Self::thumbnail_reference(digest));
        settings::private_file(&path)
            && fs::read(path).is_ok_and(|bytes| Digest::of(&bytes).to_string() == digest)
    }

    /// The caller holds the file lock and has checked for surviving references.
    pub(super) fn unlink_thumbnail(&self, digest: &str) -> Result<(), Failure> {
        if digest.len() != 64 || !lower_hex(digest) {
            return Err(Failure::Protocol);
        }
        match fs::remove_file(self.root.join(Self::thumbnail_reference(digest))) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(Failure::Storage),
        }
    }

    /// Delete thumbnails that no committed record uses. Hold the file lock, and
    /// read `referenced` behind the graph lock.
    pub(super) fn remove_orphans(&self, referenced: &HashSet<String>) -> Result<(), Failure> {
        let root = self.root.join(THUMBNAILS);
        for entry in fs::read_dir(&root).map_err(|_| Failure::Storage)? {
            let entry = entry.map_err(|_| Failure::Storage)?;
            let name = entry.file_name();
            let Some(shard) = name
                .to_str()
                .filter(|name| name.len() == 2 && lower_hex(name))
            else {
                continue;
            };
            if !entry.file_type().map_err(|_| Failure::Storage)?.is_dir() {
                continue;
            }
            for asset in fs::read_dir(entry.path()).map_err(|_| Failure::Storage)? {
                let asset = asset.map_err(|_| Failure::Storage)?;
                let name = asset.file_name();
                let Some(name) = name.to_str() else { continue };
                let orphan = name.strip_suffix(".jpg").is_some_and(|digest| {
                    digest.len() == 64
                        && digest.starts_with(shard)
                        && lower_hex(digest)
                        && !referenced.contains(digest)
                });
                if (orphan || settings::is_private_write_temp(name))
                    && asset.file_type().map_err(|_| Failure::Storage)?.is_file()
                {
                    fs::remove_file(asset.path()).map_err(|_| Failure::Storage)?;
                }
            }
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

fn lower_hex(text: &str) -> bool {
    text.bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn files(directory: &Path) -> Result<Vec<PathBuf>, Failure> {
    fs::read_dir(directory)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        })
        .map_err(|_| Failure::Storage)
}

/// Create a private temporary file in a library's folder. Its lock marks it as
/// active.
pub fn stage(root: &Path, extension: &str) -> Result<Staged, Failure> {
    let path = root
        .join(STAGING)
        .join(format!("{}.{extension}", native::new_id()?));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| Failure::Storage)?;
    let staged = Staged { file, path };
    native::lock(staged.file.as_raw_fd())
        .then_some(staged)
        .ok_or(Failure::Storage)
}

/// A private temporary file that is removed when dropped.
pub struct Staged {
    file: File,
    path: PathBuf,
}

impl Staged {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Give the file the extension its reader expects.
    pub fn rename(&mut self, extension: &str) -> Result<(), Failure> {
        let path = self.path.with_extension(extension);
        fs::rename(&self.path, &path).map_err(|_| Failure::Storage)?;
        self.path = path;
        Ok(())
    }
}

impl Write for Staged {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
