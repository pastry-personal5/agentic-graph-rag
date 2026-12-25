//! The account-bound traversal of verified viewer items.

use crate::{
    ai::WaitReason,
    import::{Digest, Hasher, Interruption, Place, exif_time},
    jobs::{Cancel, Claim, Job, Outcome, Payload, UpdateCheckpoint, UpdateReason},
    viewer::{Kind, valid_item},
};

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

mod transport;
pub use transport::{Call, Operation, Reply, ViewerPort, ViewerReceiver};

const IMAGE_LIMIT: usize = 16 * 1024 * 1024;
pub const STORED_PHOTO_LIMIT: usize = 128 * 1024 * 1024;
pub const DEFAULT_INTERVAL_SECONDS: u32 = 15;

#[derive(Clone, Default)]
pub struct Playback {
    stop: Cancel,
    state: Arc<(Mutex<PlaybackState>, Condvar)>,
}

#[derive(Default)]
struct PlaybackState {
    paused: bool,
    parked: bool,
    downloading: bool,
    describing: bool,
    resumed: Option<Instant>,
    acquisition: Option<Cancel>,
    #[cfg(test)]
    clock: Option<Instant>,
}

impl PlaybackState {
    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(now) = self.clock {
            return now;
        }
        Instant::now()
    }
}

impl Playback {
    fn state(&self) -> MutexGuard<'_, PlaybackState> {
        self.state.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stop(&self) {
        let state = self.state();
        self.stop.set();
        if let Some(cancel) = &state.acquisition {
            cancel.set();
        }
        self.state.1.notify_all();
    }

    pub fn pause(&self) {
        let mut state = self.state();
        state.paused = true;
        if let Some(cancel) = &state.acquisition {
            cancel.set();
        }
        self.state.1.notify_all();
    }

    pub fn resume(&self) {
        let mut state = self.state();
        if state.paused {
            state.paused = false;
            state.parked = false;
            state.resumed = Some(state.now());
            self.state.1.notify_all();
        }
    }

    pub fn stopped(&self) -> bool {
        self.stop.is_set()
    }

    pub fn status(&self) -> &'static str {
        let state = self.state();
        if self.stopped() {
            "stopping"
        } else if state.parked {
            "paused"
        } else if state.paused {
            "pausing"
        } else if state.downloading {
            "downloading"
        } else if state.acquisition.is_some() {
            "saving"
        } else if state.describing {
            "describing"
        } else {
            "playing"
        }
    }

    fn wait(&self, settled: Instant, interval: Duration) -> Result<(), Stop> {
        let mut state = self.state();
        loop {
            if self.stopped() {
                return Err(Stop::NotRunning);
            }
            state = if state.paused {
                state.parked = true;
                self.state
                    .1
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner)
            } else {
                let start = state.resumed.map_or(settled, |resume| resume.max(settled));
                let remaining =
                    interval.saturating_sub(state.now().saturating_duration_since(start));
                if remaining.is_zero() {
                    return Ok(());
                }
                self.state
                    .1
                    .wait_timeout(state, remaining)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            };
        }
    }

    fn download(&self, action: impl FnOnce() -> Result<Vec<u8>, Stop>) -> Result<Vec<u8>, Stop> {
        self.state().downloading = true;
        let result = action();
        self.state().downloading = false;
        result
    }

    fn describe<T>(&self, action: impl FnOnce() -> Result<T, Stop>) -> Result<T, Stop> {
        self.state().describing = true;
        let result = action();
        self.state().describing = false;
        result
    }

    fn acquire<T>(&self, visit: impl Fn(&Cancel) -> Result<T, Stop>) -> Result<T, Stop> {
        loop {
            self.wait(Instant::now(), Duration::ZERO)?;
            let cancel = Cancel::default();
            {
                let mut state = self.state();
                if state.paused || self.stopped() {
                    continue;
                }
                state.acquisition = Some(cancel.clone());
            }
            let result = visit(&cancel);
            self.state().acquisition = None;
            match result {
                Err(Stop::NotRunning) if cancel.is_set() && !self.stopped() => {}
                _ => return result,
            }
        }
    }
}

