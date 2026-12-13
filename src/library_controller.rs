use crate::{
    app_log::{AppLog, Level},
    job_worker::{Command, Ready},
    local_library::{Action, Connection, Failure, Status},
};
use agentic_graph_rag_core::library::Library;
use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::{
    cell::RefCell,
    io,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, state, READ = state, NOTIFY = view_changed)]
        #[qproperty(QString, target, READ = target, NOTIFY = view_changed)]
        #[qproperty(QString, browseLibrary, READ = browse_library, NOTIFY = view_changed)]
        type LibraryController = super::LibraryControllerRust;

        fn state(self: &LibraryController) -> QString;
        fn target(self: &LibraryController) -> QString;
        fn browse_library(self: &LibraryController) -> QString;

        #[qinvokable]
        fn retry(self: Pin<&mut LibraryController>);
        #[qinvokable]
        #[cxx_name = "checkReady"]
        fn check_ready(self: Pin<&mut LibraryController>);
        #[qinvokable]
        #[cxx_name = "submitPassword"]
        fn submit_password(self: Pin<&mut LibraryController>, password: &QString);
        #[qinvokable]
        fn confirm(self: Pin<&mut LibraryController>);
        #[qinvokable]
        fn cancel(self: Pin<&mut LibraryController>);
        #[qinvokable]
        fn close(self: Pin<&mut LibraryController>);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut LibraryController>);
    }

    impl cxx_qt::Threading for LibraryController {}
}

#[derive(Default)]
pub struct LibraryControllerRust {
    sender: Option<Sender<Request>>,
    id: u64,
    in_flight: bool,
    closed: bool,
    state: &'static str,
    target: String,
    library: Option<Library>,
}

impl ffi::LibraryController {
    fn state(&self) -> QString {
        QString::from(self.rust().state)
    }

    fn target(&self) -> QString {
        QString::from(self.rust().target.as_str())
    }

    fn browse_library(&self) -> QString {
        QString::from(
            self.library
                .as_ref()
                .filter(|library| !library.upgrade_required)
                .map_or("", |library| library.id.as_str()),
        )
    }

    fn retry(self: Pin<&mut Self>) {
        self.request(Action::Check, true);
    }

    fn check_ready(self: Pin<&mut Self>) {
        if self.library.is_some() && !self.in_flight {
            self.request(Action::Check, false);
        }
    }

    fn submit_password(self: Pin<&mut Self>, password: &QString) {
        if matches!(self.rust().state, "password" | "credentials" | "keychain") {
            self.request(Action::credentials(password.to_string()), true);
        }
    }

    fn confirm(self: Pin<&mut Self>) {
        if matches!(self.rust().state, "initialize" | "confirm") {
            self.request(Action::Confirm, true);
        }
    }

    fn cancel(self: Pin<&mut Self>) {
        if matches!(self.rust().state, "initialize" | "confirm") {
            self.request(Action::Cancel, true);
        }
    }

    fn close(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.closed = true;
        state.library = None;
        state.sender = None;
    }

    fn request(mut self: Pin<&mut Self>, action: Action, show_progress: bool) {
        if self.closed {
            return;
        }
        let receiver = self.qt_thread();
        let sent = {
            let mut state = self.as_mut().rust_mut();
            state.id += 1;
            state.in_flight = true;
            state.library = None;
            if show_progress {
                state.state = "checking";
                state.target.clear();
            }
            if state.sender.is_none() {
                state.sender = WORKER.with(|worker| worker.borrow().clone());
            }
            let request = Request {
                id: state.id,
                receiver,
                action,
            };
            let sent = state
                .sender
                .as_ref()
                .is_some_and(|sender| sender.send(request).is_ok());
            if !sent {
                state.in_flight = false;
                state.state = Failure::Unavailable.code();
                state.target.clear();
            }
            sent
        };
        if show_progress || !sent {
            self.view_changed();
        }
    }

    fn complete(mut self: Pin<&mut Self>, id: u64, status: Status) {
        if self.closed || self.id != id {
            return;
        }
        let (state, target, library) = match status {
            Status::PasswordRequired { target } => ("password", target, None),
            Status::Confirmation { target, initialize } => (
                if initialize { "initialize" } else { "confirm" },
                target,
                None,
            ),
            Status::Open { target, library } => ("ready", target, Some(library)),
            Status::Canceled => ("canceled", String::new(), None),
            Status::Failed(reason) => (reason.code(), String::new(), None),
        };
        {
            let mut current = self.as_mut().rust_mut();
            current.state = state;
            current.target = target;
            current.library = library;
            current.in_flight = false;
        }
        self.view_changed();
    }
}

struct Request {
    id: u64,
    receiver: CxxQtThread<ffi::LibraryController>,
    action: Action,
}

thread_local! {
    static WORKER: RefCell<Option<Sender<Request>>> = const { RefCell::new(None) };
}

pub struct LibraryWorker(Option<JoinHandle<()>>);

