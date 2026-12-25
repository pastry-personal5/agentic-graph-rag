//! Settings: AI backends, task assignments, permissions, the call limit, and
//! the throttle.
//! Valid edits save at once. Invalid edits and new rows stay as drafts until
//! they pass, and are discarded when Settings closes.

use crate::shortcuts;
use agr_ai::{
    backends::{self as ai_backends, Host},
    preferences::{self, FileState},
};
use agr_domain::ai::{
    Backend, Effort, Kind, ListError, MAX_PARALLEL_REQUESTS, ModelDescriptor, Preferences, Support,
    Task, Throttle, WaitReason, alias_error, call_limit, candidate, endpoint_parts, listed,
    ollama_endpoint, omlx_endpoint,
};
use agr_domain::shortcuts::{self as registry, Overrides};
use agr_domain::web::Source;
use agr_library::Connection;
use agr_places::web;
use agr_platform::app_log::AppLog;
use alt_ai::Client;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QUrl};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        mpsc::{self, Sender},
    },
};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, view, READ = view, NOTIFY = view_changed)]
        #[qproperty(QString, shortcuts, READ = shortcuts, NOTIFY = shortcuts_changed)]
        #[qproperty(QUrl, layout_location, cxx_name = "layoutLocation", READ = layout_location, CONSTANT)]
        type SettingsController = super::SettingsControllerRust;

        fn view(self: &SettingsController) -> QString;

        /// Every action with its shortcuts, apart from `view` so that a backend
        /// check does not rebuild the menus.
        fn shortcuts(self: &SettingsController) -> QString;

        /// Reads the saved shortcuts. The app calls this at launch, because
        /// `open` also checks every backend.
        #[qinvokable]
        #[cxx_name = "loadShortcuts"]
        fn load_shortcuts(self: Pin<&mut SettingsController>);

        /// The binding for a pressed key, or empty for a modifier alone.
        #[qinvokable]
        #[cxx_name = "shortcutBinding"]
        fn shortcut_binding(self: &SettingsController, key: i32, modifiers: i32) -> QString;

        /// Each binding of a JSON list as shown in the editor.
        #[qinvokable]
        #[cxx_name = "shortcutTexts"]
        fn shortcut_texts(self: &SettingsController, bindings: &QString) -> QString;

        /// The first problem with a JSON list of bindings, or empty.
        #[qinvokable]
        #[cxx_name = "checkShortcuts"]
        fn check_shortcuts(
            self: &SettingsController,
            action: &QString,
            bindings: &QString,
        ) -> QString;

        /// Saves a JSON list of bindings, or the factory list when it is empty
        /// text. Returns the problem that prevented it, or empty.
        #[qinvokable]
        #[cxx_name = "setShortcuts"]
        fn set_shortcuts(
            self: Pin<&mut SettingsController>,
            action: &QString,
            bindings: &QString,
        ) -> QString;

        #[qsignal]
        #[cxx_name = "shortcutsChanged"]
        fn shortcuts_changed(self: Pin<&mut SettingsController>);

        #[qinvokable]
        #[cxx_name = "geoapifyUsage"]
        fn geoapify_usage(self: &SettingsController) -> QString;

        /// The main window layout file in the private settings folder, or
        /// empty when no folder is set.
        fn layout_location(self: &SettingsController) -> QUrl;

        #[qinvokable]
        #[cxx_name = "reduceMotion"]
        fn reduce_motion(self: &SettingsController) -> bool;

        /// Whether a Tavily key is set, and the last test of each service.
        #[qinvokable]
        #[cxx_name = "webSearchServices"]
        fn web_search_services(self: &SettingsController) -> QString;

        #[qinvokable]
        #[cxx_name = "setWebSearch"]
        fn set_web_search(self: Pin<&mut SettingsController>, on: bool) -> bool;

        /// Sends one fixed public search to each service.
        #[qinvokable]
        #[cxx_name = "testWebSearch"]
        fn test_web_search(self: Pin<&mut SettingsController>);

        /// The saved web searches as they were last read, and what is under way.
        #[qinvokable]
        #[cxx_name = "webCache"]
        fn web_cache(self: &SettingsController) -> QString;

        #[qinvokable]
        #[cxx_name = "readWebCache"]
        fn read_web_cache(self: Pin<&mut SettingsController>);

        #[qinvokable]
        #[cxx_name = "clearWebCache"]
        fn clear_web_cache(self: Pin<&mut SettingsController>);

        /// Loads preferences and checks every backend again.
        #[qinvokable]
        fn open(self: Pin<&mut SettingsController>);

        /// Discards drafts.
        #[qinvokable]
        fn close(self: Pin<&mut SettingsController>);

        /// Returns the new row's ID.
        #[qinvokable]
        #[cxx_name = "addBackend"]
        fn add_backend(self: Pin<&mut SettingsController>) -> QString;

        #[qinvokable]
        #[cxx_name = "setType"]
        fn set_type(self: Pin<&mut SettingsController>, id: &QString, kind: &QString);

        #[qinvokable]
        #[cxx_name = "setAlias"]
        fn set_alias(self: Pin<&mut SettingsController>, id: &QString, alias: &QString);

        #[qinvokable]
        #[cxx_name = "setProfileHome"]
        fn set_profile_home(self: Pin<&mut SettingsController>, id: &QString, path: &QString);

        /// Saves an Ollama native chat - Local row's connection. Returns an
        /// error code, or an empty string when it saved.
        #[qinvokable]
        #[cxx_name = "setOllama"]
        fn set_ollama(
            self: Pin<&mut SettingsController>,
            id: &QString,
            host: &QString,
            port: &QString,
            think: bool,
        ) -> QString;

        /// Saves an oMLX Chat Completions - Local row's connection, like `setOllama`.
        #[qinvokable]
        #[cxx_name = "setOmlx"]
        fn set_omlx(
            self: Pin<&mut SettingsController>,
            id: &QString,
            host: &QString,
            port: &QString,
            think: bool,
        ) -> QString;

        #[qinvokable]
        #[cxx_name = "removeBackend"]
        fn remove_backend(self: Pin<&mut SettingsController>, id: &QString);

        #[qinvokable]
        #[cxx_name = "testBackend"]
        fn test_backend(self: Pin<&mut SettingsController>, id: &QString);

        #[qinvokable]
        fn assign(self: Pin<&mut SettingsController>, task: &QString, id: &QString);

        #[qinvokable]
        #[cxx_name = "selectModel"]
        fn select_model(
            self: Pin<&mut SettingsController>,
            task: &QString,
            id: &QString,
            model: &QString,
        );

        #[qinvokable]
        #[cxx_name = "copyTaskAssignment"]
        fn copy_task_assignment(self: Pin<&mut SettingsController>, task: &QString);

        #[qinvokable]
        #[cxx_name = "setEffort"]
        fn set_effort(self: Pin<&mut SettingsController>, task: &QString, effort: &QString);

        #[qinvokable]
        #[cxx_name = "setReadFiles"]
        fn set_read_files(self: Pin<&mut SettingsController>, id: &QString, on: bool);

        #[qinvokable]
        #[cxx_name = "setRunCommands"]
        fn set_run_commands(self: Pin<&mut SettingsController>, id: &QString, on: bool);

        #[qinvokable]
        #[cxx_name = "setCallLimit"]
        fn set_call_limit(self: Pin<&mut SettingsController>, text: &QString);
        #[qinvokable]
        #[cxx_name = "setLookUpCapturePlaces"]
        fn set_look_up_capture_places(self: Pin<&mut SettingsController>, enabled: bool) -> bool;
        #[qinvokable]
        #[cxx_name = "setShowOriginalPhotos"]
        fn set_show_original_photos(self: Pin<&mut SettingsController>, enabled: bool) -> bool;

        /// `auto`, or whole seconds.
        #[qinvokable]
        #[cxx_name = "setThrottle"]
        fn set_throttle(self: Pin<&mut SettingsController>, text: &QString);
        #[qinvokable]
        #[cxx_name = "setParallelRequests"]
        fn set_parallel_requests(self: Pin<&mut SettingsController>, count: u32);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut SettingsController>);
    }

    impl cxx_qt::Threading for SettingsController {}
}

