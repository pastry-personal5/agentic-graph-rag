//! Jobs, their transitions and the queue that runs them one at a time.

mod queue;
pub mod tasks;

pub use queue::{JobQueue, JobRunner, JobStore, Notice, Outcome, Report, StoreError};

use crate::{
    ai::WaitReason,
    import::{Account, Counts, Interruption},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Queued,
    Running,
    Stopped,
    Done,
    Failed,
    Canceled,
}

impl State {
    pub const ALL: [Self; 6] = [
        Self::Queued,
        Self::Running,
        Self::Stopped,
        Self::Done,
        Self::Failed,
        Self::Canceled,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.code() == code)
    }
}

/// Why a job is stopped or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    AppClosed,
    Internal,
    IndexModel,
    LibraryUnavailable,
    Owner,
    Storage,
    /// Other writes kept changing the library under a removal.
    LibraryChanged,
    CorrectionConflict,
    Source(Interruption),
    Update(UpdateReason),
    /// Metered tasks wait for a higher call limit.
    CallLimit,
    /// Only tasks that cannot run yet remain.
    Wait(WaitReason),
    Place(PlaceBlock),
}

impl Reason {
    pub fn code(self) -> String {
        match self {
            Self::AppClosed => "app_closed",
            Self::Internal => "internal",
            Self::IndexModel => "index_model",
            Self::LibraryUnavailable => "library_unavailable",
            Self::Owner => "owner",
            Self::Storage => "storage",
            Self::LibraryChanged => "library_changed",
            Self::CorrectionConflict => "correction_conflict",
            Self::Source(reason) => reason.code(),
            Self::Update(reason) => reason.code(),
            Self::CallLimit => "call_limit",
            Self::Place(reason) => reason.code(),
            // Prefixed, so wait codes cannot collide with the others.
            Self::Wait(reason) => return format!("wait:{}", reason.code()),
        }
        .into()
    }

