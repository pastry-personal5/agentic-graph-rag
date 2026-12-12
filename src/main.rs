mod app_log;
mod search_controller;
mod synthetic_photos;

use std::{
    io,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use app_log::{AppLog, Level};
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use search_controller::SearchWorker;
use synthetic_photos::SyntheticPhotos;

fn main() -> ExitCode {
    let log = start_log()
        .inspect_err(|error| eprintln!("Application log unavailable ({:?})", error.kind()))
        .ok();
    if let Some(log) = &log {
        log.record(Level::Info, "app", "startup");
    }

    let exit = run_gui();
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

fn run_gui() -> ExitCode {
    let mut application = QGuiApplication::new();
    let Some(mut app) = application.as_mut() else {
        return ExitCode::FAILURE;
    };
    app.as_mut()
        .set_application_name(&QString::from("Agentic Graph RAG"));

    let Ok(_worker) = SearchWorker::start(SyntheticPhotos) else {
        eprintln!("Could not start the photo search worker");
        return ExitCode::FAILURE;
    };
    cxx_qt::init_qml_module!("AgenticGraphRag");
    // Drop the engine and its controllers before joining the worker.
    let mut engine_owner = QQmlApplicationEngine::new();
    let Some(mut engine) = engine_owner.as_mut() else {
        return ExitCode::FAILURE;
    };

    let created = Arc::new(AtomicBool::new(false));
    let root_created = Arc::clone(&created);
    let _connection = engine.as_mut().on_object_created(move |_, object, _| {
        root_created.store(!object.is_null(), Ordering::Relaxed);
    });
    engine.load(&QUrl::from("qrc:/qt/qml/AgenticGraphRag/qml/Main.qml"));
    if !created.load(Ordering::Relaxed) {
        eprintln!("Could not open the search window");
        return ExitCode::FAILURE;
    }
    if app.exec() == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