#[derive(Clone)]
struct SettingsPaths {
    directory: PathBuf,
    config: PathBuf,
    log: Weak<AppLog>,
    connection: Arc<Mutex<Connection>>,
}

thread_local! {
    static PATHS: RefCell<Option<SettingsPaths>> = const { RefCell::new(None) };
    /// The preferences Settings last loaded or saved, so job setup reads no file.
    static SAVED: RefCell<Option<Preferences>> = const { RefCell::new(None) };
}

/// Sets the private directory that holds `preferences.sqlite3`, and the
/// config file that may hold the oMLX and Tavily keys. `connection` reaches the
/// library, which holds the saved web searches.
pub fn connect(
    directory: PathBuf,
    config: PathBuf,
    log: Weak<AppLog>,
    connection: Arc<Mutex<Connection>>,
) {
    PATHS.with(|slot| {
        slot.replace(Some(SettingsPaths {
            directory,
            config,
            log,
            connection,
        }))
    });
}

fn saved_preferences() -> Preferences {
    SAVED.with(|saved| {
        saved
            .borrow_mut()
            .get_or_insert_with(|| {
                PATHS
                    .with(|slot| slot.borrow().as_ref().map(|paths| paths.directory.clone()))
                    .map(|directory| agr_ai::preferences::load(&directory).0)
                    .unwrap_or_default()
            })
            .clone()
    })
}

pub fn throttle() -> agr_domain::ai::Throttle {
    saved_preferences().throttle
}

pub fn look_up_capture_places() -> bool {
    saved_preferences().look_up_capture_places
}

pub fn searches_web() -> bool {
    saved_preferences().searches_web()
}

/// The saved default call limit for new jobs and the calls a new job needs,
/// `None` when they cannot be estimated before the items are known.
pub fn call_setup() -> (u32, Option<u64>) {
    let preferences = saved_preferences();
    let metered = agr_domain::ai::metered_categories(
        &preferences,
        &[Task::PhotoDescription, Task::VideoDescription],
    );
    (
        preferences.call_limit,
        agr_domain::ai::estimate(None, metered),
    )
}

/// The fewest calls of a job that a run adds, `None` until its items are known.
pub fn follow_up_estimate(task: Task, items: Option<u64>) -> Option<u64> {
    let metered = agr_domain::ai::metered_categories(&saved_preferences(), &[task]);
    agr_domain::ai::estimate(items, metered)
}

type Job = Box<dyn FnOnce(Client, Host) -> Pin<Box<dyn Future<Output = ()>>> + Send>;

/// Runs alt-ai calls one at a time off the GUI thread.
fn start_worker(host: Host) -> Option<Sender<Job>> {
    let (sender, receiver) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("settings-ai".into())
        .spawn(move || {
            // One worker thread keeps polling pooled HTTP connections between
            // jobs, so a connection that Ollama or oMLX closed while idle is
            // dropped instead of failing the next request.
            let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
            else {
                return;
            };
            let client = host.client();
            for job in receiver {
                runtime.block_on(job(client.clone(), host.clone()));
            }
        })
        .ok()?;
    Some(sender)
}

struct Draft {
    backend: Backend,
    alias_error: Option<&'static str>,
    home_error: Option<&'static str>,
}

/// A task and the effort its support check covers.
type TaskEffort = (Task, Option<Effort>, bool);

/// A model listing, or why it failed.
type Listing = Result<Vec<ModelDescriptor>, ListError>;

/// Identifies one support question: a task on a backend revision, model, and effort.
type SupportKey = (String, u64, String, bool, Option<Effort>, bool, Task);

/// A test of Tavily and Wikipedia, in that order. It shows only while the key
/// that it began with is still in use.
struct WebTest {
    key: Option<web::Key>,
    results: [&'static str; 2],
}

const TESTING: &str = "testing";

/// The saved web searches as the library last reported them.
#[derive(Default)]
struct WebCache {
    state: &'static str,
    saved: Value,
    /// Searches that the current clear has deleted so far.
    cleared: u64,
}

impl WebCache {
    /// Returns whether the work may start. One read or clear runs at a time.
    fn begin(&mut self, clear: bool) -> bool {
        if matches!(self.state, "reading" | "clearing") {
            return false;
        }
        self.state = if clear { "clearing" } else { "reading" };
        self.cleared = 0;
        true
    }

