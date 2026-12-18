//! Runs the job queue with real imports against a disposable Neo4j instance.

use super::{fixtures::*, *};
use crate::local_library::{FAULT, Failure, Fault, Jobs, import_fixture::FixtureLibrary};
use agentic_graph_rag_core::{
    ai::{self, Profile, Task, WaitReason},
    import::Counts,
    jobs::{
        self, Event, Job, JobQueue, JobStore, Kind, Notice, Payload, Phase, Reason, Request, State,
        StoreError, Trouble,
        tasks::{Attempt, Call, Clock, Dispatcher, Provider, Reply, TaskStore, Wait},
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
        payload: Payload::import(selection(folder)),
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
fn disposable_neo4j_reimports_removed_photos() {
    use agentic_graph_rag_core::removal::{AllowReimport, RemovalStore, Remove};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let mut library = Arc::new(fixture.open("app").unwrap());
    let inputs = TempDirectory::new();
    let folder = export(&inputs.0, "reimport", 1..3);
    let owner = "reimport@example.invalid";
    let mut queue = open(&library, true);
    let run = |queue: &Queue, id: &str| {
        assert!(queue.run_next().unwrap());
        let job = job(queue, id);
        assert_eq!(job.state, State::Done);
        job.progress.unwrap().totals
    };
    let remove = |library: &Writable, command: &str, media: &str| {
        let rows = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision");
        library
            .remove(&Remove {
                command_id: command.into(),
                media_id: media.into(),
                library_id: library.library_id.clone(),
                revision: rows[0][0].as_u64().unwrap(),
            })
            .unwrap();
    };
    let media = || {
        fixture.query(
            "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN s.locator, m.id ORDER BY s.locator",
        )
    };
    queue.start(&request("original", owner, &folder)).unwrap();
    assert_eq!(run(&queue, "original").created, 2);
    let original = media();
    let first = original[0][1].as_str().unwrap();
    let second = original[1][1].as_str().unwrap();
    remove(&library, "first-removal", first);

    queue.start(&request("unchecked", owner, &folder)).unwrap();
    let counts = run(&queue, "unchecked");
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (0, 1, 1)
    );

    let checked = Request {
        payload: Payload::Import {
            selection: selection(&folder),
            reimport: true,
            look_up_capture_places: true,
        },
        ..request("checked", owner, &folder)
    };
    queue.start(&checked).unwrap();
    assert_eq!(
        queue.start(&request("checked", owner, &folder)),
        Err(StoreError::Rejected)
    );
    for conflicting in [
        Request {
            limit: checked.limit + 1,
            ..checked.clone()
        },
        Request {
            account: Account::new("different@example.invalid").unwrap(),
            ..checked.clone()
        },
        Request {
            payload: Payload::Import {
                selection: selection(&inputs.0),
                reimport: true,
                look_up_capture_places: true,
            },
            ..checked.clone()
        },
    ] {
        assert_eq!(queue.start(&conflicting), Err(StoreError::Rejected));
    }
    let accepted = job(&queue, "checked");
    queue
        .limit("checked", accepted.generation, checked.limit + 1)
        .unwrap();
    assert_eq!(
        queue.start(&checked).unwrap().calls.limit,
        Some(checked.limit + 1)
    );
    remove(&library, "late-removal", second);
    drop(queue);
    drop(library);

    library = Arc::new(fixture.open("app").unwrap());
    queue = open(&library, true);
    let stopped = job(&queue, "checked");
    assert!(stopped.payload.reimports_removed_photos());
    queue.resume("checked", stopped.generation).unwrap();
    let counts = run(&queue, "checked");
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (1, 0, 1)
    );
    let restored = media();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0][0], original[0][0]);
    assert_ne!(restored[0][1], original[0][1]);

    let repeat = Request {
        id: "checked-again".into(),
        ..checked
    };
    queue.start(&repeat).unwrap();
    let claimed = queue.store().claim().unwrap().unwrap();
    assert_eq!(claimed.id, repeat.id);
    let claim = claimed.claim();
    let Opened::Ready(mut attempt) = start(
        &library,
        &claim,
        &claimed.account,
        Selection::from(claimed.payload.export().unwrap()),
        Limits::default(),
    )
    .unwrap() else {
        panic!("expected an open reimport");
    };
    let revision = library.suppression_revision().unwrap();
    let items = vec![
        attempt.prepare(&library, 0).unwrap(),
        attempt.prepare(&library, 1).unwrap(),
    ];
    let work = attempt
        .source
        .work
        .iter()
        .fold(Hasher::new("agr-batch-v1"), |hasher, item| {
            item.identify(hasher)
        })
        .finish();
    remove(&library, "removed-again", restored[0][1].as_str().unwrap());
    let stale = Batch {
        claim: &claim,
        session: &attempt.session,
        key: "batch-0",
        from: 0,
        to: 2,
        work,
        items: &items,
        suppression_revision: revision,
    };
    assert_eq!(
        library.commit_batch(&stale),
        Err(ImportError::SuppressionChanged)
    );
    assert_eq!(library.batch_receipt(&stale), Ok(None));
    attempt.prepared = Some((0, 2, revision, items));
    let counts = attempt.run_batch(&library, 0, "batch-0", 2).unwrap().totals;
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (1, 0, 1)
    );
    attempt.finish(&library, 2, "finish").unwrap();

    // Allowing the earlier removal must never clear the later removal.
    let allow = |group: &str| {
        library
            .allow_reimport(&AllowReimport {
                command_id: format!("allow-{group}"),
                library_id: library.library_id.clone(),
                group_id: group.into(),
            })
            .unwrap();
    };
    allow("first-removal");
    queue
        .start(&request("after-old-allow", owner, &folder))
        .unwrap();
    assert_eq!(run(&queue, "after-old-allow").suppressed, 2);

    let other = request("other-account", "other@example.invalid", &folder);
    queue.start(&other).unwrap();
    let counts = run(&queue, "other-account");
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (1, 1, 0)
    );

    // A different export has new exact keys. Only the account-scoped
    // qualified viewer ID connects its entries to the removal.
    let alias_export = |name: &str, filename: &str, bytes: Vec<u8>| {
        let root = inputs.0.join(name);
        let files = vec![
            (format!("{ENGLISH}/{filename}"), bytes),
            (
                format!("{ENGLISH}/{filename}.supplemental-metadata.json"),
                sidecar(
                    filename,
                    1_777_863_600,
                    r#","url":"https://photos.google.com/photo/reimport-qualified""#,
                ),
            ),
        ];
        write_folder(&root, &files);
        root
    };
    let alias_original = alias_export("alias-original", "original.jpg", jpeg(73));
    let alias_owner = "alias@example.invalid";
    queue
        .start(&request("alias-original", alias_owner, &alias_original))
        .unwrap();
    assert_eq!(run(&queue, "alias-original").created, 1);
    let alias_media = fixture.query(
        "MATCH (:AGRSource {viewer_item:'reimport-qualified'})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN m.id",
    );
    remove(
        &library,
        "remove-alias",
        alias_media[0][0].as_str().unwrap(),
    );
    let renamed = alias_export("alias-renamed", "renamed.jpg", jpeg(73));
    queue
        .start(&request("alias-unchecked", alias_owner, &renamed))
        .unwrap();
    assert_eq!(run(&queue, "alias-unchecked").suppressed, 1);
    let checked_alias = |id: &str, root: &Path| Request {
        payload: Payload::Import {
            selection: selection(root),
            reimport: true,
            look_up_capture_places: true,
        },
        ..request(id, alias_owner, root)
    };
    let broken = alias_export("alias-broken", "broken.jpg", b"invalid JPEG".to_vec());
    queue
        .start(&checked_alias("alias-broken", &broken))
        .unwrap();
    let counts = run(&queue, "alias-broken");
    assert_eq!((counts.created, counts.suppressed), (0, 1));
    queue
        .start(&checked_alias("alias-checked", &renamed))
        .unwrap();
    let counts = run(&queue, "alias-checked");
    assert_eq!((counts.created, counts.suppressed), (1, 0));
    let alias_media = fixture.query(
        "MATCH (:AGRSource {viewer_item:'reimport-qualified'})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN m.id",
    );
    remove(
        &library,
        "remove-alias-again",
        alias_media[0][0].as_str().unwrap(),
    );
    allow("remove-alias");
    queue
        .start(&request(
            "alias-after-old-allow",
            alias_owner,
            &alias_original,
        ))
        .unwrap();
    assert_eq!(run(&queue, "alias-after-old-allow").suppressed, 1);
    allow("remove-alias-again");
    queue
        .start(&request(
            "alias-after-new-allow",
            alias_owner,
            &alias_original,
        ))
        .unwrap();
    assert_eq!(run(&queue, "alias-after-new-allow").created, 1);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_deletes_import_history_entries() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    let inputs = TempDirectory::new();
    let folder = export(&inputs.0, "history", 1..2);
    let first = request("history-first", "first@gmail.com", &folder);
    let second = request("history-second", "second@example.invalid", &folder);
    let queue = open(&library, true);
    let store = queue.store();
    let queued = queue.start(&first).unwrap();
    queue.start(&second).unwrap();
    assert_eq!(queue.history(Kind::Import, None, 10).unwrap().len(), 2);
    assert_eq!(
        store.import_accounts().unwrap(),
        ["second@example.invalid", "first@gmail.com"]
    );
    let repeated = request("history-third", "First@GMAIL.COM", &folder);
    let repeated_job = queue.start(&repeated).unwrap();
    assert_eq!(
        store.import_accounts().unwrap(),
        ["First@GMAIL.COM", "second@example.invalid"]
    );
    store.hide_import(&first.id).unwrap();
    store.hide_import(&first.id).unwrap();
    assert_eq!(
        store.import_accounts().unwrap(),
        ["First@GMAIL.COM", "second@example.invalid"]
    );
    store.hide_import(&repeated.id).unwrap();
    queue.cancel(&repeated.id, repeated_job.generation).unwrap();
    assert_eq!(store.import_accounts().unwrap(), ["second@example.invalid"]);
    assert_eq!(store.job(&first.id), Ok(Some(queued)));
    assert!(queue.run_next().unwrap());
    assert_eq!(job(&queue, &first.id).state, State::Done);
    assert_eq!(job(&queue, &first.id).progress.unwrap().totals.created, 1);
    assert!(queue.run_next().unwrap());
    drop(queue);

    let queue = open(&library, true);
    let history = queue.history(Kind::Import, None, 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, second.id);
    assert_eq!(
        queue.store().import_accounts().unwrap(),
        ["second@example.invalid"]
    );
    assert_eq!(
        queue.store().hidden_import_ids().unwrap(),
        [first.id, repeated.id].into()
    );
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
    photo_pair(&fixture, &library);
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
        task: Task::BuildTriples,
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
        throttle: agentic_graph_rag_core::ai::Throttle::Off,
        cancel: &cancel,
    };

    // At capacity the third task waits and the job stops at its limit.
    let claim = start("ai-limit", 2);
    jobs.plan(&claim, Task::BuildTriples, &items[..3]).unwrap();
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
    jobs.plan(&claim, Task::BuildTriples, &items).unwrap();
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
    jobs.plan(&claim, Task::BuildTriples, &items[..1]).unwrap();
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

