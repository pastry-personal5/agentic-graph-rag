//! Reads one Takeout export from archives or an extracted folder. The first pass
//! records a digest for everything it accepts. Later reads must match it.

use super::media::composed;
use agentic_graph_rag_core::{
    import::{
        Account, Digest, Hasher, INVENTORY_VERSION, Interruption, Issue, Observation, PartName,
        Problem, Sidecar, associate, check_parts, fingerprint, parse_sidecar,
    },
    jobs::{self, Cancel},
};
use flate2::read::MultiGzDecoder;
use sha2::{Digest as _, Sha256};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use zip::{
    read::{Config, OwnedZipFileEntry, ZipReadOptions},
    unstable::read::ZipIterable,
};

const TAKEOUT: &str = "Takeout";
const MANIFEST: &str = "archive_browser.html";
/// The Google Photos directory in English and Korean exports. Korean may be
/// decomposed when the folder came through another file system.
const SERVICES: [&str; 3] = [
    "Google Photos",
    "Google 포토",
    "Google \u{1111}\u{1169}\u{1110}\u{1169}",
];
/// The owner chose to leave Trash and the Locked Folder out of imports.
const SKIPPED: [(&str, Issue); 6] = [
    ("Trash", Issue::TrashSkipped),
    ("휴지통", Issue::TrashSkipped),
    (
        "\u{1112}\u{1172}\u{110c}\u{1175}\u{1110}\u{1169}\u{11bc}",
        Issue::TrashSkipped,
    ),
    ("Locked Folder", Issue::LockedFolderSkipped),
    ("잠긴 폴더", Issue::LockedFolderSkipped),
    (
        "\u{110c}\u{1161}\u{11b7}\u{1100}\u{1175}\u{11ab} \u{1111}\u{1169}\u{11af}\u{1103}\u{1165}",
        Issue::LockedFolderSkipped,
    ),
];

#[derive(Clone, Debug)]
pub enum Selection {
    Folder(PathBuf),
    Archives(Vec<PathBuf>),
}

impl From<&jobs::Selection> for Selection {
    fn from(selection: &jobs::Selection) -> Self {
        match selection {
            jobs::Selection::Folder(path) => Self::Folder(path.into()),
            jobs::Selection::Archives(paths) => {
                Self::Archives(paths.iter().map(PathBuf::from).collect())
            }
        }
    }
}

/// Turn the owner's choice into one export, or say why it cannot be one.
pub fn choose(paths: Vec<String>) -> Result<jobs::Selection, Interruption> {
    let folders = paths.iter().filter(|path| Path::new(path).is_dir()).count();
    let selection = match (folders, paths.len()) {
        (0, _) => jobs::Selection::Archives(paths),
        (1, 1) => jobs::Selection::Folder(paths.into_iter().next().unwrap_or_default()),
        _ => return Err(Interruption::MixedExport),
    };
    check(&Selection::from(&selection))?;
    Ok(selection)
}

/// Check a selection without hashing it. The job verifies the rest.
pub fn check(selection: &Selection) -> Result<(), Interruption> {
    match selection {
        Selection::Folder(root) => service_parent(root).map(|_| ()),
        Selection::Archives(paths) => open_parts(paths, &Limits::default()).map(|_| ()),
    }
}

/// Open the parts of one export and return their archive kind.
fn open_parts(
    paths: &[PathBuf],
    limits: &Limits,
) -> Result<(&'static str, Vec<File>), Interruption> {
    if paths.is_empty() || paths.len() > limits.parts {
        return Err(Interruption::LimitExceeded);
    }
    let names: Vec<_> = paths
        .iter()
        .map(|path| PartName::parse(path.file_name()?.to_str()?))
        .collect();
    check_parts(&names)?;
    let mut parts = vec![];
    let mut identities = HashSet::new();
    let mut kinds = HashSet::new();
    let mut total = 0;
    for path in paths {
        let file = open_regular(path)?;
        let metadata = file
            .metadata()
            .map_err(|_| Interruption::SourceUnavailable)?;
        if !identities.insert((metadata.dev(), metadata.ino())) {
            return Err(Interruption::RepeatedPart);
        }
        total += metadata.len();
        if total > limits.source_bytes {
            return Err(Interruption::LimitExceeded);
        }
        let mut magic = [0; 4];
        let read = file
            .read_at(&mut magic, 0)
            .map_err(|_| Interruption::SourceUnavailable)?;
        kinds.insert(match &magic[..read] {
            [0x1f, 0x8b, ..] => "tgz",
            b"PK\x03\x04" | b"PK\x05\x06" => "zip",
            _ => return Err(Interruption::UnsupportedSource),
        });
        parts.push(file);
    }
    if kinds.len() != 1 {
        return Err(Interruption::MixedExport);
    }
    Ok((kinds.into_iter().next().unwrap_or_default(), parts))
}

