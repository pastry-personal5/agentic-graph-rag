//! Runs the job queue with real imports against a disposable Neo4j instance.

use super::{fixtures::*, *};
use crate::local_library::{FAULT, Failure, Fault, Jobs, import_fixture::FixtureLibrary};
use agentic_graph_rag_core::{
    ai::{self, Profile, Task, WaitReason},
    import::Counts,
    jobs::{
        self, Event, Job, JobQueue, JobStore, Kind, Notice, Payload, Phase, Reason, Request, State,
        StoreError, Trouble,
        tasks::{Attempt, Call, Clock, Dispatcher, Provider, Reply, TaskStore},
    },
};
use serde_json::json;
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

type Queue = JobQueue<Jobs, ImportRunner>;

fn open(library: &Arc<Writable>, app_closed: bool) -> Queue {
    watch(library, app_closed, Box::new(|_| {}))
}

fn watch(
    library: &Arc<Writable>,
    app_closed: bool,
    notify: Box<dyn Fn(Notice) + Send + Sync>,
) -> Queue {
    JobQueue::open(
        Jobs(library.clone()),
        ImportRunner(library.clone()),
        app_closed,
        notify,
    )
    .unwrap()
}

fn request(id: &str, owner: &str, folder: &Path) -> Request {
    Request {
        id: id.into(),
        account: Account::new(owner).unwrap(),
        payload: Payload::Import(selection(folder)),
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
    }
}

fn selection(folder: &Path) -> jobs::Selection {
    jobs::Selection::Folder(folder.to_str().unwrap().into())
}

fn export(root: &Path, name: &str, numbers: std::ops::Range<u64>) -> std::path::PathBuf {
    let mut files = vec![];
    for number in numbers {
        pair(&mut files, ENGLISH, &format!("{number}.jpg"), jpeg(number));
    }
    let path = root.join(name);
    write_folder(&path, &files);
    path
}

fn job(queue: &Queue, id: &str) -> Job {
    queue.store().job(id).unwrap().unwrap()
}

fn state(queue: &Queue, id: &str) -> (State, Option<Reason>) {
    let job = job(queue, id);
    (job.state, job.reason)
}

fn troubles(queue: &Queue) -> Vec<Trouble> {
    queue.snapshot().unwrap().troubles
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_runs_the_job_queue() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    let inputs = TempDirectory::new();
    let root = &inputs.0;

    let owner = library.lock_queue().unwrap();
    let second = fixture.open(fixture.second_settings()).unwrap();
    assert_eq!(second.lock_queue().err(), Some(Failure::InUse));
    drop(owner);
    drop(second.lock_queue().unwrap());

    lost_replies(&library, root);
    fenced_writes(&library, root);
    commands_during_a_run(&library, root);
    sources(&library, root);
    lost_library(&library, root);
    closed_app(&fixture, &library, root);
    problems(&library, root);
    mixed_jobs(&fixture, &library, root);
    ai_tasks(&fixture, &library);
}

fn mixed_jobs(fixture: &FixtureLibrary, library: &Arc<Writable>, root: &Path) {
    let queue = open(library, true);
    let importing = request(
        "mixed-import",
        "mixed@example.invalid",
        &root.join("unused"),
    );
    let updating = Request {
        id: "mixed-update".into(),
        account: importing.account.clone(),
        payload: Payload::Update {
            account_id: "mixed-account".into(),
            start_item: "start".into(),
        },
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
    };
    queue.start(&importing).unwrap();
    queue.start(&updating).unwrap();
    let store = queue.store();
    let first = store.claim().unwrap().unwrap();
    assert_eq!(first.id, importing.id);
    assert_eq!(store.claim(), Ok(None));
    store
        .apply(&first.id, first.generation, &Event::Fail(Reason::Internal))
        .unwrap();
    let second = store.claim().unwrap().unwrap();
    assert_eq!(second.payload, updating.payload);
    fixture.query(
        "MATCH (j:AGRJob {id: 'mixed-update'}) SET j.update_step = 1,
        j.update_anchor = 'end', j.update_added = 1, j.update_matched = 0, j.update_failed = 0",
    );
    let done = store
        .apply(&second.id, second.generation, &Event::Finish)
        .unwrap();
    assert_eq!(done.checkpoint.unwrap().anchor, "end");
    assert!(
        queue
            .history(Kind::Import, None, 100)
            .unwrap()
            .iter()
            .all(|job| job.payload.export().is_some())
    );
    assert_eq!(
        queue.history(Kind::Update, None, 100).unwrap()[0].id,
        updating.id
    );
    assert!(
        troubles(&queue)
            .iter()
            .any(|trouble| matches!(trouble, Trouble::Failed(job) if job.id == importing.id))
    );
}