fn photo_pair(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    fixture.query("CREATE (:AGRSource {key: 'pair-source'})-[:AGR_SOURCE_OF]->
        (m:AGRMedia {id: 'pair-item', filename: 'synthetic.jpg', kind: 'photo', digest: 'pair-digest'})
        CREATE (:AGRSource {key: 'other-account-source'})-[:AGR_SOURCE_OF]->(m)
        CREATE (:AGRSource {key: 'pair-video-source'})-[:AGR_SOURCE_OF]->
        (:AGRMedia {id: 'pair-video', kind: 'video', digest: 'video-digest'})");
    let jobs = Jobs(library.clone());
    jobs.add(&request(
        "pair-job",
        "pair@example.invalid",
        Path::new("/synthetic"),
    ))
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    let photos = &[
        json!({"source": "pair-source", "digest": "pair-digest", "position": 4}),
        json!({"source": "other-account-source", "digest": "pair-digest", "position": 5}),
        json!({"source": "pair-video-source", "digest": "video-digest", "position": 6}),
    ];
    jobs.fixture_plan_photos(&claim, photos).unwrap();
    jobs.fixture_plan_photos(&claim, photos).unwrap();
    assert_eq!(
        fixture.query("MATCH (t:AGRTask {job_id: 'pair-job'}) RETURN count(t)"),
        [[json!(1)]]
    );

    let interrupted = jobs.lease(&claim, 1).unwrap().remove(0);
    jobs.recover(true).unwrap();
    assert_eq!(jobs.fail(&interrupted), Err(StoreError::Rejected));
    assert_eq!(
        jobs.park(&interrupted, Wait::CallLimit),
        Err(StoreError::Rejected)
    );
    let stopped = jobs.job(&claim.job_id).unwrap().unwrap();
    jobs.apply(&claim.job_id, stopped.generation, &Event::Resume)
        .unwrap();
    let resumed = jobs.claim().unwrap().unwrap().claim();
    let leases = jobs.lease(&resumed, 10).unwrap();
    assert_eq!(leases.len(), 1);
    let other = &leases[0];
    let answer_other = jobs.reserve(other, true, 5).unwrap().unwrap();
    jobs.settle(
        &answer_other.id,
        Some(r#"{"title":"A cup","description":"Tea in a cup","language":"en"}"#),
    )
    .unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert_eq!(
        jobs.publish(other, &answer_other.id),
        Err(StoreError::Unavailable)
    );
    assert!(jobs.publish(other, &answer_other.id).unwrap());
    assert_eq!(
        fixture.query(
            "MATCH (g:AGRGeneratedText)-[:AGR_TEXT_OF]->(m:AGRMedia {id:'pair-item'})
        RETURN g.kind, g.text, g.source_digest, g.language,
            g.id IN [m.current_title_id, m.current_description_id] ORDER BY g.kind"
        ),
        [
            [
                json!("photo_description"),
                json!("Tea in a cup"),
                json!("pair-digest"),
                json!("en"),
                json!(true)
            ],
            [
                json!("photo_title"),
                json!("A cup"),
                json!("pair-digest"),
                json!("en"),
                json!(true)
            ]
        ]
    );
    jobs.apply(&resumed.job_id, resumed.generation, &Event::Finish)
        .unwrap();
    let finished = jobs.job(&resumed.job_id).unwrap().unwrap();
    assert_eq!(
        (
            finished.calls.used,
            finished.calls.described,
            finished.calls.waiting_analysis
        ),
        (1, 1, 1)
    );

    jobs.add(&request(
        "pair-replacement",
        "pair@example.invalid",
        Path::new("/synthetic"),
    ))
    .unwrap();
    let replacement = jobs.claim().unwrap().unwrap().claim();
    jobs.fixture_plan_photos(
        &replacement,
        &[json!({
            "source": "pair-source", "digest": "replacement-digest", "position": 4,
        })],
    )
    .unwrap();
    let leases = jobs.lease(&replacement, 2).unwrap();
    assert_eq!(leases.len(), 1);
    let later = jobs.reserve(&leases[0], true, 5).unwrap().unwrap();
    jobs.apply(&replacement.job_id, replacement.generation, &Event::Cancel)
        .unwrap();
    assert_eq!(
        jobs.settle(&later.id, Some("Late result")).unwrap().result,
        None
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia {id: 'pair-item'}) RETURN m.described_input, COUNT {
            (m)<-[:AGR_TEXT_OF]-(:AGRGeneratedText)
        }"
        ),
        [[json!("pair-digest"), json!(2)]],
    );
    assert_eq!(
        fixture.query(
            "MATCH (a:AGRAttempt {job_id: 'pair-replacement'})
            RETURN count(a.result), count(a)"
        ),
        [[json!(0), json!(1)]],
    );

    // Another verified observation can restore the original bytes while a
    // replacement is in flight. The current pair then satisfies the new job.
    let start = |id| {
        jobs.add(&request(
            id,
            "pair@example.invalid",
            Path::new("/synthetic"),
        ))
        .unwrap();
        jobs.claim().unwrap().unwrap().claim()
    };
    let stale = start("pair-stale");
    jobs.fixture_plan_photos(
        &stale,
        &[json!({"source": "pair-source", "digest": "replacement-digest", "position": 4})],
    )
    .unwrap();
    let leases = jobs.lease(&stale, 2).unwrap();
    assert_eq!(leases.len(), 1);
    let dispatched = jobs.reserve(&leases[0], true, 5).unwrap().unwrap();
    let observation = library.fixture_claim("pair-original-observed");
    jobs.fixture_plan_photos(&observation, photos).unwrap();
    assert!(jobs.lease(&observation, 2).unwrap().is_empty());
    assert_eq!(
        jobs.settle(&dispatched.id, Some("Superseded result"))
            .unwrap()
            .result,
        None
    );
    assert!(jobs.publish(&leases[0], &dispatched.id).unwrap());
    assert!(!jobs.pending_photos(&stale).unwrap());
    assert_eq!(jobs.job(&stale.job_id).unwrap().unwrap().calls.used, 1);
    jobs.apply(&stale.job_id, stale.generation, &Event::Finish)
        .unwrap();
    jobs.apply(&observation.job_id, observation.generation, &Event::Finish)
        .unwrap();

    fixture.query(
        "MATCH (m:AGRMedia {id: 'pair-item'}) SET m.analyzed_description_id = m.current_description_id",
    );
    let analyzed = jobs.job(&resumed.job_id).unwrap().unwrap();
    assert_eq!(
        (analyzed.calls.described, analyzed.calls.waiting_analysis),
        (1, 0)
    );

    // A library from before the combined request: a staged description waits
    // for its separate title task. App start removes the title task and sends
    // the photo again.
    fixture.query(
        "CREATE (:AGRTask {key: 'legacy|pair-item|photo_title', job_id: 'legacy', item: 'pair-item',
            category: 'photo_title', state: 'ready', attempts: 1, photo_revision: 'pair-digest'}),
         (:AGRAttempt {id: 'legacy|pair-item|photo_title#1', task: 'legacy|pair-item|photo_title',
            job_id: 'legacy', settled: 'used', result: 'title'}),
         (:AGRTask {key: 'legacy|pair-item|photo_description', job_id: 'legacy', item: 'pair-item',
            category: 'photo_description', state: 'done', attempts: 1, photo_revision: 'pair-digest',
            photo_stage: 'legacy|pair-item|photo_description#1'}),
         (:AGRAttempt {id: 'legacy|pair-item|photo_description#1',
            task: 'legacy|pair-item|photo_description', job_id: 'legacy', settled: 'used',
            result: 'description'}),
         (:AGRAttempt {id: 'legacy|pair-item|photo_description#0',
            task: 'legacy|pair-item|photo_description', job_id: 'legacy', settled: 'used',
            result: '{\"text\":\"description only\"}'})",
    );
    for _ in 0..2 {
        jobs.recover(true).unwrap();
        assert_eq!(
            fixture.query(
                "MATCH (t:AGRTask {job_id: 'legacy'}) RETURN t.category, t.state, t.photo_stage"
            ),
            [[json!("photo_description"), json!("ready"), json!(null)]]
        );
        assert_eq!(
            fixture.query(
                "MATCH (a:AGRAttempt {job_id: 'legacy'}) RETURN a.id, a.settled, a.result ORDER BY a.id"
            ),
            [
                [json!("legacy|pair-item|photo_description#0"), json!("used"), json!(null)],
                [json!("legacy|pair-item|photo_description#1"), json!("used"), json!(null)],
                [json!("legacy|pair-item|photo_title#1"), json!("used"), json!(null)],
            ]
        );
    }
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified Ollama Local image inference"]
fn disposable_neo4j_describes_original_takeout_with_ollama() {
    original_source_jobs(None, true, ai::Kind::Ollama);
}