    fn finish(&mut self, clear: bool, saved: Option<Value>) {
        self.state = match (&saved, clear) {
            (Some(_), _) => "ready",
            (None, true) => "clear_failed",
            (None, false) => "read_failed",
        };
        // After a failed clear, the last numbers still allow another try.
        if saved.is_some() || !clear {
            self.saved = saved.unwrap_or_default();
        }
    }
}

#[derive(Default)]
pub struct SettingsControllerRust {
    directory: Option<PathBuf>,
    host: Option<Host>,
    sender: Option<Sender<Job>>,
    preferences: Preferences,
    file: Option<FileState>,
    save_failed: bool,
    drafts: BTreeMap<String, Draft>,
    /// New rows in the order they were added.
    added: Vec<String>,
    call_limit_draft: Option<(String, &'static str)>,
    throttle_draft: Option<(String, &'static str)>,
    parallel_failed: bool,
    shortcuts: Overrides,
    /// `None` while listing. Keyed by backend ID and revision.
    models: HashMap<(String, u64), Option<Listing>>,
    /// `None` while checking.
    support: HashMap<SupportKey, Option<Support>>,
    tests: HashMap<String, &'static str>,
    web: Option<Arc<web::Client>>,
    web_test: Option<WebTest>,
    /// The number of the current test, so an earlier one can't report late.
    web_tests: u64,
    web_cache: WebCache,
}

pub(crate) fn geoapify_usage() -> QString {
    let value = PATHS.with(|slot| {
        let slot = slot.borrow();
        let Some(paths) = slot.as_ref() else {
            return Value::Null;
        };
        let usage = agr_places::usage(&paths.directory);
        let configured = agr_places::has_configured_key(&paths.config);
        json!({
            "available": usage.as_ref().map(|entry| entry.available),
            "next": usage.as_ref().and_then(|entry| entry.next),
            "providerRetryUnknown": usage.is_some_and(|entry| entry.provider_retry_unknown),
            "configured": configured,
        })
    });
    QString::from(value.to_string().as_str())
}

unsafe extern "C" {
    fn native_reduce_motion() -> bool;
}

impl ffi::SettingsController {
    fn reduce_motion(&self) -> bool {
        unsafe { native_reduce_motion() }
    }

    fn geoapify_usage(&self) -> QString {
        geoapify_usage()
    }

    fn view(&self) -> QString {
        QString::from(self.rust().view().to_string().as_str())
    }

    fn shortcuts(&self) -> QString {
        QString::from(shortcuts::view(&self.shortcuts).to_string().as_str())
    }

    fn load_shortcuts(mut self: Pin<&mut Self>) {
        let directory =
            PATHS.with(|slot| slot.borrow().as_ref().map(|paths| paths.directory.clone()));
        // A file that cannot be read now keeps the shortcuts in use.
        if let Some(Ok(saved)) = directory.map(|directory| preferences::shortcuts(&directory)) {
            self.as_mut().rust_mut().shortcuts = saved;
            self.shortcuts_changed();
        }
    }

    fn shortcut_binding(&self, key: i32, modifiers: i32) -> QString {
        shortcuts::binding(key, modifiers)
    }

    fn shortcut_texts(&self, bindings: &QString) -> QString {
        let texts: Vec<Value> = bindings_of(bindings)
            .unwrap_or_default()
            .iter()
            .map(|binding| shortcuts::shown(binding))
            .collect();
        QString::from(json!(texts).to_string().as_str())
    }

    fn check_shortcuts(&self, action: &QString, bindings: &QString) -> QString {
        problem_text(self.checked_shortcuts(&action.to_string(), bindings).err())
    }

    fn set_shortcuts(mut self: Pin<&mut Self>, action: &QString, bindings: &QString) -> QString {
        let result = self
            .as_mut()
            .rust_mut()
            .save_shortcuts(&action.to_string(), bindings);
        // The first save after an unreadable file also replaces it.
        self.as_mut().view_changed();
        self.shortcuts_changed();
        problem_text(result.err())
    }

    fn layout_location(&self) -> QUrl {
        PATHS.with(|slot| match &*slot.borrow() {
            Some(paths) => QUrl::from_local_file(&QString::from(
                paths
                    .directory
                    .join("layout.ini")
                    .to_string_lossy()
                    .as_ref(),
            )),
            None => QUrl::default(),
        })
    }

    fn open(mut self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        if state.directory.is_none()
            && let Some(paths) = PATHS.with(|slot| slot.borrow().clone())
        {
            state.web = Some(Arc::new(web::Client::new(paths.config.clone())));
            state.host = Host::capture(&paths.directory, paths.config, paths.log);
            state.directory = Some(paths.directory);
            state.sender = state.host.clone().and_then(start_worker);
        }
        if let Some(directory) = &state.directory {
            let (preferences, file) = preferences::load(directory);
            SAVED.with(|saved| saved.replace(Some(preferences.clone())));
            state.preferences = preferences;
            state.file = Some(file);
        }
        state.save_failed = false;
        state.models.clear();
        state.support.clear();
        state.request_checks(&qt);
        self.as_mut().load_shortcuts();
        self.view_changed();
    }

    fn close(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.drafts.clear();
        state.added.clear();
        state.call_limit_draft = None;
        state.throttle_draft = None;
        state.parallel_failed = false;
        self.view_changed();
    }

    fn add_backend(mut self: Pin<&mut Self>) -> QString {
        let Ok(id) = agr_library::new_id() else {
            return QString::default();
        };
        let mut state = self.as_mut().rust_mut();
        let backend = Backend::new(id.clone(), Kind::Codex);
        state.added.push(id.clone());
        state.drafts.insert(
            id.clone(),
            Draft {
                backend,
                alias_error: None,
                home_error: None,
            },
        );
        self.view_changed();
        QString::from(id.as_str())
    }

    fn set_type(self: Pin<&mut Self>, id: &QString, kind: &QString) {
        if let Some(kind) = Kind::parse(&kind.to_string()) {
            self.edit(&id.to_string(), |backend| {
                if backend.kind != kind {
                    *backend = backend.with_kind(kind);
                }
            });
        }
    }

    fn set_alias(self: Pin<&mut Self>, id: &QString, alias: &QString) {
        let alias = alias.to_string();
        self.edit(&id.to_string(), |backend| backend.alias = alias);
    }

    fn set_profile_home(self: Pin<&mut Self>, id: &QString, path: &QString) {
        let path = path.to_string();
        self.edit(&id.to_string(), |backend| {
            if backend.kind.has_home() {
                backend.profile_home = path;
            }
        });
    }

    fn set_ollama(
        self: Pin<&mut Self>,
        id: &QString,
        host: &QString,
        port: &QString,
        think: bool,
    ) -> QString {
        self.set_endpoint(
            Kind::Ollama,
            ollama_endpoint(&host.to_string(), &port.to_string()),
            id,
            think,
        )
    }

    fn set_omlx(
        self: Pin<&mut Self>,
        id: &QString,
        host: &QString,
        port: &QString,
        think: bool,
    ) -> QString {
        self.set_endpoint(
            Kind::Omlx,
            omlx_endpoint(&host.to_string(), &port.to_string()),
            id,
            think,
        )
    }

    fn set_endpoint(
        self: Pin<&mut Self>,
        kind: Kind,
        endpoint: Result<String, agr_domain::ai::EndpointError>,
        id: &QString,
        think: bool,
    ) -> QString {
        match endpoint {
            Ok(endpoint) => {
                self.edit(&id.to_string(), |backend| {
                    if backend.kind == kind {
                        backend.endpoint = endpoint;
                        backend.think = think;
                    }
                });
                QString::default()
            }
            Err(error) => QString::from(error.code()),
        }
    }

    /// Validates the row with one change, then saves it or keeps it as a draft.
    fn edit(mut self: Pin<&mut Self>, id: &str, change: impl FnOnce(&mut Backend)) {
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let Some(mut backend) = state
            .drafts
            .get(id)
            .map(|draft| draft.backend.clone())
            .or_else(|| state.preferences.backend(id).cloned())
        else {
            return;
        };
        change(&mut backend);
        let alias_error = alias_error(&backend.alias, state.preferences.other_aliases(id))
            .map(|error| error.code());
        let home_error = match (&state.host, backend.kind) {
            (Some(host), kind) if kind.has_home() => host
                .profile_home(&backend.profile_home)
                .err()
                .map(|error| error.code()),
            _ => None,
        };
        if alias_error.is_some() || home_error.is_some() {
            state.drafts.insert(
                id.into(),
                Draft {
                    backend,
                    alias_error,
                    home_error,
                },
            );
        } else {
            let previous = state.preferences.clone();
            state.preferences.put_backend(backend);
            if state.save(previous) {
                state.tests.remove(id);
                state.drafts.remove(id);
                state.added.retain(|added| added != id);
            }
            state.request_checks(&qt);
        }
        self.view_changed();
    }

    fn remove_backend(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let mut state = self.as_mut().rust_mut();
        state.drafts.remove(&id);
        state.added.retain(|added| *added != id);
        state.tests.remove(&id);
        if state.preferences.backend(&id).is_some() {
            let previous = state.preferences.clone();
            state.preferences.remove_backend(&id);
            state.save(previous);
        }
        self.view_changed();
    }

    fn test_backend(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let Some(backend) = state.preferences.backend(&id).cloned() else {
            return;
        };
        let model = match backend.kind.pinned_model() {
            Some(model) => Some(model.to_owned()),
            None => state.test_model(&backend),
        };
        let Some(model) = model else {
            state.tests.insert(id, "choose_model");
            self.view_changed();
            return;
        };
        if state.tests.get(&id) == Some(&"testing") {
            return;
        }
        state.tests.insert(id.clone(), "testing");
        state.send(Box::new(move |client, host| {
            Box::pin(async move {
                let result = ai_backends::test_backend(&client, &host, &backend, &model).await;
                let _ = qt.queue(move |mut controller| {
                    let code = result.err().unwrap_or("ok");
                    let mut state = controller.as_mut().rust_mut();
                    if state
                        .preferences
                        .backend(&backend.id)
                        .is_some_and(|row| row.revision == backend.revision)
                    {
                        state.tests.insert(backend.id, code);
                    }
                    controller.view_changed();
                });
            })
        }));
        self.view_changed();
    }

    fn assign(self: Pin<&mut Self>, task: &QString, id: &QString) {
        let id = id.to_string();
        self.change_assignments(&task.to_string(), |preferences, task| {
            if preferences.backend(&id).is_some() {
                preferences.assign(task, &id);
            }
        });
    }

    fn select_model(mut self: Pin<&mut Self>, task: &QString, id: &QString, model: &QString) {
        let Some(task) = Task::parse(&task.to_string()) else {
            return;
        };
        let id = id.to_string();
        let model = model.to_string();
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let previous = state.preferences.clone();
        if state.select_pair(task, &id, &model) && state.preferences != previous {
            state.save(previous);
            state.request_checks(&qt);
        }
        self.view_changed();
    }

    fn copy_task_assignment(mut self: Pin<&mut Self>, task: &QString) {
        let Some(task) = Task::parse(&task.to_string()) else {
            return;
        };
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let previous = state.preferences.clone();
        if state.copy_pair(task) && state.preferences != previous {
            state.save(previous);
            state.request_checks(&qt);
        }
        self.view_changed();
    }

    fn set_effort(mut self: Pin<&mut Self>, task: &QString, effort: &QString) {
        let Some(task) = Task::parse(&task.to_string()) else {
            return;
        };
        let effort = effort.to_string();
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let view = state.task_view(task);
        let selectable = view["efforts"].as_array().is_some_and(|options| {
            options
                .iter()
                .any(|option| option.as_str() == Some(&effort))
        });
        if !selectable {
            return;
        }
        let previous = state.preferences.clone();
        if effort == "default" {
            state.preferences.inherit_effort(task);
        } else if let Some(effort) = Effort::parse(&effort) {
            state.preferences.set_effort(task, effort);
        }
        if state.preferences != previous {
            state.save(previous);
            state.request_checks(&qt);
        }
        self.view_changed();
    }

    fn change_assignments(
        mut self: Pin<&mut Self>,
        task: &str,
        change: impl FnOnce(&mut Preferences, Task),
    ) {
        let Some(task) = Task::parse(task) else {
            return;
        };
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let previous = state.preferences.clone();
        change(&mut state.preferences, task);
        if state.preferences != previous {
            state.save(previous);
            state.request_checks(&qt);
        }
        self.view_changed();
    }

    fn set_read_files(self: Pin<&mut Self>, id: &QString, on: bool) {
        self.change_grants(&id.to_string(), |grants| grants.with_read_files(on));
    }

    fn set_run_commands(self: Pin<&mut Self>, id: &QString, on: bool) {
        self.change_grants(&id.to_string(), |grants| grants.with_run_commands(on));
    }

    fn change_grants(
        mut self: Pin<&mut Self>,
        id: &str,
        change: impl FnOnce(agr_domain::ai::Grants) -> agr_domain::ai::Grants,
    ) {
        let qt = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let Some(grants) = state.preferences.backend(id).map(|row| row.grants) else {
            return;
        };
        let previous = state.preferences.clone();
        state.preferences.set_grants(id, change(grants));
        state.save(previous);
        // A type that requires grants is checked only once they are on.
        state.request_checks(&qt);
        self.view_changed();
    }

    fn set_call_limit(mut self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        let mut state = self.as_mut().rust_mut();
        match call_limit(&text) {
            Ok(limit) => {
                let previous = state.preferences.clone();
                state.preferences.call_limit = limit;
                state.call_limit_draft = None;
                if !state.save(previous) {
                    state.call_limit_draft = Some((text, "save"));
                }
            }
            Err(_) => state.call_limit_draft = Some((text, "call_limit")),
        }
        self.view_changed();
    }

    fn set_throttle(mut self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        let mut state = self.as_mut().rust_mut();
        match Throttle::parse(&text) {
            Some(throttle) => {
                let previous = state.preferences.clone();
                state.preferences.throttle = throttle;
                state.throttle_draft = None;
                if !state.save(previous) {
                    state.throttle_draft = Some((text, "save"));
                }
            }
            None => state.throttle_draft = Some((text, "throttle")),
        }
        self.view_changed();
    }

    fn set_parallel_requests(mut self: Pin<&mut Self>, count: u32) {
        if !(1..=MAX_PARALLEL_REQUESTS).contains(&count) {
            return;
        }
        let mut state = self.as_mut().rust_mut();
        let previous = state.preferences.clone();
        state.preferences.parallel_requests = count;
        state.parallel_failed = !state.save(previous);
        self.view_changed();
    }

    fn set_look_up_capture_places(mut self: Pin<&mut Self>, enabled: bool) -> bool {
        let mut state = self.as_mut().rust_mut();
        let previous = state.preferences.clone();
        state.preferences.look_up_capture_places = enabled;
        let saved = state.save(previous);
        self.view_changed();
        saved
    }

    fn web_search_services(&self) -> QString {
        QString::from(self.rust().web_services().to_string().as_str())
    }

    fn set_web_search(mut self: Pin<&mut Self>, on: bool) -> bool {
        let saved = self.as_mut().rust_mut().set_web_search(on);
        self.view_changed();
        saved
    }

    fn test_web_search(mut self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        let Some((test, client)) = self.as_mut().rust_mut().begin_web_test() else {
            return;
        };
        for source in [Source::Tavily, Source::Wikipedia] {
            let (qt, client) = (qt.clone(), client.clone());
            std::thread::spawn(move || {
                let result = client.test(source);
                let _ = qt.queue(move |mut controller| {
                    let mut state = controller.as_mut().rust_mut();
                    state.finish_web_test(test, source, result);
                });
            });
        }
    }

    fn web_cache(&self) -> QString {
        let WebCache {
            state,
            saved,
            cleared,
        } = &self.rust().web_cache;
        QString::from(
            json!({"state": state, "saved": saved, "cleared": cleared})
                .to_string()
                .as_str(),
        )
    }

    fn read_web_cache(self: Pin<&mut Self>) {
        self.use_web_cache(false);
    }

    fn clear_web_cache(self: Pin<&mut Self>) {
        self.use_web_cache(true);
    }

    fn use_web_cache(mut self: Pin<&mut Self>, clear: bool) {
        let paths = PATHS.with(|slot| slot.borrow().clone());
        let qt = self.qt_thread();
        let Some(SettingsPaths { connection, .. }) = paths else {
            return;
        };
        if !self.as_mut().rust_mut().web_cache.begin(clear) {
            return;
        }
        std::thread::spawn(move || {
            let library = connection
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .open_writable();
            let saved = library.and_then(|library| {
                if clear {
                    library.clear_web_cache(|cleared| {
                        let _ = qt.queue(move |mut controller| {
                            controller.as_mut().rust_mut().web_cache.cleared = cleared;
                        });
                    })
                } else {
                    library.web_cache()
                }
            });
            let _ = qt.queue(move |mut controller| {
                let mut state = controller.as_mut().rust_mut();
                state.web_cache.finish(clear, saved.ok());
            });
        });
    }

    fn set_show_original_photos(mut self: Pin<&mut Self>, enabled: bool) -> bool {
        let mut state = self.as_mut().rust_mut();
        let previous = state.preferences.clone();
        state.preferences.show_original_photos = enabled;
        let saved = state.save(previous);
        self.view_changed();
        saved
    }
}

fn bindings_of(json: &QString) -> Option<Vec<String>> {
    serde_json::from_str(&json.to_string()).ok()
}

fn problem_text(problem: Option<Value>) -> QString {
    QString::from(
        problem
            .map_or(String::new(), |problem| problem.to_string())
            .as_str(),
    )
}

impl SettingsControllerRust {
    fn set_web_search(&mut self, on: bool) -> bool {
        if on && self.preferences.web_search_blocked().is_some() {
            return false;
        }
        self.web_test = None;
        self.web_tests += 1;
        let previous = self.preferences.clone();
        self.preferences.web_search = on;
        self.save(previous)
    }

    /// Returns the number of a new test, or `None` while one is running.
    fn begin_web_test(&mut self) -> Option<(u64, Arc<web::Client>)> {
        let client = self.web.clone()?;
        let key = client.key();
        if let Some(test) = &self.web_test
            && test.key == key
            && test.results.contains(&TESTING)
        {
            return None;
        }
        self.web_test = Some(WebTest {
            key,
            results: [TESTING; 2],
        });
        self.web_tests += 1;
        Some((self.web_tests, client))
    }

    fn finish_web_test(&mut self, test: u64, source: Source, result: &'static str) {
        if let Some(current) = &mut self.web_test
            && test == self.web_tests
        {
            current.results[usize::from(source == Source::Wikipedia)] = result;
        }
    }

    fn web_services(&self) -> Value {
        let key = self.web.as_ref().and_then(|client| client.key());
        let [tavily, wikipedia] = self
            .web_test
            .as_ref()
            .filter(|test| test.key == key)
            .map_or([""; 2], |test| test.results);
        json!({"key": key.is_some(), "tavily": tavily, "wikipedia": wikipedia})
    }

    /// The list to save for an action. Empty text asks for its factory list.
    fn checked_shortcuts(
        &self,
        id: &str,
        json: &QString,
    ) -> Result<(&'static registry::Action, Vec<String>), Value> {
        let failed = || json!({"code": "failed"});
        let action = registry::find(id).ok_or_else(failed)?;
        let bindings = if json.is_empty() {
            registry::current(action, &Overrides::new())
        } else {
            bindings_of(json).ok_or_else(failed)?
        };
        registry::check(action, &bindings, &self.shortcuts)
            .map_err(|(binding, problem)| shortcuts::problem(&binding, &problem))?;
        Ok((action, bindings))
    }

    fn save_shortcuts(&mut self, id: &str, json: &QString) -> Result<(), Value> {
        let (action, bindings) = self.checked_shortcuts(id, json)?;
        let failed = json!({"code": "failed"});
        // Only a save of the preferences may replace a damaged file.
        if self.file == Some(FileState::Unreadable) && !self.save(self.preferences.clone()) {
            return Err(failed);
        }
        let (Some(directory), Some(FileState::Ready)) = (&self.directory, self.file) else {
            return Err(failed);
        };
        let factory = registry::current(action, &Overrides::new());
        let custom = (bindings != factory).then_some(bindings.as_slice());
        self.shortcuts =
            preferences::set_shortcuts(directory, action.id, custom).map_err(|_| failed)?;
        Ok(())
    }

    /// Saves, or restores `previous` when saving fails.
    fn save(&mut self, previous: Preferences) -> bool {
        let saved = match (&self.directory, self.file) {
            (Some(directory), Some(file)) => {
                preferences::save(directory, &self.preferences, file).is_ok()
            }
            _ => false,
        };
        if saved {
            self.file = Some(FileState::Ready);
            SAVED.with(|saved| saved.replace(Some(self.preferences.clone())));
        } else {
            self.preferences = previous;
        }
        self.save_failed = !saved;
        saved
    }

    fn send(&self, job: Job) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(job);
        }
    }

