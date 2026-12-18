//! Threads and library access for the job queue. The queue itself decides what
//! runs. Nothing here depends on Qt or on an open window.

use crate::{
    app_log::{AppLog, Level},
    local_library::{Connection, Failure, IssueRow, Jobs, ViewerIssue, Writable},
    takeout_import::{ImportRunner, source},
};
use agentic_graph_rag_core::{
    browse::{Duplicates, Position},
    import::Interruption,
    jobs::{
        Actions, Claim, Job, JobQueue, JobStore, Kind, Notice, Outcome, Reason, Request, Selection,
        State, StoreError, View,
    },
    update::{self, Playback, ViewerPort},
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub const HISTORY_PAGE: usize = 50;
pub const ISSUE_PAGE: usize = 100;
pub const DUPLICATE_PAGE: usize = 48;

pub type Sink = Box<dyn Fn(Update) + Send + Sync>;

pub enum Act {
    Stop,
    Resume,
    ContinueWithoutCapturePlaces,
    Cancel,
    Choose(Selection),
    Limit(u32),
}

pub enum Command {
    /// Send updates here from now on.
    Attach(Sink),
    /// A library check settled. `None` means the library cannot be used now.
    Library(Option<Ready>),
    Start(Request),
    EstimateAnalysis {
        request: u64,
        account: Option<String>,
    },
    StartAnalysis {
        id: String,
        account: Option<String>,
        all: bool,
        limit: u32,
    },
    StartUpdate {
        request: Request,
        resume: Option<String>,
        seconds: u32,
    },
    PauseUpdate,
    ContinueUpdate,
    StopUpdate,
    UpdateChanged {
        epoch: u64,
        id: String,
    },
    UpdateEnded {
        epoch: u64,
        id: String,
        generation: u64,
    },
    Act {
        id: String,
        generation: u64,
        act: Act,
    },
    View(String),
    RefreshPlaceJobs,
    History(Kind, Option<(u64, String)>),
    DeleteImportHistory(String),
    Issues {
        id: String,
        request: u64,
        failed: bool,
        after: Option<IssueRow>,
    },
    ViewerIssues {
        id: String,
        request: u64,
        failed: bool,
        after: Option<(i64, String)>,
    },
    Duplicates {
        id: String,
        request: u64,
        after: Option<Position>,
    },
    UpdateCopies {
        id: String,
        request: u64,
        likely: bool,
        after: Option<Position>,
    },
    /// Check an export that the owner chose.
    Check {
        request: u64,
        paths: Vec<String>,
    },
    Upgrade(PathBuf),
    /// The runner has nothing more to do with this opening of the library.
    Idle {
        epoch: u64,
        lost: bool,
    },
    Close,
}

#[derive(Clone)]
pub struct Ready {
    pub library_id: String,
    pub upgrade_required: bool,
}

/// `epoch` counts openings of the library, so a receiver can drop updates from
/// an earlier one.
pub enum Update {
    State {
        epoch: u64,
        library_id: String,
        state: &'static str,
    },
    Notice {
        epoch: u64,
        notice: Notice,
        hidden_from_history: bool,
    },
    ImportHistoryDeleted {
        epoch: u64,
        id: String,
    },
    History {
        epoch: u64,
        kind: Kind,
        rows: Vec<Job>,
        first: bool,
    },
    ImportAccounts {
        epoch: u64,
        addresses: Vec<String>,
    },
    View {
        epoch: u64,
        id: String,
        view: Option<View>,
    },
    Issues {
        epoch: u64,
        id: String,
        request: u64,
        failed: bool,
        rows: Vec<IssueRow>,
        first: bool,
    },
    ViewerIssues {
        epoch: u64,
        id: String,
        request: u64,
        failed: bool,
        after: Option<(i64, String)>,
        root: PathBuf,
        rows: Vec<ViewerIssue>,
    },
    Duplicates {
        epoch: u64,
        id: String,
        request: u64,
        after: Option<Position>,
        /// Where the previews are stored.
        root: PathBuf,
        /// Nothing until the import has finished.
        page: Option<Duplicates>,
    },
    ViewerCopies {
        epoch: u64,
        id: String,
        request: u64,
        likely: bool,
        after: Option<Position>,
        root: PathBuf,
        page: Option<Duplicates>,
    },
    Checked {
        request: u64,
        result: Result<Selection, Interruption>,
    },
    Started(Job),
    AnalysisEstimate {
        epoch: u64,
        request: u64,
        value: Option<serde_json::Value>,
    },
    /// A command did not apply, or its outcome could not be confirmed.
    Playback {
        state: &'static str,
        seconds: u32,
    },
    Refused(&'static str),
    UpgradeFailed(&'static str),
}

struct OpenQueue {
    epoch: u64,
    queue: JobQueue<Jobs, ImportRunner>,
    library: Arc<Writable>,
    hidden_imports: Arc<Mutex<HashSet<String>>>,
    /// The last library check failed, so no new job starts.
    suspended: AtomicBool,
    /// The queue runner has finished its initial recovery of staged assets.
    assets_ready: AtomicBool,
    _owner: File,
}

type Shared<T> = Arc<Mutex<Option<T>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct ForegroundRun {
    id: String,
    library_id: String,
    generation: u64,
    epoch: u64,
    playback: Playback,
    seconds: u32,
    closing: Arc<AtomicBool>,
    library_lost: Arc<AtomicBool>,
    thread: JoinHandle<Option<(Claim, Reason)>>,
}

struct Service {
    photos: Option<Arc<crate::photo_text::Service>>,
    foreground: Option<ForegroundRun>,
    pending_update_stops: HashMap<String, (Claim, Reason)>,
    playback_status: (&'static str, u32),
    commands: Sender<Command>,
    connection: Arc<Mutex<Connection>>,
    viewer: ViewerPort,
    log: Option<Arc<AppLog>>,
    sink: Shared<Sink>,
    open: Shared<Arc<OpenQueue>>,
    /// The previous opening, until the runner lets go of its lock file.
    closing: Weak<OpenQueue>,
    wake: SyncSender<()>,
    ready: Option<Ready>,
    /// Libraries that this process already opened.
    seen: HashSet<String>,
    epoch: u64,
    state: &'static str,
}

impl Service {
    fn run(mut self, commands: &Receiver<Command>) {
        loop {
            self.publish_playback();
            let command = if self
                .foreground
                .as_ref()
                .is_some_and(|run| !run.thread.is_finished())
            {
                match commands.recv_timeout(Duration::from_millis(100)) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                let Ok(command) = commands.recv() else { break };
                command
            };
            match command {
                Command::Close => break,
                Command::Attach(sink) => {
                    *lock(&self.sink) = Some(sink);
                    self.set_state(self.state);
                    if let Some(open) = self.current() {
                        self.publish_import_accounts(&open);
                    }
                }
                Command::Library(ready) => self.library(ready),
                Command::Idle { epoch, lost } => self.idle(epoch, lost),
                Command::StartUpdate {
                    request,
                    resume,
                    seconds,
                } => {
                    if let Err(failure) = self.start_update(request, resume.as_deref(), seconds) {
                        self.send(Update::Refused(failure.code()));
                    }
                }
                Command::PauseUpdate => {
                    if let Some(run) = &self.foreground {
                        run.playback.pause();
                    }
                }
                Command::ContinueUpdate => {
                    if let Some(run) = &self.foreground
                        && let Some(open) = self.current()
                    {
                        match open.library.check_update_writer() {
                            Ok(()) => run.playback.resume(),
                            Err(failure) => self.send(Update::Refused(failure.code())),
                        }
                    }
                }
                Command::StopUpdate => {
                    if let Some(run) = &self.foreground {
                        run.playback.stop();
                    }
                }
                Command::UpdateEnded {
                    epoch,
                    id,
                    generation,
                } => {
                    if self.foreground.as_ref().is_some_and(|run| {
                        run.epoch == epoch && run.id == id && run.generation == generation
                    }) && let Some(run) = self.foreground.take()
                    {
                        self.join_foreground(run);
                    }
                    self.publish_update(epoch, &id);
                }
                Command::UpdateChanged { epoch, id } => self.publish_update(epoch, &id),
                Command::Upgrade(backup) => self.upgrade(&backup),
                Command::Check { request, paths } => self.send(Update::Checked {
                    request,
                    result: source::choose(paths),
                }),
                other => self.with_queue(other),
            }
        }
        self.retire();
    }

    fn publish_update(&mut self, epoch: u64, id: &str) {
        let Some(open) = self.current().filter(|open| open.epoch == epoch) else {
            return;
        };
        if self.settle_update_stop(&open.library).is_err() {
            return;
        }
        if let Ok(Some(job)) = open.queue.store().job(id) {
            self.send(Update::Notice {
                epoch,
                notice: Notice::Changed(Box::new(job)),
                hidden_from_history: false,
            });
        }
        let _ = open.queue.publish();
    }

    fn publish_playback(&mut self) {
        let status = self
            .foreground
            .as_ref()
            .filter(|run| !run.thread.is_finished())
            .map_or(("", 0), |run| (run.playback.status(), run.seconds));
        if self.playback_status != status {
            self.playback_status = status;
            self.send(Update::Playback {
                state: status.0,
                seconds: status.1,
            });
        }
    }

    fn send(&self, update: Update) {
        if let Some(sink) = &*lock(&self.sink) {
            sink(update);
        }
    }

    fn publish_import_accounts(&self, open: &OpenQueue) {
        if let Ok(addresses) = open.queue.store().import_accounts() {
            self.send(Update::ImportAccounts {
                epoch: open.epoch,
                addresses,
            });
        }
    }

    fn set_state(&mut self, state: &'static str) {
        if state != self.state
            && !matches!(state, "ready" | "checking" | "upgrading")
            && let Some(log) = &self.log
        {
            log.record(Level::Warn, "jobs", state);
        }
        self.state = state;
        self.send(Update::State {
            epoch: self.epoch,
            library_id: self
                .ready
                .as_ref()
                .map(|ready| ready.library_id.clone())
                .unwrap_or_default(),
            state,
        });
    }

    fn current(&self) -> Option<Arc<OpenQueue>> {
        lock(&self.open).clone()
    }

    fn join_foreground(&mut self, run: ForegroundRun) {
        if let Ok(Some(stop)) = run.thread.join() {
            self.pending_update_stops.insert(run.library_id, stop);
        }
    }

    fn settle_update_stop(&mut self, library: &Arc<Writable>) -> Result<(), Failure> {
        if let Some(stop) = self.pending_update_stops.get(&library.library_id) {
            Jobs(library.clone()).recover_updates(Some(stop))?;
            self.pending_update_stops.remove(&library.library_id);
        }
        Ok(())
    }

    fn stop_update_for_library_loss(&self) {
        if let Some(run) = &self.foreground {
            run.library_lost.store(true, Ordering::Relaxed);
            run.playback.stop();
        }
    }

    /// End the running job without recording anything, and let the runner
    /// release the library.
    fn retire(&mut self) {
        if let Some(run) = self.foreground.take() {
            run.closing.store(true, Ordering::Relaxed);
            run.playback.stop();
            self.join_foreground(run);
        }
        if let Some(open) = lock(&self.open).take() {
            open.queue.close();
            self.closing = Arc::downgrade(&open);
        }
    }

    fn library(&mut self, ready: Option<Ready>) {
        let Some(ready) = ready else {
            self.ready = None;
            self.stop_update_for_library_loss();
            if let Some(open) = self.current() {
                open.suspended.store(true, Ordering::Relaxed);
            }
            self.set_state("unavailable");
            return;
        };
        let same = self
            .current()
            .filter(|open| !ready.upgrade_required && open.library.library_id == ready.library_id);
        self.ready = Some(ready);
        if let Some(open) = same {
            // A restarted service leaves this opening bound to its old process.
            if self.settle_update_stop(&open.library).is_err()
                || open.suspended.load(Ordering::Relaxed) && open.queue.publish().is_err()
            {
                drop(open);
                self.retire();
                return self.reopen();
            }
            if open.suspended.swap(false, Ordering::Relaxed) || self.state != "ready" {
                self.set_state("ready");
            }
            let _ = self.wake.try_send(());
            return;
        }
        self.retire();
        self.reopen();
    }

    fn idle(&mut self, epoch: u64, lost: bool) {
        if lost && self.current().is_some_and(|open| open.epoch == epoch) {
            self.stop_update_for_library_loss();
            self.retire();
            // The next successful check opens the library again.
            self.set_state("unavailable");
        } else if self.current().is_none() && self.state == "checking" {
            self.reopen();
        }
    }

    fn reopen(&mut self) {
        let Some(ready) = self.ready.clone() else {
            return;
        };
        if ready.upgrade_required {
            return self.set_state("upgrade_required");
        }
        self.set_state("checking");
        // The runner still holds the previous opening. Its Idle comes back here.
        if self.closing.upgrade().is_some() {
            return;
        }
        match self.open_queue(&ready.library_id) {
            Ok(open) => {
                self.seen.insert(ready.library_id);
                *lock(&self.open) = Some(open);
                self.set_state("ready");
                if let Some(open) = self.current() {
                    self.publish_import_accounts(&open);
                }
                self.with_queue(Command::History(Kind::Import, None));
                self.with_queue(Command::History(Kind::Update, None));
                self.with_queue(Command::History(Kind::Analyze, None));
                let _ = self.wake.try_send(());
            }
            Err(reason) => self.set_state(reason.code()),
        }
    }

    fn open_queue(&mut self, library_id: &str) -> Result<Arc<OpenQueue>, Failure> {
        let mut library = lock(&self.connection).open_writable()?;
        library.photos = self.photos.clone();
        library.places = self
            .photos
            .as_ref()
            .and_then(|photos| photos.places.clone());
        let library = Arc::new(library);
        if library.library_id != library_id {
            return Err(Failure::WrongLibrary);
        }
        let owner = library.lock_queue()?;
        self.epoch += 1;
        let epoch = self.epoch;
        self.set_state("checking");
        let (sink, log) = (self.sink.clone(), self.log.clone());
        let jobs = Jobs(library.clone());
        let hidden_imports = Arc::new(Mutex::new(jobs.hidden_import_ids()?));
        let hidden_for_notices = hidden_imports.clone();
        jobs.recover_updates(self.pending_update_stops.get(library_id))?;
        self.pending_update_stops.remove(library_id);
        let queue = JobQueue::open(
            jobs,
            ImportRunner(library.clone()),
            !self.seen.contains(library_id),
            Box::new(move |notice| {
                if let (Notice::Changed(job), Some(log)) = (&notice, &log) {
                    log.record(Level::Info, "jobs", job.state.code());
                }
                let hidden = lock(&hidden_for_notices);
                let hidden_from_history =
                    matches!(&notice, Notice::Changed(job) if hidden.contains(&job.id));
                if let Some(sink) = &*lock(&sink) {
                    sink(Update::Notice {
                        epoch,
                        notice,
                        hidden_from_history,
                    });
                }
            }),
        )
        .map_err(|_| Failure::Unavailable)?;
        Ok(Arc::new(OpenQueue {
            epoch,
            queue,
            library,
            hidden_imports,
            suspended: AtomicBool::new(false),
            assets_ready: AtomicBool::new(false),
            _owner: owner,
        }))
    }

    fn upgrade(&mut self, backup: &std::path::Path) {
        if self.state != "upgrade_required" {
            return;
        }
        self.set_state("upgrading");
        let result = lock(&self.connection).upgrade(backup);
        match result {
            Ok(()) => {
                if let Some(ready) = &mut self.ready {
                    ready.upgrade_required = false;
                }
                self.reopen();
            }
            Err(reason) => {
                if let Some(log) = &self.log {
                    log.record(Level::Warn, "library_upgrade", reason.code());
                }
                self.set_state("upgrade_required");
                self.send(Update::UpgradeFailed(reason.code()));
            }
        }
    }

    fn start_update(
        &mut self,
        request: Request,
        resume: Option<&str>,
        seconds: u32,
    ) -> Result<(), Failure> {
        if self
            .foreground
            .as_ref()
            .is_some_and(|run| !run.thread.is_finished())
        {
            return Err(Failure::Busy);
        }
        if !self.viewer.attached() {
            return Err(Failure::Unavailable);
        }
        if let Some(run) = self.foreground.take() {
            self.join_foreground(run);
        }
        let open = self
            .current()
            .filter(|open| !open.suspended.load(Ordering::Relaxed))
            .ok_or(Failure::Unavailable)?;
        if !open.assets_ready.load(Ordering::Acquire) {
            return Err(Failure::Busy);
        }
        let library = open.library.clone();
        self.settle_update_stop(&library)?;
        let owner = library.lock_playback()?;
        let jobs = Jobs(library.clone());
        let (job, seconds) = jobs.begin_update(request, resume, seconds)?;
        let playback = Playback::default();
        let runner = playback.clone();
        let viewer = self.viewer.clone();
        let closing = Arc::new(AtomicBool::new(false));
        let retired = closing.clone();
        let library_lost = Arc::new(AtomicBool::new(false));
        let disconnected = library_lost.clone();
        let commands = self.commands.clone();
        let epoch = open.epoch;
        let running = job.clone();
        let thread = thread::spawn(move || {
            let changed = || {
                let _ = commands.send(Command::UpdateChanged {
                    epoch,
                    id: running.id.clone(),
                });
            };
            let describe = |request: &update::Request<'_>,
                            item: &update::VerifiedItem,
                            original: Option<&[u8]>| {
                crate::photo_text::describe_slide(&library, &viewer, request, item, original)
            };
            let outcome = update::run_foreground_describing(
                library.as_ref(),
                &viewer,
                &running,
                &runner,
                Duration::from_secs(seconds.into()),
                library
                    .photos
                    .is_some()
                    .then_some(&describe as &update::Describe<'_>),
                |_| changed(),
            );
            let reason = match outcome {
                Outcome::Finished => None,
                _ if viewer.app_closing() => Some(Reason::AppClosed),
                _ if disconnected.load(Ordering::Relaxed) => Some(Reason::LibraryUnavailable),
                _ if retired.load(Ordering::Relaxed) => Some(Reason::AppClosed),
                Outcome::Interrupted(_) if runner.stopped() => Some(Reason::Owner),
                Outcome::Interrupted(_) => Some(Reason::Internal),
                Outcome::UpdateInterrupted(reason) => Some(Reason::Update(reason)),
                Outcome::Storage => Some(Reason::Storage),
                Outcome::LibraryChanged => Some(Reason::LibraryChanged),
                Outcome::LibraryLost => Some(Reason::LibraryUnavailable),
                Outcome::CallLimit => Some(Reason::CallLimit),
                Outcome::Waiting(reason) => Some(Reason::Wait(reason)),
                Outcome::Place(reason) => Some(Reason::Place(reason)),
            };
            let unsettled = reason.and_then(|reason| {
                // Keep playback ownership until Stop settles. On quit, the next open
                // recovers the session if another writer still owns the lock.
                loop {
                    match jobs.interrupt_update(&running, reason) {
                        Ok(()) => return None,
                        Err(Failure::Busy)
                            if !retired.load(Ordering::Relaxed) && !viewer.app_closing() =>
                        {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => return Some((running.claim(), reason)),
                    }
                }
            });
            drop(owner);
            let _ = commands.send(Command::UpdateEnded {
                epoch,
                id: running.id,
                generation: running.generation,
            });
            unsettled
        });
        let id = job.id.clone();
        self.foreground = Some(ForegroundRun {
            id: id.clone(),
            library_id: open.library.library_id.clone(),
            generation: job.generation,
            epoch,
            playback,
            seconds,
            closing,
            library_lost,
            thread,
        });
        self.send(Update::Started(job));
        self.with_queue(Command::View(id));
        self.with_queue(Command::History(Kind::Update, None));
        Ok(())
    }

    fn with_queue(&self, command: Command) {
        let Some(open) = self.current() else {
            if matches!(
                command,
                Command::Start(_)
                    | Command::StartAnalysis { .. }
                    | Command::Act { .. }
                    | Command::DeleteImportHistory(_)
            ) {
                self.send(Update::Refused("unavailable"));
            }
            return;
        };
        let (epoch, queue) = (open.epoch, &open.queue);
        let result = match command {
            Command::Start(request)
                if matches!(request.payload.kind(), Kind::Import | Kind::Remove) =>
            {
                queue.start(&request).map(|job| {
                    let _ = self.wake.try_send(());
                    if job.payload.kind() == Kind::Import {
                        self.publish_import_accounts(&open);
                    }
                    self.send(Update::Started(job));
                })
            }
            Command::EstimateAnalysis { request, account } => {
                self.send(Update::AnalysisEstimate {
                    epoch,
                    request,
                    value: queue.store().analysis_estimate(account.as_deref()).ok(),
                });
                Ok(())
            }
            Command::StartAnalysis {
                id,
                account,
                all,
                limit,
            } => queue
                .store()
                .analysis_request(account, all, id, limit)
                .and_then(|request| queue.start(&request))
                .map(|job| {
                    let _ = self.wake.try_send(());
                    self.send(Update::Started(job));
                }),
            Command::Act {
                id,
                generation,
                act,
            } => match act {
                Act::Stop => queue.stop(&id, generation),
                Act::Resume => queue.resume(&id, generation),
                Act::ContinueWithoutCapturePlaces => {
                    queue.continue_without_capture_places(&id, generation)
                }
                Act::Cancel => queue.cancel(&id, generation),
                Act::Choose(selection) => queue.choose(&id, generation, selection),
                Act::Limit(limit) => queue.limit(&id, generation, limit),
            }
            .map(|_| {
                let _ = self.wake.try_send(());
            })
            .inspect_err(|reason| {
                // The job changed first, so show what it is now.
                if *reason == StoreError::Rejected {
                    let _ = queue.publish();
                }
            }),
            Command::View(id) => {
                let job = queue.store().job(&id);
                let view = match job {
                    Ok(Some(job)) if job.payload.kind() == Kind::Update => {
                        let resume =
                            job.state == State::Stopped && open.library.place_resume_ready(&job);
                        Ok(Some(View {
                            job,
                            position: None,
                            phase: None,
                            actions: Actions {
                                resume,
                                ..Actions::default()
                            },
                        }))
                    }
                    Ok(_) => queue.view(&id),
                    Err(error) => Err(error),
                };
                view.map(|view| self.send(Update::View { epoch, id, view }))
            }
            Command::RefreshPlaceJobs => queue.publish(),
            Command::History(kind, after) => {
                let first = after.is_none();
                let after = after.as_ref().map(|(time, id)| (*time, id.as_str()));
                queue.history(kind, after, HISTORY_PAGE).map(|rows| {
                    self.send(Update::History {
                        epoch,
                        kind,
                        rows,
                        first,
                    })
                })
            }
            Command::DeleteImportHistory(id) => queue.store().hide_import(&id).map(|()| {
                // Send deletion in the same order as runner notices.
                let mut hidden = lock(&open.hidden_imports);
                hidden.insert(id.clone());
                self.send(Update::ImportHistoryDeleted { epoch, id });
                drop(hidden);
                self.publish_import_accounts(&open);
            }),
            Command::Issues {
                id,
                request,
                failed,
                after,
            } => {
                let first = after.is_none();
                open.library
                    .import_issues(&id, failed, after.as_ref(), ISSUE_PAGE)
                    .map(|rows| {
                        self.send(Update::Issues {
                            epoch,
                            id,
                            request,
                            failed,
                            rows,
                            first,
                        });
                    })
                    .map_err(StoreError::from)
            }
            Command::ViewerIssues {
                id,
                request,
                failed,
                after,
            } => open
                .library
                .viewer_issues(
                    &id,
                    failed,
                    after
                        .as_ref()
                        .map(|(position, key)| (*position, key.as_str())),
                    ISSUE_PAGE,
                )
                .map(|rows| {
                    self.send(Update::ViewerIssues {
                        epoch,
                        id,
                        request,
                        failed,
                        after,
                        root: open.library.browse_assets().to_owned(),
                        rows,
                    })
                })
                .map_err(StoreError::from),
            Command::Duplicates { id, request, after } => open
                .library
                .duplicates(&id, after.as_ref(), DUPLICATE_PAGE)
                .map(|page| {
                    self.send(Update::Duplicates {
                        epoch,
                        id,
                        request,
                        after,
                        root: open.library.browse_assets().to_owned(),
                        page,
                    });
                })
                .map_err(StoreError::from),
            Command::UpdateCopies {
                id,
                request,
                likely,
                after,
            } => open
                .library
                .update_copies(&id, likely, after.as_ref(), DUPLICATE_PAGE)
                .map(|page| {
                    self.send(Update::ViewerCopies {
                        epoch,
                        id,
                        request,
                        likely,
                        after,
                        root: open.library.browse_assets().to_owned(),
                        page,
                    })
                })
                .map_err(StoreError::from),
            _ => Ok(()),
        };
        if let Err(reason) = result {
            self.send(Update::Refused(match reason {
                StoreError::Rejected => "rejected",
                StoreError::Unavailable => "unavailable",
            }));
        }
    }
}

/// Run jobs whenever the queue may have one.
fn run_jobs(open: &Shared<Arc<OpenQueue>>, wake: &Receiver<()>, commands: &Sender<Command>) {
    let mut recovered = HashSet::new();
    while wake.recv().is_ok() {
        let Some(current) = lock(open).clone() else {
            continue;
        };
        let id = &current.library.library_id;
        // Reading every thumbnail is slow, so do it once for each library.
        // shortcut: quitting waits for this, add a cancel check when a library
        // holds so many thumbnails that the wait is noticeable.
        let ready = recovered.contains(id)
            || (current.library.recover().is_ok() && recovered.insert(id.clone()));
        current.assets_ready.store(ready, Ordering::Release);
        let mut lost = !ready
            || (!current.suspended.load(Ordering::Relaxed) && current.queue.publish().is_err());
        while !lost && !current.suspended.load(Ordering::Relaxed) {
            match current.queue.run_next() {
                Ok(true) => {}
                Ok(false) => break,
                Err(_) => lost = true,
            }
        }
        let epoch = current.epoch;
        drop(current);
        if commands.send(Command::Idle { epoch, lost }).is_err() {
            return;
        }
    }
}

/// Owns both threads. Dropping it ends the running job and joins them.
pub struct JobWorker {
    commands: Sender<Command>,
    threads: Vec<JoinHandle<()>>,
}

impl JobWorker {
    #[cfg(test)]
    pub fn start(
        connection: Arc<Mutex<Connection>>,
        log: Option<Arc<AppLog>>,
        viewer: ViewerPort,
    ) -> io::Result<Self> {
        Self::start_describing(connection, log, viewer, None)
    }

    pub fn start_describing(
        connection: Arc<Mutex<Connection>>,
        log: Option<Arc<AppLog>>,
        viewer: ViewerPort,
        photos: Option<Arc<crate::photo_text::Service>>,
    ) -> io::Result<Self> {
        let (commands, receiver) = mpsc::channel();
        // One pending wake covers all starts and checks during a long job.
        let (wake, waiting) = mpsc::sync_channel(1);
        let open = Shared::default();
        let service = Service {
            photos,
            foreground: None,
            pending_update_stops: HashMap::new(),
            playback_status: ("", 0),
            commands: commands.clone(),
            connection,
            viewer,
            log,
            sink: Shared::default(),
            open: open.clone(),
            closing: Weak::new(),
            wake,
            ready: None,
            seen: HashSet::new(),
            epoch: 0,
            state: "checking",
        };
        let idle = commands.clone();
        let mut worker = Self {
            commands,
            threads: vec![],
        };
        worker.threads.push(
            thread::Builder::new()
                .name("job-commands".into())
                .spawn(move || service.run(&receiver))?,
        );
        worker.threads.push(
            thread::Builder::new()
                .name("job-runner".into())
                .spawn(move || run_jobs(&open, &waiting, &idle))?,
        );
        Ok(worker)
    }

    pub fn commands(&self) -> Sender<Command> {
        self.commands.clone()
    }
}

impl Drop for JobWorker {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Close);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
