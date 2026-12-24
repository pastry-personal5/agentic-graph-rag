//! Imports one Takeout export into the verified library, one batch at a time.
//! The job queue owns scheduling and dispatches the import runner.

pub mod runner;

use agr_domain::{
    import::{Account, Digest, Hasher, Interruption, Issue, Receipt},
    jobs::Claim,
    media::{Media, MediaDecoder, PhotoFormat, SAMPLING_VERSION, Sampled, extension},
};
use agr_library::{Batch, ImportError, Outcome, Prepared, Session, Writable};
use agr_takeout::source::{CopyError, Item, Limits, Selection, Source, Work};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    sync::Arc,
    time::Instant,
};

pub const MAX_BATCH_ENTRIES: u64 = 50;
const MAX_BATCH_BYTES: u64 = 512 << 20;

/// A session whose source matched its binding in this process.
pub struct Attempt {
    pub session: Session,
    pub claim: Claim,
    pub source: Source,
    /// Verified media kept until its batch commits, so a retry in this attempt
    /// does not read the source again.
    pub prepared: Option<(u64, u64, u64, Vec<Prepared>)>,
    /// Verified originals for the current description batch, bounded by the batch size.
    originals: HashMap<usize, Arc<agr_library::Staged>>,
    media: Arc<dyn MediaDecoder>,
    /// Largest number of bytes staged at one time.
    #[cfg(test)]
    pub peak_staging: u64,
}

pub enum Opened {
    Ready(Box<Attempt>),
    /// The import already finished. No source is needed.
    Finished,
}

/// Start a job's import, or return the session that it already created.
pub fn start(
    library: &Writable,
    claim: &Claim,
    account: &Account,
    selection: Selection,
    limits: Limits,
    media: Arc<dyn MediaDecoder>,
) -> Result<Opened, ImportError> {
    // The export's structure and account metadata fail during Checking,
    // before the inventory scan counts the export's photos.
    agr_takeout::source::check(&selection)?;
    agr_takeout::source::check_account_files_detailed(&selection, account, &limits).map_err(
        |error| match error {
            agr_takeout::source::AccountFileCheckError::Interruption(reason) => {
                ImportError::Interrupted(reason)
            }
            agr_takeout::source::AccountFileCheckError::Conflict(details) => {
                ImportError::AccountConflict(details)
            }
        },
    )?;
    let source = Source::open(selection, limits)?;
    source.check_exporter(account)?;
    let session = library.start_import(
        claim,
        account,
        source.kind,
        source.fingerprint,
        source.work.len() as u64,
        source.file_counts(),
    )?;
    Ok(attempt(claim, session, source, media))
}

/// Continue an unfinished import from its last committed cursor.
pub fn resume(
    claim: &Claim,
    session: Session,
    account: &Account,
    selection: Selection,
    limits: Limits,
    media: Arc<dyn MediaDecoder>,
) -> Result<Opened, ImportError> {
    if session.account_key != account.key {
        return Err(Interruption::WrongAccount.into());
    }
    if session.finished {
        return Ok(Opened::Finished);
    }
    let source = Source::open_version(selection, limits, session.inventory_version)?;
    if source.kind != session.kind
        || source.fingerprint.to_string() != session.fingerprint
        || source.work.len() as u64 != session.total
    {
        return Err(Interruption::SourceChanged.into());
    }
    Ok(attempt(claim, session, source, media))
}

fn attempt(
    claim: &Claim,
    session: Session,
    source: Source,
    media: Arc<dyn MediaDecoder>,
) -> Opened {
    if session.finished {
        return Opened::Finished;
    }
    Opened::Ready(Box::new(Attempt {
        session,
        claim: claim.clone(),
        source,
        prepared: None,
        originals: HashMap::new(),
        media,
        #[cfg(test)]
        peak_staging: 0,
    }))
}