    fn listing(&self, backend: &Backend) -> Option<&Listing> {
        self.models
            .get(&(backend.id.clone(), backend.revision))
            .and_then(Option::as_ref)
    }

    fn select_pair(&mut self, task: Task, id: &str, model: &str) -> bool {
        let listing = self
            .preferences
            .backend(id)
            .and_then(|backend| self.listing(backend)?.as_ref().ok().cloned());
        self.preferences
            .assign_model(task, id, model, listing.as_deref())
    }

    /// Resolves a complete, currently selectable pair from saved preferences.
    fn assignment_pair(&self, task: Task) -> Option<(String, String)> {
        let assignment = self.preferences.assignment(task);
        let id = assignment.backend?;
        let backend = self.preferences.backend(&id)?;
        let model = match backend.kind.pinned_model() {
            Some(pinned) => pinned.to_owned(),
            None => {
                let model = assignment.model?;
                let listed = self.listing(backend)?.as_ref().ok()?;
                listed.iter().find(|entry| entry.id == model)?;
                model
            }
        };
        Some((id, model))
    }

    fn copy_pair(&mut self, source: Task) -> bool {
        let Some((id, model)) = self.assignment_pair(source) else {
            return false;
        };
        for task in Task::ALL {
            if task != source {
                self.select_pair(task, &id, &model);
            }
        }
        true
    }