#[test]
#[ignore = "requires disposable Neo4j and a qualified loopback Ollama"]
fn disposable_neo4j_checks_ollama_photo_input() {
    original_source_jobs(None, false, ai::Kind::Ollama);
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified oMLX Local image inference"]
fn disposable_neo4j_describes_original_takeout_with_omlx() {
    original_source_jobs(None, true, ai::Kind::Omlx);
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified oMLX Local image inference"]
fn disposable_neo4j_checks_omlx_webp_input() {
    original_source_jobs(None, false, ai::Kind::Omlx);
}

#[test]
#[ignore = "requires a disposable Neo4j library"]
fn disposable_neo4j_describes_original_sources() {
    let provider =
        |call: &Call| {
            if let Call::Analysis {
                prompt, signature, ..
            } = call
            {
                assert!(prompt.contains("A bottle labeled 茶 (cha)."));
                assert!(prompt.contains("2026-05-04"));
                assert!(!prompt.contains("synthetic private caption"));
                let reply = json!({"claims": [{
                    "predicate": "captured_on", "type": "date", "value": "2026-05-04",
                    "evidence": [{"input": 2, "quote": "2026-05-04"}]
                }]});
                return Reply::Answer(json!({
                "signature": signature, "reply": reply.to_string(), "model": "fixture-analysis"
            }).to_string());
            }
            let Call::Photo {
                profile,
                bytes,
                media_type,
                dimensions,
                metadata,
                ..
            } = call
            else {
                panic!("expected original photo");
            };
            if metadata.format.as_deref() == Some("public.heic") {
                assert_eq!(*media_type, "image/webp");
                assert_eq!(&bytes[8..12], b"WEBP");
            }
            match profile.kind {
                ai::Kind::Ollama => {}
                ai::Kind::Codex => {
                    assert_eq!(profile.model, profile.task.id());
                    assert_eq!(profile.effort, Some(ai::Effort::Low));
                }
                _ => panic!("unexpected photo backend"),
            }
            if *dimensions == [1, 1] {
                return Reply::Failed { retry: false };
            }
            // Each photo's first call fails once and its retry succeeds, so a
            // limit of one call stops between them, as the title call once did.
            static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            if CALLS
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                .is_multiple_of(2)
            {
                return Reply::Failed { retry: true };
            }
            Reply::Answer(
                json!({
                    "title": "Tea", "description": "A bottle labeled 茶 (cha).",
                    "language": "en", "mime": media_type,
                    "width": dimensions[0], "height": dimensions[1],
                    "original_format": metadata.format,
                    "original_capture_date": metadata.capture_date,
                    "original_capture_local_time": metadata.capture_local_time,
                })
                .to_string(),
            )
        };
    original_source_jobs(Some(provider), false, ai::Kind::Ollama);
}

fn original_source_jobs(provider: Option<fn(&Call) -> Reply>, check_labels: bool, kind: ai::Kind) {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let export = inputs.0.join("originals");
    fs::create_dir_all(export.join(ENGLISH)).unwrap();
    fs::copy(
        "tests/fixtures/local.heic",
        export.join(ENGLISH).join("original.heic"),
    )
    .unwrap();
    fs::write(
        export
            .join(ENGLISH)
            .join("original.heic.supplemental-metadata.json"),
        sidecar(
            "original.heic",
            1_700_000_000,
            r#","description":"synthetic private caption""#,
        ),
    )
    .unwrap();
    let live = provider.is_none();
    if check_labels {
        for name in ["readable-brand.jpg", "blurred-brand.jpg"] {
            fs::copy(
                Path::new("tests/fixtures").join(name),
                export.join(ENGLISH).join(name),
            )
            .unwrap();
        }
    }
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("synthetic-local".into(), kind);
    backend.alias = format!("fixture-{}", kind.code());
    backend.think = check_labels;
    let (endpoint_variable, default_endpoint, unqualified_variable) = match kind {
        ai::Kind::Omlx => ("AGR_FIXTURE_OMLX_ENDPOINT", "http://127.0.0.1:8196", None),
        _ => (
            "AGR_FIXTURE_OLLAMA_ENDPOINT",
            "http://127.0.0.1:8186",
            Some("AGR_FIXTURE_UNQUALIFIED_OLLAMA_ENDPOINT"),
        ),
    };
    let qualified_endpoint =
        std::env::var(endpoint_variable).unwrap_or_else(|_| default_endpoint.to_owned());
    let unqualified = live
        .then(|| unqualified_variable.and_then(|name| std::env::var(name).ok()))
        .flatten();
    backend.endpoint = unqualified.as_ref().unwrap_or(&qualified_endpoint).clone();
    preferences.put_backend(backend.clone());
    if live {
        preferences.assign(Task::PhotoDescription, &backend.id);
        let model_variable = match kind {
            ai::Kind::Omlx => "AGR_FIXTURE_OMLX_MODEL",
            _ => "AGR_FIXTURE_OLLAMA_MODEL",
        };
        let default_model = match kind {
            ai::Kind::Omlx => "Qwen4-35B-A3B-oQ6e-mtp",
            _ => "qwen3.6:35b-a3b",
        };
        let model = std::env::var(model_variable).unwrap_or_else(|_| default_model.to_owned());
        preferences.set_model(Task::PhotoDescription, &model, None);
    } else {
        let mut codex = ai::Backend::new("fixture-codex".into(), ai::Kind::Codex);
        codex.alias = "fixture-codex".into();
        preferences.put_backend(codex);
        preferences.assign(Task::BuildTriples, "fixture-codex");
        preferences.set_model(Task::BuildTriples, "fixture-analysis", None);
        let task = Task::PhotoDescription;
        preferences.assign(task, "fixture-codex");
        preferences.set_model(task, task.id(), None);
        preferences.set_effort(task, ai::Effort::Low);
    }
    crate::ai_backends::save(&prefs, &preferences, crate::ai_backends::FileState::Ready).unwrap();
    assert_eq!(crate::ai_backends::load(&prefs).0, preferences);
    let mut library = fixture.open("app").unwrap();
    library.photos = Some(match provider {
        Some(provider) => crate::photo_text::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            provider,
        ),
        None => crate::photo_text::Service::new(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            Default::default(),
        )
        .unwrap(),
    });
    let library = Arc::new(library);
    let queue = open(&library, true);
    let mut job = request("original-photos", "photos@example.invalid", &export);
    if !live {
        job.limit = 1;
    }
    queue.start(&job).unwrap();
    queue.run_next().unwrap();
    if unqualified.is_some() {
        let waiting = queue.store().job(&job.id).unwrap().unwrap();
        assert_eq!(waiting.state, State::Stopped);
        assert!(
            matches!(waiting.reason, Some(Reason::Wait(_))),
            "{waiting:?}"
        );
        assert_eq!(
            fixture.query("MATCH (a:AGRAttempt) RETURN count(a)"),
            [[json!(0)]]
        );
        backend.endpoint = qualified_endpoint;
        preferences.put_backend(backend);
        crate::ai_backends::save(&prefs, &preferences, crate::ai_backends::FileState::Ready)
            .unwrap();
        queue.resume(&job.id, waiting.generation).unwrap();
        queue.run_next().unwrap();
    } else if !live {
        let stopped = queue.store().job(&job.id).unwrap().unwrap();
        assert_eq!(
            (stopped.state, stopped.reason),
            (State::Stopped, Some(Reason::CallLimit))
        );
        assert_eq!((stopped.calls.used, stopped.calls.described), (1, 0));
        // Changing the saved assignment must leave the waiting category on
        // the model and effort frozen when the import started.
        let mut changed = preferences.clone();
        changed.set_model(Task::PhotoDescription, "changed-in-settings", None);
        changed.set_effort(Task::PhotoDescription, ai::Effort::High);
        crate::ai_backends::save(&prefs, &changed, crate::ai_backends::FileState::Ready).unwrap();
        queue.limit(&job.id, stopped.generation, 2).unwrap();
        queue.resume(&job.id, stopped.generation).unwrap();
        queue.run_next().unwrap();
        crate::ai_backends::save(&prefs, &preferences, crate::ai_backends::FileState::Ready)
            .unwrap();
    }
    let settled = queue.store().job(&job.id).unwrap().unwrap();
    assert_eq!((settled.state, settled.reason), (State::Done, None));
    assert_eq!(
        (
            settled.calls.described,
            settled.calls.used,
            settled.calls.waiting_analysis
        ),
        match (live, check_labels) {
            (true, true) => (3, 0, 3),
            (true, false) => (1, 0, 1),
            (false, _) => (1, 2, 1),
        }
    );
    let out = fixture.query(
        "MATCH (g:AGRGeneratedText)-[:AGR_TEXT_OF]->(m:AGRMedia)
        WHERE m.filename = 'original.heic'
        RETURN g.kind, g.mime, g.source_digest = m.digest, g.width = m.width, g.height = m.height,
            size(g.text) > 0, g.original_format, g.original_capture_date, g.original_capture_local_time
        ORDER BY g.kind",
    );
    // One request writes both texts.
    let mime = match (live, kind) {
        (true, ai::Kind::Ollama) => {
            let mime = out[0][1].as_str().unwrap();
            assert!(matches!(mime, "image/png" | "image/webp"));
            mime
        }
        _ => "image/webp",
    };
    assert_eq!(
        out,
        [
            [
                json!("photo_description"),
                json!(mime),
                json!(true),
                json!(true),
                json!(true),
                json!(true),
                json!("public.heic"),
                json!("2026-05-04"),
                json!("2026-05-04T12:00:00")
            ],
            [
                json!("photo_title"),
                json!(mime),
                json!(true),
                json!(true),
                json!(true),
                json!(true),
                json!("public.heic"),
                json!("2026-05-04"),
                json!("2026-05-04T12:00:00")
            ],
        ]
    );
    if check_labels {
        let descriptions = fixture.query(
            "MATCH (g:AGRGeneratedText {kind: 'photo_description'})-[:AGR_TEXT_OF]->(m:AGRMedia)
             WHERE m.filename IN ['readable-brand.jpg', 'blurred-brand.jpg']
             RETURN g.text ORDER BY m.filename",
        );
        let [blurred, readable] = descriptions.as_slice() else {
            panic!("expected a saved description for each label: {descriptions:?}");
        };
        let readable = readable[0].as_str().unwrap();
        let blurred = blurred[0].as_str().unwrap();
        let has_romanization = |text: &str| {
            text.to_ascii_lowercase()
                .split_whitespace()
                .collect::<String>()
                .replace(['\'', '’'], "")
                .contains("haier")
        };
        assert!(
            readable.contains("海尔") && has_romanization(readable),
            "the readable label must keep its source characters and romanization"
        );
        assert!(
            !blurred
                .chars()
                .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
                && !has_romanization(blurred),
            "the blurred label must omit guessed text"
        );
    } else if !live {
        let store = queue.store();
        let analysis = store
            .analysis_request(None, false, "prepared-photo-analysis".into(), 1)
            .unwrap();
        queue.start(&analysis).unwrap();
        queue.run_next().unwrap();
        let analyzed = super::queue_tests::job(&queue, "prepared-photo-analysis");
        assert_eq!(analyzed.state, State::Done);
        let progress = analyzed.analysis.unwrap();
        assert_eq!(
            (progress.total, progress.succeeded, progress.triples),
            (1, 1, 1)
        );

        verify_described_update(&fixture, &library);
        let mixed = inputs.0.join("mixed");
        fs::create_dir_all(mixed.join(ENGLISH)).unwrap();
        fs::copy(
            "tests/fixtures/pixel.webp",
            mixed.join(ENGLISH).join("failed.webp"),
        )
        .unwrap();
        fs::write(mixed.join(ENGLISH).join("described.jpg"), jpeg(987654)).unwrap();
        let mixed_job = request("original-with-failure", "photos@example.invalid", &mixed);
        queue.start(&mixed_job).unwrap();
        queue.run_next().unwrap();
        let result = queue.store().job(&mixed_job.id).unwrap().unwrap();
        assert_eq!(
            (result.state, result.calls.described, result.calls.failed),
            (State::Done, 1, 1)
        );
        assert_eq!(
            fixture.query(
                "MATCH (session:AGRImport {request_id: 'original-with-failure'}),
                       (i:AGRIssue {import_id: session.id, code: 'photo_description_failed'})
                 RETURN count(i)"
            ),
            [[json!(1)]]
        );
    }
}

struct PhotoViewer {
    item: agentic_graph_rag_core::update::VerifiedItem,
    original: &'static [u8],
    downloads: std::sync::atomic::AtomicUsize,
    advances: std::sync::atomic::AtomicUsize,
}

impl agentic_graph_rag_core::update::ViewerSource for PhotoViewer {
    fn open(
        &self,
        _: &agentic_graph_rag_core::update::Request<'_>,
        account: &str,
        id: &str,
    ) -> Result<agentic_graph_rag_core::update::VerifiedItem, agentic_graph_rag_core::update::Stop>
    {
        assert_eq!(
            (account, id),
            (self.item.account_id.as_str(), self.item.item_id.as_str())
        );
        Ok(self.item.clone())
    }

    fn current(
        &self,
        request: &agentic_graph_rag_core::update::Request<'_>,
        account: &str,
        id: &str,
    ) -> Result<agentic_graph_rag_core::update::VerifiedItem, agentic_graph_rag_core::update::Stop>
    {
        self.open(request, account, id)
    }

    fn verify(
        &self,
        _: &agentic_graph_rag_core::update::Request<'_>,
        expected: &agentic_graph_rag_core::update::VerifiedItem,
    ) -> Result<agentic_graph_rag_core::update::VerifiedItem, agentic_graph_rag_core::update::Stop>
    {
        assert_eq!(*expected, self.item);
        Ok(self.item.clone())
    }

    fn read(
        &self,
        _: &agentic_graph_rag_core::update::Request<'_>,
        _: &agentic_graph_rag_core::update::VerifiedItem,
    ) -> Result<Option<agentic_graph_rag_core::update::Details>, agentic_graph_rag_core::update::Stop>
    {
        Ok(None)
    }

    fn download(
        &self,
        _: &agentic_graph_rag_core::update::Request<'_>,
        _: &agentic_graph_rag_core::update::VerifiedItem,
    ) -> Result<Vec<u8>, agentic_graph_rag_core::update::Stop> {
        self.downloads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.original.to_vec())
    }

    fn fetch(
        &self,
        _: &agentic_graph_rag_core::update::Request<'_>,
        _: &agentic_graph_rag_core::update::VerifiedItem,
    ) -> Result<Option<Vec<u8>>, agentic_graph_rag_core::update::Stop> {
        panic!("description work requires the stored photo")
    }

    fn next(
        &self,
        _: &agentic_graph_rag_core::update::Request<'_>,
        _: &agentic_graph_rag_core::update::VerifiedItem,
    ) -> Result<agentic_graph_rag_core::update::Next, agentic_graph_rag_core::update::Stop> {
        self.advances
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(agentic_graph_rag_core::update::Next::End(self.item.clone()))
    }
}