/// A command whose reply is lost reports what the library recorded.
fn lost_replies(library: &Arc<Writable>, root: &Path) {
    let queue = open(library, true);
    let store = queue.store();
    let one = request("replies", "replies@example.com", &root.join("unused"));
    FAULT.set(Some(Fault::BeforeCommit));
    assert_eq!(store.add(&one), Err(StoreError::Unavailable));
    assert_eq!(store.job("replies"), Ok(None));
    FAULT.set(Some(Fault::CommitReplyLost));
    let added = store.add(&one).unwrap();
    assert_eq!(store.add(&one), Ok(added.clone()));
    assert_eq!((added.state, added.progress), (State::Queued, None));

    FAULT.set(Some(Fault::CommitReplyLost));
    let claimed = store.claim().unwrap().unwrap();
    assert_eq!(claimed.state, State::Running);
    assert_eq!(store.claim(), Ok(None), "one job runs at a time");
    FAULT.set(Some(Fault::StoppedAfterCommit));
    let stop = Event::Interrupt(Reason::Owner);
    assert_eq!(
        store.apply("replies", 0, &stop),
        Err(StoreError::Unavailable)
    );
    let stopped = job(&queue, "replies");
    assert_eq!((stopped.state, stopped.generation), (State::Stopped, 1));
    // The same command now refers to a run that is over.
    assert_eq!(store.apply("replies", 0, &stop), Err(StoreError::Rejected));
    store.apply("replies", 1, &Event::Cancel).unwrap();
    assert_eq!(
        store.apply("replies", 1, &Event::Resume),
        Err(StoreError::Rejected)
    );
}

/// Nothing from an old run can commit, whichever write it was about to make.
fn fenced_writes(library: &Arc<Writable>, root: &Path) {
    let queue = open(library, true);
    let store = queue.store();
    let folder = export(root, "fenced", 100..104);
    let request = request("fenced", "fenced@example.com", &folder);
    store.add(&request).unwrap();
    let first = store.claim().unwrap().unwrap();
    let begin = |job: &Job| {
        let chosen = Selection::from(job.payload.export().unwrap());
        match library.import_session(&job.id).unwrap() {
            Some(session) => resume(
                &job.claim(),
                session,
                &job.account,
                chosen,
                Limits::default(),
            ),
            None => start(
                library,
                &job.claim(),
                &job.account,
                chosen,
                Limits::default(),
            ),
        }
    };
    let fenced = Some(ImportError::Interrupted(Interruption::NotRunning));
    let stop = Event::Interrupt(Reason::Owner);
    store.apply("fenced", 0, &stop).unwrap();
    assert_eq!(begin(&first).err(), fenced);
    assert_eq!(library.import_session("fenced"), Ok(None));

    let ready = |job: &Job| match begin(job).unwrap() {
        Opened::Ready(attempt) => attempt,
        Opened::Finished => panic!("import already finished"),
    };
    store.apply("fenced", 1, &Event::Resume).unwrap();
    let second = store.claim().unwrap().unwrap();
    let mut old = ready(&second);
    let receipt = old.run_batch(library, 0, "batch-0", 2).unwrap();
    store.apply("fenced", 1, &stop).unwrap();
    // A stored receipt still answers a repeated request.
    assert_eq!(old.run_batch(library, 0, "batch-0", 2), Ok(receipt));
    assert_eq!(old.run_batch(library, 2, "batch-2", 2).err(), fenced);

    // The old run stays fenced while the job runs again.
    store.apply("fenced", 2, &Event::Resume).unwrap();
    let third = store.claim().unwrap().unwrap();
    assert_eq!(third.progress.unwrap().cursor, 2);
    assert_eq!(old.run_batch(library, 2, "batch-2", 2).err(), fenced);
    let mut current = ready(&third);
    current.run_batch(library, 2, "batch-2", 2).unwrap();
    old.session.progress.cursor = 4;
    assert_eq!(old.finish(library, 4, "finish").err(), fenced);
    assert_eq!(state(&queue, "fenced").0, State::Running);

    // Finishing wins over a Stop that arrives after it. The session and the
    // job change together.
    FAULT.set(Some(Fault::CommitReplyLost));
    let done = current.finish(library, 4, "finish").unwrap();
    assert_eq!(done.totals.created, 4);
    assert_eq!(store.apply("fenced", 2, &stop), Err(StoreError::Rejected));
    assert_eq!(state(&queue, "fenced"), (State::Done, None));
    assert_eq!(current.finish(library, 4, "finish"), Ok(done));
}

