//! AI tasks, their attempts and the call allowance they draw on. Settlement is
//! independent of publication, so a reply can arrive after its job stopped.

use super::{Cancel, Claim, Job, Outcome, State, StoreError};
use crate::{
    ai::{Profile, Task, Throttle, WaitReason},
    evidence::Pass,
    import::{Interruption, Place},
    web::{Search, Source},
};
use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// Attempts per task, charged or not, before the item fails.
pub const ATTEMPTS: u32 = 3;

/// Web searches run one at a time, so items with the same lookup share its
/// answer. One job runs at a time, so a process-wide lock is enough.
static SEARCHES: Mutex<()> = Mutex::new(());

/// Why a task cannot run now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    CallLimit,
    Reason(WaitReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    /// Leased to one run of its job, fenced by the job's generation.
    Leased(u64),
    Waiting(Wait),
    Done,
    Failed,
}

impl TaskState {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Leased(_) => "leased",
            Self::Waiting(_) => "waiting",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

/// One AI task category for one item of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiTask {
    pub job_id: String,
    pub item: String,
    pub category: Task,
    pub state: TaskState,
    /// Attempts made so far, which also numbers the next one.
    pub attempts: u32,
    /// The sampled window of a video frame child, under its Describe task.
    pub frame: Option<u32>,
}

impl AiTask {
    pub fn key(&self) -> String {
        let parent = key(&self.job_id, &self.item, self.category);
        match self.frame {
            Some(ordinal) => frame_key(&parent, ordinal),
            None => parent,
        }
    }
}

/// A video frame child's key: its parent Describe task and window ordinal.
pub fn frame_key(parent: &str, ordinal: u32) -> String {
    format!("{parent}/{ordinal}")
}

pub fn key(job_id: &str, item: &str, category: Task) -> String {
    format!("{job_id}|{item}|{}", category.id())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settlement {
    /// Sent and answered. A used attempt may hold a validated result.
    Used,
    /// Sent, or possibly sent, with no result.
    UsedWithoutResult,
    /// Proven unsent. It used nothing.
    Released,
}

impl Settlement {
    pub fn code(self) -> &'static str {
        match self {
            Self::Used => "used",
            Self::UsedWithoutResult => "used_without_result",
            Self::Released => "released",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Used, Self::UsedWithoutResult, Self::Released]
            .into_iter()
            .find(|settlement| settlement.code() == code)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// `<task key>#<number>`.
    pub id: String,
    pub task: String,
    pub job_id: String,
    pub metered: bool,
    /// The item's input revision when the attempt was sent.
    pub revision: String,
    /// `None` while dispatching.
    pub settled: Option<Settlement>,
    pub result: Option<String>,
}

impl Attempt {
    /// Settle once. Returns false when it was already settled, which leaves
    /// the first settlement in place. `keep` is false once the result can
    /// never be published, so its content is not stored.
    pub fn settle(&mut self, result: Option<&str>, keep: bool) -> bool {
        if self.settled.is_some() {
            return false;
        }
        self.settled = Some(match result {
            Some(_) => Settlement::Used,
            None => Settlement::UsedWithoutResult,
        });
        self.result = result.filter(|_| keep).map(str::to_owned);
        true
    }
}

/// Settle an attempt still `dispatching` when the app reopens the library:
/// its outcome is unknown, so a metered one counts as used.
pub fn abandon(attempt: &mut Attempt, calls: &mut super::Calls) {
    if attempt.settle(None, false) && attempt.metered {
        calls.settle(true);
    }
}

/// A task leased to a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub task: AiTask,
    pub generation: u64,
    /// The item's input revision when it was leased.
    pub revision: String,
    /// A settled attempt whose result has not been published yet.
    pub held: Option<String>,
    /// The item is at a web search.
    pub search: bool,
}

/// The publication fence: the run is current, the item still exists with the
/// revision the attempt used, and the attempt holds a result.
pub fn fence(job: &Job, lease: &Lease, current: Option<&str>, attempt: &Attempt) -> bool {
    job.state == State::Running
        && job.generation == lease.generation
        && current == Some(attempt.revision.as_str())
        && attempt.settled == Some(Settlement::Used)
        && attempt.result.is_some()
}