impl Attempt {
    /// Record which photos and videos left in this import still need text.
    pub fn plan_text(&self, library: &Writable) -> Result<(), ImportError> {
        let mut seen = HashSet::new();
        let media: Vec<_> = (0..)
            .zip(&self.source.work)
            .filter_map(|(position, work)| match &work.item {
                // A copy of an earlier file shares its text.
                Item::Media { digest, .. } if seen.insert(digest.0) => {
                    Some((position, digest.to_string()))
                }
                _ => None,
            })
            .filter(|(position, _)| {
                library.ai.is_some() && *position >= self.session.progress.cursor
            })
            .collect();
        library.plan_text(&self.claim, &self.session, &media)
    }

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
        let started = Instant::now();
        let work = self.source.work[cursor as usize..to as usize]
            .iter()
            .fold(Hasher::new("agr-batch-v1"), |hasher, work| {
                work.identify(hasher)
            })
            .finish();
        let session = self.session.clone();
        let claim = self.claim.clone();
        let batch = Batch {
            claim: &claim,
            session: &session,
            key,
            from: cursor,
            to,
            work,
            items: &[],
            suppression_revision: 0,
            started,
        };
        let receipt = loop {
            if let Some(receipt) = library.batch_receipt(&batch)? {
                break receipt;
            }
            // Committed work moves the cursor, so this skips wasted decoding.
            if cursor != self.session.progress.cursor {
                return Err(Interruption::StaleCursor.into());
            }
            let ready = self
                .prepared
                .as_ref()
                .is_some_and(|(from, end, ..)| (*from, *end) == (cursor, to));
            if !ready {
                self.originals.clear();
                let revision = library.suppression_revision()?;
                let items = (cursor..to)
                    .map(|position| self.prepare(library, position))
                    .collect::<Result<_, _>>()?;
                self.prepared = Some((cursor, to, revision, items));
            }
            let (_, _, revision, items) =
                self.prepared.as_ref().ok_or(Interruption::StaleCursor)?;
            match library.commit_batch(&Batch {
                items,
                suppression_revision: *revision,
                ..batch
            }) {
                Err(ImportError::SuppressionChanged) => self.prepared = None,
                result => break result?,
            }
        };
        self.prepared.take_if(|(from, ..)| *from == cursor);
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
        let receipt = library.finish_import(&self.claim, &self.session, key, cursor)?;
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
            let revision = library.suppression_revision()?;
            if let Ok(media) = self.decode(library, position, false)?
                && library.repair_thumbnail(
                    &self.claim,
                    &self.session,
                    &media_id,
                    &self.source.work[position].locator,
                    &media,
                    revision,
                )?
            {
                repaired += 1;
            }
        }
        Ok(repaired)
    }

    /// Give videos that were described without previews the ones this export
    /// can supply. A frame that no longer matches its saved digest is skipped.
    pub fn restore_previews(&mut self, library: &Writable) -> Result<(), ImportError> {
        let mut after = String::new();
        loop {
            let videos = library.missing_previews(&self.session, &after)?;
            let Some(last) = videos.last() else {
                return Ok(());
            };
            after = last.media.clone();
            for video in videos {
                if self.source.canceled() {
                    return Err(Interruption::NotRunning.into());
                }
                self.restore_video(library, &video)?;
                self.originals.clear();
            }
        }
    }

    fn restore_video(
        &mut self,
        library: &Writable,
        video: &agr_library::MissingPreviews,
    ) -> Result<(), ImportError> {
        let found = self.source.work.iter().position(|work| {
            work.locator == video.locator
                && matches!(&work.item, Item::Media { digest, .. } if digest.to_string() == video.revision)
        });
        let Some(position) = found else {
            return Ok(());
        };
        if video.sampling_version != SAMPLING_VERSION {
            return Ok(());
        }
        let staged = self.copy_original(library, position, &video.revision)?;
        let sampled = self.media.sample_frames(
            staged.path(),
            video.preparation_version,
            &|| self.source.canceled(),
            &|png| agr_ai::accept_photo(PhotoFormat::Png, png.to_vec()).is_some(),
        );
        let frames = match sampled {
            Sampled::Frames(frames) => frames,
            Sampled::Stopped => return Err(Interruption::NotRunning.into()),
            Sampled::Unusable => return Ok(()),
        };
        let same = frames
            .into_iter()
            .filter(|frame| video.frames.contains(&crate::describe::planned(frame)))
            .collect::<Vec<_>>();
        let previews = crate::describe::frame_previews(library, &*self.media, &same)?;
        if !previews.is_empty() {
            library.restore_previews(&self.claim, video, &previews)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn inventory_bytes(&self) -> usize {
        self.source.inventory_bytes
    }

    #[cfg(test)]
    pub fn tar_scans(&self) -> u64 {
        self.source.tar_scans
    }

    pub fn prepare(&mut self, library: &Writable, position: u64) -> Result<Prepared, ImportError> {
        let Work {
            locator,
            path,
            bytes,
            item,
            ..
        } = self.source.work[position as usize].clone();
        // The qualified ID survives a failed decode, so the commit can still
        // resolve the entry's removal alias without a media record.
        let viewer_item = match &item {
            Item::Media { sidecar, .. } => sidecar
                .as_deref()
                .and_then(|sidecar| sidecar.viewer_item.clone()),
            Item::Notice(_) | Item::Rejected(_) => None,
        };
        let (outcome, issues) = match item {
            Item::Notice(issue) => (Outcome::Notice, vec![issue]),
            Item::Rejected(issue) => (Outcome::Rejected, vec![issue]),
            Item::Media {
                digest,
                sidecar,
                mut issues,
            } => match self.decode(library, position as usize, library.ai.is_some())? {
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
            viewer_item,
        })
    }

    pub(crate) fn copy_original(
        &mut self,
        library: &Writable,
        position: usize,
        digest: &str,
    ) -> Result<Arc<agr_library::Staged>, ImportError> {
        let work = self
            .source
            .work
            .get(position)
            .ok_or(Interruption::SourceChanged)?;
        let Item::Media {
            digest: expected, ..
        } = &work.item
        else {
            return Err(Interruption::SourceChanged.into());
        };
        if expected.to_string() != digest {
            return Err(Interruption::SourceChanged.into());
        }
        if let Some(staged) = self.originals.get(&position) {
            return Ok(staged.clone());
        }
        let mut staged = library.stage("image")?;
        self.source
            .copy_media(position, &mut staged)
            .map_err(|error| match error {
                CopyError::Source(reason) => ImportError::Interrupted(reason),
                CopyError::Destination => agr_library::Failure::Storage.into(),
            })?;
        // The video reader selects its container by extension.
        let mut head = vec![];
        File::open(staged.path())
            .and_then(|file| file.take(12).read_to_end(&mut head))
            .map_err(|_| agr_library::Failure::Storage)?;
        staged.rename(extension(&head))?;
        let staged = Arc::new(staged);
        self.originals.insert(position, staged.clone());
        Ok(staged)
    }

    /// Decode the exact bytes that matched the inventory.
    fn decode(
        &mut self,
        library: &Writable,
        position: usize,
        retain_photo: bool,
    ) -> Result<Result<Media, Issue>, ImportError> {
        if self.source.canceled() {
            return Err(Interruption::NotRunning.into());
        }
        let mut staged = library.stage("part")?;
        self.source
            .copy_media(position, &mut staged)
            .map_err(|error| match error {
                CopyError::Source(reason) => ImportError::Interrupted(reason),
                CopyError::Destination => ImportError::Library(agr_library::Failure::Storage),
            })?;
        #[cfg(test)]
        {
            self.peak_staging = self.peak_staging.max(self.source.work[position].bytes);
        }
        let mut head = vec![];
        File::open(staged.path())
            .and_then(|file| file.take(12).read_to_end(&mut head))
            .map_err(|_| agr_library::Failure::Storage)?;
        staged.rename(extension(&head))?;
        let decoded = self.media.read(staged.path());
        // Photos and videos both wait for Describe within the batch allowance.
        if retain_photo && decoded.is_ok() {
            self.originals.insert(position, Arc::new(staged));
        }
        Ok(decoded)
    }
}
