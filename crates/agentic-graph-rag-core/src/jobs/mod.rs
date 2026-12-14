//! Jobs, their transitions and the queue that runs them one at a time.

mod queue;

pub use queue::{JobQueue, JobRunner, JobStore, Notice, Outcome, Report, StoreError};

use crate::import::{Account, Counts, Interruption};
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
    LibraryUnavailable,
    Owner,
    Storage,
    Source(Interruption),
    Update(UpdateReason),
}

impl Reason {
    pub fn code(self) -> &'static str {
        match self {
            Self::AppClosed => "app_closed",
            Self::Internal => "internal",
            Self::LibraryUnavailable => "library_unavailable",
            Self::Owner => "owner",
            Self::Storage => "storage",
            Self::Source(reason) => reason.code(),
            Self::Update(reason) => reason.code(),
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [
            Self::AppClosed,
            Self::Internal,
            Self::LibraryUnavailable,
            Self::Owner,
            Self::Storage,
        ]
        .into_iter()
        .chain(Interruption::ALL.map(Self::Source))
        .chain(UpdateReason::ALL.map(Self::Update))
        .find(|reason| reason.code() == code)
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
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Update => "update",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    Import(Selection),
    Update {
        account_id: String,
        start_item: String,
    },
}

impl Payload {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Import(_) => Kind::Import,
            Self::Update { .. } => Kind::Update,
        }
    }

    pub fn export(&self) -> Option<&Selection> {
        match self {
            Self::Import(selection) => Some(selection),
            Self::Update { .. } => None,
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

/// What the owner asked to run. The caller makes the ID, so repeating a
/// request finds the job it already created.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: String,
    pub account: Account,
    pub payload: Payload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub account: Account,
    pub payload: Payload,
    pub state: State,
    pub reason: Option<Reason>,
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
    Resume,
    Cancel,
    Finish,
    Fail(Reason),
    /// Choose the export again for a job that its source stopped.
    Choose(Selection),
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
            sequence: queued.map_or(0, |(_, last)| last + 1),
            generation: 0,
            created_ms: now_ms,
            started_ms: None,
            settled_ms: None,
            progress: None,
            checkpoint: None,
        }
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
            (State::Queued, Event::Interrupt(Reason::AppClosed)) => {
                (State::Stopped, Some(Reason::AppClosed))
            }
            (State::Stopped, Event::Resume) => (State::Queued, None),
            (State::Queued | State::Running | State::Stopped, Event::Cancel) => {
                (State::Canceled, None)
            }
            (State::Running, Event::Finish) => (State::Done, None),
            (State::Running, Event::Fail(reason)) => (State::Failed, Some(*reason)),
            (State::Stopped, Event::Choose(selection)) if self.needs_source() => {
                self.payload = Payload::Import(selection.clone());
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
    Updating,
}

impl Phase {
    pub fn code(self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Importing => "importing",
            Self::Verifying => "verifying",
            Self::Updating => "updating",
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