/// Durable tasks and attempts. Each call is one transaction behind the
/// library's write lock.
pub trait TaskStore: Sync {
    /// Add a ready task for each listed item that has none.
    fn plan(&self, claim: &Claim, category: Task, items: &[String]) -> Result<(), StoreError>;
    /// Make the job's waiting tasks ready again when a run starts.
    fn wake(&self, claim: &Claim) -> Result<(), StoreError>;
    /// Lease up to `limit` ready tasks, or tasks of an older run, to this run.
    fn lease(&self, claim: &Claim, limit: usize) -> Result<Vec<Lease>, StoreError>;
    /// Commit the reservation of a metered call with its `dispatching`
    /// attempt. `None` means the job is at its call limit. A stale lease is
    /// rejected.
    fn reserve(
        &self,
        lease: &Lease,
        metered: bool,
        default_limit: u32,
    ) -> Result<Option<Attempt>, StoreError>;
    /// Release an attempt proven unsent.
    fn release(&self, attempt_id: &str) -> Result<(), StoreError>;
    fn release_capture(&self, attempt_id: &str) -> Result<(), StoreError> {
        self.release(attempt_id)
    }
    /// Settle an attempt in any job state. A repeated settlement returns the
    /// first.
    fn settle(&self, attempt_id: &str, result: Option<&str>) -> Result<Attempt, StoreError>;
    /// Check the fence and mark the task done. A failed check leaves the
    /// settlement unchanged, and drops a result whose item changed or was
    /// removed.
    fn publish(&self, lease: &Lease, attempt_id: &str) -> Result<bool, StoreError>;
    fn park(&self, lease: &Lease, wait: Wait) -> Result<(), StoreError>;
    /// The task ran out of attempts. The job counts it as a problem.
    fn fail(&self, lease: &Lease) -> Result<(), StoreError>;
    fn fail_preparation(&self, lease: &Lease) -> Result<(), StoreError> {
        self.fail(lease)
    }
    fn publish_traced(
        &self,
        lease: &Lease,
        attempt_id: &str,
        _call_id: Option<u64>,
    ) -> Result<bool, StoreError> {
        self.publish(lease, attempt_id)
    }
    fn fail_traced(&self, lease: &Lease, _call_id: Option<u64>) -> Result<(), StoreError> {
        self.fail(lease)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OriginalPhotoMetadata {
    pub format: Option<String>,
    pub capture_date: Option<String>,
    pub capture_ms: Option<i64>,
    pub capture_local_time: Option<String>,
    pub camera_place: Option<Place>,
}

/// A metered call through the one dispatch path.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    Model(Profile),
    Analysis {
        profile: Profile,
        prompt: String,
        signature: String,
        evidence: Vec<crate::evidence::Evidence>,
        pass: Pass,
        provider_version: Option<String>,
    },
    Photo {
        profile: Profile,
        bytes: Vec<u8>,
        media_type: &'static str,
        dimensions: [usize; 2],
        metadata: Box<OriginalPhotoMetadata>,
        /// The time spent converting the photo, or `None` when the original
        /// file is sent unchanged.
        conversion: Option<std::time::Duration>,
        preparation_version: u64,
        provider_version: Option<String>,
    },
    /// One sampled video frame, sent with its elapsed offset.
    Frame {
        profile: Profile,
        png: Vec<u8>,
        dimensions: [usize; 2],
        ordinal: u32,
        offset: crate::media::Offset,
        preparation_version: u64,
        sampling_version: u32,
        provider_version: Option<String>,
    },
    /// One saved preview, checked against an item's claims.
    Review {
        profile: Profile,
        jpeg: Vec<u8>,
        request: Box<crate::review::Request>,
        /// The rejected reply and its problems, when the model repairs it.
        feedback: Option<(String, Vec<String>)>,
        signature: String,
        provider_version: Option<String>,
    },
    /// One batch of labels to place in concepts.
    Concepts {
        profile: Profile,
        prompt: String,
        /// The label numbers that the reply must place.
        numbers: Vec<usize>,
        /// Every item whose label or text the prompt holds.
        media: Vec<String>,
        repair: bool,
        provider_version: Option<String>,
    },
    /// Always metered, even when the service is free.
    Search {
        source: Source,
        search: Search,
        signature: String,
    },
}

impl Call {
    pub fn metered(&self) -> bool {
        match self {
            Self::Model(profile)
            | Self::Photo { profile, .. }
            | Self::Frame { profile, .. }
            | Self::Review { profile, .. }
            | Self::Concepts { profile, .. }
            | Self::Analysis { profile, .. } => profile.kind.spec().metered,
            Self::Search { .. } => true,
        }
    }
}

/// What a provider says about one attempt. Transport retries are off, so
/// each send is one attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Proven never to have reached the provider.
    Unsent,
    UnsentPermanent,
    CaptureUnavailable,
    Answer(String),
    Failed {
        retry: bool,
    },
    /// The call ended without a known outcome.
    Unknown,
    /// Ask again after `wait`, or not in this run.
    Later {
        sent: bool,
        wait: Option<Duration>,
    },
}