    pub fn from_code(code: &str) -> Option<Self> {
        if let Some(wait) = code.strip_prefix("wait:") {
            return WaitReason::from_code(wait).map(Self::Wait);
        }
        [
            Self::AppClosed,
            Self::Internal,
            Self::IndexModel,
            Self::LibraryUnavailable,
            Self::Owner,
            Self::Storage,
            Self::LibraryChanged,
            Self::CorrectionConflict,
            Self::CallLimit,
        ]
        .into_iter()
        .chain(PlaceBlock::ALL.map(Self::Place))
        .chain(Interruption::ALL.map(Self::Source))
        .chain(UpdateReason::ALL.map(Self::Update))
        .find(|reason| reason.code() == code)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceBlock {
    Credentials,
    Rejected,
    Credits,
    Limited,
    Unavailable,
    Accounting,
}

impl PlaceBlock {
    const ALL: [Self; 6] = [
        Self::Credentials,
        Self::Rejected,
        Self::Credits,
        Self::Limited,
        Self::Unavailable,
        Self::Accounting,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Credentials => "place_credentials",
            Self::Rejected => "place_rejected",
            Self::Credits => "place_credits",
            Self::Limited => "place_limited",
            Self::Unavailable => "place_unavailable",
            Self::Accounting => "place_accounting",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateReason {
    ImportIncomplete,
    ViewerAccount,
    SignedOut,
    AccountUnclear,
    ViewerMoved,
    ViewerUnavailable,
    ItemUnavailable,
    RepeatedItem,
    PhotoDownloadUnavailable,
    LibraryBusy,
}

impl UpdateReason {
    const ALL: [Self; 10] = [
        Self::ImportIncomplete,
        Self::ViewerAccount,
        Self::SignedOut,
        Self::AccountUnclear,
        Self::ViewerMoved,
        Self::ViewerUnavailable,
        Self::ItemUnavailable,
        Self::RepeatedItem,
        Self::PhotoDownloadUnavailable,
        Self::LibraryBusy,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::ImportIncomplete => "import_incomplete",
            Self::ViewerAccount => "viewer_account",
            Self::SignedOut => "signed_out",
            Self::AccountUnclear => "account_unclear",
            Self::ViewerMoved => "viewer_moved",
            Self::ViewerUnavailable => "viewer_unavailable",
            Self::ItemUnavailable => "item_unavailable",
            Self::RepeatedItem => "repeated_item",
            Self::PhotoDownloadUnavailable => "photo_download_unavailable",
            Self::LibraryBusy => "library_busy",
        }
    }
}

/// The export that the owner chose. The paths are private.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    Folder(String),
    Archives(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Import,
    Update,
    Analyze,
    Index,
    Remove,
    Review,
    Concepts,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Update => "update",
            Self::Analyze => "analyze",
            Self::Index => "index",
            Self::Remove => "remove",
            Self::Review => "review",
            Self::Concepts => "concepts",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    Index {
        account_id: Option<String>,
    },
    Analyze {
        account_id: Option<String>,
        all: bool,
        estimated_items: u64,
        /// The call limit of a Review job for these results.
        follow_up: Option<u32>,
    },
    Import {
        selection: Selection,
        reimport: bool,
        look_up_capture_places: bool,
        /// The call limit of an Analyze job for the items this run describes.
        follow_up: Option<u32>,
    },
    Update {
        account_id: String,
        start_item: String,
        /// The same as for Import.
        follow_up: Option<u32>,
    },
    /// Remove whole items from the library, as single removal does.
    Remove {
        /// The ranges the owner confirmed, as the sheet showed them.
        summary: String,
        /// The frozen items. Only a request carries them: the store keeps one
        /// task for each, so a loaded job has none here.
        media_ids: Vec<String>,
    },
    Review {
        scope: ReviewScope,
        /// What setup showed the owner.
        estimated_items: u64,
        estimated_calls: u64,
    },
    /// Place labels in concepts.
    Concepts {
        /// Also labels that an earlier job placed.
        all: bool,
        /// What setup showed the owner.
        estimated_labels: u64,
        estimated_calls: u64,
    },
}

/// Which analyzed items a review checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewScope {
    Filter {
        account_id: Option<String>,
        /// Also items whose current analysis was already reviewed.
        all: bool,
        /// Inclusive days as `YYYY-MM-DD`, read in `zone`.
        from: Option<String>,
        to: Option<String>,
        zone: String,
    },
    /// Exact items. Only a request carries them: the store keeps one row for
    /// each, so a loaded job has none here.
    Selected(Vec<ReviewItem>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewItem {
    pub media_id: String,
    /// The one analysis to review. The item is skipped once it has another.
    pub analysis: Option<String>,
}

impl Payload {
    pub fn import(selection: Selection) -> Self {
        Self::Import {
            selection,
            reimport: false,
            look_up_capture_places: true,
            follow_up: None,
        }
    }

    /// The call limit of the job to add when this one is done, if the owner
    /// asked for one.
    pub fn follow_up(&self) -> Option<u32> {
        match self {
            Self::Import { follow_up, .. }
            | Self::Update { follow_up, .. }
            | Self::Analyze { follow_up, .. } => *follow_up,
            _ => None,
        }
    }

    /// Ask for a follow-up job with its own call limit. Other kinds have none.
    pub fn with_follow_up(mut self, limit: Option<u32>) -> Self {
        if let Self::Import { follow_up, .. }
        | Self::Update { follow_up, .. }
        | Self::Analyze { follow_up, .. } = &mut self
        {
            *follow_up = limit;
        }
        self
    }

    pub fn reimports_removed_photos(&self) -> bool {
        matches!(self, Self::Import { reimport: true, .. })
    }

    pub fn capture_place_preference(&self) -> Option<bool> {
        match self {
            Self::Import {
                look_up_capture_places,
                ..
            } => Some(*look_up_capture_places),
            _ => None,
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Import { .. } => Kind::Import,
            Self::Update { .. } => Kind::Update,
            Self::Analyze { .. } => Kind::Analyze,
            Self::Index { .. } => Kind::Index,
            Self::Remove { .. } => Kind::Remove,
            Self::Review { .. } => Kind::Review,
            Self::Concepts { .. } => Kind::Concepts,
        }
    }

    pub fn export(&self) -> Option<&Selection> {
        match self {
            Self::Import { selection, .. } => Some(selection),
            Self::Update { .. }
            | Self::Analyze { .. }
            | Self::Index { .. }
            | Self::Remove { .. }
            | Self::Review { .. }
            | Self::Concepts { .. } => None,
        }
    }
}

/// The viewer anchor is private and remains usable when its visible occurrence is removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCheckpoint {
    pub step: u64,
    pub anchor: String,
    pub occurrence: Option<String>,
    pub added: u64,
    pub matched: u64,
    pub suppressed: u64,
    pub failed: u64,
}

/// Committed progress of a job's import session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub cursor: u64,
    pub total: u64,
    pub totals: Counts,
    /// Entries with an [`Issue::FAILED`](crate::import::Issue::FAILED) issue.
    pub failed: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnalysisProgress {
    pub total: u64,
    pub succeeded: u64,
    pub skipped: u64,
    pub failed: u64,
    /// Triples that Analyze saved, or changes that Review made.
    pub triples: u64,
    /// Owner corrections that Review disagreed with and left in place.
    pub kept: u64,
    /// Triples that Review checked.
    pub checked: u64,
}

impl AnalysisProgress {
    pub fn settled(self) -> u64 {
        self.succeeded + self.skipped + self.failed
    }
}

/// What the owner asked to run. The caller makes the ID, so repeating a
/// request finds the job it already created.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: String,
    pub account: Account,
    pub payload: Payload,
    /// The call limit that setup saved for this job alone.
    pub limit: u32,
}

/// A job's call allowance and its AI task results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Calls {
    /// Missing on jobs that an earlier schema created, until their first
    /// metered call saves the default.
    pub limit: Option<u32>,
    pub used: u64,
    /// Metered attempts sent or about to be sent, whose outcome is unknown.
    pub reserved: u64,
    /// Description pairs or other AI tasks that failed.
    pub failed: u64,
    pub described: u64,
    pub waiting_analysis: u64,
}

impl Calls {
    pub fn spent(self) -> u64 {
        self.used + self.reserved
    }