fn verify_described_update(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use agentic_graph_rag_core::{
        update::{self, Playback, VerifiedItem},
        viewer::Kind,
    };
    use std::sync::atomic::Ordering;
    let account =
        fixture.query("MATCH (a:AGRAccount {address: 'photos@example.invalid'}) RETURN a.id");
    let account = account[0][0].as_str().unwrap().to_owned();
    let item = VerifiedItem {
        account_id: account.clone(),
        item_id: "test-original".into(),
        document: 1,
        route: 1,
        kind: Some(Kind::Photo),
    };
    let request = Request {
        id: "original-update".into(),
        account: Account::new("photos@example.invalid").unwrap(),
        payload: Payload::Update {
            account_id: account,
            start_item: item.item_id.clone(),
        },
        limit: 1,
    };
    let store = Jobs(library.clone());
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    let viewer = PhotoViewer {
        item,
        original: include_bytes!("../../tests/fixtures/offset.jpg"),
        downloads: Default::default(),
        advances: Default::default(),
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
        crate::photo_text::describe_slide(library, &viewer, request, item, original)
    };
    let run = |job: &Job| {
        update::run_foreground_describing(
            library.as_ref(),
            &viewer,
            job,
            &Playback::default(),
            Duration::ZERO,
            Some(&describe),
            |_| {},
        )
    };
    assert_eq!(run(&job), jobs::Outcome::CallLimit);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 0);
    assert_eq!(viewer.downloads.load(Ordering::SeqCst), 1);
    store.interrupt_update(&job, Reason::CallLimit).unwrap();
    let stopped = store.job(&job.id).unwrap().unwrap();
    assert_eq!((stopped.calls.used, stopped.calls.described), (1, 0));
    store
        .apply(&job.id, stopped.generation, &Event::Limit(2))
        .unwrap();
    let (resumed, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    assert_eq!(run(&resumed), jobs::Outcome::Finished);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 1);
    assert_eq!(viewer.downloads.load(Ordering::SeqCst), 2);
    let job = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        (
            job.state,
            job.calls.used,
            job.calls.described,
            job.calls.waiting_analysis
        ),
        (State::Done, 2, 1, 1)
    );
    let out = fixture.query(
        "MATCH (g:AGRGeneratedText {job_id:'original-update'})-[:AGR_TEXT_OF]->(m)
        MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m)
        RETURN g.source_digest = s.stored_photo_digest, g.width, g.height ORDER BY g.id",
    );
    assert_eq!(
        out,
        [
            [json!(true), json!(32), json!(64)],
            [json!(true), json!(32), json!(64)]
        ]
    );

    let viewer = PhotoViewer {
        original: include_bytes!("../../tests/fixtures/readable-brand.jpg"),
        ..viewer
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
        crate::photo_text::describe_slide(library, &viewer, request, item, original)
    };
    for (id, used, described) in [
        ("original-legacy-update", 2, 1),
        ("already-described-update", 0, 0),
    ] {
        store
            .add(&Request {
                id: id.into(),
                limit: 2,
                ..request.clone()
            })
            .unwrap();
        let legacy = store.claim().unwrap().unwrap();
        assert_eq!(legacy.id, id);
        assert_eq!(
            update::run_describing(
                library.as_ref(),
                &viewer,
                &legacy,
                &Default::default(),
                Some(&describe),
                |_| {}
            ),
            jobs::Outcome::Finished
        );
        let legacy = store.job(id).unwrap().unwrap();
        assert_eq!(
            (legacy.state, legacy.calls.used, legacy.calls.described),
            (State::Done, used, described)
        );
        assert_eq!(legacy.checkpoint.unwrap().matched, 1);
    }
    assert_eq!(
        store.job(&job.id).unwrap().unwrap().calls.waiting_analysis,
        1
    );
    verify_changed_download(fixture, library, request, viewer);
}

fn verify_changed_download(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
    mut request: Request,
    mut viewer: PhotoViewer,
) {
    use agentic_graph_rag_core::update::{self, Playback, VerifiedItem};

    let store = Jobs(library.clone());
    let run = |job: &Job, viewer: &PhotoViewer| {
        let describe =
            |request: &update::Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
                crate::photo_text::describe_slide(library, viewer, request, item, original)
            };
        update::run_foreground_describing(
            library.as_ref(),
            viewer,
            job,
            &Playback::default(),
            Duration::ZERO,
            Some(&describe),
            |_| {},
        )
    };
    let current_pair = || {
        fixture.query(
            "MATCH (g:AGRGeneratedText {job_id: 'original-legacy-update'})-[:AGR_TEXT_OF]->(m)
         WHERE m.current_description_id = g.id RETURN m.current_title_id, g.id",
        )
    };
    let published = current_pair();
    assert_eq!(published.len(), 1);
    request.id = "unreadable-download".into();
    viewer.original = b"Unreadable stored photo";
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&job, &viewer), jobs::Outcome::Finished);
    let unreadable = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        (
            unreadable.calls.used,
            unreadable.calls.described,
            unreadable.calls.failed
        ),
        (0, 0, 1)
    );
    assert_eq!(current_pair(), published);
    assert_eq!(
        fixture.query(
            "MATCH (i:AGRIssue {import_id: 'unreadable-download'}) RETURN i.code ORDER BY i.code"
        ),
        [
            [json!("item_unreadable")],
            [json!("photo_description_failed")]
        ]
    );

    request.id = "changed-download".into();
    request.limit = 1;
    viewer.original = include_bytes!("../../tests/fixtures/offset.jpg");
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&job, &viewer), jobs::Outcome::CallLimit);
    store.interrupt_update(&job, Reason::CallLimit).unwrap();
    let stopped = store.job(&job.id).unwrap().unwrap();
    store
        .apply(&job.id, stopped.generation, &Event::Limit(2))
        .unwrap();
    let (resumed, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    viewer.original = include_bytes!("../../tests/fixtures/blurred-brand.jpg");
    assert_eq!(run(&resumed, &viewer), jobs::Outcome::Finished);
    let failed = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        (
            failed.calls.used,
            failed.calls.described,
            failed.calls.failed
        ),
        (1, 0, 1)
    );
    assert_eq!(current_pair(), published);
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {import_id: 'changed-download', code: 'photo_description_failed'}) RETURN count(i)"),
        [[json!(1)]]
    );

    request.id = "retry-changed-download".into();
    request.limit = 2;
    let (retry, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&retry, &viewer), jobs::Outcome::Finished);
    assert_eq!(store.job(&retry.id).unwrap().unwrap().calls.described, 1);
    assert!(current_pair().is_empty());

    fixture.query(
        "MATCH (:AGRGeneratedText {job_id: 'retry-changed-download', kind: 'photo_description'})
                 -[:AGR_TEXT_OF]->(m:AGRMedia)
         REMOVE m.current_title_id, m.current_description_id, m.described_input
         CREATE (m)-[:AGRFixtureFact {predicate: 'taken_in'}]->(:AGRFixturePlace {name: 'Seoul'})",
    );
    request.id = "matched-without-text".into();
    let (matched, _) = store.begin_update(request, None, 1).unwrap();
    assert_eq!(run(&matched, &viewer), jobs::Outcome::Finished);
    let matched = store.job(&matched.id).unwrap().unwrap();
    assert_eq!(
        (matched.checkpoint.unwrap().matched, matched.calls.described),
        (1, 1)
    );
    assert_eq!(
        fixture.query(
            "MATCH (g:AGRGeneratedText {job_id: 'matched-without-text', kind: 'photo_description'})
                     -[:AGR_TEXT_OF]->(m:AGRMedia)-[fact:AGRFixtureFact]->(place:AGRFixturePlace)
             WHERE m.current_description_id = g.id
             RETURN fact.predicate, place.name"
        ),
        [[json!("taken_in"), json!("Seoul")]]
    );
}

fn seed_analysis(fixture: &FixtureLibrary) {
    fixture.query(
        "CREATE (:AGRAccount {id: 'a', address: 'one@example.invalid', key: 'one@example.invalid'}),
                (:AGRAccount {id: 'b', address: 'two@example.invalid', key: 'two@example.invalid'}),
                (m:AGRMedia {id: 'first', digest: 'first', kind: 'photo', current_description_id: 'first-text',
                            capture_ms: 10000}),
                (n:AGRMedia {id: 'second', digest: 'second', kind: 'photo', current_description_id: 'second-text',
                            capture_ms: 10100}),
                (:AGRGeneratedText {id: 'first-text', text: '물가의 a red kayak', original_capture_date: '2026-05-04'})
                    -[:AGR_TEXT_OF]->(m),
                (:AGRGeneratedText {id: 'second-text', text: 'Another photo of a red kayak',
                    source_key: 'older-photo', source_digest: 'second'})-[:AGR_TEXT_OF]->(n),
                (source:AGRSource {key: 'older-photo', account_id: 'a', digest: 'second'})-[:AGR_SOURCE_OF]->(n),
                (:AGRObservation {key: 'older-photo:embedded', origin: 'embedded',
                    local_time: '2026-05-05T12:00:00', camera_latitude: 31.123456,
                    caption: 'raw synthetic source caption'})-[:AGR_OBSERVED_IN]->(source),
                (:AGRCopy {key: 'first:a', media_id: 'first', account_id: 'a'})-[:AGR_COPY_OF]->(m),
                (:AGRCopy {key: 'first:b', media_id: 'first', account_id: 'b'})-[:AGR_COPY_OF]->(m),
                (:AGRCopy {key: 'second:a', media_id: 'second', account_id: 'a'})-[:AGR_COPY_OF]->(n)",
    );
}