pub trait Provider: Sync {
    fn send(&self, attempt: &Attempt, call: &Call) -> Reply;
    /// The optional correlation ID is process-local and never persisted.
    fn send_traced(&self, attempt: &Attempt, call: &Call) -> (Reply, Option<u64>) {
        (self.send(attempt, call), None)
    }
    fn send_leased(&self, _lease: &Lease, attempt: &Attempt, call: &Call) -> (Reply, Option<u64>) {
        self.send_traced(attempt, call)
    }
    fn ready(&self) -> bool {
        true
    }
    fn decision(&self, _lease: &Lease, _attempt: Option<&str>, _stage: &str) {}
    /// Called right after the pause that follows each sent call, even when it
    /// took no time.
    fn slept(&self, _lease: &Lease, _attempt: &str, _time: Duration) {}
}

pub trait Clock: Sync {
    fn sleep(&self, delay: Duration);
}

/// The wall clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn sleep(&self, delay: Duration) {
        thread::sleep(delay);
    }
}

/// How one attempt ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Answer(Attempt),
    AtCapacity,
    CaptureUnavailable,
    /// Retry with a new attempt if the bound allows.
    Again,
    /// The same, after the wait that a web search needs.
    Later(Option<Duration>),
    /// The provider refused for good.
    Refused,
    /// The lease was fenced.
    Stale,
}

pub type Resolve<'a> = dyn Fn(Task) -> Result<Profile, WaitReason> + Sync + 'a;

pub enum Preparation {
    Send(Box<Call>),
    /// The item moved on without a call. It is leased again if work is left.
    Moved,
    Fail,
    Stop(Outcome),
}

pub struct Dispatcher<'a, S> {
    pub store: &'a S,
    pub provider: &'a dyn Provider,
    pub clock: &'a dyn Clock,
    /// The frozen profile checked with fresh support, at each dispatch. See
    /// [`crate::ai::dispatch_profile`].
    pub profile: &'a Resolve<'a>,
    /// The Settings default, saved on a job that has no limit yet.
    pub default_limit: u32,
    pub cancel: &'a Cancel,
    /// The Settings pause after each sent call.
    pub throttle: Throttle,
    /// The Settings number of requests in flight at once.
    pub workers: usize,
}

