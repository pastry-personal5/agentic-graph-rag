//! Threads and library access for the job queue. The queue itself decides what
//! runs. Nothing here depends on Qt or on an open window.

use agr_ai::{
    exchanges::figures::{RequestLog, TextRequests},
    preferences::{self, RecentFolderChange},
};
use agr_domain::{ai::Throttle, media::MediaDecoder};
use agr_domain::{
    browse::{Duplicates, Position},
    import::Interruption,
    jobs::{
        Actions, Claim, Job, JobQueue, JobStore, Kind, Notice, Payload, Reason, Request,
        ReviewScope, Selection, State, StoreError, View,
    },
    update::ViewerPort,
};
use agr_library::{
    Connection, Failure, ImportItem, IssueRow, Jobs, Step, Undone, ViewerIssue, Writable,
};
use agr_platform::app_log::{AppLog, Level};
use agr_takeout::source;
use agr_workflows::Runner;
use agr_workflows::{
    Services,
    statistics::{self, Statistics},
};
use std::{
    cell::RefCell,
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

mod foreground;
use foreground::ForegroundRun;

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
    EstimateIndex {
        request: u64,
        account: Option<String>,
    },
    StartIndex {
        id: String,
        account: Option<String>,
    },
    EstimateAnalysis {
        request: u64,
        account: Option<String>,
    },
    StartAnalysis {
        id: String,
        account: Option<String>,
        all: bool,
        limit: u32,
        follow_up: Option<u32>,
    },
    /// The number of this request.
    EstimateConcepts(u64),
    StartConcepts {
        id: String,
        all: bool,
        limit: u32,
    },
    EstimateReview {
        request: u64,
        scope: ReviewScope,
    },
    StartReview {
        id: String,
        scope: ReviewScope,
        limit: u32,
    },
    /// The newest changes, or those before a sequence.
    ReviewChanges {
        request: u64,
        job: String,
        kind: Option<String>,
        before: Option<u64>,
        limit: usize,
    },
    ReviewChange(String),
    UndoReviewChange {
        key: String,
        id: String,
    },
    /// One batch. The controller asks for the next.
    UndoReview {
        key: String,
        job: String,
        before: Option<u64>,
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
    ImportActivity {
        id: String,
        request: u64,
    },
    /// Read the item that Activity Details shows.
    ImportItem {
        id: String,
        request: u64,
        step: Step,
    },
    /// Read more of an import's figures, until they are complete.
    Statistics {
        id: String,
        request: u64,
        throttle: Throttle,
    },
    RefreshPlaceJobs,
    History(Kind, Option<(u64, String)>),
    DeleteImportHistory(String),
    RemoveRecentAccount {
        epoch: u64,
        key: Option<String>,
    },
    RecentFolders(RecentFolderChange),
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
    RecentAccountChanged {
        epoch: u64,
        addresses: Option<Vec<String>>,
    },
    RecentFolders(Option<Vec<String>>),
    View {
        epoch: u64,
        id: String,
        view: Option<View>,
    },
    ImportActivity {
        epoch: u64,
        id: String,
        request: u64,
        root: PathBuf,
        activity: Option<agr_library::ImportActivity>,
    },
    ImportItem {
        epoch: u64,
        id: String,
        request: u64,
        root: PathBuf,
        item: Option<Box<ItemRead>>,
    },
    Statistics {
        epoch: u64,
        id: String,
        request: u64,
        statistics: Option<Box<Statistics>>,
    },
    Issues {
        epoch: u64,
        id: String,
        request: u64,
        failed: bool,
        rows: Option<Vec<IssueRow>>,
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
    IndexEstimate {
        epoch: u64,
        request: u64,
        value: Option<serde_json::Value>,
    },
    AnalysisEstimate {
        epoch: u64,
        request: u64,
        value: Option<serde_json::Value>,
    },
    ConceptsEstimate {
        epoch: u64,
        request: u64,
        value: Option<serde_json::Value>,
    },
    ReviewEstimate {
        epoch: u64,
        request: u64,
        value: Option<serde_json::Value>,
    },
    ReviewChanges {
        epoch: u64,
        request: u64,
        before: Option<u64>,
        page: Option<serde_json::Value>,
    },
    /// One change, or null when it is gone.
    ReviewChange {
        epoch: u64,
        id: String,
        value: Option<serde_json::Value>,
    },
    /// `None` when the undo could not be confirmed.
    ReviewUndone {
        epoch: u64,
        key: String,
        result: Option<Undone>,
    },
    /// A command did not apply, or its outcome could not be confirmed.
    Checkpoint {
        epoch: u64,
        id: String,
        generation: u64,
        checkpoint: agr_domain::jobs::UpdateCheckpoint,
    },
    Playback {
        run: Option<(u64, String, u64)>,
        state: &'static str,
        seconds: u32,
    },
    Refused(&'static str),
    UpgradeFailed(&'static str),
}

pub struct ItemRead {
    pub item: ImportItem,
    /// The requests that produced its text, while they are in the log.
    pub requests: Option<TextRequests>,
    /// Where the import's files are now.
    pub selection: Option<Selection>,
}

struct OpenQueue {
    epoch: u64,
    queue: JobQueue<Jobs, Runner>,
    library: Arc<Writable>,
    services: Services,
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

struct Service {
    preferences_directory: Option<PathBuf>,
    ai: Option<Arc<agr_ai::execution::Service>>,
    places: Option<Arc<agr_places::Service>>,
    media: Arc<dyn MediaDecoder>,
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
    /// The requests already read for the Statistics window.
    request_log: RefCell<Option<RequestLog>>,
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
                    self.recent_folders(RecentFolderChange::Read);
                }
                Command::RecentFolders(change) => self.recent_folders(change),
                Command::RemoveRecentAccount { epoch, key } => {
                    let addresses =
                        self.current()
                            .filter(|open| open.epoch == epoch)
                            .and_then(|open| {
                                let store = open.queue.store();
                                store.remove_recent_import_accounts(key.as_deref()).ok()?;
                                store.import_accounts().ok()
                            });
                    self.send(Update::RecentAccountChanged { epoch, addresses });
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
                    self.with_queue(Command::RefreshPlaceJobs);
                    // The update may have added an Analyze job.
                    let _ = self.wake.try_send(());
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

    fn recent_folders(&self, change: RecentFolderChange) {
        let folders = self
            .preferences_directory
            .as_ref()
            .and_then(|directory| preferences::recent_folders(directory, change).ok());
        self.send(Update::RecentFolders(folders));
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
                self.with_queue(Command::History(Kind::Review, None));
                self.with_queue(Command::History(Kind::Index, None));
                self.with_queue(Command::History(Kind::Concepts, None));
                let _ = self.wake.try_send(());
            }
            Err(reason) => self.set_state(reason.code()),
        }
    }

    fn open_queue(&mut self, library_id: &str) -> Result<Arc<OpenQueue>, Failure> {
        let mut library = lock(&self.connection).open_writable()?;
        library.places = self.places.clone();
        library.log = self.log.as_ref().map_or_else(Weak::new, Arc::downgrade);
        let mut services = Services::new(library, self.ai.clone(), self.media.clone());
        services.web = self.places.as_ref().map(|places| Arc::new(places.web()));
        let package = std::env::var_os("AGR_DINOV2_MODEL")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::home_dir().map(|home| {
                    home.join(
                        "Library/Application Support/Agentic Graph RAG/Models/dinov2.mlpackage",
                    )
                })
            });
        if let Some(package) = package.filter(|path| path.is_absolute() && path.is_dir()) {
            services.photo_encoder = Some(Arc::new(agr_media::photo_encoder::Dinov2::new(package)));
        }
        let library = services.library.clone();
        if library.library_id != library_id {
            return Err(Failure::WrongLibrary);
        }
        let owner = library.lock_queue()?;
        // The queue owns this library session. Recover the optional index from
        // committed vectors without blocking ordinary library operations.
        let _ = lock(&self.connection).rebuild_similarity_index();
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
            Runner(services.clone()),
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
            services,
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

    fn with_queue(&self, command: Command) {
        let Some(open) = self.current() else {
            if matches!(
                command,
                Command::Start(_)
                    | Command::StartAnalysis { .. }
                    | Command::StartIndex { .. }
                    | Command::StartReview { .. }
                    | Command::StartConcepts { .. }
                    | Command::Act { .. }
                    | Command::DeleteImportHistory(_)
            ) {
                self.send(Update::Refused("unavailable"));
            }
            return;
        };
        let (epoch, queue) = (open.epoch, &open.queue);
        let result =
            match command {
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
                Command::EstimateIndex { request, account } => {
                    let mut value = open.library.index_setup(account.as_deref()).ok();
                    if let Some(setup) = &mut value {
                        setup["modelConfigured"] = serde_json::json!(
                            open.services
                                .photo_encoder
                                .as_ref()
                                .is_some_and(|encoder| encoder.prepare().is_ok())
                        );
                    }
                    self.send(Update::IndexEstimate {
                        epoch,
                        request,
                        value,
                    });
                    Ok(())
                }
                Command::StartIndex { id, account } => {
                    let request = (|| {
                        let owner = match queue.store().job(&id)? {
                            Some(job) => job.account,
                            None => open.library.index_account(account.as_deref())?,
                        };
                        Ok(Request {
                            id,
                            account: owner,
                            payload: Payload::Index {
                                account_id: account,
                            },
                            limit: 0,
                        })
                    })();
                    request
                        .and_then(|request| queue.start(&request))
                        .map(|job| {
                            let _ = self.wake.try_send(());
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
                    follow_up,
                } => queue
                    .store()
                    .analysis_request(account, all, id, limit)
                    .and_then(|mut request| {
                        request.payload = request.payload.with_follow_up(follow_up);
                        queue.start(&request)
                    })
                    .map(|job| {
                        let _ = self.wake.try_send(());
                        self.send(Update::Started(job));
                    }),
                Command::EstimateConcepts(request) => {
                    self.send(Update::ConceptsEstimate {
                        epoch,
                        request,
                        value: queue.store().concepts_estimate().ok(),
                    });
                    Ok(())
                }
                Command::StartConcepts { id, all, limit } => queue
                    .store()
                    .concepts_request(all, id, limit)
                    .and_then(|request| queue.start(&request))
                    .map(|job| {
                        let _ = self.wake.try_send(());
                        self.send(Update::Started(job));
                    }),
                Command::EstimateReview { request, scope } => {
                    self.send(Update::ReviewEstimate {
                        epoch,
                        request,
                        value: queue.store().review_estimate(&scope).ok(),
                    });
                    Ok(())
                }
                Command::StartReview { id, scope, limit } => queue
                    .store()
                    .review_request(scope, id, limit)
                    .and_then(|request| queue.start(&request))
                    .map(|job| {
                        let _ = self.wake.try_send(());
                        self.send(Update::Started(job));
                    }),
                Command::ReviewChanges {
                    request,
                    job,
                    kind,
                    before,
                    limit,
                } => {
                    let page = open
                        .library
                        .review_changes(&job, kind.as_deref(), before, limit)
                        .ok();
                    self.send(Update::ReviewChanges {
                        epoch,
                        request,
                        before,
                        page,
                    });
                    Ok(())
                }
                Command::ReviewChange(id) => {
                    let value = open.library.review_change(&id);
                    self.send(Update::ReviewChange {
                        epoch,
                        id,
                        value: value.ok().map(serde_json::Value::from),
                    });
                    Ok(())
                }
                Command::UndoReviewChange { key, id } => {
                    let result = open.library.undo_review_change(&key, &id).ok();
                    self.send(Update::ReviewUndone { epoch, key, result });
                    Ok(())
                }
                Command::UndoReview { key, job, before } => {
                    let result = open.library.undo_review(&key, &job, before).ok();
                    self.send(Update::ReviewUndone { epoch, key, result });
                    Ok(())
                }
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
                            let resume = job.state == State::Stopped
                                && open.library.place_resume_ready(&job);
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
                Command::ImportItem { id, request, step } => {
                    let item =
                        open.library.import_item(&id, &step).ok().map(|item| {
                            let attempts = item.origin.as_ref().map(|origin| &origin.attempts);
                            let requests = open.services.ai.as_ref().zip(attempts).and_then(
                                |(ai, attempts)| {
                                    ai.exchanges
                                        .text_requests(&open.library.library_id, attempts)
                                        .ok()
                                        .flatten()
                                },
                            );
                            let job = queue.store().job(&id).ok().flatten();
                            let selection = job.and_then(|job| job.payload.export().cloned());
                            Box::new(ItemRead {
                                item,
                                requests,
                                selection,
                            })
                        });
                    self.send(Update::ImportItem {
                        epoch,
                        id,
                        request,
                        root: open.library.root().to_owned(),
                        item,
                    });
                    Ok(())
                }
                Command::Statistics {
                    id,
                    request,
                    throttle,
                } => {
                    let statistics = queue.store().job(&id).ok().flatten().and_then(|job| {
                        let log = &mut self.request_log.borrow_mut();
                        statistics::read(&open.services, &job, throttle, log).map(Box::new)
                    });
                    self.send(Update::Statistics {
                        epoch,
                        id,
                        request,
                        statistics,
                    });
                    Ok(())
                }
                Command::ImportActivity { id, request } => {
                    let activity = open.library.import_activity(&id).ok();
                    self.send(Update::ImportActivity {
                        epoch,
                        id,
                        request,
                        root: open.library.root().to_owned(),
                        activity,
                    });
                    Ok(())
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
                    let rows = open
                        .library
                        .import_issues(&id, failed, after.as_ref(), ISSUE_PAGE);
                    let status = rows
                        .as_ref()
                        .map(|_| ())
                        .map_err(|_| StoreError::Unavailable);
                    self.send(Update::Issues {
                        epoch,
                        id,
                        request,
                        failed,
                        rows: rows.ok(),
                        first,
                    });
                    status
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
        Self::start_with_services(
            connection,
            log,
            viewer,
            None,
            None,
            Arc::new(agr_media::NativeMedia),
            None,
        )
    }

    pub fn start_with_services(
        connection: Arc<Mutex<Connection>>,
        log: Option<Arc<AppLog>>,
        viewer: ViewerPort,
        ai: Option<Arc<agr_ai::execution::Service>>,
        places: Option<Arc<agr_places::Service>>,
        media: Arc<dyn MediaDecoder>,
        preferences_directory: Option<PathBuf>,
    ) -> io::Result<Self> {
        let (commands, receiver) = mpsc::channel();
        // One pending wake covers all starts and checks during a long job.
        let (wake, waiting) = mpsc::sync_channel(1);
        let open = Shared::default();
        let service = Service {
            preferences_directory,
            ai,
            places,
            media,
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
            request_log: RefCell::default(),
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
