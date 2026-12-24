//! Digest-verified archive blocks and bounded sequential TAR decoding.
use super::Limits;
use agr_domain::{
    import::{Digest, Interruption},
    jobs::Cancel,
};
use flate2::read::MultiGzDecoder;
use sha2::{Digest as _, Sha256};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    os::unix::fs::FileExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Why reads from a part failed. Archive readers hide the original error.
#[derive(Clone, Default)]
pub(super) struct PartState {
    changed: Arc<AtomicBool>,
    unavailable: Arc<AtomicBool>,
}

impl PartState {
    pub(super) fn fault(&self) -> Interruption {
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
pub(super) struct BlockFile {
    file: Arc<File>,
    length: u64,
    /// Absent when the caller checks what it reads itself.
    blocks: Option<Arc<[Digest]>>,
    pub(super) state: PartState,
    position: u64,
    loaded: Option<usize>,
    buffer: Vec<u8>,
    cancel: Cancel,
}

impl BlockFile {
    pub(super) fn inventory_bytes(&self) -> usize {
        self.blocks.as_ref().map_or(0, |blocks| blocks.len()) * size_of::<Digest>()
    }

    /// Open a part without reading it whole first.
    pub(super) fn unchecked(file: File, cancel: &Cancel) -> Result<Self, Interruption> {
        let length = file
            .metadata()
            .map_err(|_| Interruption::SourceUnavailable)?
            .len();
        Ok(Self {
            file: Arc::new(file),
            length,
            blocks: None,
            state: PartState::default(),
            position: 0,
            loaded: None,
            buffer: vec![],
            cancel: cancel.clone(),
        })
    }

    pub(super) fn scan(file: File, cancel: &Cancel) -> Result<(Digest, Self), Interruption> {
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
                blocks: Some(blocks.into()),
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
            let changed = match &self.blocks {
                Some(blocks) => Digest::of(&self.buffer) != blocks[block],
                // The file shrank after it was opened.
                None => self.buffer.len() <= (self.position % BLOCK as u64) as usize,
            };
            if changed {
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
pub(super) enum EntryKind {
    File,
    Directory,
    Special,
}

/// A sequential TAR reader that survives between batches. It bounds extended
/// headers, which the `tar` crate's iterator reads whole.
pub(super) struct TarStream {
    input: MultiGzDecoder<BlockFile>,
    state: PartState,
    limits: Limits,
    /// Ordinal of the entry that `advance` returns next.
    pub(super) next: u64,
    remaining: u64,
    padding: u64,
    pub(super) expanded: u64,
}

pub(super) struct TarEntry {
    pub(super) path: Vec<u8>,
    pub(super) kind: EntryKind,
}

impl TarStream {
    pub(super) fn new(file: BlockFile, limits: Limits) -> Self {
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

    pub(super) fn advance(&mut self) -> Result<Option<TarEntry>, Interruption> {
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