impl<S: TaskStore> Dispatcher<'_, S> {
    /// Reserve, send, then release or settle. Every metered call goes here.
    pub fn attempt(&self, lease: &Lease, call: &Call) -> Result<(Sent, Option<u64>), StoreError> {
        if !self.provider.ready() {
            return Ok((Sent::CaptureUnavailable, None));
        }
        let attempt = match self
            .store
            .reserve(lease, call.metered(), self.default_limit)
        {
            Ok(Some(attempt)) => attempt,
            Ok(None) => return Ok((Sent::AtCapacity, None)),
            Err(StoreError::Rejected) => return Ok((Sent::Stale, None)),
            Err(error) => return Err(error),
        };
        let started = Instant::now();
        let (reply, call_id) = self.provider.send_leased(lease, &attempt, call);
        let settlement = match &reply {
            Reply::Unsent
            | Reply::UnsentPermanent
            | Reply::CaptureUnavailable
            | Reply::Later { sent: false, .. } => "released",
            Reply::Answer(_) => "used",
            _ => "used_without_result",
        };
        // The pause is for AI backends.
        let pause = (settlement != "released" && !matches!(call, Call::Search { .. }))
            .then(|| self.throttle.pause(started.elapsed()));
        let sent = match reply {
            Reply::Unsent => {
                self.store.release(&attempt.id)?;
                Sent::Again
            }
            Reply::CaptureUnavailable => {
                self.store.release_capture(&attempt.id)?;
                Sent::CaptureUnavailable
            }
            Reply::UnsentPermanent => {
                self.store.release(&attempt.id)?;
                Sent::Refused
            }
            Reply::Answer(text) => Sent::Answer(self.store.settle(&attempt.id, Some(&text))?),
            Reply::Failed { retry: false } => {
                self.store.settle(&attempt.id, None)?;
                Sent::Refused
            }
            Reply::Later { sent, wait } => {
                if sent {
                    self.store.settle(&attempt.id, None)?;
                } else {
                    self.store.release(&attempt.id)?;
                }
                Sent::Later(wait)
            }
            Reply::Unknown if !matches!(call, Call::Model(_)) => {
                self.store.settle(&attempt.id, None)?;
                Sent::Refused
            }
            // Reading the excerpts is optional, so it is paid for once.
            Reply::Failed { .. }
                if matches!(
                    call,
                    Call::Analysis {
                        pass: Pass::Read,
                        ..
                    }
                ) =>
            {
                self.store.settle(&attempt.id, None)?;
                Sent::Refused
            }
            Reply::Failed { retry: true } | Reply::Unknown => {
                self.store.settle(&attempt.id, None)?;
                Sent::Again
            }
        };
        self.provider.decision(lease, Some(&attempt.id), settlement);
        // After the settle, so a stop during the pause keeps the answer.
        if let Some(pause) = pause {
            let slept = self.pause(pause);
            self.provider.slept(lease, &attempt.id, slept);
        }
        Ok((sent, call_id))
    }

    /// Sleeps in steps of at most a second, so a stop ends the pause. Returns
    /// the time slept.
    fn pause(&self, pause: Duration) -> Duration {
        let mut left = pause;
        while !left.is_zero() && !self.cancel.is_set() {
            let step = left.min(Duration::from_secs(1));
            self.clock.sleep(step);
            left -= step;
        }
        pause - left
    }

    /// Run one leased task. Returns why it waits, if it does.
    fn task(
        &self,
        lease: &Lease,
        prepare: &(impl Fn(&Lease, Profile) -> Result<Preparation, StoreError> + Sync),
    ) -> Result<Option<Outcome>, StoreError> {
        // A result kept from a stopped run needs no new reservation.
        if let Some(held) = &lease.held
            && self.store.publish(lease, held)?
        {
            self.provider
                .decision(lease, Some(held), "publication_processed");
            return Ok(None);
        }
        let profile = match (self.profile)(lease.task.category) {
            Ok(profile) => profile,
            Err(reason) => {
                self.store.park(lease, Wait::Reason(reason))?;
                self.provider.decision(lease, None, "qualification_wait");
                return Ok(Some(Outcome::Waiting(reason)));
            }
        };
        if lease.task.attempts >= ATTEMPTS {
            self.store.fail(lease)?;
            return Ok(None);
        }
        // Held from the check for a saved answer until the new one is saved.
        let _search = lease
            .search
            .then(|| SEARCHES.lock().unwrap_or_else(PoisonError::into_inner));
        let call = match prepare(lease, profile)? {
            Preparation::Send(call) => *call,
            Preparation::Moved => return Ok(None),
            Preparation::Fail => {
                self.store.fail_preparation(lease)?;
                self.provider.decision(lease, None, "preparation_failed");
                return Ok(None);
            }
            Preparation::Stop(outcome) => return Ok(Some(outcome)),
        };
        let mut last_call_id = None;
        for number in lease.task.attempts.. {
            if self.cancel.is_set() {
                return Ok(None);
            }
            if number >= ATTEMPTS {
                self.store.fail_traced(lease, last_call_id)?;
                return Ok(None);
            }
            let (sent, call_id) = self.attempt(lease, &call)?;
            last_call_id = call_id;
            match sent {
                Sent::Answer(attempt) => {
                    // A fenced result stays with its attempt for reuse.
                    let published = self.store.publish_traced(lease, &attempt.id, call_id)?;
                    self.provider.decision(
                        lease,
                        Some(&attempt.id),
                        if published {
                            "publication_processed"
                        } else {
                            "publication_fenced"
                        },
                    );
                    return Ok(None);
                }
                Sent::CaptureUnavailable => {
                    let reason = WaitReason::CaptureUnavailable;
                    self.store.park(lease, Wait::Reason(reason))?;
                    return Ok(Some(Outcome::Waiting(reason)));
                }
                Sent::AtCapacity => {
                    self.store.park(lease, Wait::CallLimit)?;
                    return Ok(Some(Outcome::CallLimit));
                }
                Sent::Refused => {
                    self.store.fail_traced(lease, call_id)?;
                    self.provider.decision(lease, None, "task_failed");
                    return Ok(None);
                }
                Sent::Stale => return Ok(None),
                Sent::Later(Some(wait)) if number + 1 < ATTEMPTS => {
                    self.pause(wait);
                }
                Sent::Later(_) => {
                    let reason = WaitReason::WebSearch;
                    self.store.park(lease, Wait::Reason(reason))?;
                    self.provider.decision(lease, None, "web_search_wait");
                    return Ok(Some(Outcome::Waiting(reason)));
                }
                Sent::Again if number + 1 < ATTEMPTS => {
                    self.clock.sleep(Duration::from_secs(1 << number));
                }
                Sent::Again => {}
            }
        }
        unreachable!("the attempt bound ends the loop")
    }

    /// Run the job's tasks until none is ready. Returns how the run must stop,
    /// or `None` when every task is done or failed.
    pub fn run(&self, claim: &Claim) -> Option<Outcome> {
        self.run_prepared(claim, |_, profile| {
            Ok(Preparation::Send(Box::new(Call::Model(profile))))
        })
    }

    pub fn run_prepared(
        &self,
        claim: &Claim,
        prepare: impl Fn(&Lease, Profile) -> Result<Preparation, StoreError> + Sync,
    ) -> Option<Outcome> {
        self.run_reporting(claim, prepare, || {})
    }

    pub fn run_reporting(
        &self,
        claim: &Claim,
        prepare: impl Fn(&Lease, Profile) -> Result<Preparation, StoreError> + Sync,
        settled: impl Fn(),
    ) -> Option<Outcome> {
        self.run_observing(claim, prepare, settled, false)
    }

    /// Deliver each settlement on the calling thread before the group finishes.
    pub fn run_reporting_each(
        &self,
        claim: &Claim,
        prepare: impl Fn(&Lease, Profile) -> Result<Preparation, StoreError> + Sync,
        settled: impl Fn(),
    ) -> Option<Outcome> {
        self.run_observing(claim, prepare, settled, true)
    }

    fn run_observing(
        &self,
        claim: &Claim,
        prepare: impl Fn(&Lease, Profile) -> Result<Preparation, StoreError> + Sync,
        settled: impl Fn(),
        each: bool,
    ) -> Option<Outcome> {
        let ended = |error| match error {
            StoreError::Unavailable => Some(Outcome::LibraryLost),
            StoreError::Rejected => Some(Outcome::Interrupted(Interruption::NotRunning)),
        };
        if let Err(error) = self.store.wake(claim) {
            return ended(error);
        }
        let waits = Mutex::new(vec![]);
        loop {
            if self.cancel.is_set() {
                return Some(Outcome::Interrupted(Interruption::NotRunning));
            }
            let leases = match self.store.lease(claim, self.workers * 4) {
                Ok(leases) if leases.is_empty() => break,
                Ok(leases) => Mutex::new(VecDeque::from(leases)),
                Err(error) => return ended(error),
            };
            let failure = Mutex::new(None);
            thread::scope(|scope| {
                let (completed, settlements) = std::sync::mpsc::channel();
                for _ in 0..self.workers {
                    let completed = completed.clone();
                    let leases = &leases;
                    let prepare = &prepare;
                    let waits = &waits;
                    let failure = &failure;
                    scope.spawn(move || {
                        loop {
                            // Release the queue before the call, so the other
                            // workers can send at the same time.
                            let next = leases.lock().unwrap().pop_front();
                            let Some(lease) = next else { break };
                            match self.task(&lease, prepare) {
                                Ok(Some(wait)) => waits.lock().unwrap().push(wait),
                                Ok(None) => {}
                                Err(error) => {
                                    *failure.lock().unwrap() = Some(error);
                                    self.cancel.set();
                                }
                            }
                            if each {
                                let _ = completed.send(());
                            }
                        }
                    });
                }
                drop(completed);
                for () in settlements {
                    settled();
                }
            });
            if !each {
                settled();
            }
            if let Some(error) = failure.into_inner().unwrap() {
                return ended(error);
            }
        }
        if self.cancel.is_set() {
            return Some(Outcome::Interrupted(Interruption::NotRunning));
        }
        let waits = waits.into_inner().unwrap();
        waits
            .iter()
            .find(|outcome| !matches!(outcome, Outcome::Waiting(_) | Outcome::CallLimit))
            .cloned()
            .or_else(|| {
                waits
                    .iter()
                    .find(|outcome| matches!(outcome, Outcome::CallLimit))
                    .cloned()
            })
            .or_else(|| waits.into_iter().next())
    }
}

#[cfg(test)]
#[path = "tasks_tests.rs"]
mod tests;