    /// Whether one more metered call fits. A missing limit takes `default`.
    pub fn has_room(self, default: u32) -> bool {
        self.spent() < u64::from(self.limit.unwrap_or(default))
    }

    /// Reserve one unit, saving the default limit first if there is none.
    pub fn reserve(&mut self, default: u32) -> bool {
        self.limit.get_or_insert(default);
        let room = self.has_room(default);
        self.reserved += u64::from(room);
        room
    }

    /// Settle a reserved unit as used, or release it when it was never sent.
    pub fn settle(&mut self, sent: bool) {
        self.reserved = self.reserved.saturating_sub(1);
        self.used += u64::from(sent);
    }
}

/// The run that added a job when it was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub job_id: String,
    pub kind: Kind,
}

/// The one job that a run can add. Deriving its ID keeps a second one out.
pub fn follow_up_id(job_id: &str) -> String {
    format!("{job_id}-follow-up")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub account: Account,
    pub payload: Payload,
    pub state: State,
    pub reason: Option<Reason>,
    /// Structured details for the latest reason, when it has useful context.
    pub reason_detail: Option<String>,
    /// The lowest queued sequence runs next.
    pub sequence: i64,
    /// Advances whenever the job leaves Running, which fences its old work.
    pub generation: u64,
    pub created_ms: u64,
    pub started_ms: Option<u64>,
    pub settled_ms: Option<u64>,
    /// Missing until the export has been checked.
    pub progress: Option<Progress>,
    pub checkpoint: Option<Box<UpdateCheckpoint>>,
    pub analysis: Option<AnalysisProgress>,
    /// Why the analysis searches Wikipedia instead of Tavily.
    pub web_reason: Option<String>,
    pub calls: Calls,
    /// How many items the follow-up got when this job was done. Zero added none.
    pub follow_up_items: Option<u64>,
    pub origin: Option<Origin>,
}

/// Identifies one run of a job. Writes require that the run is still current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub job_id: String,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Claim,
    /// Stop, or a condition that the owner must resolve.
    Interrupt(Reason),
    InterruptDetailed {
        reason: Reason,
        detail: String,
    },
    Resume,
    ContinueWithoutCapturePlaces,
    Cancel,
    Finish,
    Fail(Reason),
    /// Choose the export again for a job that its source stopped.
    Choose(Selection),
    /// Change a queued or stopped job's call limit.
    Limit(u32),
}

/// The job changed first, or its state does not allow the event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejected;

/// The lowest and highest sequence among queued jobs.
pub type Queued = Option<(i64, i64)>;

impl Job {
    pub fn new(request: Request, queued: Queued, now_ms: u64) -> Self {
        Self {
            id: request.id,
            account: request.account,
            payload: request.payload,
            state: State::Queued,
            reason: None,
            reason_detail: None,
            sequence: queued.map_or(0, |(_, last)| last + 1),
            generation: 0,
            created_ms: now_ms,
            started_ms: None,
            settled_ms: None,
            progress: None,
            checkpoint: None,
            analysis: None,
            web_reason: None,
            calls: Calls {
                limit: Some(request.limit),
                ..Calls::default()
            },
            follow_up_items: None,
            origin: None,
        }
    }

    /// The ID of the job that this one added when it was done.
    pub fn follow_up(&self) -> Option<String> {
        (self.follow_up_items? > 0).then(|| follow_up_id(&self.id))
    }

    pub fn claim(&self) -> Claim {
        Claim {
            job_id: self.id.clone(),
            generation: self.generation,
        }
    }