fn configured_analysis(
    fixture: &FixtureLibrary,
    mock: Option<fn(&Call) -> Reply>,
) -> Arc<Writable> {
    let directory = fixture.root.join("app");
    let config = directory.join("global_config.yaml");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new(
        "fixture-analysis".into(),
        if mock.is_some() {
            ai::Kind::Codex
        } else {
            ai::Kind::Ollama
        },
    );
    backend.alias = "fixture-analysis".into();
    backend.think = false;
    if mock.is_none() {
        backend.endpoint = std::env::var("AGR_FIXTURE_OLLAMA_ENDPOINT")
            .unwrap_or_else(|_| "http://127.0.0.1:8186".into());
    }
    preferences.put_backend(backend.clone());
    for task in [Task::BuildTriples, Task::PhotoDescription] {
        preferences.assign(task, &backend.id);
        preferences.set_model(
            task,
            if mock.is_some() {
                "fixture-model"
            } else {
                "qwen3.6:35b-a3b"
            },
            None,
        );
    }
    crate::ai_backends::save(
        &directory,
        &preferences,
        crate::ai_backends::FileState::Ready,
    )
    .unwrap();
    assert_eq!(crate::ai_backends::load(&directory).0, preferences);
    let mut library = fixture.open("app").unwrap();
    library.photos = Some(match mock {
        Some(mock) => crate::photo_text::Service::with_fixture(directory, config, mock),
        None => crate::photo_text::Service::new(directory, config, Default::default()).unwrap(),
    });
    Arc::new(library)
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_analyzes_photos() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let mock = |call: &Call| {
        let Call::Analysis {
            prompt, signature, ..
        } = call
        else {
            panic!("expected analysis")
        };
        assert!(!prompt.contains("@example.invalid"));
        assert!(!prompt.contains("31.123456"));
        assert!(!prompt.contains("raw synthetic source caption"));
        if prompt.contains("\"primary\":true,\"text\":\"Another photo of a red kayak\"") {
            assert!(prompt.contains("\"field\":\"capture_date\""));
            assert!(prompt.contains("2026-05-05"));
        }
        let reply = if prompt.contains("\"primary\":true,\"text\":\"물가의 a red kayak\"") {
            json!({"claims": [
                {"predicate": "depicts", "type": "thing", "value": "kayak", "evidence": [
                    {"input": 0, "quote": "a red kayak"}, {"input": 2, "quote": "a red kayak"}]},
                {"predicate": "captured_on", "type": "date", "value": "2026-05-04", "evidence": [
                    {"input": 1, "quote": "2026-05-04"}]}
            ]})
        } else {
            json!({"claims": []})
        };
        Reply::Answer(
            json!({"signature": signature, "reply": reply.to_string(), "model": "fixture-model"})
                .to_string(),
        )
    };
    let library = configured_analysis(&fixture, Some(mock));
    let queue = open(&library, true);
    let store = queue.store();
    assert_eq!(store.analysis_estimate(None).unwrap()["waiting"], 2);
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["waiting"], 1);
    let request = store
        .analysis_request(None, false, "analysis".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let first = job(&queue, "analysis");
    assert_eq!(
        (first.state, first.reason, first.calls.used),
        (State::Stopped, Some(Reason::CallLimit), 1)
    );
    assert_eq!(first.analysis.unwrap().total, 2);
    fixture.query(
        "CREATE (:AGRGeneratedText {id: 'late-text', text: 'A third photo', original_capture_date: '2026-02-31'})
             -[:AGR_TEXT_OF]->(:AGRMedia {id: 'later', digest: 'later', kind: 'photo', current_description_id: 'late-text'})",
    );
    let queue = open(&library, true);
    queue.limit("analysis", first.generation, 2).unwrap();
    queue.resume("analysis", first.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "analysis");
    let p = done.analysis.unwrap();
    assert_eq!(
        (
            done.state,
            done.calls.used,
            done.calls.reserved,
            p.total,
            p.succeeded,
            p.triples
        ),
        (State::Done, 2, 0, 2, 2, 2)
    );
    assert_eq!(queue.store().analysis_estimate(None).unwrap()["waiting"], 1);
    assert_eq!(
        fixture.query(
            "MATCH (:AGRClaim {predicate: 'depicts'})-[e:AGR_CITES]->(:AGRMedia {id: 'first'})
         RETURN e.version, e.start, e.end, e.quote"
        ),
        [[
            json!("first-text"),
            json!(10),
            json!(21),
            json!("a red kayak")
        ]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue {shared: true}) RETURN count(v)"
        ),
        [[json!(1)]]
    );
    assert_eq!(
        fixture
            .query("MATCH (:AGRClaim {predicate: 'captured_on'})-[e:AGR_CITES]->() RETURN e.field"),
        [[json!("capture_date")]]
    );

    let store = queue.store();
    for id in ["winning-waiting", "zero-after-claim"] {
        let pending = store.analysis_request(None, false, id.into(), 1).unwrap();
        queue.start(&pending).unwrap();
    }
    queue.run_next().unwrap();
    queue.run_next().unwrap();
    let empty = job(&queue, "zero-after-claim");
    assert_eq!(
        (empty.state, empty.analysis.unwrap().total, empty.calls.used),
        (State::Done, 0, 0)
    );

    let preferences = fixture.root.join("app");
    let (configured, _) = crate::ai_backends::load(&preferences);
    let mut unresolved = configured.clone();
    unresolved.assignments.remove(&Task::BuildTriples);
    let save = |settings| {
        crate::ai_backends::save(&preferences, settings, crate::ai_backends::FileState::Ready)
            .unwrap()
    };
    save(&unresolved);
    let awaiting = store
        .analysis_request(
            Some("b".into()),
            true,
            "analysis-awaiting-backend".into(),
            1,
        )
        .unwrap();
    queue.start(&awaiting).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &awaiting.id);
    assert_eq!(
        stopped.reason,
        Some(Reason::Wait(WaitReason::ChooseBackend))
    );
    assert_eq!(stopped.calls.used, 0);
    assert_eq!(
        fixture.query("MATCH (a:AGRAttempt {job_id: 'analysis-awaiting-backend'}) RETURN count(a)"),
        [[json!(0)]]
    );
    save(&configured);
    // Queue Import first and ensure it keeps its place before the new Analyze job.
    let folder = TempDirectory::new();
    let photos = export(&folder.0, "mix", 1..2);
    let import =
        super::queue_tests::request("analysis-mixed-import", "mixed@example.invalid", &photos);
    queue.start(&import).unwrap();
    let mixed = store
        .analysis_request(Some("b".into()), false, "analysis-mixed-analyze".into(), 1)
        .unwrap();
    queue.start(&mixed).unwrap();
    assert_eq!(store.claim().unwrap().unwrap().id, import.id);
    store
        .apply(&import.id, 0, &Event::Interrupt(Reason::Owner))
        .unwrap();
    assert_eq!(store.claim().unwrap().unwrap().id, mixed.id);
    store
        .finish_analysis(&store.job(&mixed.id).unwrap().unwrap().claim())
        .unwrap();
    queue.cancel(&import.id, 1).unwrap();
    queue.resume(&awaiting.id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &awaiting.id).state, State::Done);

    check_analysis_reanalysis(&fixture, &library, mock);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_links_corroborated_people() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    fixture.query(
        "MATCH (d:AGRGeneratedText) WHERE d.id IN ['first-text', 'second-text']
         SET d.text = 'Alex Lee wears Harbor Run bib 1274.'",
    );
    let mock = |call: &Call| {
        let Call::Analysis { signature, .. } = call else {
            panic!("expected analysis");
        };
        let reply = json!({"claims": [
            {"predicate": "depicts", "type": "people", "value": "Alex Lee",
                "identity_context": "Harbor Run bib 1274", "evidence": [
                    {"input": 0, "quote": "Alex Lee wears Harbor Run bib 1274"},
                    {"input": 2, "quote": "Alex Lee wears Harbor Run bib 1274"}]},
            {"predicate": "depicts", "type": "people", "value": "people",
                "evidence": [{"input": 0, "quote": "Alex Lee", "value_prefix": ""}]},
        ]});
        Reply::Answer(
            json!({"signature": signature, "reply": reply.to_string(), "model": "fixture-model"})
                .to_string(),
        )
    };
    let library = configured_analysis(&fixture, Some(mock));
    let queue = open(&library, true);
    let request = queue
        .store()
        .analysis_request(None, false, "people-analysis".into(), 10)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let finished = job(&queue, &request.id);
    assert_eq!(finished.analysis.unwrap().succeeded, 2);
    assert_eq!(finished.calls.used, 2);
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})
                   -[:AGR_CLAIM_VALUE]->(v:AGRClaimValue {kind: 'people', shared: true})
             WHERE c.provisional
             MATCH (c)-[:AGR_CITES]->(source:AGRMedia)
             RETURN v.text, v.identity_context, count(DISTINCT v), count(DISTINCT m),
                    count(DISTINCT source)",
        ),
        [[
            json!("Alex Lee"),
            json!("Harbor Run bib 1274"),
            json!(1),
            json!(2),
            json!(2)
        ]],
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_repairs_mismatched_claims() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static REPAIR_MODE: AtomicUsize = AtomicUsize::new(0);
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let mock = |call: &Call| {
        let Call::Analysis {
            prompt, signature, ..
        } = call
        else {
            panic!("expected analysis")
        };
        let date = json!({"predicate": "captured_on", "type": "date", "value": "2026-05-04",
            "evidence": [{"input": 1, "quote": "2026-05-04"}]});
        let kayak = |value| {
            json!({"predicate": "depicts", "type": "thing", "value": value,
                "evidence": [{"input": 0, "quote": "a red kayak"}]})
        };
        let repair = prompt.contains("Your previous reply was rejected");
        if repair {
            assert!(prompt.contains("the value is not in quote"));
            assert!(prompt.contains("kayaks"));
        }
        let primary = prompt.contains("\"primary\":true,\"text\":\"물가의 a red kayak\"");
        let mode = REPAIR_MODE.load(Ordering::SeqCst);
        if primary && repair && mode == 4 {
            return Reply::Unknown;
        }
        if mode == 3 {
            assert!(!repair);
            assert!(prompt.contains("A new nearby description"));
        }
        let reply = if primary && repair && mode == 2 {
            "{\"claims\":[".to_owned()
        } else if !primary {
            json!({"claims": []}).to_string()
        } else if (repair && mode == 0) || mode == 3 {
            json!({"claims": [kayak("red kayak"), date]}).to_string()
        } else {
            json!({"claims": [kayak("kayaks"), date]}).to_string()
        };
        Reply::Answer(
            json!({"signature": signature, "reply": reply, "model": "fixture-model"}).to_string(),
        )
    };
    let library = configured_analysis(&fixture, Some(mock));
    let queue = open(&library, true);
    let values = |job: &str| {
        fixture.query(&format!(
            "MATCH (:AGRMedia {{id: 'first'}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{job_id: '{job}'}})
                   -[:AGR_CLAIM_VALUE]->(v)
             RETURN v.text ORDER BY v.text"
        ))
    };
    let run = |id: &str, all| {
        let request = queue
            .store()
            .analysis_request(None, all, id.into(), 10)
            .unwrap();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        let done = job(&queue, id);
        let p = done.analysis.unwrap();
        (done.state, done.calls.used, p.succeeded)
    };

    // One repair call fixes the mismatch, and both facts are kept.
    assert_eq!(run("repaired", false), (State::Done, 3, 2));
    assert_eq!(
        values("repaired"),
        [[json!("2026-05-04")], [json!("red kayak")]]
    );

    // When repairs never help, the last attempt keeps the facts that passed.
    REPAIR_MODE.store(1, Ordering::SeqCst);
    assert_eq!(run("kept", true), (State::Done, 4, 2));
    assert_eq!(values("kept"), [[json!("2026-05-04")]]);

    // A malformed repair preserves previously verified claims and their producing attempt.
    REPAIR_MODE.store(2, Ordering::SeqCst);
    assert_eq!(run("malformed-repair", true), (State::Done, 3, 2));
    assert_eq!(values("malformed-repair"), [[json!("2026-05-04")]]);
    assert_eq!(
        fixture.query(
            "MATCH (w:AGRAnalysisWork {job_id: 'malformed-repair', item: 'first'}),
                   (c:AGRClaim {job_id: w.job_id, media_id: w.item})
             RETURN c.attempt <> w.receipt, c.effective"
        ),
        [[json!(true), json!(true)]]
    );

    // An uncertain repair is charged once and preserves the verified finding.
    REPAIR_MODE.store(4, Ordering::SeqCst);
    assert_eq!(run("uncertain-repair", true), (State::Done, 3, 2));
    assert_eq!(values("uncertain-repair"), [[json!("2026-05-04")]]);
    assert_eq!(
        fixture.query(
            "MATCH (w:AGRAnalysisWork {job_id: 'uncertain-repair', item: 'first'}),
                   (c:AGRClaim {job_id: w.job_id, media_id: w.item}),
                   (attempt:AGRAttempt {id: w.receipt})
             RETURN c.attempt <> w.receipt, c.effective, attempt.settled, attempt.result IS NULL"
        ),
        [[
            json!(true),
            json!(true),
            json!("used_without_result"),
            json!(true)
        ]]
    );

    // A nearby description can change while the metered repair waits for a higher limit.
    REPAIR_MODE.store(1, Ordering::SeqCst);
    let request = queue
        .store()
        .analysis_request(Some("b".into()), true, "changed-repair-input".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &request.id);
    assert_eq!(stopped.reason, Some(Reason::CallLimit));
    fixture.query(
        "MATCH (n:AGRMedia {id: 'second'})
         CREATE (:AGRGeneratedText {id: 'second-new-text', text: 'A new nearby description'})
                -[:AGR_TEXT_OF]->(n)
         SET n.current_description_id = 'second-new-text'",
    );
    REPAIR_MODE.store(3, Ordering::SeqCst);
    queue.limit(&request.id, stopped.generation, 2).unwrap();
    queue.resume(&request.id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &request.id).calls.used, 2);
    assert_eq!(
        values(&request.id),
        [[json!("2026-05-04")], [json!("red kayak")]]
    );
    assert_eq!(
        fixture.query("MATCH (t:AGRTask) WHERE t.analysis_feedback IS NOT NULL RETURN count(t)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {code: 'analysis_failed'}) RETURN count(i)"),
        [[json!(0)]]
    );
}

