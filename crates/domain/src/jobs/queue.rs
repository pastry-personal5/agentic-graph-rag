use super::{
    Actions, Cancel, Event, Job, Kind, Phase, Progress, Reason, Rejected, Request, Snapshot, State,
    Trouble, UpdateReason, View,
};
use crate::{ai::WaitReason, import::Interruption};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The job changed first, or its state does not allow the command.
    Rejected,
    /// The library cannot be reached. Nothing more runs until it reopens.
    Unavailable,
}

impl From<Rejected> for StoreError {
    fn from(_: Rejected) -> Self {
        Self::Rejected
    }
}

/// Durable jobs. Each write reads the job behind the library's write lock and
/// changes it only through [`Job::apply`].
pub trait JobStore {
    /// Settle jobs left by a closed app or a lost library, after any commit in
    /// progress. Returns the jobs that changed.
    fn recover(&self, app_closed: bool) -> Result<Vec<Job>, StoreError>;
    /// Add a job, or return the one that the same request created.
    fn add(&self, request: &Request) -> Result<Job, StoreError>;
    fn apply(&self, id: &str, generation: u64, event: &Event) -> Result<Job, StoreError>;
    /// Claim the next queued job unless one is running.
    fn claim(&self) -> Result<Option<Job>, StoreError>;
    fn job(&self, id: &str) -> Result<Option<Job>, StoreError>;
    /// The running job, queued jobs in order, then recently stopped jobs.
    fn active(&self) -> Result<Vec<Job>, StoreError>;
    /// Each account and kind's most recently settled Done or Failed job.
    fn latest(&self) -> Result<Vec<Job>, StoreError>;
    /// Newest jobs first, after the given creation time and ID.
    fn history(
        &self,
        kind: Kind,
        after: Option<(u64, &str)>,
        limit: usize,
    ) -> Result<Vec<Job>, StoreError>;
    fn missing_thumbnails(&self) -> Result<u64, StoreError>;
    fn index_failures(&self) -> Result<Vec<(Option<Job>, u64)>, StoreError> {
        Ok(vec![])
    }
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The runner's last commit also marked the job Done.
    Finished,
    Interrupted(Interruption),
    AccountConflict(crate::import::AccountConflictDetails),
    UpdateInterrupted(UpdateReason),
    Storage,
    LibraryLost,
    IndexModelUnavailable,
    /// Metered tasks wait for a higher call limit.
    CallLimit,
    /// Only tasks that cannot run yet remain.
    Waiting(WaitReason),
    Place(super::PlaceBlock),
    /// Other writes kept changing the library under a removal.
    LibraryChanged,
    CorrectionConflict,
}

pub type Report<'a> = &'a dyn Fn(Phase, Option<Progress>);

/// Does the work of one claimed job. Every write must check the job's claim.
pub trait JobRunner {
    fn run(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome;
    /// Whether the job's source can be opened now.
    fn source_ready(&self, job: &Job) -> bool;

    fn resume_ready(&self, _job: &Job) -> bool {
        true
    }
}

/// What the queue tells whoever is watching. The queue also works unwatched.
#[derive(Clone, Debug)]
pub enum Notice {
    /// A committed change to one job.
    Changed(Box<Job>),
    Progress {
        job_id: String,
        generation: u64,
        phase: Phase,
        progress: Option<Progress>,
    },
    Snapshot(Snapshot),
}

struct Run {
    job_id: String,
    generation: u64,
    cancel: Cancel,
    phase: Option<Phase>,
}

#[derive(Default)]
struct Current {
    run: Option<Run>,
    closed: bool,
}

pub struct JobQueue<S, R> {
    store: S,
    runner: R,
    /// Held while claiming, so a command that stops the job always finds the
    /// run it must cancel.
    current: Mutex<Current>,
    /// Held while reading and sending a snapshot, so the last one sent is the
    /// newest.
    publishing: Mutex<()>,
    /// Must not call back into the queue, which can be locked during a notice.
    notify: Box<dyn Fn(Notice) + Send + Sync>,
}

impl<S: JobStore, R: JobRunner> JobQueue<S, R> {
    /// Settle leftover jobs, then accept commands. `app_closed` is true the
    /// first time this process opens the library.
    pub fn open(
        store: S,
        runner: R,
        app_closed: bool,
        notify: Box<dyn Fn(Notice) + Send + Sync>,
    ) -> Result<Self, StoreError> {
        let queue = Self {
            store,
            runner,
            current: Mutex::default(),
            publishing: Mutex::default(),
            notify,
        };
        for job in queue.store.recover(app_closed)? {
            (queue.notify)(Notice::Changed(Box::new(job)));
        }
        queue.publish()?;
        Ok(queue)
    }

    pub fn start(&self, request: &Request) -> Result<Job, StoreError> {
        let current = self.current();
        let job = self.store.add(request)?;
        (self.notify)(Notice::Changed(Box::new(job.clone())));
        drop(current);
        self.publish()?;
        Ok(job)
    }

