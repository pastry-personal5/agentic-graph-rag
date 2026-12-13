use super::*;
use crate::synthetic_photos::SyntheticPhotos;
use cxx_qt::casting::Downcast;
use cxx_qt_lib::{QByteArray, QCoreApplication, QQmlApplicationEngine, QUrl};
use std::{
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
    time::Duration,
};

#[test]
fn delivers_pages_on_qt_thread_and_discards_stale_or_closed_work() {
    let app = QCoreApplication::new();
    let app = app.as_ref().expect("Qt application");
    cxx_qt::init_qml_module!("AgenticGraphRag");
    let mut engine = QQmlApplicationEngine::new();

    let created = Arc::new(AtomicPtr::new(ptr::null_mut()));
    let capture = Arc::clone(&created);
    let _connection = engine.pin_mut().on_object_created(move |_, object, _| {
        capture.store(object, Ordering::Relaxed);
    });
    engine.pin_mut().load_data(
        &QByteArray::from("import AgenticGraphRag\nSearchController {}"),
        &QUrl::default(),
    );
    let mut object = NonNull::new(created.load(Ordering::Relaxed)).expect("QML controller");

    let (sender, requests) = mpsc::channel();
    WORKER.with(|worker| worker.replace(Some(sender)));
    let receive = || {
        requests
            .recv_timeout(Duration::from_secs(5))
            .expect("worker request")
    };

    // The engine owns this object. Keep every borrow on this Qt thread, between
    // event-loop iterations and before dropping the engine.
    let with_controller = |f: &mut dyn FnMut(Pin<&mut ffi::SearchController>)| {
        let object = unsafe { Pin::new_unchecked(object.as_mut()) };
        f(object.downcast_pin().expect("SearchController"));
    };
    let mut with_controller = with_controller;
    let qt_thread = thread::current().id();
    let seen_thread = Arc::new(Mutex::new(None));
    with_controller(&mut |mut controller| {
        let status_thread = Arc::clone(&seen_thread);
        controller
            .as_mut()
            .on_view_changed(move |_| {
                *status_thread.lock().unwrap() = Some(thread::current().id());
            })
            .release();
        controller.submit(&QString::from("coast"));
    });
    *seen_thread.lock().unwrap() = None;
    deliver(receive()).unwrap();
    assert!(
        seen_thread.lock().unwrap().is_none(),
        "completion ran before the Qt event loop"
    );
    app.process_events();
    assert_eq!(*seen_thread.lock().unwrap(), Some(qt_thread));

    engine.pin_mut().load_data(
        &QByteArray::from("import AgenticGraphRag\nSearchController {}"),
        &QUrl::default(),
    );
    let mut second = NonNull::new(created.load(Ordering::Relaxed)).expect("second controller");
    let second = unsafe { Pin::new_unchecked(second.as_mut()) };
    let second: Pin<&mut ffi::SearchController> = second.downcast_pin().expect("SearchController");
    second.submit(&QString::from("garden"));
    let independent = receive();

    with_controller(&mut |mut controller| {
        assert_eq!(ids(&controller), [MediaId(10), MediaId(30), MediaId(50)]);
        controller.as_mut().select_row(0);
        controller.as_mut().load_next();
        controller.load_next();
    });
    let stale = receive();
    assert!(stale.is_current());
    assert!(independent.is_current());
    assert!(requests.try_recv().is_err());
    with_controller(&mut |mut controller| {
        controller.as_mut().select_row(1);
        assert_eq!(controller.rust().status, Status::Ready);
        assert!(controller.has_next());
        assert_eq!(controller.selection, Some(MediaId(30)));
        controller.load_next();
    });
    let replacement = receive();
    assert_eq!(replacement.cursor, stale.cursor);
    assert!(!stale.is_current());
    assert!(replacement.is_current());
    assert!(independent.is_current());
    deliver(independent).unwrap();
    deliver(replacement).unwrap();
    app.process_events();

    *seen_thread.lock().unwrap() = None;
    deliver(stale).unwrap();
    app.process_events();
    assert!(
        seen_thread.lock().unwrap().is_none(),
        "stale page published a change"
    );
    with_controller(&mut |mut controller| {
        assert_eq!(
            ids(&controller),
            [MediaId(10), MediaId(30), MediaId(50), MediaId(70)]
        );
        assert_eq!(controller.selection, Some(MediaId(30)));
        assert_eq!(controller.selected_index(), 1);
        assert!(!controller.has_next());
        assert_eq!(controller.rust().status, Status::Ready);
        controller.as_mut().submit(&QString::from("desert"));
    });
    deliver(receive()).unwrap();
    app.process_events();
    with_controller(&mut |mut controller| {
        assert_eq!(controller.rust().status, Status::Empty);
        assert!(controller.rows.is_empty());
        controller.as_mut().submit(&QString::from("coast"));
    });
    receive().deliver(Err(SearchError::Unavailable)).unwrap();
    app.process_events();
    with_controller(&mut |mut controller| {
        assert_eq!(controller.rust().status, Status::Failed);
        controller.as_mut().submit(&QString::from("coast"));
        controller.as_mut().submit(&QString::from("garden"));
        controller.as_mut().submit(&QString::from("mountain"));
        controller.close();
    });

    *seen_thread.lock().unwrap() = None;
    deliver(receive()).unwrap();
    app.process_events();
    assert!(
        seen_thread.lock().unwrap().is_none(),
        "closed view published a change"
    );

    let queued = receive();
    let late = receive();
    let applied = Arc::new(AtomicBool::new(false));
    let mark_applied = applied.clone();
    queued
        .receiver
        .queue(move |_| {
            mark_applied.store(true, Ordering::Relaxed);
        })
        .unwrap();
    drop(engine);
    app.process_events();
    assert!(!applied.load(Ordering::Relaxed));
    assert!(
        deliver(late).is_err(),
        "closed receiver accepted a worker completion"
    );
    WORKER.with(|worker| worker.replace(None));
    #[cfg(target_os = "macos")]
    crate::library_controller::verify_queued_delivery(app);
    #[cfg(target_os = "macos")]
    crate::job_controller::verify_queued_delivery(app);
    #[cfg(target_os = "macos")]
    crate::browse_controller::tests::verify_queued_delivery(app);
    #[cfg(target_os = "macos")]
    crate::browse_images::verify_provider();
}

fn deliver(request: Request) -> Result<(), ThreadingQueueError> {
    thread::spawn(move || {
        let result = search_photos(
            &SyntheticPhotos,
            &request.query,
            PAGE_SIZE,
            request.cursor.as_ref(),
        );
        request.deliver(result)
    })
    .join()
    .expect("test worker")
}

fn ids(controller: &ffi::SearchController) -> Vec<MediaId> {
    controller.rows.iter().map(|row| row.id).collect()
}
