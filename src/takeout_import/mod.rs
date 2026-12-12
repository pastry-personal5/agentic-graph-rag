//! Imports one Takeout export into the verified library, one batch at a time.
//! The caller owns scheduling. P1-M7 adds the job queue.
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "P1-M7 connects this entry point to the queue")
)]

pub mod media;
pub mod source;

pub use media::THUMBNAIL_RECIPE;

use crate::local_library::{Batch, ImportError, Outcome, Prepared, Session, Writable};
use agentic_graph_rag_core::import::{
    Account, Digest, Hasher, INVENTORY_VERSION, Interruption, Issue, Receipt,
};
use source::{CopyError, Item, Limits, Selection, Source, Work};
use std::{fs::File, io::Read};

const MAX_BATCH_ENTRIES: u64 = 50;
const MAX_BATCH_BYTES: u64 = 512 << 20;

/// A session whose source matched its binding in this process.
pub struct Attempt {
    pub session: Session,
    source: Source,
    /// Verified media kept until its batch commits, so a retry in this attempt
    /// does not read the source again.
    prepared: Option<(u64, u64, Vec<Prepared>)>,
    /// Largest number of bytes staged at one time.
    pub peak_staging: u64,
}

pub enum Opened {
    Ready(Box<Attempt>),
    /// The import already finished. No source is needed.
    Finished(Session),
}

/// Start an import, or return the session that the same request created.
pub fn start(
    library: &Writable,
    request_id: &str,
    address: &str,
    selection: Selection,
    limits: Limits,
) -> Result<Opened, ImportError> {
    let account = Account::new(address)?;
    let source = Source::open(selection, limits)?;
    source.check_exporter(&account)?;
    let session = library.start_import(
        request_id,
        &account,
        source.kind,
        source.fingerprint,
        source.work.len() as u64,
    )?;
    Ok(attempt(session, source))
}

/// Continue an unfinished import from its last committed cursor.
pub fn resume(
    library: &Writable,
    import_id: &str,
    address: &str,
    selection: Selection,
    limits: Limits,
) -> Result<Opened, ImportError> {
    let account = Account::new(address)?;
    let session = library.import_session(import_id)?;
    if session.account_key != account.key {
        return Err(Interruption::WrongAccount.into());
    }
    if session.finished {
        return Ok(Opened::Finished(session));
    }
    if session.inventory_version != INVENTORY_VERSION {
        return Err(Interruption::UnsupportedInventory.into());
    }
    let source = Source::open(selection, limits)?;
    if source.kind != session.kind
        || source.fingerprint.to_string() != session.fingerprint
        || source.work.len() as u64 != session.total
    {
        return Err(Interruption::SourceChanged.into());
    }
    Ok(attempt(session, source))
}

fn attempt(session: Session, source: Source) -> Opened {
    if session.finished {
        return Opened::Finished(session);
    }
    Opened::Ready(Box::new(Attempt {
        session,
        source,
        prepared: None,
        peak_staging: 0,
    }))
}

impl Attempt {
    /// Commit up to `entries` positions from `cursor`. Repeating a key with the
    /// same work returns its stored receipt.
    pub fn run_batch(
        &mut self,
        library: &Writable,
        cursor: u64,
        key: &str,
        entries: u64,
    ) -> Result<Receipt, ImportError> {
        if cursor >= self.session.total {
            return Err(Interruption::StaleCursor.into());
        }
        // The inventory alone decides the range, so a retry covers the same work.
        let limit = cursor + entries.clamp(1, MAX_BATCH_ENTRIES);
        let mut to = cursor;
        let mut bytes = 0;
        while to < limit.min(self.session.total) {
            bytes += self.source.work[to as usize].bytes;
            if to > cursor && bytes > MAX_BATCH_BYTES {
                break;
            }
            to += 1;
        }
        let work = self.source.work[cursor as usize..to as usize]
            .iter()
            .fold(Hasher::new("agr-batch-v1"), |hasher, work| {
                work.identify(hasher)
            })
            .finish();
        let session = self.session.clone();
        let batch = |items| Batch {
            session: &session,
            key,
            from: cursor,
            to,
            work,
            items,
        };
        let receipt = match library.batch_receipt(&batch(&[]))? {
            Some(receipt) => receipt,
            None => {
                // Committed work moves the cursor, so this skips wasted decoding.
                if cursor != self.session.progress.cursor {
                    return Err(Interruption::StaleCursor.into());
                }
                let ready = self
                    .prepared
                    .as_ref()
                    .is_some_and(|(from, end, _)| (*from, *end) == (cursor, to));
                if !ready {
                    let items = (cursor..to)
                        .map(|position| self.prepare(library, position))
                        .collect::<Result<_, _>>()?;
                    self.prepared = Some((cursor, to, items));
                }
                let items = self
                    .prepared
                    .as_ref()
                    .map_or(&[][..], |(_, _, items)| items);
                let receipt = library.commit_batch(&batch(items))?;
                self.prepared = None;
                receipt
            }
        };
        if receipt.cursor > self.session.progress.cursor {
            self.session.progress = receipt;
        }
        Ok(receipt)
    }