/// Stop and Cancel during real work, with another job waiting.
fn commands_during_a_run(library: &Arc<Writable>, root: &Path) {
    let (send, events) = mpsc::channel();
    let queue = watch(
        library,
        true,
        Box::new(move |notice| {
            if let Notice::Progress {
                job_id,
                phase,
                progress: Some(progress),
            } = notice
            {
                let _ = send.send((job_id, phase, progress.cursor));
            }
        }),
    );
    let long = export(root, "long", 1000..1150);
    let short = export(root, "short", 1200..1202);
    queue
        .start(&request("long", "long@example.com", &long))
        .unwrap();
    queue
        .start(&request("short", "short@example.com", &short))
        .unwrap();
    queue
        .start(&request("later", "short@example.com", &short))
        .unwrap();
    let importing = |id: &str, cursor: u64| loop {
        let event = events.recv_timeout(Duration::from_secs(60)).unwrap();
        if event.0 == id && event.1 == Phase::Importing && event.2 >= cursor {
            return;
        }
    };
    thread::scope(|scope| {
        let worker = scope.spawn(|| while queue.run_next().unwrap() {});
        importing("long", 50);
        let started = Instant::now();
        queue.stop("long", 0).unwrap();
        println!("stop: {:?}", started.elapsed());
        importing("short", 0);
        println!("next job: {:?}", started.elapsed());
        // Resume goes ahead of the job that was already waiting.
        queue.resume("long", 1).unwrap();
        importing("long", 50);
        queue.cancel("long", 1).unwrap();
        worker.join().unwrap();
    });
    let canceled = job(&queue, "long");
    assert_eq!(canceled.state, State::Canceled);
    // Committed batches stay, and the items keep their provenance.
    let kept = canceled.progress.unwrap();
    assert!(kept.cursor >= 50 && kept.cursor < 150);
    assert_eq!(kept.totals.created, kept.cursor);
    let later = job(&queue, "later");
    assert_eq!(later.state, State::Done);
    assert_eq!(later.progress.unwrap().totals.reused, 2);
    let ids: Vec<_> = queue
        .history(Kind::Import, None, 3)
        .unwrap()
        .into_iter()
        .map(|job| job.id)
        .collect();
    assert_eq!(ids, ["later", "short", "long"]);
    let last = job(&queue, "long");
    let next = queue
        .history(Kind::Import, Some((last.created_ms, &last.id)), 50)
        .unwrap();
    assert_eq!(next.first().unwrap().id, "fenced");
}