#[derive(Clone, Debug)]
pub struct Limits {
    pub parts: usize,
    pub entries: usize,
    pub source_bytes: u64,
    pub expanded_bytes: u64,
    pub path_bytes: usize,
    pub depth: usize,
    pub media_bytes: u64,
    pub sidecar_bytes: u64,
    pub inventory_bytes: usize,
    /// Ends any read soon after the job leaves Running.
    pub cancel: Cancel,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            parts: 128,
            entries: 1_000_000,
            source_bytes: 4 << 40,
            expanded_bytes: 4 << 40,
            path_bytes: 1024,
            depth: 16,
            media_bytes: 4 << 30,
            sidecar_bytes: 256 << 10,
            inventory_bytes: 512 << 20,
            cancel: Cancel::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AttachedSidecar {
    pub locator: String,
    pub digest: Digest,
    pub title: String,
    pub viewer_item: Option<String>,
    pub observation: Observation,
}

#[derive(Clone, Debug)]
pub enum Item {
    Media {
        digest: Digest,
        sidecar: Option<Box<AttachedSidecar>>,
        issues: Vec<Issue>,
    },
    /// A media entry that counts as skipped.
    Rejected(Issue),
    /// An issue that belongs to no media entry.
    Notice(Issue),
}

/// One position in the work order.
#[derive(Clone, Debug)]
pub struct Work {
    pub locator: String,
    pub path: String,
    pub bytes: u64,
    pub item: Item,
    part: usize,
    ordinal: u64,
}

impl Work {
    /// Identifies verified work independently of decoder results.
    pub fn identify(&self, hasher: Hasher) -> Hasher {
        let hasher = hasher.field(self.locator.as_bytes());
        match &self.item {
            Item::Media {
                digest,
                sidecar,
                issues,
            } => issues.iter().fold(
                hasher.field(&digest.0).field(
                    sidecar
                        .as_ref()
                        .map_or(&[] as &[u8], |sidecar| &sidecar.digest.0),
                ),
                |hasher, issue| hasher.field(issue.code().as_bytes()),
            ),
            Item::Rejected(issue) => hasher.field(b"rejected").field(issue.code().as_bytes()),
            Item::Notice(issue) => hasher.field(b"notice").field(issue.code().as_bytes()),
        }
    }
}

pub struct Source {
    pub kind: &'static str,
    pub fingerprint: Digest,
    pub work: Vec<Work>,
    /// Bytes charged to the inventory budget.
    #[cfg(test)]
    pub inventory_bytes: usize,
    /// Times a TGZ part was decompressed from its start.
    pub tar_scans: u64,
    exporter: Option<String>,
    selection: Selection,
    limits: Limits,
    version: u64,
    reader: Reader,
}

enum Reader {
    Folder(PathBuf),
    Zip(Vec<(BlockFile, Vec<OwnedZipFileEntry>)>),
    Tgz {
        parts: Vec<BlockFile>,
        current: Option<(usize, Box<TarStream>)>,
    },
}

impl Source {
    /// Verify the selection and build its inventory. Nothing is written.
    pub fn open(selection: Selection, limits: Limits) -> Result<Self, Interruption> {
        Self::open_version(selection, limits, INVENTORY_VERSION)
    }

    pub(super) fn open_version(
        selection: Selection,
        limits: Limits,
        version: u64,
    ) -> Result<Self, Interruption> {
        if !matches!(version, 2 | INVENTORY_VERSION) {
            return Err(Interruption::UnsupportedInventory);
        }
        let cancel = limits.cancel.clone();
        let source = Self::inventory(selection, limits, version);
        // A canceled read looks like a source fault, so this comes first.
        if cancel.is_set() {
            return Err(Interruption::NotRunning);
        }
        source
    }

    fn inventory(selection: Selection, limits: Limits, version: u64) -> Result<Self, Interruption> {
        match &selection {
            Selection::Folder(root) => {
                let base = service_parent(root)?;
                let mut builder = Builder::new(&limits, version);
                builder.folder(&base)?;
                let mut files = std::mem::take(&mut builder.files);
                let fingerprint = fingerprint("folder", &mut files);
                builder.finish("folder", fingerprint, selection, 0, Reader::Folder(base))
            }
            Selection::Archives(paths) => Self::archives(paths.clone(), selection, limits, version),
        }
    }

    fn archives(
        paths: Vec<PathBuf>,
        selection: Selection,
        limits: Limits,
        version: u64,
    ) -> Result<Self, Interruption> {
        let (kind, files) = open_parts(&paths, &limits)?;
        let mut parts = files
            .into_iter()
            .map(|file| BlockFile::scan(file, &limits.cancel))
            .collect::<Result<Vec<_>, _>>()?;
        // Selection order and paths do not matter after this.
        parts.sort_by_key(|(digest, _)| *digest);
        let fingerprint = fingerprint(
            kind,
            &mut parts
                .iter()
                .map(|(digest, _)| (String::new(), *digest))
                .collect::<Vec<_>>(),
        );
        let mut builder = Builder::new(&limits, version);
        for (_, file) in &parts {
            builder.charge(file.blocks.len() * size_of::<Digest>())?;
        }
        let mut occurrence = 0;
        let mut zips = vec![];
        let mut files = vec![];
        let mut previous = None;
        for (index, (digest, file)) in parts.into_iter().enumerate() {
            occurrence = if previous == Some(digest) {
                occurrence + 1
            } else {
                0
            };
            previous = Some(digest);
            let part = Part {
                index,
                prefix: format!("{digest}/{occurrence}"),
            };
            if kind == "zip" {
                let entries = builder.zip(&part, &file)?;
                zips.push((file, entries));
            } else {
                builder.tar(&part, &file)?;
                files.push(file);
            }
        }
        if !builder.found_service {
            return Err(Interruption::UnsupportedSource);
        }
        let scans = files.len() as u64;
        let reader = if kind == "zip" {
            Reader::Zip(zips)
        } else {
            Reader::Tgz {
                parts: files,
                current: None,
            }
        };
        builder.finish(kind, fingerprint, selection, scans, reader)
    }

    pub fn check_exporter(&self, account: &Account) -> Result<(), Interruption> {
        account.check_exporter(self.exporter.as_deref())
    }

    pub fn canceled(&self) -> bool {
        self.limits.cancel.is_set()
    }

    /// Copy the media at a work position. Success means the copied bytes match
    /// the inventory. TGZ positions must be requested in order.
    pub fn copy_media(
        &mut self,
        position: usize,
        destination: &mut impl Write,
    ) -> Result<(), CopyError> {
        let result = self.copy_verified(position, destination);
        if self.canceled() {
            return Err(Interruption::NotRunning.into());
        }
        result
    }