    /// The model **Test Backend** uses for a Codex row: the first one a task
    /// chose, or else the first one listed.
    fn test_model(&self, backend: &Backend) -> Option<String> {
        Task::ALL
            .into_iter()
            .map(|task| self.preferences.assignment(task))
            .filter(|assignment| assignment.backend.as_deref() == Some(&backend.id))
            .find_map(|assignment| assignment.model)
            .or_else(|| {
                self.listing(backend)?
                    .as_ref()
                    .ok()?
                    .first()
                    .map(|model| model.id.clone())
            })
    }

    /// Starts any model listing or support check that the current choices need.
    fn request_checks(&mut self, qt: &cxx_qt::CxxQtThread<ffi::SettingsController>) {
        for backend in self.preferences.backends.clone() {
            let key = (backend.id.clone(), backend.revision);
            if self.models.contains_key(&key) {
                continue;
            }
            self.models.insert(key.clone(), None);
            let qt = qt.clone();
            self.send(Box::new(move |client, host| {
                Box::pin(async move {
                    let result = ai_backends::list_models(&client, &host, &backend).await;
                    let _ = qt.queue(move |mut controller| {
                        controller
                            .as_mut()
                            .rust_mut()
                            .models
                            .insert(key, Some(result));
                        controller.as_mut().refresh();
                    });
                })
            }));
        }
        let mut questions: BTreeMap<(String, u64, String, bool), Vec<TaskEffort>> = BTreeMap::new();
        for task in Task::ALL {
            let Ok(profile) = candidate(&self.preferences, task) else {
                continue;
            };
            let key = (
                profile.backend.clone(),
                profile.revision,
                profile.model.clone(),
                profile.think,
                profile.effort.clone(),
                profile.effort_explicit == Some(true),
                task,
            );
            if !self.support.contains_key(&key) {
                questions
                    .entry((
                        profile.backend,
                        profile.revision,
                        profile.model,
                        profile.think,
                    ))
                    .or_default()
                    .push((task, profile.effort, profile.effort_explicit == Some(true)));
            }
        }
        for ((id, revision, model, think), tasks) in questions {
            let Some(mut backend) = self.preferences.backend(&id).cloned() else {
                continue;
            };
            backend.think = think;
            for (task, effort, explicit) in tasks.iter().cloned() {
                self.support.insert(
                    (
                        id.clone(),
                        revision,
                        model.clone(),
                        think,
                        effort,
                        explicit,
                        task,
                    ),
                    None,
                );
            }
            let qt = qt.clone();
            self.send(Box::new(move |client, host| {
                Box::pin(async move {
                    let answers =
                        ai_backends::support_evidence(&client, &host, &backend, &model, &tasks)
                            .await;
                    let _ = qt.queue(move |mut controller| {
                        let mut state = controller.as_mut().rust_mut();
                        for (task, effort, explicit) in tasks {
                            let answer = answers.iter().find(|(t, _)| *t == task);
                            let key = (
                                id.clone(),
                                revision,
                                model.clone(),
                                think,
                                effort,
                                explicit,
                                task,
                            );
                            state
                                .support
                                .insert(key, answer.map(|(_, evidence)| evidence.support));
                        }
                        controller.view_changed();
                    });
                })
            }));
        }
    }

