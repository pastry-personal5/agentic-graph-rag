use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j service that the test may restart"]
pub(super) fn disposable_neo4j_recovers_foreground_update_after_restart() {
    use crate::job_worker::{Command, JobWorker, Ready, Update};
    use agr_domain::{
        jobs::Reason,
        update::{Next, Operation, Reply, ViewerPort},
    };
    use std::{
        sync::{Mutex, mpsc},
        time::{Duration, Instant},
    };

    let fixture = FixtureLibrary::new();
    let target = fixture_target(&fixture.root.join("app"));
    assert_eq!(target.conf, fixture.root.join("conf"));
    assert_eq!(target.pid_file, fixture.root.join("run/neo4j.pid"));
    fixture.initialize();
    fixture.query(
        "CREATE (:AGRAccount {id: 'restart', key: 'restart@example.invalid',
                              address: 'restart@example.invalid', imported: true})",
    );
    let library = fixture.open("app").unwrap();
    let ready = Ready {
        library_id: library.library_id.clone(),
        upgrade_required: false,
    };
    let control_service = |action| {
        let result = std::process::Command::new("neo4j")
            .arg(action)
            .env("NEO4J_CONF", fixture.root.join("conf"))
            .output()
            .unwrap();
        assert!(result.status.success(), "disposable Neo4j did not {action}");
    };
    let port = ViewerPort::default();
    let viewer = port.attach();
    let worker =
        JobWorker::start(Arc::new(Mutex::new(fixture.connection("app"))), None, port).unwrap();
    let (updates, observed) = mpsc::channel();
    let send = |command| worker.commands().send(command).unwrap();
    send(Command::Attach(Box::new(move |update| {
        let _ = updates.send(update);
    })));
    let wait_for = |condition: &dyn Fn(&Update) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let event = observed
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
            if condition(&event) {
                break event;
            }
        }
    };
    let wait_ready = || wait_for(&|event| matches!(event, Update::State { state: "ready", .. }));
    send(Command::Library(Some(ready.clone())));
    wait_ready();

    let item = VerifiedItem {
        account_id: "restart".into(),
        item_id: "restart-photo".into(),
        kind: Some(Kind::Photo),
        document: 1,
        route: 1,
    };
    let request = JobRequest {
        id: "restart-update".into(),
        account: Account::new("restart@example.invalid").unwrap(),
        payload: Payload::Update {
            account_id: item.account_id.clone(),
            start_item: item.item_id.clone(),
            follow_up: None,
        },
        limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
    };
    let start = |resume: Option<String>| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            send(Command::StartUpdate {
                request: request.clone(),
                resume: resume.clone(),
                seconds: 1,
            });
            match wait_for(&|event| {
                matches!(event, Update::Started(job) if job.id == request.id)
                    || matches!(event, Update::Refused(_))
            }) {
                Update::Started(_) => break,
                Update::Refused("busy") if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Update::Refused(code) => panic!("restart fixture Start or Resume refused: {code}"),
                _ => unreachable!(),
            }
        }
    };
    let call = |phase| {
        viewer
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|| {
                let status = fixture.open("app").ok().and_then(|library| {
                    let job = Jobs(Arc::new(library)).job(&request.id).ok()??;
                    Some((
                        job.state,
                        job.reason,
                        job.checkpoint.map(|saved| saved.step),
                    ))
                });
                panic!("restart fixture did not receive {phase}; saved state: {status:?}");
            })
    };
    let anchor = || {
        let current = call("anchor verification");
        assert!(
            matches!(&current.operation, Operation::Current { account, item: id }
                         if account == &item.account_id && id == &item.item_id)
        );
        current.finish(Ok(Reply::Item(item.clone())));
    };
    let verify = || {
        let verification = call("slide verification");
        assert!(
            matches!(&verification.operation, Operation::Verify(expected) if expected == &item)
        );
        verification.finish(Ok(Reply::Item(item.clone())));
    };
    start(None);
    anchor();
    verify();
    let read = call("slide read");
    assert!(matches!(&read.operation, Operation::Read(expected) if expected == &item));
    read.finish(Ok(Reply::Details(Some(Details::default()))));
    let download = call("stored photo request");
    assert!(matches!(&download.operation, Operation::Download(expected) if expected == &item));
    download.finish(Ok(Reply::Download(agr_takeout::testing::jpeg(982))));
    verify();
    let abandoned = call("pre-advance verification");
    assert!(matches!(&abandoned.operation, Operation::Verify(expected) if expected == &item));
    wait_for(&|event| {
        matches!(event, Update::Checkpoint { id, checkpoint, .. }
        if id == &request.id && checkpoint.step == 1 && checkpoint.added == 1)
    });
    let before = Jobs(Arc::new(library)).job(&request.id).unwrap().unwrap();
    assert_eq!(before.checkpoint.as_ref().unwrap().step, 1);

    control_service("stop");
    send(Command::Library(None));
    wait_for(&|event| {
        matches!(
            event,
            Update::State {
                state: "unavailable",
                ..
            }
        )
    });
    wait_for(&|event| matches!(event, Update::Playback { state: "", .. }));
    assert!(!abandoned.is_current());

    control_service("start");
    send(Command::Library(Some(ready)));
    wait_ready();
    let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
    let stopped = jobs.job(&request.id).unwrap().unwrap();
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(stopped.reason, Some(Reason::LibraryUnavailable));
    assert_eq!(stopped.checkpoint, before.checkpoint);
    assert_eq!(stopped.generation, before.generation + 1);
    abandoned.finish(Ok(Reply::Item(item.clone())));
    assert!(viewer.try_recv().is_none());

    start(Some(request.id.clone()));
    anchor();
    verify();
    let next = call("advance after resume");
    assert!(matches!(&next.operation, Operation::Next(expected) if expected == &item));
    next.finish(Ok(Reply::Next(Next::End(item.clone()))));
    verify();
    wait_for(&|event| {
        matches!(event, Update::Notice { notice: agr_domain::jobs::Notice::Changed(job), .. }
            if job.id == request.id && job.state == State::Done)
    });
    assert_eq!(
        jobs.job(&request.id).unwrap().unwrap().checkpoint,
        before.checkpoint
    );
    assert_eq!(
        fixture.query(
            "MATCH (r:AGRReceipt) WHERE r.key STARTS WITH 'update:restart-update:' RETURN count(r)"
        ),
        [[json!(1)]],
    );
}