    fn copy_verified(
        &mut self,
        position: usize,
        destination: &mut impl Write,
    ) -> Result<(), CopyError> {
        let work = &self.work[position];
        let Item::Media { digest, .. } = &work.item else {
            return Err(CopyError::Source(Interruption::SourceChanged));
        };
        let (expected, bytes) = (*digest, work.bytes);
        let mut copy = |reader: &mut dyn Read, failed: &dyn Fn() -> Interruption| {
            // One extra byte shows a source that grew.
            match hash(&mut reader.take(bytes + 1), destination) {
                Ok((found, _)) if found == expected => Ok(()),
                Ok(_) => Err(CopyError::Source(Interruption::SourceChanged)),
                Err(HashError::Read) => Err(CopyError::Source(failed())),
                Err(HashError::Write) => Err(CopyError::Destination),
            }
        };
        match &mut self.reader {
            Reader::Folder(base) => {
                let mut file = Stoppable(
                    open_inside(base, &work.path).map_err(CopyError::Source)?,
                    &self.limits.cancel,
                );
                copy(&mut file, &|| Interruption::SourceUnavailable)
            }
            Reader::Zip(parts) => {
                let (file, entries) = &mut parts[work.part];
                let state = file.state.clone();
                let mut body = file.clone();
                let mut entry = entries[work.ordinal as usize]
                    .as_ref()
                    .with_reader(&mut body, ZipReadOptions::new())
                    .map_err(|_| CopyError::Source(state.fault()))?;
                copy(&mut entry, &|| state.fault())
            }
            Reader::Tgz { parts, current } => {
                let behind = current
                    .as_ref()
                    .is_none_or(|(part, stream)| *part != work.part || stream.next > work.ordinal);
                if behind {
                    self.tar_scans += 1;
                    *current = Some((
                        work.part,
                        Box::new(TarStream::new(
                            parts[work.part].clone(),
                            self.limits.clone(),
                        )),
                    ));
                }
                let state = parts[work.part].state.clone();
                let (_, stream) = current.as_mut().ok_or(Interruption::SourceDamaged)?;
                while stream.next <= work.ordinal {
                    stream.advance()?.ok_or(Interruption::SourceChanged)?;
                }
                copy(stream, &|| state.fault())
            }
        }
    }

    /// Read the whole selection again and compare it with the inventory.
    pub fn verify_unchanged(&self) -> Result<(), Interruption> {
        let found = match &self.selection {
            Selection::Folder(_) => {
                Self::open_version(self.selection.clone(), self.limits.clone(), self.version)?
                    .fingerprint
            }
            Selection::Archives(paths) => {
                let mut digests = vec![];
                for path in paths {
                    let (digest, _) = BlockFile::scan(open_regular(path)?, &self.limits.cancel)?;
                    digests.push((String::new(), digest));
                }
                fingerprint(self.kind, &mut digests)
            }
        };
        if self.canceled() {
            return Err(Interruption::NotRunning);
        }
        (found == self.fingerprint)
            .then_some(())
            .ok_or(Interruption::SourceChanged)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CopyError {
    Source(Interruption),
    Destination,
}

impl From<Interruption> for CopyError {
    fn from(reason: Interruption) -> Self {
        Self::Source(reason)
    }
}

/// Open a selected file. A pipe or device must not block or be read.
fn open_regular(path: &Path) -> Result<File, Interruption> {
    const O_NONBLOCK: i32 = 0x4;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
        .map_err(|_| Interruption::SourceUnavailable)?;
    file.metadata()
        .is_ok_and(|metadata| metadata.is_file())
        .then_some(file)
        .ok_or(Interruption::UnsupportedSource)
}

/// Open a file below the canonical base without following any link.
fn open_inside(base: &Path, path: &str) -> Result<File, Interruption> {
    const O_NONBLOCK: i32 = 0x4;
    // Darwin rejects the open when any component of the path is a link.
    const O_NOFOLLOW_ANY: i32 = 0x2000_0000;
    let relative = path
        .strip_prefix("Takeout/")
        .ok_or(Interruption::SourceChanged)?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK | O_NOFOLLOW_ANY)
        .open(base.join(relative))
        .map_err(|error| match error.raw_os_error() {
            // ENOTDIR and ELOOP mean that something replaced the inventoried path.
            Some(20 | 62) => Interruption::SourceChanged,
            _ => Interruption::SourceUnavailable,
        })?;
    file.metadata()
        .is_ok_and(|metadata| metadata.is_file())
        .then_some(file)
        .ok_or(Interruption::SourceChanged)
}

/// Find the directory that holds the Google Photos directory.
fn service_parent(root: &Path) -> Result<PathBuf, Interruption> {
    let root = root
        .canonicalize()
        .map_err(|_| Interruption::SourceUnavailable)?;
    let real_directory =
        |path: &Path| fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir());
    let nested = root.join(TAKEOUT);
    let candidates = if real_directory(&nested) {
        vec![nested, root]
    } else {
        vec![root]
    };
    candidates
        .into_iter()
        .find(|base| {
            SERVICES
                .iter()
                .any(|service| real_directory(&base.join(service)))
        })
        .ok_or(Interruption::UnsupportedSource)
}

/// A file whose reads fail once the job is canceled.
struct Stoppable<'a>(File, &'a Cancel);

impl Read for Stoppable<'_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.1.is_set() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.0.read(output)
    }
}

enum HashError {
    Read,
    Write,
}

fn hash(reader: &mut dyn Read, destination: &mut dyn Write) -> Result<(Digest, u64), HashError> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 128 << 10];
    let mut total = 0;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => return Ok((Digest(hasher.finalize().into()), total)),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(HashError::Read),
        };
        hasher.update(&buffer[..read]);
        total += read as u64;
        destination
            .write_all(&buffer[..read])
            .map_err(|_| HashError::Write)?;
    }
}