    /// Verify that the whole source still matches, then record completion.
    pub fn finish(
        &mut self,
        library: &Writable,
        cursor: u64,
        key: &str,
    ) -> Result<Receipt, ImportError> {
        if cursor != self.session.total {
            return Err(Interruption::StaleCursor.into());
        }
        self.source.verify_unchanged()?;
        let receipt = library.finish_import(&self.session, key, cursor)?;
        self.session.finished = true;
        Ok(receipt)
    }

    /// Restore missing thumbnails that this export can supply. Returns how many
    /// were restored. Each call handles up to 500 items.
    pub fn repair_thumbnails(&mut self, library: &Writable) -> Result<u64, ImportError> {
        let mut work: Vec<_> = library
            .repairable(&self.session)?
            .into_iter()
            .filter_map(|(media_id, locator)| {
                let position = self
                    .source
                    .work
                    .iter()
                    .position(|work| work.locator == locator)?;
                Some((position, media_id))
            })
            .collect();
        // Archive order avoids another scan of a TGZ part.
        work.sort_unstable();
        let mut repaired = 0;
        for (position, media_id) in work {
            if let Ok(media) = self.decode(library, position)?
                && media.thumbnail.is_some()
            {
                library.repair_thumbnail(&media_id, &media)?;
                repaired += 1;
            }
        }
        Ok(repaired)
    }

    pub fn inventory_bytes(&self) -> usize {
        self.source.inventory_bytes
    }

    pub fn tar_scans(&self) -> u64 {
        self.source.tar_scans
    }

    fn prepare(&mut self, library: &Writable, position: u64) -> Result<Prepared, ImportError> {
        let Work {
            locator,
            path,
            bytes,
            item,
            ..
        } = self.source.work[position as usize].clone();
        let (outcome, issues) = match item {
            Item::Notice(issue) => (Outcome::Notice, vec![issue]),
            Item::Rejected(issue) => (Outcome::Rejected, vec![issue]),
            Item::Media {
                digest,
                sidecar,
                mut issues,
            } => match self.decode(library, position as usize)? {
                Err(issue) => {
                    issues.push(issue);
                    (Outcome::Rejected, issues)
                }
                Ok(media) => {
                    let thumbnail = media
                        .thumbnail
                        .as_ref()
                        .map(|thumbnail| Digest::of(&thumbnail.jpeg).to_string());
                    if thumbnail.is_none() {
                        issues.push(Issue::ThumbnailFailed);
                    }
                    let media = Box::new(media);
                    (
                        Outcome::Usable {
                            digest,
                            sidecar,
                            media,
                            thumbnail,
                        },
                        issues,
                    )
                }
            },
        };
        let source_key = Hasher::new("agr-source-v1")
            .field(self.session.account_id.as_bytes())
            .field(self.session.fingerprint.as_bytes())
            .field(locator.as_bytes())
            .finish()
            .to_string();
        Ok(Prepared {
            position,
            locator,
            path,
            source_key,
            bytes,
            outcome,
            issues,
        })
    }

    /// Decode the exact bytes that matched the inventory.
    fn decode(
        &mut self,
        library: &Writable,
        position: usize,
    ) -> Result<Result<media::Media, Issue>, ImportError> {
        let mut staged = library.stage("part")?;
        self.source
            .copy_media(position, &mut staged)
            .map_err(|error| match error {
                CopyError::Source(reason) => ImportError::Interrupted(reason),
                CopyError::Destination => {
                    ImportError::Library(crate::local_library::Failure::Storage)
                }
            })?;
        self.peak_staging = self.peak_staging.max(self.source.work[position].bytes);
        let mut head = vec![];
        File::open(staged.path())
            .and_then(|file| file.take(12).read_to_end(&mut head))
            .map_err(|_| crate::local_library::Failure::Storage)?;
        staged.rename(media::extension(&head))?;
        Ok(media::read(staged.path()))
    }
}

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod fixtures;