fn sources(library: &Arc<Writable>, root: &Path) {
    let queue = open(library, true);
    let folder = export(root, "source", 200..202);
    let moved = root.join("source-moved");
    let other = export(root, "source-other", 200..203);
    let run = || while queue.run_next().unwrap() {};
    let stopped = |reason| (State::Stopped, Some(Reason::Source(reason)));

    // A job that waited while its export disappeared.
    queue
        .start(&request("source", "source@example.com", &folder))
        .unwrap();
    fs::rename(&folder, &moved).unwrap();
    run();
    assert_eq!(
        state(&queue, "source"),
        stopped(Interruption::SourceUnavailable)
    );
    assert!(!queue.view("source").unwrap().unwrap().actions.resume);
    assert_eq!(troubles(&queue).len(), 1);
    assert_eq!(queue.resume("source", 1), Err(StoreError::Rejected));

    // Bind the job to its export, then stop it before the last step.
    queue.choose("source", 1, selection(&moved)).unwrap();
    queue.resume("source", 1).unwrap();
    let claimed = queue.store().claim().unwrap().unwrap();
    let opened = start(
        library,
        &claimed.claim(),
        &claimed.account,
        Selection::from(claimed.payload.export().unwrap()),
        Limits::default(),
    );
    let Ok(Opened::Ready(mut attempt)) = opened else {
        panic!("import did not start");
    };
    attempt.run_batch(library, 0, "batch-0", 50).unwrap();
    let unavailable = Event::Interrupt(Reason::Source(Interruption::SourceUnavailable));
    queue.store().apply("source", 1, &unavailable).unwrap();

    // A different export stops again and writes nothing.
    queue.choose("source", 2, selection(&other)).unwrap();
    queue.resume("source", 2).unwrap();
    let before = job(&queue, "source").progress;
    run();
    assert_eq!(
        state(&queue, "source"),
        stopped(Interruption::SourceChanged)
    );
    assert_eq!(job(&queue, "source").progress, before);

    // All batches are committed, so the job goes straight to verification.
    queue.choose("source", 3, selection(&moved)).unwrap();
    queue.resume("source", 3).unwrap();
    run();
    let done = job(&queue, "source");
    assert_eq!(done.state, State::Done);
    assert_eq!(done.progress.unwrap().totals.created, 2);

    // An export with no media finishes without any batch.
    let empty = root.join("empty");
    fs::create_dir_all(empty.join(ENGLISH)).unwrap();
    queue
        .start(&request("empty", "empty@example.com", &empty))
        .unwrap();
    run();
    let done = job(&queue, "empty");
    assert_eq!(done.state, State::Done);
    assert_eq!(done.progress.unwrap().total, 0);
    assert_eq!(
        library.fixture_rows(
            "MATCH (a:AGRAccount) WHERE a.address = 'empty@example.com' RETURN a.imported"
        ),
        [[serde_json::json!(false)]]
    );
    assert!(troubles(&queue).is_empty());
}

fn lost_library(library: &Arc<Writable>, root: &Path) {
    let folder = export(root, "lost", 300..302);
    let queue = watch(
        library,
        true,
        Box::new(|notice| {
            if let Notice::Progress {
                phase: Phase::Importing,
                ..
            } = notice
            {
                FAULT.set(Some(Fault::BeforeCommit));
            }
        }),
    );
    for id in ["lost", "waiting"] {
        queue
            .start(&request(id, "lost@example.com", &folder))
            .unwrap();
    }
    assert_eq!(queue.run_next(), Err(StoreError::Unavailable));
    assert_eq!(state(&queue, "lost").0, State::Running);
    drop(queue);

    let queue = open(library, false);
    assert_eq!(
        state(&queue, "lost"),
        (State::Stopped, Some(Reason::LibraryUnavailable))
    );
    assert_eq!(state(&queue, "waiting").0, State::Queued);
    while queue.run_next().unwrap() {}
    assert_eq!(state(&queue, "waiting").0, State::Done);
    queue.resume("lost", 1).unwrap();
    while queue.run_next().unwrap() {}
    assert_eq!(state(&queue, "lost").0, State::Done);
    assert_eq!(
        job(&queue, "lost").progress.unwrap().totals,
        Counts {
            reused: 2,
            issues: 1,
            ..Counts::default()
        }
    );
}

fn closed_app(fixture: &FixtureLibrary, library: &Arc<Writable>, root: &Path) {
    let folder = export(root, "closed", 400..402);
    let queue = open(library, true);
    for id in ["closed", "closed-next"] {
        queue
            .start(&request(id, "closed@example.com", &folder))
            .unwrap();
    }
    queue.store().claim().unwrap().unwrap();
    queue.close();
    assert_eq!(state(&queue, "closed").0, State::Running);
    drop(queue);

    // The server is still committing when the app opens again. The queue
    // waits, then keeps what the commit recorded.
    let reopened = thread::scope(|scope| {
        let reopened = library.fixture_delayed_commit(
            "MATCH (j:AGRJob {id: 'closed'}) SET j.state = 'done', j.generation = 1, j.settled_ms = 1",
            || {
                let reopened = scope.spawn(|| {
                    let library = Arc::new(fixture.open("app").unwrap());
                    library.recover().unwrap();
                    open(&library, true)
                });
                let started = Instant::now();
                while started.elapsed() < Duration::from_secs(1) {
                    assert!(!reopened.is_finished(), "the queue ignored the open commit");
                    thread::sleep(Duration::from_millis(50));
                }
                reopened
            },
        );
        reopened.join().unwrap()
    });
    assert_eq!(state(&reopened, "closed").0, State::Done);
    assert_eq!(
        state(&reopened, "closed-next"),
        (State::Stopped, Some(Reason::AppClosed))
    );
    assert_eq!(reopened.run_next(), Ok(false), "nothing runs by itself");
    assert!(troubles(&reopened).is_empty());
    reopened.resume("closed-next", 0).unwrap();
    assert_eq!(reopened.run_next(), Ok(true));
    assert_eq!(state(&reopened, "closed-next").0, State::Done);
}