    pub fn stop(&self, id: &str, generation: u64) -> Result<Job, StoreError> {
        self.command(id, generation, &Event::Interrupt(Reason::Owner))
    }

    pub fn cancel(&self, id: &str, generation: u64) -> Result<Job, StoreError> {
        self.command(id, generation, &Event::Cancel)
    }

    pub fn resume(&self, id: &str, generation: u64) -> Result<Job, StoreError> {
        let job = self.store.job(id)?.ok_or(StoreError::Rejected)?;
        if (job.needs_source() && !self.runner.source_ready(&job))
            || !self.runner.resume_ready(&job)
        {
            return Err(StoreError::Rejected);
        }
        self.command(id, generation, &Event::Resume)
    }

    pub fn continue_without_capture_places(
        &self,
        id: &str,
        generation: u64,
    ) -> Result<Job, StoreError> {
        self.command(id, generation, &Event::ContinueWithoutCapturePlaces)
    }

    /// Change a queued or stopped job's call limit.
    pub fn limit(&self, id: &str, generation: u64, limit: u32) -> Result<Job, StoreError> {
        self.command(id, generation, &Event::Limit(limit))
    }

    pub fn choose(
        &self,
        id: &str,
        generation: u64,
        selection: super::Selection,
    ) -> Result<Job, StoreError> {
        self.command(id, generation, &Event::Choose(selection))
    }

    fn command(&self, id: &str, generation: u64, event: &Event) -> Result<Job, StoreError> {
        // Hold off the next claim. A resumed job could otherwise start before
        // the check below, which would then end its new run.
        let current = self.current();
        let job = self.store.apply(id, generation, event)?;
        // The commit already fenced the old run. This only ends it sooner.
        if let Some(run) = &current.run
            && run.job_id == id
            && run.generation == generation
        {
            run.cancel.set();
        }
        (self.notify)(Notice::Changed(Box::new(job.clone())));
        drop(current);
        self.publish()?;
        Ok(job)
    }

    /// Run the next queued job to its end. Returns false when nothing can run.
    pub fn run_next(&self) -> Result<bool, StoreError> {
        let cancel = Cancel::default();
        let job = {
            let mut current = self.current();
            if current.closed || current.run.is_some() {
                return Ok(false);
            }
            let Some(job) = self.store.claim()? else {
                return Ok(false);
            };
            current.run = Some(Run {
                job_id: job.id.clone(),
                generation: job.generation,
                cancel: cancel.clone(),
                phase: None,
            });
            job
        };
        (self.notify)(Notice::Changed(Box::new(job.clone())));
        let result = self.publish().and_then(|()| {
            let photo_counts = Mutex::new((job.calls, job.analysis));
            let outcome = self.runner.run(&job, &cancel, &|phase, progress| {
                let mut current = self.current();
                let Some(run) = current.run.as_mut().filter(|run| !run.cancel.is_set()) else {
                    return;
                };
                run.phase = Some(phase);
                drop(current);
                if matches!(
                    phase,
                    Phase::Describing
                        | Phase::Analyzing
                        | Phase::Indexing
                        | Phase::Removing
                        | Phase::Organizing
                ) && let Ok(Some(saved)) = self.store.job(&job.id)
                {
                    let counts = (saved.calls, saved.analysis);
                    let mut previous = photo_counts
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    if counts != *previous && saved.state == State::Running {
                        *previous = counts;
                        (self.notify)(Notice::Changed(Box::new(saved)));
                    }
                }
                (self.notify)(Notice::Progress {
                    job_id: job.id.clone(),
                    generation: job.generation,
                    phase,
                    progress,
                });
            });
            self.settle(&job, outcome)
        });
        self.current().run = None;
        let settled = result?;
        if let Some(job) = settled {
            let added = job.follow_up();
            (self.notify)(Notice::Changed(Box::new(job)));
            if let Some(added) = added
                && let Some(job) = self.store.job(&added)?
            {
                (self.notify)(Notice::Changed(Box::new(job)));
            }
        }
        self.publish()?;
        Ok(true)
    }

    /// Record how a run ended unless a command already did.
    fn settle(&self, job: &Job, outcome: Outcome) -> Result<Option<Job>, StoreError> {
        let event = match outcome {
            Outcome::LibraryLost => return Err(StoreError::Unavailable),
            Outcome::Finished => return self.store.job(&job.id),
            Outcome::IndexModelUnavailable => Event::Interrupt(Reason::IndexModel),
            Outcome::Storage => Event::Interrupt(Reason::Storage),
            Outcome::LibraryChanged => Event::Interrupt(Reason::LibraryChanged),
            Outcome::CorrectionConflict => Event::Interrupt(Reason::CorrectionConflict),
            Outcome::CallLimit => Event::Interrupt(Reason::CallLimit),
            Outcome::Waiting(reason) => Event::Interrupt(Reason::Wait(reason)),
            Outcome::Place(reason) => Event::Interrupt(Reason::Place(reason)),
            Outcome::UpdateInterrupted(
                reason @ (UpdateReason::ImportIncomplete | UpdateReason::RepeatedItem),
            ) => Event::Fail(Reason::Update(reason)),
            Outcome::UpdateInterrupted(reason) => Event::Interrupt(Reason::Update(reason)),
            Outcome::Interrupted(reason) => match interrupted(reason) {
                Some(event) => event,
                None => return Ok(None),
            },
            Outcome::AccountConflict(details) => Event::InterruptDetailed {
                reason: Reason::Source(Interruption::AccountConflict),
                detail: serde_json::to_string(&details).unwrap_or_default(),
            },
        };
        match self.store.apply(&job.id, job.generation, &event) {
            Err(StoreError::Rejected) => Ok(None),
            result => result.map(Some),
        }
    }