    fn view(&self) -> Value {
        let mut rows: Vec<Value> = self
            .preferences
            .backends
            .iter()
            .map(|backend| self.backend_view(backend))
            .collect();
        rows.extend(
            self.added
                .iter()
                .filter_map(|id| self.drafts.get(id))
                .map(|draft| self.backend_view(&draft.backend)),
        );
        let tasks: Vec<Value> = Task::ALL.iter().map(|&task| self.task_view(task)).collect();
        let (limit_text, limit_error) = match &self.call_limit_draft {
            Some((text, error)) => (text.clone(), *error),
            None => (self.preferences.call_limit.to_string(), ""),
        };
        let (throttle_text, throttle_error) = match &self.throttle_draft {
            Some((text, error)) => (text.clone(), *error),
            None => (self.preferences.throttle.code(), ""),
        };
        json!({
            "file": match self.file {
                None => "unavailable",
                Some(FileState::Ready) if self.save_failed => "save_failed",
                Some(FileState::Ready) => "",
                Some(FileState::Unreadable) => "unreadable",
                Some(FileState::Newer) => "newer",
                Some(FileState::Busy) => "busy",
            },
            "types": Kind::ALL.map(|kind| {
                let spec = kind.spec();
                let (host, port) = spec.endpoint.map(endpoint_parts).unzip();
                json!({
                    "value": spec.code,
                    "label": spec.label,
                    "homeHint": spec.home_hint,
                    "grants": spec.grants.code(),
                    "defaultHost": host,
                    "defaultPort": port,
                })
            }),
            "callLimit": limit_text,
            "lookUpCapturePlaces": self.preferences.look_up_capture_places,
            "showOriginalPhotos": self.preferences.show_original_photos,
            "webSearch": self.preferences.web_search,
            "webSearchBlocked": self.preferences.web_search_blocked().map_or("", |row| &row.alias),
            "callLimitError": limit_error,
            "throttle": throttle_text,
            "throttleError": throttle_error,
            "parallelRequests": self.preferences.parallel_requests,
            "parallelRequestsFailed": self.parallel_failed,
            "backends": rows,
            "catalog": self.preferences.backends.iter().map(|backend| self.catalog_view(backend)).collect::<Vec<_>>(),
            "tasks": tasks,
        })
    }

    fn backend_view(&self, saved: &Backend) -> Value {
        let draft = self.drafts.get(&saved.id);
        let backend = draft.map_or(saved, |draft| &draft.backend);
        let listing = match self.models.get(&(saved.id.clone(), saved.revision)) {
            _ if saved.kind.pinned_model().is_some() || draft.is_some() => "",
            Some(None) | None => "listing",
            Some(Some(Ok(_))) => "",
            Some(Some(Err(ListError::Unavailable))) => "list_unavailable",
            Some(Some(Err(ListError::InvalidProfile))) => "list_invalid_profile",
        };
        let (host, port) = endpoint_parts(&backend.endpoint);
        json!({
            "id": backend.id,
            "alias": backend.alias,
            "type": backend.kind.code(),
            "profileHome": backend.profile_home,
            "host": host,
            "port": port,
            "think": backend.think,
            "aliasError": draft.and_then(|draft| draft.alias_error).unwrap_or(""),
            "homeError": draft.and_then(|draft| draft.home_error).unwrap_or(""),
            "saved": self.preferences.backend(&backend.id).is_some(),
            "savedAlias": self.preferences.backend(&backend.id).map(|row| row.alias.as_str()),
            "readFiles": saved.grants.read_files,
            "runCommands": saved.grants.run_commands,
            "listing": listing,
            "test": self.tests.get(&saved.id).copied().unwrap_or(""),
        })
    }

    fn catalog_view(&self, backend: &Backend) -> Value {
        let (listing, models) = match self.listing(backend) {
            _ if backend.kind.pinned_model().is_some() => ("", &[][..]),
            None => ("listing", &[][..]),
            Some(Err(ListError::Unavailable)) => ("list_unavailable", &[][..]),
            Some(Err(ListError::InvalidProfile)) => ("list_invalid_profile", &[][..]),
            Some(Ok(models)) => ("", models.as_slice()),
        };
        json!({
            "id": backend.id,
            "alias": backend.alias,
            "type": backend.kind.code(),
            "pinnedModel": backend.kind.pinned_model(),
            "listing": listing,
            "models": models.iter().map(|model| json!({
                "id": model.id,
                "name": model.display_name.as_deref().unwrap_or(&model.id),
            })).collect::<Vec<_>>(),
        })
    }

