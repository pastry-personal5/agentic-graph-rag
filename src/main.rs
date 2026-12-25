#[cfg(target_os = "macos")]
mod ask_controller;
#[cfg(target_os = "macos")]
mod browse_controller;
#[cfg(target_os = "macos")]
mod browse_images;
#[cfg(target_os = "macos")]
mod browse_worker;
#[cfg(target_os = "macos")]
mod exchange_cli;
#[cfg(target_os = "macos")]
mod graph_controller;
#[cfg(target_os = "macos")]
mod import_photos;
#[cfg(target_os = "macos")]
mod job_controller;
#[cfg(target_os = "macos")]
mod job_worker;
#[cfg(target_os = "macos")]
mod library_controller;
#[cfg(all(test, target_os = "macos"))]
mod library_tests;
#[cfg(all(test, target_os = "macos"))]
mod library_update;
mod search_controller;
#[cfg(target_os = "macos")]
mod settings_controller;
#[cfg(target_os = "macos")]
mod shortcuts;
mod synthetic_photos;
#[cfg(target_os = "macos")]
mod viewer_controller;
mod viewer_playback;
#[cfg(target_os = "macos")]
mod webengine;

use std::{
    io,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use agr_platform::app_log::{AppLog, Level};
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use search_controller::SearchWorker;
use synthetic_photos::SyntheticPhotos;

fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    {
        let mut args = std::env::args_os().skip(1);
        if args.next().is_some_and(|arg| arg == "--ai-exchanges") {
            let Ok(args) = args
                .map(|arg| arg.into_string())
                .collect::<Result<Vec<_>, _>>()
            else {
                eprintln!("Invalid exchange command argument");
                return ExitCode::FAILURE;
            };
            return match exchange_cli::run(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            };
        }
    }
    #[cfg(target_os = "macos")]
    {
        webengine::clear_overrides();
        if webengine::passes_engine_arguments(std::env::args_os()) {
            eprintln!("--webEngineArgs is not supported");
            return ExitCode::FAILURE;
        }
    }
    let log = start_log()
        .inspect_err(|error| eprintln!("Application log unavailable ({:?})", error.kind()))
        .ok()
        .map(Arc::new);
    if let Some(log) = &log {
        log.record(Level::Info, "app", "startup");
    }

    let exit = run_gui(log.clone());
    if let Some(log) = &log {
        if exit != ExitCode::SUCCESS {
            log.record(Level::Error, "app", "gui_failed");
        }
        log.record(Level::Info, "app", "shutdown");
    }
    exit
}

fn start_log() -> io::Result<AppLog> {
    let home = std::env::home_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "home directory unavailable"))?;
    AppLog::start(home.join("Library/Logs/Agentic Graph RAG"))
}