fn problems(library: &Arc<Writable>, root: &Path) {
    let seen = Arc::new(Mutex::new(0));
    let failed = seen.clone();
    let queue = watch(
        library,
        true,
        Box::new(move |notice| {
            if let Notice::Progress {
                progress: Some(progress),
                ..
            } = notice
            {
                *failed.lock().unwrap() = progress.failed;
            }
        }),
    );
    let folder = export(root, "problems", 500..501);
    fs::write(folder.join(ENGLISH).join("broken.jpg"), b"not an image").unwrap();
    let run = |id: &str| {
        queue
            .start(&request(id, "problems@example.com", &folder))
            .unwrap();
        assert_eq!(queue.run_next(), Ok(true));
    };
    run("problems");
    let done = job(&queue, "problems");
    assert_eq!(done.state, State::Done);
    assert_eq!(done.progress.unwrap().failed, 1);
    assert_eq!(*seen.lock().unwrap(), 1, "live progress agrees");
    assert_eq!(troubles(&queue), [Trouble::FailedEntries(done)]);
    let rows = library.import_issues("problems", true, None, 100).unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| (row.code.as_str(), row.path.as_deref().unwrap()))
            .collect::<Vec<_>>(),
        [(
            "unsupported_media",
            format!("{ENGLISH}/broken.jpg").as_str()
        )]
    );

    // A later import of the repaired export clears the row.
    fs::write(folder.join(ENGLISH).join("broken.jpg"), jpeg(501)).unwrap();
    let thumbnails = library.root().join("thumbnails");
    let missing = || {
        for directory in fs::read_dir(&thumbnails).unwrap() {
            for file in fs::read_dir(directory.unwrap().path()).unwrap() {
                fs::remove_file(file.unwrap().path()).unwrap();
            }
        }
        library.recover().unwrap()
    };
    run("problems-again");
    assert!(troubles(&queue).is_empty());
    let count = missing();
    assert!(count > 2);
    assert_eq!(troubles(&queue), [Trouble::MissingThumbnails(count)]);
    run("problems-repair");
    assert_eq!(troubles(&queue), [Trouble::MissingThumbnails(count - 2)]);
}

/// Answers every call and counts the sends.
#[derive(Default)]
struct Answers(std::sync::atomic::AtomicUsize);

impl Provider for Answers {
    fn send(&self, _: &Attempt, _: &Call) -> Reply {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Reply::Answer("synthetic title".into())
    }
}

struct NoWait;

impl Clock for NoWait {
    fn sleep(&self, _: Duration) {}
}

fn codex(_: Task) -> Result<Profile, WaitReason> {
    Ok(Profile {
        task: Task::PhotoTitle,
        backend: "codex".into(),
        revision: 1,
        kind: ai::Kind::Codex,
        profile_home: String::new(),
        endpoint: String::new(),
        think: false,
        model: "synthetic".into(),
        effort: None,
        grants: ai::Grants::default(),
    })
}