fn check_analysis_reanalysis(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
    mock: fn(&Call) -> Reply,
) {
    use agentic_graph_rag_core::removal::{RemovalStore, Remove};
    let store = Jobs(library.clone());
    let run = |id: &str| {
        store
            .add(
                &store
                    .analysis_request(Some("b".into()), true, id.into(), 2)
                    .unwrap(),
            )
            .unwrap();
        let claim = store.claim().unwrap().unwrap().claim();
        let lease = store.lease(&claim, 1).unwrap().remove(0);
        let input = store.analysis_input(&lease).unwrap().unwrap();
        let attempt = store.reserve(&lease, true, 2).unwrap().unwrap();
        (claim, lease, input, attempt)
    };
    let findings = || {
        fixture.query(
            "MATCH (c:AGRClaim {media_id: 'first', origin: 'ai', effective: true}) RETURN count(c)",
        )[0][0]
            .clone()
    };
    let response = |input: &crate::local_library::AnalysisInput, reply: &str| {
        json!({"signature": input.signature, "reply": reply}).to_string()
    };

    let (claim, lease, input, attempt) = run("analysis-invalid");
    store
        .settle(&attempt.id, Some(&response(&input, "{\"claims\":[")))
        .unwrap();
    // Repeated settlement cannot change the result or mark the task obsolete.
    store
        .settle(&attempt.id, Some(r#"{"signature":"wrong"}"#))
        .unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(findings(), 2);
    assert_eq!(
        library
            .import_issues(&claim.job_id, true, None, 5)
            .unwrap()
            .len(),
        1
    );

    let (claim, lease, input, attempt) = run("analysis-canceled");
    store
        .apply(&claim.job_id, claim.generation, &Event::Cancel)
        .unwrap();
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(!store.publish(&lease, &attempt.id).unwrap());
    assert_eq!(findings(), 2);

    fixture.query(
        "MATCH (m:AGRMedia {id: 'first'})<-[:AGR_CLAIM_OF]-(old:AGRClaim {predicate: 'depicts', effective: true})
         SET m.reviewed_analysis_task = m.analysis_task
         CREATE (fix:AGRClaim {id: 'review-fix', media_id: m.id, slot: old.slot, description: m.current_description_id,
                    origin: 'review', effective: true, source_revision: m.digest})
                    -[:AGR_CLAIM_OF]->(m),
                (fix)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key: 'fixed', text: 'canoe', kind: 'thing'})",
    );
    let (claim, _lease, input, attempt) = run("analysis-replay");
    let profile = ai::candidate(
        &crate::ai_backends::load(&fixture.root.join("app")).0,
        Task::BuildTriples,
    )
    .unwrap();
    let Reply::Answer(reply) = mock(&Call::Analysis {
        profile,
        prompt: crate::analysis::prompt(&input.fields, None),
        signature: input.signature,
        provider_version: None,
    }) else {
        panic!("expected fixture reply")
    };
    store.settle(&attempt.id, Some(&reply)).unwrap();
    let stop = store
        .apply(
            &claim.job_id,
            claim.generation,
            &Event::Interrupt(Reason::Owner),
        )
        .unwrap();
    store
        .apply(&claim.job_id, stop.generation, &Event::Resume)
        .unwrap();
    let resumed = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&resumed, 1).unwrap().remove(0);
    assert_eq!(lease.held.as_deref(), Some(attempt.id.as_str()));
    FAULT.set(Some(Fault::CommitReplyLost));
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&resumed).unwrap();
    let saved = store.job(&claim.job_id).unwrap().unwrap();
    assert_eq!((saved.calls.used, saved.analysis.unwrap().triples), (1, 1));
    assert_eq!(findings(), 1);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id: 'first'}) RETURN m.reviewed_analysis_task"),
        [[json!(null)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRClaim)-[:AGR_COMPETES_WITH]->(:AGRClaim {id:'review-fix'}) RETURN count(*)"
        ),
        [[json!(1)]]
    );

    let (claim, lease, input, attempt) = run("analysis-empty");
    store
        .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
        .unwrap();
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(findings(), 0);
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {id:'review-fix'}) RETURN c.effective"),
        [[json!(true)]]
    );

    let (claim, lease, input, attempt) = run("analysis-neighbor-changed");
    fixture.query(
        "MATCH (m:AGRMedia {id: 'second'}) SET m.current_description_id = 'second-replaced'
         CREATE (:AGRGeneratedText {id: 'second-replaced', text: 'Updated nearby evidence'})-[:AGR_TEXT_OF]->(m)",
    );
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        store
            .job(&claim.job_id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );

    let (claim, lease, input, attempt) = run("analysis-description-changed");
    fixture.query(
        "MATCH (m:AGRMedia {id: 'first'}) SET m.current_description_id = 'first-replaced'
         CREATE (:AGRGeneratedText {id: 'first-replaced', text: 'Updated primary evidence'})-[:AGR_TEXT_OF]->(m)",
    );
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        store
            .job(&claim.job_id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["waiting"], 1);

    let (claim, lease, input, attempt) = run("analysis-removed");
    fixture.query(
        "MATCH (removed:AGRMedia {id: 'first'}), (survivor:AGRMedia {id: 'second'})
         CREATE (event:AGRClaimValue {key: 'trip', kind: 'event', text: 'kayak trip'}),
                (claim:AGRClaim {id: 'trip-claim', origin: 'ai', effective: true})-[:AGR_CLAIM_VALUE]->(event),
                (claim)-[:AGR_CITES]->(removed), (claim)-[:AGR_CLAIM_OF]->(survivor),
                (place:AGRClaim {id: 'trip-place-claim', origin: 'ai', effective: true})-[:AGR_CLAIM_SUBJECT]->(event),
                (place)-[:AGR_CLAIM_OF]->(survivor), (place)-[:AGR_CITES]->(survivor),
                (place)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key: 'trip-place', kind: 'place', text: 'Lake Blue'}),
                (reject:AGRClaim {id: 'private-rejection', origin: 'review', rejected: true})-[:AGR_CLAIM_OF]->(removed),
                (reject)-[:AGR_CITES {quote: 'private quote'}]->(survivor),
                (unrelated:AGRClaim {id: 'unrelated-claim', origin: 'ai', effective: true})-[:AGR_CLAIM_OF]->(survivor),
                (unrelated)-[:AGR_CITES]->(survivor)",
    );
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    library
        .remove(&Remove {
            command_id: "remove-analysis-photo".into(),
            library_id: library.library_id.clone(),
            media_id: "first".into(),
            revision,
        })
        .unwrap();
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(!store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        store
            .job(&claim.job_id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {media_id: 'first'}) RETURN count(c)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id: 'second'}) RETURN m.current_description_id"),
        [[json!("second-replaced")]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim) WHERE c.id IN ['trip-claim', 'trip-place-claim', 'private-rejection'] RETURN count(c)"
        ),
        [[json!(0)]]
    );
    assert_eq!(
        fixture
            .query("MATCH (v:AGRClaimValue) WHERE v.key IN ['trip', 'trip-place'] RETURN count(v)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {id: 'unrelated-claim'}) RETURN c.effective"),
        [[json!(true)]]
    );

    fixture.query(
        "CREATE (m:AGRMedia {id: 'viewer-before-merge', kind: 'photo', photo_input: 'verified',
                             described_input: 'verified', current_description_id: 'viewer-description'}),
                (:AGRMedia {id: 'kept-after-merge', digest: 'verified', kind: 'photo'}),
                (:AGRGeneratedText {id: 'viewer-description', text: 'A white flower'})-[:AGR_TEXT_OF]->(m),
                (:AGRCopy {key: 'viewer-before-merge:b', media_id: 'viewer-before-merge',
                           account_id: 'b', viewer_count: 0})-[:AGR_COPY_OF]->(m)",
    );
    let (claim, lease, input, attempt) = run("analysis-merged");
    library
        .fixture_merge_viewer_media("viewer-before-merge", "kept-after-merge")
        .unwrap();
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(!store.publish(&lease, &attempt.id).unwrap());
    let kept = store.lease(&claim, 1).unwrap().remove(0);
    assert_eq!(kept.task.item, "kept-after-merge");
    assert_eq!(kept.task.attempts, 1);
    assert!(kept.held.is_none());
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["waiting"], 1);
    let input = store.analysis_input(&kept).unwrap().unwrap();
    let second = store.reserve(&kept, true, 2).unwrap().unwrap();
    store
        .settle(&second.id, Some(&response(&input, "{\"claims\":[]}")))
        .unwrap();
    assert!(store.publish(&kept, &second.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    let progress = store.job(&claim.job_id).unwrap().unwrap().analysis.unwrap();
    assert_eq!(
        (progress.total, progress.succeeded, progress.skipped),
        (1, 1, 0)
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance and a qualified local Ollama model"]
fn disposable_neo4j_analyzes_with_ollama() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let library = configured_analysis(&fixture, None);
    let queue = open(&library, true);
    let request = queue
        .store()
        .analysis_request(Some("b".into()), false, "seeded-analysis".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let seeded = job(&queue, "seeded-analysis");
    assert_eq!((seeded.state, seeded.reason), (State::Done, None));
    assert_eq!(
        (
            seeded.calls.used,
            seeded.calls.reserved,
            seeded.analysis.unwrap().succeeded
        ),
        (0, 0, 1)
    );
    assert!(seeded.analysis.unwrap().triples > 0);
    let temp = TempDirectory::new();
    let export = temp.0.join("analyze-photos");
    fs::create_dir_all(export.join(ENGLISH)).unwrap();
    fs::copy(
        "tests/fixtures/local.heic",
        export.join(ENGLISH).join("original.heic"),
    )
    .unwrap();
    queue
        .start(&super::queue_tests::request(
            "photo-input",
            "photos@example.invalid",
            &export,
        ))
        .unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "photo-input").calls.waiting_analysis, 1);
    let account =
        fixture.query("MATCH (a:AGRAccount {address: 'photos@example.invalid'}) RETURN a.id");
    let account = account[0][0].as_str().unwrap();
    let request = queue
        .store()
        .analysis_request(Some(account.into()), false, "heic-analysis".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let heic = job(&queue, "heic-analysis");
    assert_eq!(
        (
            heic.state,
            heic.calls.used,
            heic.calls.reserved,
            heic.analysis.unwrap().succeeded
        ),
        (State::Done, 0, 0, 1)
    );
    assert_eq!(job(&queue, "photo-input").calls.waiting_analysis, 0);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos"]
fn disposable_neo4j_resumes_capture_place() {
    use jobs::PlaceBlock;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let root = inputs.0.join("photos");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "gps.jpg",
        include_bytes!("../../tests/fixtures/offset.jpg").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "no-gps.heic",
        include_bytes!("../../tests/fixtures/local.heic").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "gps-zero.heic",
        include_bytes!("../../tests/fixtures/gps-zero.heic").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "no-gps.jpg",
        include_bytes!("../../tests/fixtures/no-gps.jpg").to_vec(),
    );
    // The fixture stores latitude as 33 degrees and 30 minutes in EXIF
    // rationals. Keep its image intact while making the latitude invalid.
    let mut invalid_gps = OFFSET_JPEG.to_vec();
    let latitude = [0, 0, 0, 33, 0, 0, 0, 1, 0, 0, 0, 30, 0, 0, 0, 1];
    let offset = invalid_gps
        .windows(latitude.len())
        .position(|bytes| bytes == latitude)
        .unwrap();
    invalid_gps[offset + 3] = 100;
    pair(&mut files, ENGLISH, "invalid-gps.jpg", invalid_gps);
    write_folder(&root, &files);
    fs::write(
        root.join(ENGLISH)
            .join("gps.jpg.supplemental-metadata.json"),
        sidecar(
            "gps.jpg",
            1_700_000_000,
            r#", "geoDataExif": {"latitude": 70.0, "longitude": 20.0}"#,
        ),
    )
    .unwrap();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Codex);
    backend.alias = "fixture-describe".into();
    preferences.put_backend(backend);
    let task = Task::PhotoDescription;
    preferences.assign(task, "fixture-place");
    preferences.set_model(task, task.id(), None);
    preferences.set_effort(task, ai::Effort::Low);
    crate::ai_backends::save(&prefs, &preferences, crate::ai_backends::FileState::Ready).unwrap();
    assert_eq!(crate::ai_backends::load(&prefs).0, preferences);

    static REQUESTS: AtomicUsize = AtomicUsize::new(0);
    static BLOCK_NEXT: AtomicBool = AtomicBool::new(false);
    static REMOVE_DURING: AtomicBool = AtomicBool::new(false);
    let open_library = || {
        let mut library = fixture.open("app").unwrap();
        library.photos = Some(crate::photo_text::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            |_| {
                Reply::Answer(
                    json!({"title":"Photo","description":"A synthetic photo."}).to_string(),
                )
            },
        ));
        library.places = Some(Arc::new(crate::local_library::geoapify::Service::scripted(
            prefs.clone(),
            |url| {
                assert!(url.contains("lat=-33.5&lon=126.5") || url.contains("lat=0&lon=0"));
                let attempt = REQUESTS.fetch_add(1, Ordering::SeqCst);
                if attempt == 1 {
                    FAULT.set(Some(Fault::CommitReplyLost));
                } else if attempt == 2 {
                    FAULT.set(Some(Fault::BeforeCommit));
                }
                if attempt < 3 || BLOCK_NEXT.load(Ordering::SeqCst) {
                    return Err(PlaceBlock::Rejected);
                }
                if url.contains("lat=0&lon=0") {
                    return Ok(br#"{"results":[]}"#.to_vec());
                }
                if REMOVE_DURING.swap(false, Ordering::SeqCst) {
                    use agentic_graph_rag_core::removal::{RemovalStore, Remove};
                    let fixture = FixtureLibrary::new();
                    let rows = fixture.query(&format!("MATCH (m:AGRMedia {{photo_input:'{}'}}),(l:AGRLibrary) RETURN m.id,l.revision", Digest::of(OFFSET_JPEG)));
                    let library = fixture.open("app").unwrap();
                    library
                        .remove(&Remove {
                            command_id: "remove-during-place-request".into(),
                            library_id: library.library_id.clone(),
                            media_id: rows[0][0].as_str().unwrap().into(),
                            revision: rows[0][1].as_u64().unwrap(),
                        })
                        .unwrap();
                }
                Ok(r#"{"results":[{"city":"Fixture locality","country":"Fixture country","result_type":"city","datasource":{"attribution":"© OpenStreetMap contributors"}}]}"#.as_bytes().to_vec())
            },
        )));
        Arc::new(library)
    };

    let library = open_library();
    let queue = open(&library, true);
    let request = request("capture-place-fixture", "places@example.invalid", &root);
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &request.id);
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    assert_eq!(stopped.calls.described, 5);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 1);
    let titles =
        fixture.query("MATCH (m:AGRMedia) RETURN m.id,m.current_description_id ORDER BY m.id");
    assert!(
        titles.iter().all(|row| row[1].is_string()),
        "job: {stopped:?}; text tasks: {:?}",
        fixture.query("MATCH (t:AGRTask) RETURN t.category,t.state,t.wait,t.attempts")
    );

    drop(queue);
    drop(library);

    let library = open_library();
    let queue = open(&library, true);
    queue.resume(&request.id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    let blocked_again = job(&queue, &request.id);
    assert_eq!(blocked_again.state, State::Stopped);
    assert_eq!(blocked_again.reason, stopped.reason);
    assert_eq!(blocked_again.progress, stopped.progress);
    assert_eq!(blocked_again.calls.used, stopped.calls.used);
    queue.resume(&request.id, blocked_again.generation).unwrap();
    assert_eq!(queue.run_next(), Err(StoreError::Unavailable));
    drop(queue);
    drop(library);
    let library = open_library();
    let queue = open(&library, true);
    let recovered = job(&queue, &request.id);
    assert_eq!(recovered.state, State::Stopped);
    assert_eq!(recovered.reason, stopped.reason);
    assert_eq!(recovered.calls.used, stopped.calls.used);
    assert_eq!(recovered.progress, stopped.progress);
    queue.resume(&request.id, recovered.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, &request.id);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.calls.used, stopped.calls.used);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN m.id,m.current_description_id ORDER BY m.id"),
        titles
    );
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL RETURN m.capture_place"),
        [[json!("Fixture locality, Fixture country")]]
    );
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
    assert_eq!(fixture.query("MATCH (m:AGRMedia) WHERE m.capture_place IS NULL AND m.capture_place_lookup_ms IS NOT NULL RETURN count(m)"), [[json!(1)]]);
    assert_eq!(fixture.query("MATCH (m:AGRMedia) WHERE m.capture_place_revision=m.photo_input AND m.capture_place_lookup_ms IS NULL RETURN count(m)"), [[json!(3)]]);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 5);

    let revisit = Request {
        id: "capture-place-revisit".into(),
        ..request.clone()
    };
    queue.start(&revisit).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &revisit.id).state, State::Done);
    assert_eq!(job(&queue, &revisit.id).calls.used, 0);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 5);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN m.id,m.current_description_id ORDER BY m.id"),
        titles
    );

    use agentic_graph_rag_core::removal::{AllowReimport, RemovalStore, Remove};
    let rows = fixture.query("MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL MATCH (l:AGRLibrary) RETURN m.id,m.capture_place_cache,l.revision");
    let row = &rows[0];
    let key = row[1].as_str().unwrap();
    let cache =
        rusqlite::Connection::open(library.browse_assets().join("capture-places-v1.sqlite3"))
            .unwrap();
    let cached = || {
        cache
            .query_row("SELECT count(*) FROM exact WHERE key=?1", [key], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    assert_eq!(cached(), 1);
    let (label, expires, accessed) = cache
        .query_row(
            "SELECT result,until,accessed FROM exact WHERE key=?1",
            [key],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .unwrap();
    cache
        .execute("DELETE FROM exact WHERE key=?1", [key])
        .unwrap();
    let agentic_graph_rag_core::browse::Located::Found(details) = fixture
        .browse(1)
        .details(None, row[0].as_str().unwrap())
        .unwrap()
    else {
        panic!("published place remains in Browse after cache eviction")
    };
    assert_eq!(
        details.capture_place.as_deref(),
        Some("Fixture locality, Fixture country")
    );
    assert_eq!(
        details.capture_place_attribution.as_deref(),
        Some("© OpenStreetMap contributors")
    );
    assert_eq!(details.description.as_deref(), Some("A synthetic photo."));
    cache
        .execute(
            "INSERT INTO exact VALUES(?1,?2,?3,?4)",
            rusqlite::params![key, label, expires, accessed],
        )
        .unwrap();
    let removed = library
        .remove(&Remove {
            command_id: "remove-resolved-place".into(),
            library_id: library.library_id.clone(),
            media_id: row[0].as_str().unwrap().into(),
            revision: row[2].as_u64().unwrap(),
        })
        .unwrap();
    assert_eq!(cached(), 0);
    assert_eq!(
        fixture.query("MATCH (d:AGRPlaceCacheRemoval) RETURN count(d)"),
        [[json!(0)]]
    );
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-resolved-place".into(),
            library_id: library.library_id.clone(),
            group_id: removed.group_id,
        })
        .unwrap();
    BLOCK_NEXT.store(true, Ordering::SeqCst);
    let canceled = Request {
        id: "capture-place-canceled".into(),
        ..request.clone()
    };
    queue.start(&canceled).unwrap();
    queue.run_next().unwrap();
    let blocked = job(&queue, &canceled.id);
    assert_eq!(blocked.state, State::Stopped);
    queue.cancel(&canceled.id, blocked.generation).unwrap();
    assert_eq!(job(&queue, &canceled.id).state, State::Canceled);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.current_description_id IS NOT NULL RETURN count(m)"),
        [[json!(5)]]
    );
    BLOCK_NEXT.store(false, Ordering::SeqCst);
    REMOVE_DURING.store(true, Ordering::SeqCst);
    let retired = Request {
        id: "capture-place-removed-during-request".into(),
        ..request
    };
    queue.start(&retired).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &retired.id).state, State::Done);
    assert_eq!(job(&queue, &retired.id).calls.used, 0);
    assert_eq!(cached(), 0);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos"]