    /// Apply one event to the job that the caller saw in `generation`.
    pub fn apply(
        &mut self,
        generation: u64,
        event: &Event,
        queued: Queued,
        now_ms: u64,
    ) -> Result<(), Rejected> {
        if generation != self.generation {
            return Err(Rejected);
        }
        let (state, reason) = match (self.state, event) {
            (State::Queued, Event::Claim) => (State::Running, None),
            (State::Running, Event::Interrupt(reason)) => (State::Stopped, Some(*reason)),
            (State::Running, Event::InterruptDetailed { reason, .. }) => {
                (State::Stopped, Some(*reason))
            }
            (State::Queued, Event::Interrupt(Reason::AppClosed)) => {
                (State::Stopped, Some(Reason::AppClosed))
            }
            (State::Stopped, Event::Resume) if self.has_room() => (State::Queued, None),
            (State::Stopped, Event::ContinueWithoutCapturePlaces)
                if self.payload.kind() == Kind::Import
                    && matches!(self.reason, Some(Reason::Place(_))) =>
            {
                (State::Queued, None)
            }
            (State::Queued | State::Running | State::Stopped, Event::Cancel) => {
                (State::Canceled, None)
            }
            (State::Running, Event::Finish) => (State::Done, None),
            (State::Running, Event::Fail(reason)) => (State::Failed, Some(*reason)),
            (State::Stopped, Event::Choose(selection)) if self.needs_source() => {
                let Payload::Import {
                    selection: export, ..
                } = &mut self.payload
                else {
                    return Err(Rejected);
                };
                *export = selection.clone();
                return Ok(());
            }
            // Settlements that arrive during an edit are already counted.
            (State::Queued | State::Stopped, Event::Limit(limit))
                if u64::from(*limit) >= self.calls.spent() =>
            {
                self.calls.limit = Some(*limit);
                return Ok(());
            }
            _ => return Err(Rejected),
        };
        if self.state == State::Running {
            self.generation += 1;
        }
        match state {
            State::Running => {
                self.started_ms.get_or_insert(now_ms);
            }
            State::Queued => {
                self.sequence = queued.map_or(0, |(first, _)| first - 1);
                self.settled_ms = None;
            }
            _ => self.settled_ms = Some(now_ms),
        }
        (self.state, self.reason) = (state, reason);
        self.reason_detail = match event {
            Event::InterruptDetailed { detail, .. } => Some(detail.clone()),
            _ => None,
        };
        Ok(())
    }

    /// The event that settles a job left behind by a closed app or a lost
    /// library. A lost library keeps queued jobs in place.
    pub fn leftover(&self, app_closed: bool) -> Option<Event> {
        match self.state {
            State::Running | State::Queued if app_closed => {
                Some(Event::Interrupt(Reason::AppClosed))
            }
            State::Running => Some(Event::Interrupt(Reason::LibraryUnavailable)),
            _ => None,
        }
    }

    /// A job stopped at its call limit resumes only once the limit is raised.
    pub fn has_room(&self) -> bool {
        self.reason != Some(Reason::CallLimit) || self.calls.has_room(0)
    }

    /// Whether its source stopped the job.
    pub fn needs_source(&self) -> bool {
        self.payload.kind() == Kind::Import
            && self.state == State::Stopped
            && matches!(self.reason, Some(Reason::Source(_)))
    }
}

/// The part of a run that is in progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Checking,
    Importing,
    Verifying,
    Describing,
    Updating,
    Analyzing,
    Indexing,
    Removing,
    Reviewing,
    Organizing,
}

impl Phase {
    pub fn code(self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Importing => "importing",
            Self::Verifying => "verifying",
            Self::Describing => "describing",
            Self::Updating => "updating",
            Self::Analyzing => "analyzing",
            Self::Indexing => "indexing",
            Self::Removing => "removing",
            Self::Reviewing => "reviewing",
            Self::Organizing => "organizing",
        }
    }
}

/// Commands that a job accepts now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub stop: bool,
    pub resume: bool,
    pub cancel: bool,
    pub choose: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub job: Job,
    /// Place in the queue, counted from one.
    pub position: Option<usize>,
    pub phase: Option<Phase>,
    pub actions: Actions,
}

/// An unresolved condition, derived from committed state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Stopped(Job),
    Failed(Job),
    FailedEntries(Job),
    MissingThumbnails(u64),
    IndexFailures { job: Option<Job>, count: u64 },
}

/// The running job, queued jobs in order and stopped jobs, with every problem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub jobs: Vec<View>,
    pub troubles: Vec<Trouble>,
}

/// Tells running work to give up. Clones share one flag.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests;
