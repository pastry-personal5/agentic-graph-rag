use super::*;

pub(super) fn recovers_when_desktop_worker_closes(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use crate::job_worker::{Command, JobWorker, Ready, Update};
    use agr_domain::{
        jobs::{Kind as JobKind, Notice, Reason, Trouble},
        update::{Next, Operation, Reply, ViewerPort},
    };
    use std::{
        sync::{Mutex, mpsc},
        time::{Duration, Instant},
    };

    let port = ViewerPort::default();
    let viewer = port.attach();
    let timeout = Duration::from_secs(8);
    let start = || {
        let worker = JobWorker::start(
            Arc::new(Mutex::new(fixture.connection("app"))),
            None,
            port.clone(),
        )
        .unwrap();
        let (updates, observed) = mpsc::channel();
        worker
            .commands()
            .send(Command::Attach(Box::new(move |update| {
                let _ = updates.send(update);
            })))
            .unwrap();
        worker
            .commands()
            .send(Command::Library(Some(Ready {
                library_id: library.library_id.clone(),
                upgrade_required: false,
            })))
            .unwrap();
        (worker, observed)
    };

    let (worker, observed) = start();
    let mut ready = None;
    let deadline = Instant::now() + timeout;
    loop {
        match observed
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
        {
            Update::Notice {
                notice: Notice::Snapshot(_),
                ..
            } if ready.is_some() => break,
            Update::State {
                state: "ready",
                epoch,
                ..
            } => ready = Some(epoch),
            Update::State { state, .. } if state != "checking" => {
                panic!("fixture library did not open: {state}")
            }
            _ => {}
        }
    }
    let epoch = ready.unwrap();
    let account = Account::new("fixture@example.invalid").unwrap();
    let request = JobRequest {
        id: "worker-update".into(),
        account: account.clone(),
        payload: Payload::Update {
            account_id: "a".into(),
            start_item: "saved-on-second-account-page".into(),
            follow_up: Some(7),
        },
        limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
    };
    let send = |command| worker.commands().send(command).unwrap();
    let try_start = |resume: bool| {
        send(Command::StartUpdate {
            request: request.clone(),
            resume: resume.then(|| request.id.clone()),
            seconds: 1,
        });
    };
    let wait_for = |matches: &dyn Fn(&Update) -> bool| {
        let deadline = Instant::now() + timeout;
        loop {
            let event = observed
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
            if matches(&event) {
                break;
            }
        }
    };
    let refused = |event: &Update| matches!(event, Update::Refused("busy"));
    let jobs = Jobs(library.clone());
    fixture.query(
        "CREATE (:AGRAccount {id: 'worker-incomplete', key: 'incomplete@example.invalid',
         address: 'incomplete@example.invalid', imported: false})",
    );
    send(Command::StartUpdate {
        request: JobRequest {
            id: "worker-no-import".into(),
            account: Account::new("incomplete@example.invalid").unwrap(),
            payload: Payload::Update {
                account_id: "worker-incomplete".into(),
                start_item: "never-read".into(),
                follow_up: None,
            },
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        },
        resume: None,
        seconds: 1,
    });
    wait_for(&|event| matches!(event, Update::Refused("import_incomplete")));
    assert!(jobs.job("worker-no-import").unwrap().is_none());
    assert!(viewer.try_recv().is_none());
    let busy = agr_library::testing::lock_files(library).unwrap();
    try_start(false);
    wait_for(&refused);
    assert!(jobs.job(&request.id).unwrap().is_none());
    assert!(viewer.try_recv().is_none());
    drop(busy);
    try_start(false);
    let waiting = viewer.recv_timeout(timeout).unwrap_or_else(|| {
        let refused = observed.try_iter().find_map(|update| match update {
            Update::Refused(code) => Some(code),
            _ => None,
        });
        panic!("foreground fixture did not receive the anchor request: {refused:?}");
    });
    assert!(
        matches!(&waiting.operation, Operation::Current { account, item }
        if account == "a" && item == "saved-on-second-account-page")
    );
    let directory = agr_takeout::testing::TempDirectory::new();
    let mut export = vec![];
    agr_takeout::testing::pair(
        &mut export,
        agr_takeout::testing::ENGLISH,
        "writer-valid.jpg",
        agr_takeout::testing::jpeg(412),
    );
    agr_takeout::testing::pair(
        &mut export,
        agr_takeout::testing::ENGLISH,
        "writer-bad.jpg",
        b"invalid image".to_vec(),
    );
    agr_takeout::testing::write_folder(&directory.0, &export);
    std::fs::write(
        directory.0.join("account.yaml"),
        format!("account: {}\n", account.address),
    )
    .unwrap();
    worker
        .commands()
        .send(Command::Start(JobRequest {
            id: "worker-import".into(),
            account,
            payload: Payload::import(Selection::Folder(directory.0.to_str().unwrap().into())),
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        }))
        .unwrap();
    let deadline = Instant::now() + timeout;
    loop {
        if let Update::Started(job) = observed
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            && job.id == "worker-import"
        {
            assert_eq!(job.state, State::Queued);
            break;
        }
    }
    let running = jobs.job(&request.id).unwrap().unwrap();
    assert_eq!(running.state, State::Running);
    let competing = Arc::new(fixture.open("app").unwrap());
    assert!(matches!(competing.lock_playback(), Err(Failure::Busy)));
    assert_eq!(Jobs(competing).recover_updates(None), Err(Failure::Busy));
    assert_eq!(
        fixture.query("MATCH (j:AGRJob {id: 'worker-update'}) RETURN count(j)"),
        [[json!(0)]]
    );
    let deadline = Instant::now() + timeout;
    loop {
        let import = jobs.job("worker-import").unwrap().unwrap();
        if import.state == State::Done {
            assert_eq!(import.progress.unwrap().failed, 1);
            break;
        }
        assert!(
            matches!(import.state, State::Queued | State::Running) && Instant::now() < deadline,
            "import did not finish while playback waited: {:?}",
            import.reason
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let busy = agr_library::testing::lock_files(library).unwrap();
    send(Command::StopUpdate);
    wait_for(&|event| {
        matches!(
            event,
            Update::Playback {
                state: "stopping",
                ..
            }
        )
    });
    waiting.finish(Err(Stop::NotRunning));
    // A longer competing write used to exhaust the worker's Stop retries.
    std::thread::sleep(Duration::from_millis(2_750));
    assert_eq!(jobs.job(&request.id).unwrap(), Some(running.clone()));
    assert!(matches!(library.lock_playback(), Err(Failure::Busy)));
    drop(busy);
    wait_for(&|event| {
        matches!(event, Update::Notice { notice: Notice::Changed(job), .. }
        if job.id == request.id && job.state == State::Stopped)
    });
    let stopped = jobs.job(&request.id).unwrap().unwrap();
    assert_eq!(stopped.reason, Some(Reason::Owner));
    let busy = agr_library::testing::lock_files(library).unwrap();
    try_start(true);
    wait_for(&refused);
    assert_eq!(jobs.job(&request.id).unwrap(), Some(stopped));
    assert!(viewer.try_recv().is_none());
    drop(busy);
    try_start(true);
    let waiting = viewer
        .recv_timeout(timeout)
        .expect("explicit Resume should reopen the anchor");
    assert!(
        matches!(&waiting.operation, Operation::Current { item, .. } if item == "saved-on-second-account-page")
    );
    send(Command::UpdateEnded {
        epoch,
        id: request.id.clone(),
        generation: running.generation,
    });
    send(Command::View("worker-import".into()));
    wait_for(&|event| matches!(event, Update::View { id, .. } if id == "worker-import"));
    let source = VerifiedItem {
        account_id: "a".into(),
        item_id: "saved-on-second-account-page".into(),
        kind: Some(Kind::Photo),
        document: 1,
        route: 1,
    };
    waiting.finish(Ok(Reply::Item(source.clone())));
    for expected in ["verify", "read", "download", "verify", "verify", "end"] {
        let call = viewer.recv_timeout(timeout).unwrap();
        let (actual, response) = match &call.operation {
            Operation::Verify(item) if item == &source => ("verify", Reply::Item(source.clone())),
            Operation::Read(item) if item == &source => {
                ("read", Reply::Details(Some(Details::default())))
            }
            Operation::Download(item) if item == &source => {
                ("download", Reply::Download(agr_takeout::testing::jpeg(413)))
            }
            Operation::Next(item) if item == &source => {
                ("end", Reply::Next(Next::End(source.clone())))
            }
            _ => panic!("unexpected operation finishing the resumed update"),
        };
        assert_eq!(actual, expected);
        call.finish(Ok(response));
    }
    // This worker has no AI, so save the description of this run here. Nothing
    // else wakes the queue after the update adds its Analyze job.
    fixture.query(&format!(
        "MATCH (:AGRCopy {{account_id: 'a'}})-[:AGR_COPY_OF]->(m:AGRMedia {{kind: 'photo'}})
         WHERE NOT coalesce(m.historical, false) WITH m ORDER BY m.id LIMIT 1
         SET m.current_description_id = '{0}|item|photo_description'
         CREATE (:AGRTask {{key: '{0}|item|photo_description', job_id: '{0}', item: m.id,
             category: 'photo_description', state: 'done', attempts: 1}}),
             (:AGRGeneratedText {{id: '{0}|item|photo_description', text: 'A lake.'}})-[:AGR_TEXT_OF]->(m)",
        request.id
    ));
    let last = viewer.recv_timeout(timeout).unwrap();
    assert!(matches!(&last.operation, Operation::Verify(item) if item == &source));
    last.finish(Ok(Reply::Item(source.clone())));
    let done = std::cell::Cell::new(false);
    let idle = std::cell::Cell::new(false);
    let import_problem_retained = std::cell::Cell::new(false);
    wait_for(&|event| {
        match event {
            Update::Notice {
                notice: Notice::Changed(job),
                ..
            } if job.id == request.id && job.state == State::Done => done.set(true),
            Update::Playback { state: "", .. } => idle.set(true),
            Update::Notice {
                notice: Notice::Snapshot(snapshot),
                ..
            } if done.get() => {
                import_problem_retained.set(snapshot.troubles.iter().any(|trouble| {
                    matches!(trouble,
                    Trouble::FailedEntries(job) if job.id == "worker-import")
                }));
            }
            _ => {}
        }
        done.get() && idle.get() && import_problem_retained.get()
    });
    assert!(
        jobs.active()
            .unwrap()
            .iter()
            .all(|job| job.id != request.id)
    );
    let added = agr_domain::jobs::follow_up_id(&request.id);
    let deadline = Instant::now() + timeout;
    while jobs.job(&added).unwrap().unwrap().state == State::Queued {
        assert!(Instant::now() < deadline, "the added job never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        fixture.query("MATCH (:AGRJob {id: 'worker-update'}) RETURN count(*)"),
        [[json!(0)]]
    );
    assert!(
        jobs.history(JobKind::Update, None, 48)
            .unwrap()
            .iter()
            .any(|job| job.id == request.id)
    );

    let closing_id = "worker-closing";
    send(Command::StartUpdate {
        request: JobRequest {
            id: closing_id.into(),
            ..request
        },
        resume: None,
        seconds: 15,
    });
    let waiting = viewer
        .recv_timeout(timeout)
        .expect("closing fixture should request the anchor");
    let timer = Instant::now();
    port.close_app();
    drop(viewer);
    while jobs.job(closing_id).unwrap().unwrap().state == State::Running {
        assert!(timer.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        jobs.job(closing_id).unwrap().unwrap().reason,
        Some(Reason::AppClosed)
    );
    drop(worker);
    assert!(timer.elapsed() < Duration::from_secs(5));
    waiting.finish(Ok(Reply::Item(source)));

    let (_reopened, observed) = start();
    let deadline = Instant::now() + timeout;
    loop {
        if matches!(
            observed
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap(),
            Update::Notice {
                notice: Notice::Snapshot(_),
                ..
            }
        ) {
            break;
        }
    }
    let job = jobs.job(closing_id).unwrap().unwrap();
    assert_eq!(
        (job.state, job.reason),
        (State::Stopped, Some(Reason::AppClosed))
    );
    assert!(job.checkpoint.is_none());
}