fn disposable_neo4j_skips_import_capture_places() {
    use agentic_graph_rag_core::removal::{RemovalStore, Remove};
    use jobs::PlaceBlock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Codex);
    backend.alias = "fixture-describe".into();
    preferences.put_backend(backend);
    let task = Task::PhotoDescription;
    preferences.assign(task, "fixture-place");
    preferences.set_model(task, task.id(), None);
    preferences.set_effort(task, ai::Effort::Low);
    crate::ai_backends::save(&prefs, &preferences, crate::ai_backends::FileState::Ready).unwrap();

    static REQUESTS: AtomicUsize = AtomicUsize::new(0);
    let gps_zero = include_bytes!("../../tests/fixtures/gps-zero.heic").to_vec();
    let open_library = || {
        let mut library = fixture.open("app").unwrap();
        library.photos = Some(crate::photo_text::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            |_| {
                Reply::Answer(
                    json!({"title":"Photo","description":"A synthetic photo."}).to_string(),
                )
            },
        ));
        library.places = Some(Arc::new(crate::local_library::geoapify::Service::scripted(
            prefs.clone(),
            |url| {
                let call = REQUESTS.fetch_add(1, Ordering::SeqCst);
                match call {
                    0 => {
                        assert!(url.contains("lat=-33.5&lon=126.5"));
                        Ok(
                            br#"{"results":[{"city":"Fixture locality","result_type":"city"}]}"#
                                .to_vec(),
                        )
                    }
                    1 | 2 => {
                        assert!(url.contains("lat=0&lon=0"));
                        Err(PlaceBlock::Rejected)
                    }
                    _ => panic!("unexpected Geoapify request"),
                }
            },
        )));
        Arc::new(library)
    };
    let owner = "skip-place@example.invalid";
    let off_root = inputs.0.join("off");
    let mut off_files = vec![];
    pair(&mut off_files, ENGLISH, "off.heic", gps_zero.clone());
    write_folder(&off_root, &off_files);
    let off = Request {
        payload: Payload::Import {
            selection: selection(&off_root),
            reimport: false,
            look_up_capture_places: false,
        },
        ..request("lookup-off", owner, &off_root)
    };
    let library = open_library();
    let queue = open(&library, true);
    queue.start(&off).unwrap();
    assert_eq!(
        queue.start(&request("lookup-off", owner, &off_root)),
        Err(StoreError::Rejected)
    );
    queue.run_next().unwrap();
    let done = job(&queue, &off.id);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.calls.described, 1);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 0);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );

    let root = inputs.0.join("blocked");
    let mut files = vec![];
    pair(&mut files, ENGLISH, "00.jpg", jpeg(100));
    pair(&mut files, ENGLISH, "01.heic", gps_zero);
    let no_gps = include_bytes!("../../tests/fixtures/no-gps.jpg");
    for index in 2..MAX_BATCH_ENTRIES {
        pair(
            &mut files,
            ENGLISH,
            &format!("{index:02}.jpg"),
            no_gps.to_vec(),
        );
    }
    pair(&mut files, ENGLISH, "zz.jpg", jpeg(101));
    write_folder(&root, &files);
    let import = request("lookup-blocked", owner, &root);
    queue.start(&import).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &import.id);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    assert_eq!(stopped.progress.unwrap().cursor, MAX_BATCH_ENTRIES);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 2);
    let published = || {
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL
         RETURN m.id,m.capture_place,m.current_description_id",
        )
    };
    let before = published();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0][1], "Fixture locality");
    assert_eq!(
        queue.continue_without_capture_places(&import.id, stopped.generation - 1),
        Err(StoreError::Rejected)
    );
    FAULT.set(Some(Fault::CommitReplyLost));
    let resumed = queue
        .continue_without_capture_places(&import.id, stopped.generation)
        .unwrap();
    assert_eq!(resumed.state, State::Queued);
    assert_eq!(resumed.calls, stopped.calls);
    assert_eq!(
        queue.continue_without_capture_places(&import.id, stopped.generation),
        Err(StoreError::Rejected)
    );
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
    drop(queue);
    drop(library);

    let library = open_library();
    let queue = open(&library, true);
    let recovered = job(&queue, &import.id);
    assert_eq!(recovered.state, State::Stopped);
    queue.resume(&import.id, recovered.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, &import.id);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.progress.unwrap().cursor, MAX_BATCH_ENTRIES + 1);
    assert_eq!(done.calls.described, stopped.calls.described + 1);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 2);
    assert_eq!(published(), before);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );

    // If the blocked photo is removed while the job is stopped, the owner
    // can still skip the remaining lookups for the export.
    let removed = request("lookup-removed", owner, &off_root);
    queue.start(&removed).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &removed.id);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    let rows = fixture.query(
        "MATCH (l:AGRLibrary), (w:AGRPlaceWork {job_id:'lookup-removed'})
         MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN l.revision,m.id",
    );
    library
        .remove(&Remove {
            command_id: "remove-blocked-photo".into(),
            library_id: library.library_id.clone(),
            media_id: rows[0][1].as_str().unwrap().into(),
            revision: rows[0][0].as_u64().unwrap(),
        })
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork {job_id:'lookup-removed'}) RETURN count(w)"),
        [[json!(0)]]
    );
    queue
        .continue_without_capture_places(&removed.id, stopped.generation)
        .unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &removed.id).state, State::Done);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 3);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos"]