fn ai_tasks(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    let jobs = Jobs(library.clone());
    jobs.recover(true).unwrap();
    fixture.query(
        "UNWIND range(1, 4) AS i CREATE (:AGRMedia {id: 'ai-' + toString(i), digest: 'd' + toString(i)})",
    );
    let items: Vec<String> = (1..=4).map(|i| format!("ai-{i}")).collect();
    let start = |id: &str, limit| {
        jobs.add(&Request {
            limit,
            ..request(id, "ai@example.invalid", Path::new("/synthetic"))
        })
        .unwrap();
        let job = jobs.claim().unwrap().unwrap();
        assert_eq!(job.id, id);
        job.claim()
    };
    let calls = |id: &str| jobs.job(id).unwrap().unwrap().calls;
    let answers = Answers::default();
    let cancel = jobs::Cancel::default();
    let dispatcher = Dispatcher {
        store: &jobs,
        provider: &answers,
        clock: &NoWait,
        profile: &codex,
        default_limit: 5,
        cancel: &cancel,
    };

    // At capacity the third task waits and the job stops at its limit.
    let claim = start("ai-limit", 2);
    jobs.plan(&claim, Task::PhotoTitle, &items[..3]).unwrap();
    assert_eq!(dispatcher.run(&claim), Some(jobs::Outcome::CallLimit));
    assert_eq!((calls("ai-limit").used, calls("ai-limit").reserved), (2, 0));
    let stopped = jobs
        .apply(
            "ai-limit",
            claim.generation,
            &Event::Interrupt(Reason::CallLimit),
        )
        .unwrap();
    let generation = stopped.generation;
    assert_eq!(
        jobs.apply("ai-limit", generation, &Event::Resume),
        Err(StoreError::Rejected)
    );
    assert_eq!(
        jobs.apply("ai-limit", generation, &Event::Limit(1)),
        Err(StoreError::Rejected)
    );
    jobs.apply("ai-limit", generation, &Event::Limit(3))
        .unwrap();
    jobs.apply("ai-limit", generation, &Event::Resume).unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    assert_eq!(dispatcher.run(&claim), None);
    assert_eq!(calls("ai-limit").used, 3);
    jobs.apply("ai-limit", claim.generation, &Event::Finish)
        .unwrap();

    // Leave one task at each crash point.
    let claim = start("ai-crash", 10);
    jobs.plan(&claim, Task::PhotoTitle, &items).unwrap();
    let leases = jobs.lease(&claim, 4).unwrap();
    assert_eq!(leases.len(), 4);
    // 0: before the reservation. 1: dispatching. 2: replied, never stored.
    for lease in &leases[1..] {
        jobs.reserve(lease, true, 5).unwrap().unwrap();
    }
    // 3: after the result commit.
    let kept = format!("{}#1", leases[3].task.key());
    jobs.settle(&kept, Some("kept title")).unwrap();
    let reserved = |id: &str| (calls(id).used, calls(id).reserved);
    assert_eq!(reserved("ai-crash"), (1, 2));
    // A reconnect in the same process stops the run but keeps both
    // reservations, because their calls can still return.
    jobs.recover(false).unwrap();
    assert_eq!(reserved("ai-crash"), (1, 2));
    // Reopening counts them as used without a result.
    jobs.recover(true).unwrap();
    assert_eq!(reserved("ai-crash"), (3, 0));
    assert_eq!(
        fixture.query(
            "MATCH (a:AGRAttempt {job_id: 'ai-crash'}) RETURN a.settled, a.result IS NOT NULL ORDER BY a.id"
        ),
        [
            [json!("used_without_result"), json!(false)],
            [json!("used_without_result"), json!(false)],
            [json!("used"), json!(true)],
        ]
    );
    let job = jobs.job("ai-crash").unwrap().unwrap();
    assert_eq!(job.reason, Some(Reason::LibraryUnavailable));
    jobs.apply("ai-crash", job.generation, &Event::Resume)
        .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    let before = answers.0.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(dispatcher.run(&claim), None);
    // The kept result is reused without another call.
    assert_eq!(
        answers.0.load(std::sync::atomic::Ordering::SeqCst) - before,
        3
    );
    assert_eq!(reserved("ai-crash"), (6, 0));
    assert_eq!(
        fixture.query(
            "MATCH (t:AGRTask {job_id: 'ai-crash'}) RETURN t.state, t.attempts ORDER BY t.key"
        ),
        [
            [json!("done"), json!(1)],
            [json!("done"), json!(2)],
            [json!("done"), json!(2)],
            [json!("done"), json!(1)],
        ]
    );
    jobs.apply("ai-crash", claim.generation, &Event::Finish)
        .unwrap();

    // A reply after Cancel keeps only its settlement.
    let claim = start("ai-cancel", 10);
    jobs.plan(&claim, Task::PhotoTitle, &items[..1]).unwrap();
    let lease = jobs.lease(&claim, 1).unwrap().remove(0);
    let attempt = jobs.reserve(&lease, true, 5).unwrap().unwrap();
    jobs.apply("ai-cancel", claim.generation, &Event::Cancel)
        .unwrap();
    let settled = jobs.settle(&attempt.id, Some("late")).unwrap();
    assert_eq!(settled.result, None);
    assert_eq!(jobs.settle(&attempt.id, None).unwrap(), settled);
    assert!(!jobs.publish(&lease, &attempt.id).unwrap());
    assert_eq!(reserved("ai-cancel"), (1, 0));
}