pub fn source_key(account_id: &str, item_id: &str) -> String {
    Hasher::new("agr-viewer-source-v1")
        .field(account_id.as_bytes())
        .field(item_id.as_bytes())
        .finish()
        .to_string()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchKeys {
    pub utc: Option<Digest>,
    pub local: Option<Digest>,
}

/// Every field belongs to one source. UTC and local time use separate keys.
pub fn match_keys(
    filename: &str,
    kind: Kind,
    (width, height): (u64, u64),
    instant_ms: Option<i64>,
    local_time: Option<&str>,
) -> MatchKeys {
    if filename.is_empty() || filename.contains('/') || width == 0 || height == 0 {
        return MatchKeys::default();
    }
    let shared = |clock: &str| {
        Hasher::new("agr-viewer-match-v1")
            .field(clock.as_bytes())
            .field(filename.as_bytes())
            .field(match kind {
                Kind::Photo => b"photo",
                Kind::Video => b"video",
            })
            .field(&width.to_be_bytes())
            .field(&height.to_be_bytes())
    };
    MatchKeys {
        utc: instant_ms.map(|ms| {
            shared("utc")
                .field(&ms.div_euclid(60_000).to_be_bytes())
                .finish()
        }),
        local: local_time
            .and_then(local_minute)
            .map(|minute| shared("local").field(minute.as_bytes()).finish()),
    }
}

fn local_minute(local: &str) -> Option<&str> {
    let minute = local.get(..16)?;
    let (date, time) = minute.split_once('T')?;
    let (seconds, fraction) = match local.get(16..)? {
        "" => ("00", None),
        remainder => match remainder.strip_prefix(':')?.split_once('.') {
            Some((seconds, fraction))
                if (1..=9).contains(&fraction.len())
                    && fraction.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                (seconds, Some(fraction))
            }
            Some(_) => return None,
            None => (remainder.strip_prefix(':')?, None),
        },
    };
    let verified = exif_time(
        &format!("{} {time}:{seconds}", date.replace('-', ":")),
        fraction,
        None,
    )
    .1?;
    (verified.get(..16) == Some(minute)).then_some(minute)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedItem {
    pub account_id: String,
    pub item_id: String,
    pub kind: Option<Kind>,
    pub document: u64,
    pub route: u64,
}

impl VerifiedItem {
    fn require_account(&self, account: &str) -> Result<(), Stop> {
        if self.account_id == account {
            Ok(())
        } else {
            Err(UpdateReason::ViewerAccount.into())
        }
    }

    pub fn require_page(&self, expected: &Self) -> Result<(), Stop> {
        self.require_account(&expected.account_id)?;
        if self.item_id == expected.item_id
            && self.document == expected.document
            && self.route == expected.route
        {
            Ok(())
        } else {
            Err(UpdateReason::ViewerMoved.into())
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub filename: Option<String>,
    pub caption: Option<String>,
    pub dimensions: Option<(u64, u64)>,
    pub instant_ms: Option<i64>,
    pub local_time: Option<String>,
    pub place: Option<Place>,
}

pub struct Request<'a> {
    pub claim: &'a Claim,
    pub step: u64,
    pub cancel: &'a Cancel,
}

impl Request<'_> {
    pub fn check(&self) -> Result<(), Stop> {
        if self.cancel.is_set() {
            Err(Stop::NotRunning)
        } else {
            Ok(())
        }
    }
}

pub enum Next {
    Item(VerifiedItem),
    End(VerifiedItem),
}

/// Verify the expected account and page before using page data. A missing detail
/// or image is item-local. Loss of identity or page state ends the run.
pub trait ViewerSource {
    fn open(&self, request: &Request<'_>, account: &str, item: &str) -> Result<VerifiedItem, Stop>;
    /// Confirms the already-open anchor. A foreground run never opens it itself.
    fn current(
        &self,
        _request: &Request<'_>,
        _account: &str,
        _item: &str,
    ) -> Result<VerifiedItem, Stop> {
        Err(UpdateReason::ItemUnavailable.into())
    }

    fn settle(&self, request: &Request<'_>) -> Result<(), Stop> {
        request.check()
    }

    fn verify(&self, request: &Request<'_>, expected: &VerifiedItem) -> Result<VerifiedItem, Stop>;
    fn read(&self, request: &Request<'_>, expected: &VerifiedItem)
    -> Result<Option<Details>, Stop>;
    fn fetch(
        &self,
        request: &Request<'_>,
        expected: &VerifiedItem,
    ) -> Result<Option<Vec<u8>>, Stop>;
    /// Supplies bytes from the stored-file route. Previews use `fetch`.
    fn download(&self, _request: &Request<'_>, _expected: &VerifiedItem) -> Result<Vec<u8>, Stop> {
        Err(UpdateReason::PhotoDownloadUnavailable.into())
    }
    fn next(&self, request: &Request<'_>, expected: &VerifiedItem) -> Result<Next, Stop>;
}

pub struct PreparedStep<'a> {
    pub previous: Option<&'a UpdateCheckpoint>,
    pub item: &'a VerifiedItem,
    pub details: Option<Details>,
    pub image: Image,
    pub suppression_revision: u64,
    /// Set when the core prepared the step without acquiring details or image
    /// bytes because the acquisition hint found a removal marker. Distinct from
    /// an ordinary step with missing image data: the writer retries the slide
    /// instead of committing it when the marker is gone.
    pub suppression_only: bool,
}

/// The scoped marker and the suppression revision read together before a slide
/// is acquired. This is an acquisition hint only; the writer rechecks the
/// marker and the revision under its lock before settling the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuppressionHint {
    pub marked: bool,
    pub revision: u64,
}

pub enum Image {
    Retained,
    Unavailable,
    Bytes(Vec<u8>),
    StoredPhoto(Arc<Vec<u8>>),
}

/// The writer checks the claim and preceding checkpoint in the same transaction
/// as it commits a step. The step result is also its durable replay receipt.
pub trait UpdateStore {
    fn require_import(&self, job: &Job, account: &str) -> Result<(), Stop>;
    /// The acquisition hint for one verified slide: whether its scoped source
    /// key carries a removal marker, read together with the suppression
    /// revision. Read before acquiring details, a preview or the stored photo.
    fn suppression_hint(&self, item: &VerifiedItem) -> Result<SuppressionHint, Stop>;
    fn needs_image(&self, item: &VerifiedItem, details: Option<&Details>) -> Result<bool, Stop>;
    fn commit(
        &self,
        request: &Request<'_>,
        step: PreparedStep<'_>,
    ) -> Result<UpdateCheckpoint, Stop>;
    fn finish(&self, request: &Request<'_>, checkpoint: &UpdateCheckpoint) -> Result<(), Stop>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Viewer(UpdateReason),
    NotRunning,
    Storage,
    LibraryLost,
    SuppressionChanged,
    CallLimit,
    Waiting(WaitReason),
    Place(crate::jobs::PlaceBlock),
}

impl From<UpdateReason> for Stop {
    fn from(reason: UpdateReason) -> Self {
        Self::Viewer(reason)
    }
}

pub type Describe<'a> = dyn Fn(&Request<'_>, &VerifiedItem, Option<&[u8]>) -> Result<(), Stop> + 'a;

struct Reached {
    checkpoint: UpdateCheckpoint,
    original: Option<Arc<Vec<u8>>>,
}

pub fn run(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    job: &Job,
    cancel: &Cancel,
    report: impl Fn(&UpdateCheckpoint),
) -> Outcome {
    run_describing(store, viewer, job, cancel, None, report)
}

pub fn run_describing(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    job: &Job,
    cancel: &Cancel,
    describe: Option<&Describe<'_>>,
    report: impl Fn(&UpdateCheckpoint),
) -> Outcome {
    outcome(traverse(store, viewer, job, cancel, None, describe, report))
}

pub fn run_foreground(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    job: &Job,
    playback: &Playback,
    interval: Duration,
    report: impl Fn(&UpdateCheckpoint),
) -> Outcome {
    run_foreground_describing(store, viewer, job, playback, interval, None, report)
}

pub fn run_foreground_describing(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    job: &Job,
    playback: &Playback,
    interval: Duration,
    describe: Option<&Describe<'_>>,
    report: impl Fn(&UpdateCheckpoint),
) -> Outcome {
    outcome(traverse(
        store,
        viewer,
        job,
        &playback.stop,
        Some((playback, interval)),
        describe,
        report,
    ))
}

fn outcome(result: Result<(), Stop>) -> Outcome {
    match result {
        Ok(()) => Outcome::Finished,
        Err(Stop::NotRunning) => Outcome::Interrupted(Interruption::NotRunning),
        Err(Stop::Viewer(reason)) => Outcome::UpdateInterrupted(reason),
        Err(Stop::Storage) => Outcome::Storage,
        Err(Stop::LibraryLost | Stop::SuppressionChanged) => Outcome::LibraryLost,
        Err(Stop::CallLimit) => Outcome::CallLimit,
        Err(Stop::Waiting(reason)) => Outcome::Waiting(reason),
        Err(Stop::Place(reason)) => Outcome::Place(reason),
    }
}

fn traverse(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    job: &Job,
    cancel: &Cancel,
    playback: Option<(&Playback, Duration)>,
    describe: Option<&Describe<'_>>,
    report: impl Fn(&UpdateCheckpoint),
) -> Result<(), Stop> {
    let Payload::Update {
        account_id,
        start_item,
        ..
    } = &job.payload
    else {
        return Err(Stop::NotRunning);
    };
    let claim = job.claim();
    let checkpoint = job.checkpoint.as_deref().cloned();
    let mut request = Request {
        claim: &claim,
        step: checkpoint.as_ref().map_or(1, |saved| saved.step + 1),
        cancel,
    };
    request.check()?;
    store.require_import(job, account_id)?;
    let anchor = checkpoint
        .as_ref()
        .map_or(start_item.as_str(), |saved| &saved.anchor);
    if !valid_item(anchor) {
        return Err(UpdateReason::ItemUnavailable.into());
    }
    let mut item = if playback.is_some() {
        viewer.current(&request, account_id, anchor)?
    } else {
        viewer.open(&request, account_id, anchor)?
    };
    item.require_account(account_id)?;
    if item.item_id != anchor {
        return Err(UpdateReason::ItemUnavailable.into());
    }
    let now = || playback.map_or_else(Instant::now, |(playback, _)| playback.state().now());
    let describe = describe.map(|describe| {
        move |request: &Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
            let action = || describe(request, item, original);
            match playback {
                Some((playback, _)) => playback.describe(action),
                None => action(),
            }
        }
    });
    let mut settled = now();
    let mut checkpoint = match checkpoint {
        Some(saved) => {
            if let Some(describe) = describe {
                let description_request = Request {
                    step: saved.step,
                    ..request
                };
                describe(&description_request, &item, None)?;
                report(&saved);
            }
            saved
        }
        None => {
            let reached = acquire_step(
                store,
                viewer,
                &request,
                &item,
                None,
                playback,
                describe.is_some(),
            )?;
            report(&reached.checkpoint);
            if let Some(describe) = describe {
                describe(
                    &request,
                    &item,
                    reached.original.as_deref().map(Vec::as_slice),
                )?;
                report(&reached.checkpoint);
            }
            reached.checkpoint
        }
    };
    loop {
        request.step = checkpoint.step + 1;
        request.check()?;
        if let Some((playback, interval)) = playback {
            playback.wait(settled, interval)?;
            viewer.verify(&request, &item)?.require_page(&item)?;
            playback.wait(settled, interval)?;
        }
        match viewer.next(&request, &item)? {
            Next::End(end) => {
                end.require_page(&item)?;
                if let Some((playback, _)) = playback {
                    playback.wait(Instant::now(), Duration::ZERO)?;
                    viewer.verify(&request, &item)?.require_page(&item)?;
                }
                request.check()?;
                return store.finish(&request, &checkpoint);
            }
            Next::Item(next) => {
                next.require_account(account_id)?;
                if item.document != next.document || item.route.checked_add(1) != Some(next.route) {
                    return Err(UpdateReason::ViewerMoved.into());
                }
                if next.item_id == item.item_id {
                    return Err(UpdateReason::RepeatedItem.into());
                }
                if !valid_item(&next.item_id) {
                    return Err(UpdateReason::ItemUnavailable.into());
                }
                settled = now();
                let reached = acquire_step(
                    store,
                    viewer,
                    &request,
                    &next,
                    Some(&checkpoint),
                    playback,
                    describe.is_some(),
                )?;
                report(&reached.checkpoint);
                if let Some(describe) = describe {
                    describe(
                        &request,
                        &next,
                        reached.original.as_deref().map(Vec::as_slice),
                    )?;
                    report(&reached.checkpoint);
                }
                checkpoint = reached.checkpoint;
                item = next;
            }
        }
    }
}

fn acquire_step(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    request: &Request<'_>,
    item: &VerifiedItem,
    previous: Option<&UpdateCheckpoint>,
    playback: Option<(&Playback, Duration)>,
    describe: bool,
) -> Result<Reached, Stop> {
    match playback {
        None => visit(store, viewer, request, item, previous, None, describe),
        Some((playback, _)) => playback.acquire(|cancel| {
            let request = Request { cancel, ..*request };
            viewer.settle(&request)?;
            viewer.verify(&request, item)?.require_page(item)?;
            visit(
                store,
                viewer,
                &request,
                item,
                previous,
                Some(playback),
                describe,
            )
        }),
    }
}

fn visit(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    request: &Request<'_>,
    item: &VerifiedItem,
    previous: Option<&UpdateCheckpoint>,
    playback: Option<&Playback>,
    describe: bool,
) -> Result<Reached, Stop> {
    loop {
        let hint = store.suppression_hint(item)?;
        match prepare_step(
            store, viewer, request, item, previous, hint, playback, describe,
        ) {
            Err(Stop::SuppressionChanged) => request.check()?,
            result => return result,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_step(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    request: &Request<'_>,
    item: &VerifiedItem,
    previous: Option<&UpdateCheckpoint>,
    hint: SuppressionHint,
    playback: Option<&Playback>,
    describe: bool,
) -> Result<Reached, Stop> {
    request.check()?;
    if hint.marked {
        // A marked slide advances without reading details, fetching a preview
        // or downloading the stored photo.
        return commit_verified(
            store,
            viewer,
            request,
            item,
            PreparedStep {
                previous,
                item,
                details: None,
                image: Image::Unavailable,
                suppression_revision: hint.revision,
                suppression_only: true,
            },
        );
    }
    let (details, image) = match acquire_item(store, viewer, request, item, playback, describe) {
        Ok(acquired) => acquired,
        Err(failure) => {
            // A removal may commit beside a failed acquisition. Reverify the
            // same slide and settle only as suppressed while its marker is
            // current; cancellation, account changes, uncertain identity and
            // storage errors keep their existing stop behavior.
            if !matches!(
                failure,
                Stop::Viewer(
                    UpdateReason::ItemUnavailable | UpdateReason::PhotoDownloadUnavailable
                )
            ) {
                return Err(failure);
            }
            request.check()?;
            viewer.verify(request, item)?.require_page(item)?;
            request.check()?;
            let current = store.suppression_hint(item)?;
            if !current.marked {
                return Err(failure);
            }
            return commit_verified(
                store,
                viewer,
                request,
                item,
                PreparedStep {
                    previous,
                    item,
                    details: None,
                    image: Image::Unavailable,
                    suppression_revision: current.revision,
                    suppression_only: true,
                },
            );
        }
    };
    commit_verified(
        store,
        viewer,
        request,
        item,
        PreparedStep {
            previous,
            item,
            details,
            image,
            suppression_revision: hint.revision,
            suppression_only: false,
        },
    )
}

/// Read the slide's details and image without committing anything, so a failed
/// item acquisition can fall back to the suppression-only step.
fn acquire_item(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    request: &Request<'_>,
    item: &VerifiedItem,
    playback: Option<&Playback>,
    describe: bool,
) -> Result<(Option<Details>, Image), Stop> {
    request.check()?;
    let details = viewer.read(request, item)?;
    request.check()?;
    let image = if (playback.is_some() || describe) && item.kind != Some(Kind::Video) {
        let bytes = match playback {
            Some(playback) => playback.download(|| viewer.download(request, item))?,
            None => viewer.download(request, item)?,
        };
        if bytes.is_empty() || bytes.len() > STORED_PHOTO_LIMIT {
            return Err(UpdateReason::PhotoDownloadUnavailable.into());
        }
        Image::StoredPhoto(Arc::new(bytes))
    } else if store.needs_image(item, details.as_ref())? {
        match viewer.fetch(request, item)? {
            Some(bytes) if !bytes.is_empty() && bytes.len() <= IMAGE_LIMIT => Image::Bytes(bytes),
            _ => Image::Unavailable,
        }
    } else {
        Image::Retained
    };
    Ok((details, image))
}

fn commit_verified(
    store: &impl UpdateStore,
    viewer: &(impl ViewerSource + ?Sized),
    request: &Request<'_>,
    item: &VerifiedItem,
    step: PreparedStep<'_>,
) -> Result<Reached, Stop> {
    request.check()?;
    viewer.verify(request, item)?.require_page(item)?;
    request.check()?;
    let original = match &step.image {
        Image::StoredPhoto(bytes) => Some(bytes.clone()),
        _ => None,
    };
    let checkpoint = store.commit(request, step)?;
    Ok(Reached {
        checkpoint,
        original,
    })
}

#[cfg(test)]
mod tests;