fn run_gui(log: Option<Arc<AppLog>>) -> ExitCode {
    #[cfg(target_os = "macos")]
    webengine::initialize();
    let mut application = QGuiApplication::new();
    let Some(mut app) = application.as_mut() else {
        return ExitCode::FAILURE;
    };
    app.as_mut()
        .set_application_name(&QString::from("Agentic Graph RAG"));

    let preview =
        std::env::args_os().any(|arg| arg == "--search-preview") || cfg!(not(target_os = "macos"));
    let _search_worker = if preview {
        let Ok(worker) = SearchWorker::start(SyntheticPhotos) else {
            eprintln!("Could not start the photo search worker");
            return ExitCode::FAILURE;
        };
        Some(worker)
    } else {
        None
    };
    #[cfg(target_os = "macos")]
    let _workers = if preview {
        None
    } else {
        // Fixture settings bring their own config, so they never reach the owner's service.
        let paths = match std::env::var_os("AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS") {
            Some(fixture) => {
                let directory = std::path::PathBuf::from(fixture);
                let config = directory.join("global_config.yaml");
                let libraries = directory.parent().map(|root| root.join("libraries"));
                Some((directory, config, libraries))
            }
            None => std::env::home_dir()
                .map(|home| home.join("Library/Application Support/Agentic Graph RAG"))
                .zip(std::path::absolute("config/global_config.yaml").ok())
                .map(|(directory, config)| (directory, config, None)),
        };
        let Some(workers) = paths.and_then(|(directory, config, libraries)| {
            start_workers(directory, config, libraries, log).ok()
        }) else {
            eprintln!("Could not start the local library workers");
            return ExitCode::FAILURE;
        };
        Some(workers)
    };
    #[cfg(not(target_os = "macos"))]
    let _ = log;
    cxx_qt::init_qml_module!("AgenticGraphRag");
    // Drop the engine and its controllers before joining the worker.
    let mut engine_owner = QQmlApplicationEngine::new();
    let Some(mut engine) = engine_owner.as_mut() else {
        return ExitCode::FAILURE;
    };

    #[cfg(target_os = "macos")]
    browse_images::install_browse_images(engine.as_mut());

    let created = Arc::new(AtomicBool::new(false));
    let root_created = Arc::clone(&created);
    let _connection = engine.as_mut().on_object_created(move |_, object, _| {
        root_created.store(!object.is_null(), Ordering::Relaxed);
        #[cfg(target_os = "macos")]
        if !preview && !object.is_null() {
            // The engine just created this window on the main thread.
            unsafe { shortcuts::install_shortcut_keys(object) };
        }
    });
    let entry = if preview {
        "SearchPreview.qml"
    } else {
        "Main.qml"
    };
    engine.load(&QUrl::from(
        format!("qrc:/qt/qml/AgenticGraphRag/qml/{entry}").as_str(),
    ));
    if !created.load(Ordering::Relaxed) {
        eprintln!("Could not open the application window");
        return ExitCode::FAILURE;
    }
    let result = app.exec();
    #[cfg(target_os = "macos")]
    viewer_controller::close_app();
    if result == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The library checks and the job queue share one connection, so neither finds
/// the other holding its lock. The library worker stops first.
#[cfg(target_os = "macos")]
fn start_workers(
    directory: std::path::PathBuf,
    config: std::path::PathBuf,
    libraries: Option<std::path::PathBuf>,
    log: Option<Arc<AppLog>>,
) -> io::Result<(
    library_controller::LibraryWorker,
    job_worker::JobWorker,
    browse_worker::BrowseWorker,
    graph_controller::GraphWorker,
    ask_controller::AskWorker,
    Option<webengine::BrowserHome>,
)> {
    // The library works without the browser, which reports its own failure.
    let ai_log = log.as_ref().map(Arc::downgrade).unwrap_or_default();
    let home = webengine::BrowserHome::open(&directory).ok();
    let viewer = agr_domain::update::ViewerPort::default();
    viewer_controller::connect(home.as_ref(), log.clone(), viewer.clone());
    let ai = agr_ai::Service::new(directory.clone(), config.clone(), ai_log.clone())?;
    let places = Arc::new(agr_places::Service::new(directory.clone(), config.clone()));
    let mut connection = agr_library::Connection::new(directory.clone(), config.clone())
        .with_exchanges(ai.exchanges.clone());
    if let Some(libraries) = libraries {
        connection = connection.with_libraries(libraries);
    }
    let connection = Arc::new(std::sync::Mutex::new(connection));
    settings_controller::connect(directory.clone(), config, ai_log, connection.clone());
    let jobs = job_worker::JobWorker::start_with_services(
        connection.clone(),
        log.clone(),
        viewer,
        Some(ai.clone()),
        Some(places),
        Arc::new(agr_media::NativeMedia),
        Some(directory),
    )?;
    job_controller::connect(Some(jobs.commands()));
    let browse = browse_worker::BrowseWorker::start(connection.clone())?;
    let graph = graph_controller::GraphWorker::start(connection.clone())?;
    let ask = ask_controller::AskWorker::start(connection.clone(), ai)?;
    let library = library_controller::LibraryWorker::start(connection, jobs.commands(), log)?;
    Ok((library, jobs, browse, graph, ask, home))
}