/// Why reads from a part failed. Archive readers hide the original error.
#[derive(Clone, Default)]
struct PartState {
    changed: Arc<AtomicBool>,
    unavailable: Arc<AtomicBool>,
}

impl PartState {
    fn fault(&self) -> Interruption {
        if self.changed.load(Ordering::Relaxed) {
            Interruption::SourceChanged
        } else if self.unavailable.load(Ordering::Relaxed) {
            Interruption::SourceUnavailable
        } else {
            Interruption::SourceDamaged
        }
    }
}

const BLOCK: usize = 1 << 20;

/// A raw archive part whose blocks are checked against its first full read.
/// Each clone has its own position.
#[derive(Clone)]
struct BlockFile {
    file: Arc<File>,
    length: u64,
    blocks: Arc<[Digest]>,
    state: PartState,
    position: u64,
    loaded: Option<usize>,
    buffer: Vec<u8>,
    cancel: Cancel,
}

impl BlockFile {
    fn scan(file: File, cancel: &Cancel) -> Result<(Digest, Self), Interruption> {
        let mut whole = Sha256::new();
        let mut blocks = vec![];
        let mut buffer = vec![0; BLOCK];
        let mut length = 0;
        loop {
            if cancel.is_set() {
                return Err(Interruption::NotRunning);
            }
            let read = read_block(&file, &mut buffer, length)
                .map_err(|_| Interruption::SourceUnavailable)?;
            if read == 0 {
                break;
            }
            whole.update(&buffer[..read]);
            blocks.push(Digest::of(&buffer[..read]));
            length += read as u64;
            if read < BLOCK {
                break;
            }
        }
        Ok((
            Digest(whole.finalize().into()),
            Self {
                file: Arc::new(file),
                length,
                blocks: blocks.into(),
                state: PartState::default(),
                position: 0,
                loaded: None,
                buffer: vec![],
                cancel: cancel.clone(),
            },
        ))
    }
}