    /// Stop claiming jobs and end the current run. Writes no job state. The
    /// next open settles whatever was left.
    pub fn close(&self) {
        let mut current = self.current();
        current.closed = true;
        if let Some(run) = &current.run {
            run.cancel.set();
        }
    }

    pub fn snapshot(&self) -> Result<Snapshot, StoreError> {
        let active = self.store.active()?;
        let mut position = 0;
        let mut troubles = vec![];
        for job in &active {
            if job.state == State::Stopped
                && !matches!(job.reason, Some(Reason::Owner | Reason::AppClosed))
            {
                troubles.push(Trouble::Stopped(job.clone()));
            }
        }
        for job in self.store.latest()? {
            if job.state == State::Failed {
                troubles.push(Trouble::Failed(job));
            } else if job.state == State::Stopped {
                troubles.push(Trouble::Stopped(job));
            } else if job.calls.failed > 0
                || job.progress.is_some_and(|progress| progress.failed > 0)
                || job
                    .checkpoint
                    .as_ref()
                    .is_some_and(|checkpoint| checkpoint.failed > 0)
            {
                troubles.push(Trouble::FailedEntries(job));
            }
        }
        match self.store.missing_thumbnails()? {
            0 => {}
            count => troubles.push(Trouble::MissingThumbnails(count)),
        }
        for (job, count) in self.store.index_failures()? {
            troubles.push(Trouble::IndexFailures { job, count });
        }
        let jobs = active
            .into_iter()
            .map(|job| {
                let place = (job.state == State::Queued).then(|| {
                    position += 1;
                    position
                });
                self.describe(job, place)
            })
            .collect();
        Ok(Snapshot { jobs, troubles })
    }

    /// One job as the snapshot shows it, or a finished job from history.
    pub fn view(&self, id: &str) -> Result<Option<View>, StoreError> {
        let Some(job) = self.store.job(id)? else {
            return Ok(None);
        };
        let place = if job.state == State::Queued {
            self.store
                .active()?
                .iter()
                .filter(|other| other.state == State::Queued)
                .position(|other| other.id == job.id)
                .map(|index| index + 1)
        } else {
            None
        };
        Ok(Some(self.describe(job, place)))
    }

    pub fn history(
        &self,
        kind: Kind,
        after: Option<(u64, &str)>,
        limit: usize,
    ) -> Result<Vec<Job>, StoreError> {
        self.store.history(kind, after, limit)
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    fn describe(&self, job: Job, position: Option<usize>) -> View {
        let phase = self
            .current()
            .run
            .as_ref()
            .filter(|run| run.job_id == job.id && run.generation == job.generation)
            .and_then(|run| run.phase);
        let source = job.needs_source();
        let actions = Actions {
            stop: job.state == State::Running,
            resume: job.state == State::Stopped
                && job.has_room()
                && (!source || self.runner.source_ready(&job))
                && self.runner.resume_ready(&job),
            cancel: matches!(job.state, State::Queued | State::Running | State::Stopped),
            choose: source,
        };
        View {
            job,
            position,
            phase,
            actions,
        }
    }

    pub fn publish(&self) -> Result<(), StoreError> {
        let _order = self
            .publishing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        (self.notify)(Notice::Snapshot(self.snapshot()?));
        Ok(())
    }

    fn current(&self) -> MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether the owner can resolve an interruption, or a new job is needed.
fn interrupted(reason: Interruption) -> Option<Event> {
    use Interruption as I;
    Some(match reason {
        I::NotRunning => return None,
        I::MissingPart
        | I::MixedExport
        | I::RepeatedPart
        | I::SourceChanged
        | I::SourceUnavailable
        | I::UnsupportedSource => Event::Interrupt(Reason::Source(reason)),
        I::AccountConflict
        | I::AccountFileMissing
        | I::InvalidAccount
        | I::LimitExceeded
        | I::SourceDamaged
        | I::UnsupportedInventory => Event::Fail(Reason::Source(reason)),
        // The queue's own checks should prevent these.
        I::BatchKeyConflict
        | I::RequestConflict
        | I::StaleCursor
        | I::UnknownSession
        | I::WrongAccount => Event::Fail(Reason::Internal),
    })
}
