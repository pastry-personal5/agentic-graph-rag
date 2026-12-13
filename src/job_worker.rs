//! Threads and library access for the job queue. The queue itself decides what
//! runs. Nothing here depends on Qt or on an open window.

use crate::{
    app_log::{AppLog, Level},
    local_library::{Connection, Failure, IssueRow, Jobs, Writable},
    takeout_import::{ImportRunner, source},
};
use agentic_graph_rag_core::{
    browse::{Duplicates, Position},
    import::Interruption,
    jobs::{Job, JobQueue, Notice, Request, Selection, StoreError, View},
};
use std::{
    collections::HashSet,
    fs::File,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    thread::{self, JoinHandle},
};

pub const HISTORY_PAGE: usize = 50;
pub const ISSUE_PAGE: usize = 100;
pub const DUPLICATE_PAGE: usize = 48;

pub type Sink = Box<dyn Fn(Update) + Send + Sync>;

pub enum Act {
    Stop,
    Resume,
    Cancel,
    Choose(Selection),
}

pub enum Command {
    /// Send updates here from now on.
    Attach(Sink),
    /// A library check settled. `None` means the library cannot be used now.
    Library(Option<Ready>),
    Start(Request),
    Act {
        id: String,
        generation: u64,
        act: Act,
    },
    View(String),
    History(Option<(u64, String)>),
    Issues {
        id: String,
        failed: bool,
        after: Option<IssueRow>,
    },
    Duplicates {
        id: String,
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
    },
    History {
        epoch: u64,
        rows: Vec<Job>,
        first: bool,
    },
    View {
        epoch: u64,
        id: String,
        view: Option<View>,
    },
    Issues {
        epoch: u64,
        id: String,
        failed: bool,
        rows: Vec<IssueRow>,
        first: bool,
    },
    Duplicates {
        epoch: u64,
        id: String,
        /// Where the previews are stored.
        root: PathBuf,
        /// Nothing until the import has finished.
        page: Option<Duplicates>,
        first: bool,
    },
    Checked {
        request: u64,
        result: Result<Selection, Interruption>,
    },
    Started(Job),
    /// A command did not apply, or its outcome could not be confirmed.
    Refused(&'static str),
    UpgradeFailed(&'static str),
}

struct OpenQueue {
    epoch: u64,
    queue: JobQueue<Jobs, ImportRunner>,
    library: Arc<Writable>,
    /// The last library check failed, so no new job starts.
    suspended: AtomicBool,
    _owner: File,
}

type Shared<T> = Arc<Mutex<Option<T>>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Service {
    connection: Arc<Mutex<Connection>>,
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
        while let Ok(command) = commands.recv() {
            match command {
                Command::Close => break,
                Command::Attach(sink) => {
                    *lock(&self.sink) = Some(sink);
                    self.set_state(self.state);
                }
                Command::Library(ready) => self.library(ready),
                Command::Idle { epoch, lost } => self.idle(epoch, lost),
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
        if let Some(open) = lock(&self.open).take() {
            open.queue.close();
            self.closing = Arc::downgrade(&open);
        }
    }

    fn library(&mut self, ready: Option<Ready>) {
        let Some(ready) = ready else {
            self.ready = None;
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
            if open.suspended.load(Ordering::Relaxed) && open.queue.publish().is_err() {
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
                self.with_queue(Command::History(None));
                let _ = self.wake.try_send(());
            }
            Err(reason) => self.set_state(reason.code()),
        }
    }

    fn open_queue(&mut self, library_id: &str) -> Result<Arc<OpenQueue>, Failure> {
        let library = Arc::new(lock(&self.connection).open_for_import()?);
        if library.library_id != library_id {
            return Err(Failure::WrongLibrary);
        }
        let owner = library.lock_queue()?;
        self.epoch += 1;
        let epoch = self.epoch;
        self.set_state("checking");
        let (sink, log) = (self.sink.clone(), self.log.clone());
        let queue = JobQueue::open(
            Jobs(library.clone()),
            ImportRunner(library.clone()),
            !self.seen.contains(library_id),
            Box::new(move |notice| {
                if let (Notice::Changed(job), Some(log)) = (&notice, &log) {
                    log.record(Level::Info, "jobs", job.state.code());
                }
                if let Some(sink) = &*lock(&sink) {
                    sink(Update::Notice { epoch, notice });
                }
            }),
        )
        .map_err(|_| Failure::Unavailable)?;
        Ok(Arc::new(OpenQueue {
            epoch,
            queue,
            library,
            suspended: AtomicBool::new(false),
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
            if matches!(command, Command::Start(_) | Command::Act { .. }) {
                self.send(Update::Refused("unavailable"));
            }
            return;
        };
        let (epoch, queue) = (open.epoch, &open.queue);
        let result = match command {
            Command::Start(request) => queue.start(&request).map(|job| {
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
                Act::Cancel => queue.cancel(&id, generation),
                Act::Choose(selection) => queue.choose(&id, generation, selection),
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
            Command::View(id) => queue
                .view(&id)
                .map(|view| self.send(Update::View { epoch, id, view })),
            Command::History(after) => {
                let first = after.is_none();
                let after = after.as_ref().map(|(time, id)| (*time, id.as_str()));
                queue
                    .history(after, HISTORY_PAGE)
                    .map(|rows| self.send(Update::History { epoch, rows, first }))
            }
            Command::Issues { id, failed, after } => {
                let first = after.is_none();
                open.library
                    .import_issues(&id, failed, after.as_ref(), ISSUE_PAGE)
                    .map(|rows| {
                        self.send(Update::Issues {
                            epoch,
                            id,
                            failed,
                            rows,
                            first,
                        });
                    })
                    .map_err(StoreError::from)
            }
            Command::Duplicates { id, after } => {
                let first = after.is_none();
                open.library
                    .duplicates(&id, after.as_ref(), DUPLICATE_PAGE)
                    .map(|page| {
                        self.send(Update::Duplicates {
                            epoch,
                            id,
                            root: open.library.browse_assets().to_owned(),
                            page,
                            first,
                        });
                    })
                    .map_err(StoreError::from)
            }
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
    pub fn start(connection: Arc<Mutex<Connection>>, log: Option<Arc<AppLog>>) -> io::Result<Self> {
        let (commands, receiver) = mpsc::channel();
        // One pending wake covers all starts and checks during a long job.
        let (wake, waiting) = mpsc::sync_channel(1);
        let open = Shared::default();
        let service = Service {
            connection,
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