    fn task_view(&self, task: Task) -> Value {
        let assignment = self.preferences.assignment(task);
        let backend = assignment
            .backend
            .as_deref()
            .and_then(|id| self.preferences.backend(id));
        let listing = backend.map(|row| {
            self.models
                .get(&(row.id.clone(), row.revision))
                .and_then(Option::as_ref)
        });
        let models: &[ModelDescriptor] = match listing {
            Some(Some(Ok(models))) => models,
            _ => &[],
        };
        let selected_model = backend
            .and_then(|row| row.kind.pinned_model())
            .or(assignment.model.as_deref());
        let local = backend.is_some_and(|row| row.kind.has_endpoint());
        let mut efforts: Vec<String> = models
            .iter()
            .find(|model| Some(model.id.as_str()) == selected_model)
            .map(|model| model.efforts_for(task).iter().map(Effort::code).collect())
            .unwrap_or_default();
        if local && (!efforts.is_empty() || assignment.effort_explicit) {
            efforts.push("default".into());
        }
        let effort = if local && !assignment.effort_explicit && !efforts.is_empty() {
            Some("default".to_owned())
        } else {
            candidate(&self.preferences, task)
                .map_or(assignment.effort.clone(), |profile| profile.effort)
                .as_ref()
                .map(Effort::code)
        };
        let status_listing = if backend.is_some_and(|row| row.kind.pinned_model().is_some())
            && assignment.effort.is_none()
        {
            None
        } else {
            listing
        };
        let (status, reason) = match self.task_status(task, status_listing) {
            Ok(Some(true)) if !agr_domain::ai::ENABLED_TASKS.contains(&task) => {
                ("waiting", WaitReason::NotEnabled.code())
            }
            Ok(Some(true)) => ("supported", ""),
            Ok(Some(false)) => ("checking", ""),
            Ok(None) => ("listing", ""),
            Err(reason) => ("waiting", reason.code()),
        };
        json!({
            "id": task.id(),
            "backend": assignment.backend,
            "type": backend.map(|row| row.kind.code()),
            "model": assignment.model,
            "effort": effort,
            "inheritedEffort": if local { backend.map(|row| if !row.think { "off".to_owned() } else { agr_domain::ai::Effort::omlx_qwen4(selected_model.unwrap_or_default(), assignment.effort.clone()).unwrap_or(Effort::On).code() }) } else { None },
            "pinnedModel": backend.and_then(|row| row.kind.pinned_model()),
            "copyReady": self.assignment_pair(task).is_some(),
            "efforts": efforts,
            "status": status,
            "reason": reason,
        })
    }

    /// `Ok(None)` while listing, `Ok(Some(false))` while checking support, and
    /// `Ok(Some(true))` when supported.
    fn task_status(
        &self,
        task: Task,
        listing: Option<Option<&Listing>>,
    ) -> Result<Option<bool>, WaitReason> {
        let profile = candidate(&self.preferences, task);
        if profile == Err(WaitReason::VideoFrames) {
            return Err(WaitReason::VideoFrames);
        }
        match listing {
            Some(None) => return Ok(None),
            Some(Some(models)) => {
                let mut assignment = self.preferences.assignment(task);
                if let Ok(profile) = &profile {
                    assignment.effort = profile.effort.clone();
                    if let Some(pinned) = self
                        .preferences
                        .backend(&profile.backend)
                        .and_then(|row| row.kind.pinned_model())
                    {
                        assignment.model = Some(pinned.into());
                    }
                }
                if profile.as_ref().is_ok_and(|profile| {
                    profile.kind.has_endpoint() && profile.effort_explicit != Some(true)
                }) {
                    let model = assignment.model.as_deref().ok_or(WaitReason::ChooseModel)?;
                    let available = models
                        .as_ref()
                        .map_err(|error| WaitReason::ModelList(*error))?;
                    if !available.iter().any(|entry| entry.id == model) {
                        return Err(WaitReason::ModelNotListed);
                    }
                } else {
                    // A Claude route may use its default without a settable effort.
                    if assignment.effort.is_some()
                        || !profile
                            .as_ref()
                            .is_ok_and(|profile| profile.kind == Kind::ClaudeCode)
                    {
                        listed(task, &assignment, models)?;
                    }
                }
            }
            _ => {}
        }
        let profile = profile?;
        let key = (
            profile.backend,
            profile.revision,
            profile.model,
            profile.think,
            profile.effort,
            profile.effort_explicit == Some(true),
            task,
        );
        match self.support.get(&key).copied().flatten() {
            None => Ok(Some(false)),
            Some(Support::Supported) => Ok(Some(true)),
            Some(Support::Unsupported(reason)) => Err(WaitReason::Unsupported(reason)),
            Some(Support::Unknown(reason)) => Err(WaitReason::Unknown(reason)),
        }
    }
}

impl ffi::SettingsController {
    /// Applies a finished listing and starts the checks it allows.
    fn refresh(mut self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        self.as_mut().rust_mut().request_checks(&qt);
        self.view_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_platform::testing::TempDirectory;

    fn backend(id: &str, kind: Kind) -> Backend {
        Backend {
            alias: id.into(),
            profile_home: if kind == Kind::Codex {
                "/tmp/codex".into()
            } else {
                String::new()
            },
            ..Backend::new(id.into(), kind)
        }
    }

    fn model(id: &str) -> ModelDescriptor {
        ModelDescriptor {
            id: id.into(),
            display_name: Some(format!("Model {id}")),
            efforts: vec![Effort::Low, Effort::High],
            local_efforts: None,
            default_effort: Some(Effort::High),
        }
    }

    fn fixture() -> SettingsControllerRust {
        let mut state = SettingsControllerRust::default();
        for id in ["main", "spare"] {
            let backend = backend(id, Kind::Codex);
            state.models.insert(
                (id.into(), backend.revision),
                Some(Ok(vec![model("shared"), model(id)])),
            );
            state.preferences.put_backend(backend);
        }
        state
            .preferences
            .put_backend(backend("claude", Kind::ClaudeCode));
        state
    }

    #[test]
    fn catalog_includes_unassigned_backends_and_rejects_stale_models() {
        let mut state = fixture();
        let view = state.view();
        assert_eq!(view["catalog"][0]["models"][0]["id"], "shared");
        assert_eq!(view["catalog"][1]["models"][1]["id"], "spare");
        assert_eq!(view["catalog"][2]["pinnedModel"], "claude-sonnet-4-6");
        let task = Task::PhotoDescription;
        assert!(state.select_pair(task, "main", "shared"));
        assert!(state.select_pair(task, "spare", "shared"));
        assert_eq!(
            state.assignment_pair(task),
            Some(("spare".into(), "shared".into()))
        );
        assert!(!state.select_pair(task, "spare", "main"));
        assert!(!state.select_pair(task, "missing", "shared"));
        let mut changed = state.preferences.backend("spare").unwrap().clone();
        changed.profile_home = "/tmp/different".into();
        state.preferences.put_backend(changed);
        assert!(!state.select_pair(task, "spare", "shared"));
        assert!(!state.copy_pair(task));
        assert_eq!(state.task_view(task)["model"], "shared");
        assert_eq!(state.task_view(task)["copyReady"], false);
        assert_eq!(state.view()["catalog"][1]["listing"], "listing");
    }

    #[test]
    fn saved_qwen4_assignment_defaults_to_high_and_restores_selected_effort() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let task = Task::Answer;
        let id = "local";
        let preset = "Qwen4-35B-A3B-oQ6e-mtp:agentic-coding-no-ngram-ssd-offl";
        let mut row = backend(id, Kind::Omlx);
        row.think = true;

        let mut state = SettingsControllerRust {
            directory: Some(directory.clone()),
            file: Some(FileState::Ready),
            ..SettingsControllerRust::default()
        };
        state.preferences.put_backend(row.clone());
        // Preferences saved before oMLX models advertised any effort.
        state.preferences.assign(task, id);
        state.preferences.set_model(task, preset, None);
        state.models.insert(
            (id.into(), row.revision),
            Some(Ok(vec![ModelDescriptor {
                id: preset.into(),
                display_name: None,
                efforts: Effort::OMLX_QWEN4.to_vec(),
                local_efforts: None,
                default_effort: Some(Effort::High),
            }])),
        );
        state.support.insert(
            (
                id.into(),
                row.revision,
                preset.into(),
                true,
                Some(Effort::High),
                false,
                task,
            ),
            Some(Support::Supported),
        );
        let view = state.task_view(task);
        assert_eq!(
            view["efforts"],
            json!(["off", "low", "high", "xhigh", "default"])
        );
        assert_eq!(view["effort"], "default");
        assert_eq!(view["status"], "supported");

        let previous = state.preferences.clone();
        state.preferences.set_effort(task, Effort::ExtraHigh);
        assert!(state.save(previous));
        (state.preferences, _) = preferences::load(&directory);
        let profile = candidate(&state.preferences, task).unwrap();
        assert!(profile.think);
        assert_eq!(profile.model, preset);
        assert_eq!(profile.effort, Some(Effort::ExtraHigh));
        assert_eq!(state.task_view(task)["effort"], "xhigh");
    }