fn read_block(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read_at(&mut buffer[filled..], offset + filled as u64) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

impl Read for BlockFile {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.length {
            return Ok(0);
        }
        let block = (self.position / BLOCK as u64) as usize;
        if self.loaded != Some(block) {
            if self.cancel.is_set() {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            self.loaded = None;
            self.buffer.resize(BLOCK, 0);
            let read = read_block(&self.file, &mut self.buffer, (block * BLOCK) as u64)
                .inspect_err(|_| self.state.unavailable.store(true, Ordering::Relaxed))?;
            self.buffer.truncate(read);
            if Digest::of(&self.buffer) != self.blocks[block] {
                self.state.changed.store(true, Ordering::Relaxed);
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.loaded = Some(block);
        }
        let start = (self.position % BLOCK as u64) as usize;
        let count = output.len().min(self.buffer.len() - start);
        output[..count].copy_from_slice(&self.buffer[start..start + count]);
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for BlockFile {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let position = match target {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.length.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryKind {
    File,
    Directory,
    Special,
}

/// A sequential TAR reader that survives between batches. It bounds extended
/// headers, which the `tar` crate's iterator reads whole.
struct TarStream {
    input: MultiGzDecoder<BlockFile>,
    state: PartState,
    limits: Limits,
    /// Ordinal of the entry that `advance` returns next.
    next: u64,
    remaining: u64,
    padding: u64,
    expanded: u64,
}

struct TarEntry {
    path: Vec<u8>,
    kind: EntryKind,
}

impl TarStream {
    fn new(file: BlockFile, limits: Limits) -> Self {
        Self {
            state: file.state.clone(),
            input: MultiGzDecoder::new(file),
            limits,
            next: 0,
            remaining: 0,
            padding: 0,
            expanded: 0,
        }
    }

    fn spend(&mut self, bytes: u64) -> Result<(), Interruption> {
        self.expanded = self.expanded.saturating_add(bytes);
        (self.expanded <= self.limits.expanded_bytes)
            .then_some(())
            .ok_or(Interruption::LimitExceeded)
    }

    fn skip(&mut self, bytes: u64) -> Result<(), Interruption> {
        match io::copy(&mut (&mut self.input).take(bytes), &mut io::sink()) {
            Ok(read) if read == bytes => Ok(()),
            _ => Err(self.state.fault()),
        }
    }

    /// Read the next block, or `None` at the end of the decompressed stream.
    fn header(&mut self) -> Result<Option<tar::Header>, Interruption> {
        let mut block = [0; 512];
        let mut filled = 0;
        while filled < block.len() {
            match self.input.read(&mut block[filled..]) {
                Ok(0) if filled == 0 => return Ok(None),
                Ok(0) => return Err(Interruption::SourceDamaged),
                Ok(read) => filled += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(self.state.fault()),
            }
        }
        self.spend(512)?;
        if block == [0; 512] {
            return Ok(None);
        }
        let header = tar::Header::from_byte_slice(&block).clone();
        // The checksum field counts as spaces.
        let sum = block
            .iter()
            .enumerate()
            .map(|(index, byte)| {
                if (148..156).contains(&index) {
                    32
                } else {
                    u32::from(*byte)
                }
            })
            .sum::<u32>();
        (header.cksum().ok() == Some(sum))
            .then_some(Some(header))
            .ok_or(Interruption::SourceDamaged)
    }

    fn advance(&mut self) -> Result<Option<TarEntry>, Interruption> {
        let unread = self.remaining + self.padding;
        (self.remaining, self.padding) = (0, 0);
        self.skip(unread)?;
        let mut long_name = None;
        let mut pax_name = None;
        let mut pax_size = None;
        loop {
            let Some(header) = self.header()? else {
                // Reach the compressed trailer so its checksum is verified.
                let allowed = self.limits.expanded_bytes - self.expanded;
                let drained = io::copy(
                    &mut (&mut self.input).take(allowed.saturating_add(1)),
                    &mut io::sink(),
                )
                .map_err(|_| self.state.fault())?;
                self.spend(drained)?;
                return Ok(None);
            };
            let kind = header.entry_type();
            let mut size = header
                .entry_size()
                .map_err(|_| Interruption::SourceDamaged)?;
            let extension = kind.is_gnu_longname()
                || kind.is_gnu_longlink()
                || kind.is_pax_local_extensions()
                || kind.is_pax_global_extensions();
            if !extension {
                size = pax_size.unwrap_or(size);
            }
            let padding = size.wrapping_neg() % 512;
            self.spend(size.saturating_add(padding))?;
            if extension {
                if size > 64 << 10 {
                    return Err(Interruption::LimitExceeded);
                }
                let mut data = vec![0; size as usize];
                self.input
                    .read_exact(&mut data)
                    .map_err(|_| self.state.fault())?;
                self.skip(padding)?;
                if kind.is_gnu_longname() {
                    while data.last() == Some(&0) {
                        data.pop();
                    }
                    long_name = Some(data);
                } else if kind.is_pax_local_extensions() {
                    for field in tar::PaxExtensions::new(&data) {
                        let field = field.map_err(|_| Interruption::SourceDamaged)?;
                        match field.key_bytes() {
                            b"path" => pax_name = Some(field.value_bytes().to_vec()),
                            b"size" => {
                                pax_size = Some(
                                    field
                                        .value()
                                        .ok()
                                        .and_then(|text| text.parse().ok())
                                        .ok_or(Interruption::SourceDamaged)?,
                                );
                            }
                            _ => {}
                        }
                    }
                }
                continue;
            }
            // Sparse files use extra headers that this reader does not follow.
            if kind.is_gnu_sparse() {
                return Err(Interruption::SourceDamaged);
            }
            self.remaining = size;
            self.padding = padding;
            self.next += 1;
            return Ok(Some(TarEntry {
                path: pax_name
                    .or(long_name)
                    .unwrap_or_else(|| header.path_bytes().into_owned()),
                kind: if kind.is_file() || kind.is_contiguous() {
                    EntryKind::File
                } else if kind.is_dir() {
                    EntryKind::Directory
                } else {
                    EntryKind::Special
                },
            }));
        }
    }
}

impl Read for TarStream {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let count = (output.len() as u64).min(self.remaining) as usize;
        if count == 0 {
            return Ok(0);
        }
        let read = self.input.read(&mut output[..count])?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.remaining -= read as u64;
        Ok(read)
    }
}

struct Part {
    index: usize,
    prefix: String,
}

enum Content {
    Media(Result<Digest, Issue>),
    Sidecar(Digest, Box<Sidecar>),
    Notice(Issue),
}

struct Entry {
    locator: String,
    path: String,
    bytes: u64,
    part: usize,
    ordinal: u64,
    content: Content,
}

struct Builder<'a> {
    limits: &'a Limits,
    version: u64,
    entries: Vec<Entry>,
    /// Folder paths and digests that form the fingerprint.
    files: Vec<(String, Digest)>,
    noticed: HashSet<String>,
    exporter: Option<String>,
    found_service: bool,
    seen: usize,
    expanded: u64,
    memory: usize,
}

enum Scope<'p> {
    Outside,
    Manifest,
    /// The skipped folder's path and the issue that reports it.
    Skipped(&'p str, Issue),
    Inside,
}

/// Accept only plain relative paths that cannot leave the export.
fn logical_path(raw: &[u8], limits: &Limits) -> Option<String> {
    let path = std::str::from_utf8(raw).ok()?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let safe = !path.is_empty()
        && path.len() <= limits.path_bytes
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').count() <= limits.depth
        && path
            .split('/')
            .all(|component| !matches!(component, "" | "." | ".."));
    safe.then(|| path.to_owned())
}

fn scope(path: &str) -> Scope<'_> {
    let mut components = path.split('/');
    if components.next() != Some(TAKEOUT) {
        return Scope::Outside;
    }
    let Some(service) = components.next() else {
        return Scope::Outside;
    };
    if service == MANIFEST && components.next().is_none() {
        return Scope::Manifest;
    }
    if !SERVICES.contains(&service) {
        return Scope::Outside;
    }
    if let Some(folder) = components.next()
        && let Some((_, issue)) = SKIPPED.iter().find(|(name, _)| *name == folder)
    {
        let length = TAKEOUT.len() + service.len() + folder.len() + 2;
        return Scope::Skipped(&path[..length], *issue);
    }
    Scope::Inside
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn extension_is(path: &str, extension: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, found)| found.eq_ignore_ascii_case(extension))
}

impl<'a> Builder<'a> {
    fn new(limits: &'a Limits, version: u64) -> Self {
        Self {
            limits,
            version,
            entries: vec![],
            files: vec![],
            noticed: HashSet::new(),
            exporter: None,
            found_service: false,
            seen: 0,
            expanded: 0,
            memory: 0,
        }
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Interruption> {
        self.memory += bytes;
        (self.memory <= self.limits.inventory_bytes)
            .then_some(())
            .ok_or(Interruption::LimitExceeded)
    }

    fn count(&mut self) -> Result<(), Interruption> {
        if self.limits.cancel.is_set() {
            return Err(Interruption::NotRunning);
        }
        self.seen += 1;
        (self.seen <= self.limits.entries)
            .then_some(())
            .ok_or(Interruption::LimitExceeded)
    }

    fn push(&mut self, entry: Entry) -> Result<(), Interruption> {
        let text = match &entry.content {
            Content::Sidecar(_, sidecar) => {
                size_of::<Sidecar>()
                    + sidecar.title.len()
                    + sidecar.viewer_item.as_ref().map_or(0, String::len)
                    + sidecar.observation.caption.as_ref().map_or(0, String::len)
            }
            _ => 0,
        };
        // Locators and paths are kept again in the work order.
        self.charge(
            size_of::<Entry>()
                + size_of::<Work>()
                + 2 * (entry.locator.len() + entry.path.len())
                + text,
        )?;
        self.entries.push(entry);
        Ok(())
    }

    fn zip(
        &mut self,
        part: &Part,
        file: &BlockFile,
    ) -> Result<Vec<OwnedZipFileEntry>, Interruption> {
        let damaged = |_| file.state.fault();
        let mut archive = ZipIterable::try_new(file.clone(), Config::default()).map_err(damaged)?;
        let mut entries = vec![];
        for entry in archive.files().map_err(damaged)? {
            self.count()?;
            let entry = entry.map_err(damaged)?;
            self.charge(size_of::<OwnedZipFileEntry>() + 512 + entry.name_raw().len())?;
            entries.push(OwnedZipFileEntry::from(entry));
        }
        let mut body = file.clone();
        for (ordinal, entry) in entries.iter().enumerate() {
            let kind = if entry.is_dir() {
                EntryKind::Directory
            } else if entry
                .unix_mode()
                .is_some_and(|mode| !matches!(mode & 0o170_000, 0 | 0o100_000))
            {
                EntryKind::Special
            } else {
                EntryKind::File
            };
            let opened = entry
                .as_ref()
                .with_reader(&mut body, ZipReadOptions::new())
                .map_err(|_| file.state.fault());
            let name = entry.name_raw();
            match opened {
                Ok(mut reader) => {
                    self.archived(
                        part,
                        ordinal as u64,
                        name,
                        kind,
                        &mut reader,
                        &file.state,
                        true,
                    )?;
                }
                Err(Interruption::SourceDamaged) => {
                    let mut broken = BrokenReader;
                    self.archived(
                        part,
                        ordinal as u64,
                        name,
                        kind,
                        &mut broken,
                        &file.state,
                        true,
                    )?;
                }
                Err(reason) => return Err(reason),
            }
        }
        Ok(entries)
    }

    fn tar(&mut self, part: &Part, file: &BlockFile) -> Result<(), Interruption> {
        let mut stream = TarStream::new(file.clone(), self.limits.clone());
        stream.expanded = self.expanded;
        while let Some(entry) = stream.advance()? {
            self.count()?;
            let ordinal = stream.next - 1;
            self.archived(
                part,
                ordinal,
                &entry.path,
                entry.kind,
                &mut stream,
                &file.state,
                false,
            )?;
        }
        self.expanded = stream.expanded;
        Ok(())
    }

    /// Classify one archive entry. A damaged ZIP entry can be skipped because
    /// the central directory still locates the next one.
    #[allow(clippy::too_many_arguments)]
    fn archived(
        &mut self,
        part: &Part,
        ordinal: u64,
        raw: &[u8],
        kind: EntryKind,
        reader: &mut dyn Read,
        state: &PartState,
        independent: bool,
    ) -> Result<(), Interruption> {
        let locator = format!("{}/{ordinal}", part.prefix);
        let entry = |path: String, bytes, content| Entry {
            locator: locator.clone(),
            path,
            bytes,
            part: part.index,
            ordinal,
            content,
        };
        let Some(path) = logical_path(raw, self.limits) else {
            return self.push(entry(String::new(), 0, Content::Notice(Issue::UnsafeEntry)));
        };
        let place = scope(&path);
        self.found_service |= matches!(place, Scope::Inside | Scope::Skipped(..));
        if let Scope::Skipped(folder, issue) = place {
            return if self.noticed.insert(folder.to_owned()) {
                self.push(entry(folder.to_owned(), 0, Content::Notice(issue)))
            } else {
                Ok(())
            };
        }
        if matches!(place, Scope::Outside) || kind == EntryKind::Directory {
            return Ok(());
        }
        if kind == EntryKind::Special {
            return self.push(entry(path, 0, Content::Notice(Issue::UnsafeEntry)));
        }
        let read = self.read(&path, matches!(place, Scope::Manifest), reader, independent);
        match read {
            Ok((_, Some((bytes, content)))) => self.push(entry(path, bytes, content)),
            Ok((_, None)) => Ok(()),
            Err(Fault::Limit) => Err(Interruption::LimitExceeded),
            Err(Fault::Read) if independent && state.fault() == Interruption::SourceDamaged => {
                let content = if extension_is(&path, "json") {
                    Content::Notice(Issue::DamagedEntry)
                } else {
                    Content::Media(Err(Issue::DamagedEntry))
                };
                self.push(entry(path, 0, content))
            }
            Err(Fault::Read) => Err(state.fault()),
        }
    }

    /// Hash an accepted file and parse it when it is a sidecar.
    fn read(
        &mut self,
        path: &str,
        manifest: bool,
        reader: &mut dyn Read,
        charge_expanded: bool,
    ) -> Result<(Digest, Option<(u64, Content)>), Fault> {
        let name = file_name(path);
        let sidecar = extension_is(name, "json");
        let limit = if sidecar {
            self.limits.sidecar_bytes
        } else {
            self.limits.media_bytes
        };
        // TAR charges each entry from its header. Other readers charge here.
        let allowed = if charge_expanded {
            self.limits.expanded_bytes - self.expanded
        } else {
            u64::MAX
        };
        let mut head = Head {
            bytes: vec![],
            limit: if sidecar {
                limit as usize
            } else if manifest {
                4 << 20
            } else {
                0
            },
        };
        // Read past the entry limit to keep its full digest and the next offset.
        let (digest, bytes) = hash(&mut reader.take(allowed.saturating_add(1)), &mut head)
            .map_err(|_| Fault::Read)?;
        if bytes > allowed {
            return Err(Fault::Limit);
        }
        if charge_expanded {
            self.expanded += bytes;
        }
        if manifest {
            let text = String::from_utf8_lossy(&head.bytes);
            self.exporter = stated_exporter(&text);
            return Ok((digest, None));
        }
        let content = if sidecar {
            let parsed = if bytes <= limit {
                parse_sidecar(&head.bytes)
            } else {
                Err(Problem::Malformed)
            };
            match parsed {
                Ok(sidecar) => Content::Sidecar(digest, Box::new(sidecar)),
                Err(Problem::NotMedia) if !name.contains(".supplemental-metadata") => {
                    return Ok((digest, None));
                }
                Err(_) => Content::Notice(Issue::SidecarMalformed),
            }
        } else if name == ".DS_Store" || name.starts_with("._") || extension_is(name, "html") {
            return Ok((digest, None));
        } else if bytes > limit {
            Content::Media(Err(Issue::MediaTooLarge))
        } else {
            Content::Media(Ok(digest))
        };
        Ok((digest, Some((bytes, content))))
    }

    fn folder(&mut self, base: &Path) -> Result<(), Interruption> {
        let mut manifest = false;
        let mut paths = BTreeMap::new();
        // Match listed names. APFS opens one directory under several Unicode
        // spellings, which would import it more than once.
        for entry in fs::read_dir(base).map_err(|_| Interruption::SourceUnavailable)? {
            let entry = entry.map_err(|_| Interruption::SourceUnavailable)?;
            let name = entry.file_name();
            if let Some(service) = name.to_str().filter(|name| SERVICES.contains(name))
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                self.list(&entry.path(), &format!("{TAKEOUT}/{service}"), &mut paths)?;
            }
        }
        if fs::symlink_metadata(base.join(MANIFEST)).is_ok_and(|found| found.is_file()) {
            paths.insert(format!("{TAKEOUT}/{MANIFEST}"), Listed::File);
            manifest = true;
        }
        for (path, listed) in paths {
            let issue = match listed {
                Listed::File => None,
                Listed::Issue(issue) => Some(issue),
            };
            let entry = |bytes, content| Entry {
                locator: path.clone(),
                path: path.clone(),
                bytes,
                part: 0,
                ordinal: 0,
                content,
            };
            if let Some(issue) = issue {
                // Reported positions are part of the export's identity.
                self.files
                    .push((path.clone(), Digest::of(issue.code().as_bytes())));
                self.push(entry(0, Content::Notice(issue)))?;
                continue;
            }
            let is_manifest = manifest && matches!(scope(&path), Scope::Manifest);
            let mut file = Stoppable(open_inside(base, &path)?, &self.limits.cancel);
            let (digest, found) =
                self.read(&path, is_manifest, &mut file, true)
                    .map_err(|fault| match fault {
                        Fault::Limit => Interruption::LimitExceeded,
                        Fault::Read => Interruption::SourceUnavailable,
                    })?;
            self.charge(path.len() + size_of::<(String, Digest)>())?;
            self.files.push((path.clone(), digest));
            if let Some((bytes, content)) = found {
                self.push(entry(bytes, content))?;
            }
        }
        Ok(())
    }

    fn list(
        &mut self,
        directory: &Path,
        logical: &str,
        paths: &mut BTreeMap<String, Listed>,
    ) -> Result<(), Interruption> {
        for entry in fs::read_dir(directory).map_err(|_| Interruption::SourceUnavailable)? {
            self.count()?;
            let entry = entry.map_err(|_| Interruption::SourceUnavailable)?;
            let kind = entry
                .file_type()
                .map_err(|_| Interruption::SourceUnavailable)?;
            let name = entry.file_name();
            // Finder writes these while the owner browses the export.
            if name == ".DS_Store" || name.as_encoded_bytes().starts_with(b"._") {
                continue;
            }
            let joined = format!("{logical}/{}", name.to_string_lossy());
            let Some(path) = name
                .to_str()
                .and_then(|_| logical_path(joined.as_bytes(), self.limits))
            else {
                paths.insert(joined, Listed::Issue(Issue::UnsafeEntry));
                continue;
            };
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) {
                paths.insert(path, Listed::Issue(Issue::UnsafeEntry));
            } else if let Scope::Skipped(_, issue) = scope(&path) {
                paths.insert(path, Listed::Issue(issue));
            } else if kind.is_dir() {
                self.list(&entry.path(), &path, paths)?;
            } else {
                paths.insert(path, Listed::File);
            }
        }
        Ok(())
    }

    fn finish(
        self,
        kind: &'static str,
        fingerprint: Digest,
        selection: Selection,
        tar_scans: u64,
        reader: Reader,
    ) -> Result<Source, Interruption> {
        Ok(Source {
            kind,
            fingerprint,
            work: order(self.entries, self.version),
            #[cfg(test)]
            inventory_bytes: self.memory,
            tar_scans,
            exporter: self.exporter,
            selection,
            limits: self.limits.clone(),
            version: self.version,
            reader,
        })
    }
}

enum Listed {
    File,
    Issue(Issue),
}

enum Fault {
    Read,
    Limit,
}

/// Stands in for a ZIP entry that cannot be opened.
struct BrokenReader;

impl Read for BrokenReader {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::InvalidData.into())
    }
}