fn disposable_neo4j_resumes_update_capture_place() {
    use agentic_graph_rag_core::{
        jobs::PlaceBlock,
        update::{self, Playback, VerifiedItem},
        viewer::Kind,
    };
    use std::sync::atomic::{AtomicBool, Ordering};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let root = export(&inputs.0, "seed-account", 3..4);
    let library = Arc::new(fixture.open("app").unwrap());
    let queue = open(&library, true);
    let owner = "update-place@example.invalid";
    queue
        .start(&request("update-place-import", owner, &root))
        .unwrap();
    queue.run_next().unwrap();
    drop(queue);
    drop(library);

    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Codex);
    backend.alias = "fixture-describe".into();
    preferences.put_backend(backend);
    let task = Task::PhotoDescription;
    preferences.assign(task, "fixture-place");
    preferences.set_model(task, task.id(), None);
    preferences.set_effort(task, ai::Effort::Low);
    crate::ai_backends::save(&prefs, &preferences, crate::ai_backends::FileState::Ready).unwrap();
    assert_eq!(crate::ai_backends::load(&prefs).0, preferences);

    static BLOCK: AtomicBool = AtomicBool::new(true);
    let mut library = fixture.open("app").unwrap();
    library.photos = Some(crate::photo_text::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |_| Reply::Answer(json!({"title":"Photo","description":"A synthetic photo."}).to_string()),
    ));
    library.places = Some(Arc::new(crate::local_library::geoapify::Service::scripted(
        prefs,
        |url| {
            assert!(url.contains("lat=-33.5&lon=126.5") || url.contains("lat=0&lon=0"));
            if BLOCK.load(Ordering::SeqCst) {
                return Err(PlaceBlock::Rejected);
            }
            if url.contains("lat=0&lon=0") {
                return Ok(br#"{"results":[]}"#.to_vec());
            }
            Ok(br#"{"results":[{"state":"Fixture region","country":"Fixture country","result_type":"state"}]}"#.to_vec())
        },
    )));
    let library = Arc::new(library);
    let store = Jobs(library.clone());
    let response =
        fixture.query("MATCH (a:AGRAccount {address:'update-place@example.invalid'}) RETURN a.id");
    let account_id = response[0][0].as_str().unwrap().to_owned();
    let viewer = PhotoViewer {
        item: VerifiedItem {
            account_id: account_id.clone(),
            item_id: "capture-place-slide".into(),
            document: 1,
            route: 1,
            kind: Some(Kind::Photo),
        },
        original: OFFSET_JPEG,
        advances: Default::default(),
        downloads: Default::default(),
    };
    let request = Request {
        id: "update-place-foreground".into(),
        account: Account::new(owner).unwrap(),
        payload: Payload::Update {
            account_id,
            start_item: viewer.item.item_id.clone(),
        },
        limit: 10,
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, bytes: Option<&[u8]>| {
        crate::photo_text::describe_slide(&library, &viewer, request, item, bytes)
    };
    let run = |job: &Job| {
        update::run_foreground_describing(
            library.as_ref(),
            &viewer,
            job,
            &Playback::default(),
            Duration::ZERO,
            Some(&describe),
            |_| {},
        )
    };
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&job), jobs::Outcome::Place(PlaceBlock::Rejected));
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 0);
    store
        .interrupt_update(&job, Reason::Place(PlaceBlock::Rejected))
        .unwrap();
    let stopped = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        stopped.checkpoint.as_ref().unwrap().anchor,
        viewer.item.item_id
    );
    assert_eq!(
        stopped.calls.described,
        1,
        "job: {stopped:?}; text tasks: {:?}",
        fixture.query("MATCH (t:AGRTask) RETURN t.category,t.state,t.wait,t.attempts")
    );
    let (retry, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    assert_eq!(run(&retry), jobs::Outcome::Place(PlaceBlock::Rejected));
    store.recover_updates(None).unwrap();
    let recovered = store.job(&job.id).unwrap().unwrap();
    assert_eq!(recovered.reason, stopped.reason);
    assert_eq!(recovered.checkpoint, stopped.checkpoint);
    assert_eq!(recovered.calls.used, stopped.calls.used);
    let merged = fixture.query("MATCH (w:AGRPlaceWork {job_id:'update-place-foreground'}),(m:AGRMedia {id:w.item}) RETURN m.id,m.digest,m.current_description_id");
    assert!(merged[0][1].is_null());
    fixture.query(
        "MATCH (w:AGRPlaceWork {job_id:'update-place-foreground'}),(m:AGRMedia {id:w.item})
        CREATE (keep:AGRMedia) SET keep=m{.*,id:'canonical-place',digest:w.revision,
            current_title_id:null,current_description_id:null,described_input:null}",
    );
    library
        .fixture_merge_viewer_media(merged[0][0].as_str().unwrap(), "canonical-place")
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork {job_id:'update-place-foreground'}) RETURN w.item"),
        [[json!("canonical-place")]]
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id:'canonical-place'}) RETURN m.current_description_id"),
        [[merged[0][2].clone()]]
    );
    let legacy = Request {
        id: "update-place-queued".into(),
        ..request.clone()
    };
    store.add(&legacy).unwrap();
    let queued = store.claim().unwrap().unwrap();
    let run_queued = |claim: &Job| {
        update::run_describing(
            library.as_ref(),
            &viewer,
            claim,
            &Default::default(),
            Some(&describe),
            |_| {},
        )
    };
    assert_eq!(
        run_queued(&queued),
        jobs::Outcome::Place(PlaceBlock::Rejected)
    );
    let queued_stop = store
        .apply(
            &queued.id,
            queued.generation,
            &Event::Interrupt(Reason::Place(PlaceBlock::Rejected)),
        )
        .unwrap();
    assert_eq!(queued_stop.calls.used, 0);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 0);
    BLOCK.store(false, Ordering::SeqCst);
    let (resumed, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    assert_eq!(run(&resumed), jobs::Outcome::Finished);
    assert_eq!(viewer.downloads.load(Ordering::SeqCst), 2);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 1);
    assert_eq!(
        store.job(&job.id).unwrap().unwrap().calls.used,
        stopped.calls.used
    );
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL RETURN m.capture_place"),
        [[json!("Fixture region, Fixture country")]]
    );
    let agentic_graph_rag_core::browse::Located::Found(details) =
        fixture.browse(1).details(None, "canonical-place").unwrap()
    else {
        panic!("broader place remains readable")
    };
    assert_eq!(
        details.capture_place.as_deref(),
        Some("Fixture region, Fixture country")
    );

    store
        .apply(&legacy.id, queued_stop.generation, &Event::Resume)
        .unwrap();
    let queued = store.claim().unwrap().unwrap();
    assert_eq!(run_queued(&queued), jobs::Outcome::Finished);
    assert_eq!(store.job(&legacy.id).unwrap().unwrap().calls.used, 0);

    let changed = PhotoViewer {
        item: viewer.item.clone(),
        original: include_bytes!("../../tests/fixtures/gps-zero.heic"),
        downloads: Default::default(),
        advances: Default::default(),
    };
    let changed_request = Request {
        id: "update-place-changed-rendition".into(),
        ..legacy
    };
    store.add(&changed_request).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let describe_changed =
        |request: &update::Request<'_>, item: &VerifiedItem, bytes: Option<&[u8]>| {
            crate::photo_text::describe_slide(&library, &changed, request, item, bytes)
        };
    assert_eq!(
        update::run_describing(
            library.as_ref(),
            &changed,
            &claimed,
            &Default::default(),
            Some(&describe_changed),
            |_| {}
        ),
        jobs::Outcome::Finished
    );
    assert_eq!(fixture.query("MATCH (m:AGRMedia {id:'canonical-place'}) RETURN m.capture_place,m.capture_place_revision"), [[json!(null),json!(Digest::of(changed.original).to_string())]]);
}