impl LibraryWorker {
    /// `jobs` learns the result of each check, so the queue needs no window.
    pub fn start(
        connection: Arc<Mutex<Connection>>,
        jobs: Sender<Command>,
        log: Option<Arc<AppLog>>,
    ) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Request>();
        let worker = thread::Builder::new()
            .name("local-library".into())
            .spawn(move || {
                let mut last_failure = None;
                while let Ok(Request {
                    id,
                    receiver,
                    action,
                }) = receiver.recv()
                {
                    if receiver.is_destroyed() {
                        continue;
                    }
                    let result = connection
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .perform(action);
                    let _ = jobs.send(Command::Library(match &result {
                        Status::Open { library, .. } => Some(Ready {
                            library_id: library.id.clone(),
                            upgrade_required: library.upgrade_required,
                        }),
                        _ => None,
                    }));
                    let failure = match &result {
                        Status::Failed(reason) => Some(*reason),
                        _ => None,
                    };
                    if failure != last_failure
                        && let Some(log) = &log
                        && let Some(reason) = failure
                    {
                        log.record(Level::Warn, "library", reason.code());
                    }
                    last_failure = failure;
                    let _ = receiver.queue(move |controller| controller.complete(id, result));
                }
            })?;
        WORKER.with(|worker| worker.replace(Some(sender)));
        Ok(Self(Some(worker)))
    }
}

impl Drop for LibraryWorker {
    fn drop(&mut self) {
        WORKER.with(|worker| worker.replace(None));
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
pub(crate) fn verify_queued_delivery(app: &cxx_qt_lib::QCoreApplication) {
    use cxx_qt::casting::Downcast;
    use cxx_qt_lib::{QByteArray, QQmlApplicationEngine, QUrl};
    use std::{
        ptr::{self, NonNull},
        sync::atomic::{AtomicPtr, Ordering},
        time::Duration,
    };

    let mut engine = QQmlApplicationEngine::new();
    let created = Arc::new(AtomicPtr::new(ptr::null_mut()));
    let capture = Arc::clone(&created);
    let _connection = engine.pin_mut().on_object_created(move |_, object, _| {
        capture.store(object, Ordering::Relaxed);
    });
    engine.pin_mut().load_data(
        &QByteArray::from("import AgenticGraphRag\nLibraryController {}"),
        &QUrl::default(),
    );
    let mut object = NonNull::new(created.load(Ordering::Relaxed)).expect("library controller");
    let mut with_controller = |f: &mut dyn FnMut(Pin<&mut ffi::LibraryController>)| {
        // The engine owns this object. Access stays on its Qt thread.
        let object = unsafe { Pin::new_unchecked(object.as_mut()) };
        f(object.downcast_pin().expect("LibraryController"));
    };

    let (sender, requests) = mpsc::channel();
    WORKER.with(|worker| worker.replace(Some(sender)));
    let receive = || {
        requests
            .recv_timeout(Duration::from_secs(2))
            .expect("library request")
    };
    let ready = || Status::Open {
        target: "fixture".into(),
        library: Library {
            id: "fixture-id".into(),
            revision: 0,
            vector_ready: false,
            upgrade_required: false,
        },
    };
    let deliver = |request: Request, status: Status| {
        let Request { id, receiver, .. } = request;
        thread::spawn(move || receiver.queue(move |controller| controller.complete(id, status)))
            .join()
            .expect("deliver from worker")
    };

    with_controller(&mut |mut controller| {
        controller.as_mut().retry();
        controller.retry();
    });
    let first = receive();
    let second = receive();
    deliver(second, Status::Failed(Failure::WrongLibrary)).unwrap();
    with_controller(&mut |controller| assert_eq!(controller.rust().state, "checking"));
    app.process_events();
    deliver(first, ready()).unwrap();
    app.process_events();
    with_controller(&mut |mut controller| {
        assert_eq!(controller.rust().state, "wrong_library");
        assert!(controller.library.is_none());
        controller.as_mut().retry();
    });
    deliver(receive(), ready()).unwrap();
    app.process_events();

    let (disconnected, disconnected_receiver) = mpsc::channel();
    drop(disconnected_receiver);
    let notifications = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    with_controller(&mut |mut controller| {
        assert_eq!(controller.rust().state, "ready");
        let observed = Arc::clone(&notifications);
        let _connection = controller.as_mut().on_view_changed(move |_| {
            observed.fetch_add(1, Ordering::Relaxed);
        });
        let sender = controller
            .as_mut()
            .rust_mut()
            .sender
            .replace(disconnected.clone());
        controller.as_mut().check_ready();
        assert_eq!(controller.rust().state, "unavailable");
        assert!(controller.target.is_empty());
        assert!(controller.library.is_none());
        assert_eq!(notifications.load(Ordering::Relaxed), 1);
        controller.as_mut().rust_mut().sender = sender;
        controller.as_mut().retry();
        controller.as_mut().retry();
        controller.close();
    });
    deliver(receive(), ready()).unwrap();
    app.process_events();
    with_controller(&mut |controller| assert!(controller.library.is_none()));
    let after_destruction = receive();
    drop(engine);
    assert!(deliver(after_destruction, ready()).is_err());
    WORKER.with(|worker| worker.replace(None));
}