    #[test]
    fn one_read_or_clear_of_the_web_cache_runs_at_a_time() {
        let mut cache = WebCache::default();
        assert!(cache.begin(false));
        assert!(!cache.begin(true));
        cache.finish(false, Some(json!({"searches": 2})));
        assert_eq!(cache.state, "ready");
        assert!(cache.begin(true));
        cache.finish(true, None);
        assert_eq!(
            (cache.state, &cache.saved["searches"]),
            ("clear_failed", &json!(2))
        );
        assert!(cache.begin(false));
        cache.finish(false, None);
        assert_eq!((cache.state, &cache.saved), ("read_failed", &Value::Null));
    }

    #[test]
    fn a_web_test_ends_with_its_key_or_switch() {
        let root = TempDirectory::new();
        let key = |key: &str| {
            let text = format!("config: {{backend: {{tavily: {{api_key: '{key}'}}}}}}");
            agr_platform::files::write_private(&root.0, "config.yaml", text.as_bytes()).unwrap();
        };
        key("Synthetic-1");
        let mut state = SettingsControllerRust {
            directory: Some(root.0.join("app")),
            file: Some(FileState::Ready),
            web: Some(Arc::new(web::Client::new(root.0.join("config.yaml")))),
            ..SettingsControllerRust::default()
        };
        let shown = |state: &SettingsControllerRust| {
            let view = state.web_services();
            (
                view["tavily"].as_str().unwrap().to_owned(),
                view["wikipedia"].as_str().unwrap().to_owned(),
            )
        };
        let none = || (String::new(), String::new());
        assert_eq!(shown(&state), none());
        assert_eq!(state.web_services()["key"], true);

        let (test, _) = state.begin_web_test().unwrap();
        assert_eq!(shown(&state), ("testing".into(), "testing".into()));
        assert!(state.begin_web_test().is_none());
        state.finish_web_test(test, Source::Wikipedia, "ok");
        assert_eq!(shown(&state), ("testing".into(), "ok".into()));

        // The key changes before Tavily answers.
        key("Synthetic-2");
        state.finish_web_test(test, Source::Tavily, "refused");
        assert_eq!(shown(&state), none());
        let (next, _) = state.begin_web_test().unwrap();
        state.finish_web_test(test, Source::Tavily, "refused");
        assert_eq!(shown(&state), ("testing".into(), "testing".into()));
        state.finish_web_test(next, Source::Tavily, "ok");

        // So does the switch.
        assert!(state.set_web_search(true));
        assert!(state.preferences.web_search);
        state.finish_web_test(next, Source::Wikipedia, "unavailable");
        assert_eq!(shown(&state), none());

        // A backend that can act keeps the switch off.
        state.preferences.put_backend(backend("main", Kind::Codex));
        state.preferences.assign(Task::BuildTriples, "main");
        let grants = agr_domain::ai::Grants::default().with_read_files(true);
        state.preferences.set_grants("main", grants);
        assert!(!state.set_web_search(true));
        assert_eq!(state.view()["webSearchBlocked"], "main");
        assert!(state.set_web_search(false));
        assert_eq!(state.view()["webSearch"], false);
    }

    #[test]
    fn a_supported_task_without_a_workflow_reports_why_it_waits() {
        let model = "Qwen4-35B-A3B-oQ6e-mtp";
        let mut row = backend("local", Kind::Omlx);
        row.think = true;
        let mut state = SettingsControllerRust::default();
        state.preferences.put_backend(row.clone());
        state.models.insert(
            ("local".into(), row.revision),
            Some(Ok(vec![ModelDescriptor {
                id: model.into(),
                display_name: None,
                efforts: Effort::OMLX_QWEN4.to_vec(),
                local_efforts: None,
                default_effort: Some(Effort::High),
            }])),
        );
        for (task, status, reason) in [
            (Task::VideoDescription, "supported", ""),
            (Task::ReviewTriples, "supported", ""),
        ] {
            state.preferences.assign(task, "local");
            state.preferences.set_model(task, model, None);
            state.support.insert(
                (
                    "local".into(),
                    row.revision,
                    model.into(),
                    true,
                    Some(Effort::High),
                    false,
                    task,
                ),
                Some(Support::Supported),
            );
            let view = state.task_view(task);
            assert_eq!(
                (view["status"].as_str(), view["reason"].as_str()),
                (Some(status), Some(reason)),
                "{task:?}"
            );
        }
    }

    #[test]
    fn copies_pairs_with_destination_efforts_and_persists_or_restores_all_tasks() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let mut state = fixture();
        state.directory = Some(directory.clone());
        state.file = Some(FileState::Ready);
        let source = Task::BuildTriples;
        let destination = Task::Answer;
        assert!(!state.copy_pair(source));
        assert!(state.select_pair(source, "main", "shared"));
        state.preferences.set_effort(source, Effort::Low);
        assert!(state.select_pair(destination, "main", "main"));
        state.preferences.set_effort(destination, Effort::Low);
        assert!(state.select_pair(Task::PhotoDescription, "spare", "shared"));
        let previous = state.preferences.clone();
        assert!(state.copy_pair(source));
        for task in Task::ALL {
            let assignment = state.preferences.assignment(task);
            assert_eq!(assignment.backend.as_deref(), Some("main"));
            assert_eq!(assignment.model.as_deref(), Some("shared"));
            let expected = if task == source || task == destination {
                Effort::Low
            } else {
                Effort::High
            };
            assert_eq!(assignment.effort, Some(expected));
        }
        assert!(state.save(previous));
        let saved = state.preferences.clone();
        assert_eq!(
            preferences::load(&directory),
            (saved.clone(), FileState::Ready)
        );

        assert!(state.select_pair(source, "claude", "claude-sonnet-4-6"));
        assert!(!state.select_pair(source, "claude", "unknown"));
        assert!(state.copy_pair(source));
        for task in Task::ALL {
            assert_eq!(
                state.assignment_pair(task),
                Some(("claude".into(), "claude-sonnet-4-6".into()))
            );
            assert_eq!(state.preferences.assignment(task).model, None);
        }
        state.file = Some(FileState::Busy);
        assert!(!state.save(saved.clone()));
        assert_eq!(state.preferences, saved);
        assert_eq!(preferences::load(&directory).0, saved);
    }
}