/// Keeps the beginning of a file and discards the rest.
struct Head {
    bytes: Vec<u8>,
    limit: usize,
}

impl Write for Head {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let room = self.limit - self.bytes.len();
        self.bytes
            .extend_from_slice(&bytes[..room.min(bytes.len())]);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Takeout's archive browser states `Archive for <address>`.
fn stated_exporter(html: &str) -> Option<String> {
    let (_, rest) = html.split_once("Archive for ")?;
    let address: String = rest
        .chars()
        .take(320)
        .take_while(|ch| !ch.is_whitespace() && !matches!(ch, '<' | '"' | '&'))
        .collect();
    address.contains('@').then_some(address)
}

/// Attach sidecars within each directory and keep the inventory order.
fn order(entries: Vec<Entry>, version: u64) -> Vec<Work> {
    let mut paths: HashMap<&str, usize> = HashMap::new();
    for entry in &entries {
        if !matches!(entry.content, Content::Notice(_)) {
            *paths.entry(&entry.path).or_default() += 1;
        }
    }
    let duplicate: Vec<_> = entries
        .iter()
        .map(|entry| paths.get(entry.path.as_str()).is_some_and(|n| *n > 1))
        .collect();
    #[derive(Default)]
    struct Directory {
        media: Vec<usize>,
        sidecars: Vec<usize>,
    }
    let mut directories: HashMap<&str, Directory> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let parent = entry.path.rsplit_once('/').map_or("", |(parent, _)| parent);
        match entry.content {
            // Rejected media still competes for its sidecar.
            Content::Media(_) if !duplicate[index] => {
                directories.entry(parent).or_default().media.push(index);
            }
            Content::Sidecar(..) if !duplicate[index] => {
                directories.entry(parent).or_default().sidecars.push(index);
            }
            _ => {}
        }
    }
    let mut attached: HashMap<usize, Result<usize, Issue>> = HashMap::new();
    let mut unattached: HashMap<usize, Issue> = HashMap::new();
    // A localized Trash or Locked Folder marks every one of its sidecars.
    let mut flagged: HashMap<&str, Issue> = HashMap::new();
    // Version 2 used raw names. Keep those associations and work positions
    // when rebuilding an inventory for an existing checkpoint.
    let matching_name = if version == 2 {
        Cow::Borrowed
    } else {
        composed
    };
    for (parent, directory) in &directories {
        let sidecars: Vec<_> = directory
            .sidecars
            .iter()
            .filter_map(|index| match &entries[*index].content {
                Content::Sidecar(_, sidecar) => {
                    Some((file_name(&entries[*index].path), &**sidecar))
                }
                _ => None,
            })
            .collect();
        for (issue, flag) in [
            (
                Issue::TrashSkipped,
                (|sidecar| sidecar.trashed) as fn(&Sidecar) -> bool,
            ),
            (Issue::LockedFolderSkipped, |sidecar| sidecar.locked),
        ] {
            if !sidecars.is_empty() && sidecars.iter().all(|(_, sidecar)| flag(sidecar)) {
                flagged.insert(parent, issue);
            }
        }
        let names: Vec<_> = directory
            .media
            .iter()
            .map(|index| matching_name(file_name(&entries[*index].path)))
            .collect();
        let titles: Vec<_> = sidecars
            .iter()
            .map(|(name, sidecar)| (matching_name(name), matching_name(&sidecar.title)))
            .collect();
        let result = associate(
            &names.iter().map(Cow::as_ref).collect::<Vec<_>>(),
            &titles
                .iter()
                .map(|(name, title)| (name.as_ref(), title.as_ref()))
                .collect::<Vec<_>>(),
        );
        for (index, found) in directory.media.iter().zip(result.media) {
            attached.insert(*index, found.map(|sidecar| directory.sidecars[sidecar]));
        }
        for (index, issue) in directory.sidecars.iter().zip(result.sidecars) {
            if let Some(issue) = issue {
                unattached.insert(*index, issue);
            }
        }
    }
    let mut work = vec![];
    for (index, entry) in entries.iter().enumerate() {
        let parent = entry.path.rsplit_once('/').map_or("", |(parent, _)| parent);
        let item = match &entry.content {
            Content::Notice(issue) => Item::Notice(*issue),
            Content::Sidecar(..) => {
                let issue = if duplicate[index] {
                    Some(Issue::DuplicatePath)
                } else {
                    unattached.get(&index).copied()
                };
                match issue {
                    Some(issue) => Item::Notice(issue),
                    None => continue,
                }
            }
            Content::Media(Err(issue)) => Item::Rejected(*issue),
            Content::Media(Ok(digest)) => {
                let found = attached.get(&index);
                let source = found.and_then(|found| found.ok()).map(|at| &entries[at]);
                let sidecar = source.and_then(|source| match &source.content {
                    Content::Sidecar(digest, sidecar) => Some((source, digest, sidecar)),
                    _ => None,
                });
                let skipped = flagged.get(parent).copied().or_else(|| {
                    let (_, _, sidecar) = sidecar.as_ref()?;
                    if sidecar.trashed {
                        Some(Issue::TrashSkipped)
                    } else {
                        sidecar.locked.then_some(Issue::LockedFolderSkipped)
                    }
                });
                if let Some(issue) = skipped {
                    Item::Rejected(issue)
                } else {
                    let mut issues = vec![];
                    if duplicate[index] {
                        issues.push(Issue::DuplicatePath);
                    }
                    issues.extend(found.and_then(|found| found.err()));
                    if sidecar
                        .as_ref()
                        .is_some_and(|(_, _, sidecar)| sidecar.invalid_field)
                    {
                        issues.push(Issue::SidecarMalformed);
                    }
                    Item::Media {
                        digest: *digest,
                        sidecar: sidecar.map(|(source, digest, sidecar)| {
                            Box::new(AttachedSidecar {
                                locator: source.locator.clone(),
                                digest: *digest,
                                title: sidecar.title.clone(),
                                viewer_item: sidecar.viewer_item.clone(),
                                observation: sidecar.observation.clone(),
                            })
                        }),
                        issues,
                    }
                }
            }
        };
        work.push(Work {
            locator: entry.locator.clone(),
            path: entry.path.clone(),
            bytes: entry.bytes,
            item,
            part: entry.part,
            ordinal: entry.ordinal,
        });
    }
    work
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
