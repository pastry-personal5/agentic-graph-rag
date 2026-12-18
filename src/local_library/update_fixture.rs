use super::*;
use crate::{
    local_library::{
        FAULT, Jobs,
        import_fixture::{FixtureLibrary, fixture_target},
    },
    takeout_import::{ImportRunner, fixtures},
};
use agentic_graph_rag_core::{
    import::Account,
    jobs::{
        Cancel, JobRunner, JobStore, Outcome, Payload, Request as JobRequest, Selection, State,
    },
    removal::{AllowReimport, RemovalStore, Remove},
};
use std::sync::Arc;

thread_local! {
    static STEP_COMMIT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(None);
}

pub(super) fn before_step_commit() {
    if let Some(hook) = STEP_COMMIT.with(|hook| hook.take()) {
        hook();
    }
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance for the 100,000-item synthetic chain"]
fn disposable_neo4j_measures_update_steps() {
    use agentic_graph_rag_core::jobs::Reason;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    let jobs = Jobs(library.clone());
    let account = "scale";
    fixture.query("CREATE (:AGRAccount {id: 'scale', key: 'scale@example.invalid', address: 'scale@example.invalid', imported: true})");
    for first in (0..100_000).step_by(5_000) {
        let last = first + 4_999;
        fixture.query(&format!(
            "UNWIND range({first}, {last}) AS i
             CREATE (m:AGRMedia {{id: 'scale-' + toString(i), kind: 'photo', filename: 'synthetic', capture_unknown: true}})
             CREATE (:AGRCopy {{key: m.id + ':scale', media_id: m.id, account_id: 'scale', viewer_count: 1}})-[:AGR_COPY_OF]->(m)
             CREATE (:AGRSource {{key: m.id, kind: 'viewer', account_id: 'scale', viewer_item: toString(i),
                                  viewer_head: CASE i WHEN 0 THEN 1 END}})-[:AGR_SOURCE_OF]->(m)"
        ));
    }
    for first in (0..99_999).step_by(5_000) {
        let last = (first + 4_999).min(99_998);
        fixture.query(&format!(
            "UNWIND range({first}, {last}) AS i
             MATCH (a:AGRSource {{key: 'scale-' + toString(i)}}), (b:AGRSource {{key: 'scale-' + toString(i + 1)}})
             CREATE (a)-[:AGR_NEXT]->(b)"
        ));
    }
    let item = |id: &str, route| VerifiedItem {
        account_id: account.into(),
        item_id: id.into(),
        kind: Some(Kind::Photo),
        document: 1,
        route,
    };
    let (middle, successor, beginning) = (item("50000", 1), item("50001", 2), item("0", 3));
    let summary = Summary::default().to_json();
    for item in [&middle, &successor, &beginning] {
        let key = update::source_key(account, &item.item_id);
        fixture.query(&format!(
            "MATCH (s:AGRSource {{key: 'scale-{}'}})-[:AGR_SOURCE_OF]->(m) SET s.key = '{key}', m.summary = '{summary}'",
            item.item_id
        ));
    }
    fixture.query(
        "UNWIND range(1, 100) AS i
         CREATE (a:AGRSource {key: 'pending-a-' + toString(i), account_id: 'scale', kind: 'viewer', viewer_pending: true})
         CREATE (b:AGRSource {key: 'pending-b-' + toString(i), account_id: 'scale', kind: 'viewer'})
         CREATE (a)-[:AGR_NEXT_PENDING {job_id: 'synthetic', step: i, seen_ms: 1}]->(b)",
    );
    jobs.recover_updates(None).unwrap();
    let playback_owner = library.lock_playback().unwrap();
    let (job, _) = jobs
        .begin_update(
            JobRequest {
                id: "scale-update".into(),
                account: Account::new("scale@example.invalid").unwrap(),
                payload: Payload::Update {
                    account_id: account.into(),
                    start_item: middle.item_id.clone(),
                },
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap();
    let claim = job.claim();
    let cancel = Cancel::default();
    let commit = |step, item, previous| {
        library
            .commit(
                &Request {
                    claim: &claim,
                    step,
                    cancel: &cancel,
                },
                PreparedStep {
                    suppression_revision: 0,
                    previous,
                    item,
                    details: Some(Details::default()),
                    image: Image::Unavailable,
                    suppression_only: false,
                },
            )
            .unwrap()
    };
    let first = commit(1, &middle, None);
    let timer = Instant::now();
    let second = commit(2, &successor, Some(&first));
    eprintln!("Middle step in 100,000-item chain: {:?}", timer.elapsed());
    let (locked, at_commit) = mpsc::sync_channel(0);
    let (release, released) = mpsc::sync_channel(0);
    let (stopping, stop_started) = mpsc::sync_channel(0);
    let (stopped, stop_result) = mpsc::channel();
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            STEP_COMMIT.with(|hook| {
                hook.replace(Some(Box::new(move || {
                    locked.send(()).unwrap();
                    released.recv_timeout(Duration::from_secs(5)).unwrap();
                })));
            });
            let timer = Instant::now();
            let saved = commit(3, &beginning, Some(&second));
            (saved, timer.elapsed())
        });
        at_commit.recv_timeout(Duration::from_secs(10)).unwrap();
        let jobs = &jobs;
        let job = &job;
        scope.spawn(move || {
            let timer = Instant::now();
            stopping.send(()).unwrap();
            let deadline = timer + Duration::from_secs(5);
            loop {
                match jobs.interrupt_update(job, Reason::Owner) {
                    Ok(()) => break,
                    Err(Failure::Busy) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(error) => panic!("could not stop foreground session: {}", error.code()),
                }
            }
            stopped
                .send((jobs.job(&job.id).unwrap(), timer.elapsed()))
                .unwrap();
        });
        stop_started.recv_timeout(Duration::from_secs(2)).unwrap();
        let premature_stop = stop_result.recv_timeout(Duration::from_millis(30));
        release.send(()).unwrap();
        assert!(matches!(
            premature_stop,
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        let (saved, elapsed) = writer.join().unwrap();
        let (stopped, stop_time) = stop_result.recv_timeout(Duration::from_secs(5)).unwrap();
        let stopped = stopped.unwrap();
        assert_eq!(stopped.state, State::Stopped);
        assert_eq!(stopped.checkpoint.as_deref(), Some(&saved));
        eprintln!("Step with 100 pending links (includes 30 ms test hold): {elapsed:?}");
        eprintln!("Stop waiting on step commit (includes 30 ms test hold): {stop_time:?}");
    });
    let pending = || {
        fixture.query(
        "MATCH (a:AGRAccount {id: 'scale'}) OPTIONAL MATCH (:AGRSource {account_id: 'scale'})-[p:AGR_NEXT_PENDING]->()
         RETURN a.pending_after IS NOT NULL, count(p)",
    )
    };
    assert_eq!(pending(), [[json!(true), json!(86)]]);
    drop(playback_owner);
    let reopened = Arc::new(fixture.open("app").unwrap());
    let _owner = reopened.lock_playback().unwrap();
    save_order_steps(
        &reopened,
        "scale-continuation",
        "scale",
        "scale@example.invalid",
        &["scale-new-start"],
    );
    assert_eq!(pending(), [[json!(true), json!(70)]]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_updates_the_library() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    let jobs = Jobs(library.clone());
    fixture.query("CREATE (:AGRAccount {id: 'a', key: 'fixture@example.invalid', address: 'fixture@example.invalid', imported: true})");
    let queued = jobs
        .add(&JobRequest {
            id: "update".into(),
            account: Account::new("fixture@example.invalid").unwrap(),
            payload: Payload::Update {
                account_id: "a".into(),
                start_item: "item-a".into(),
            },
            limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
    let job = jobs.claim().unwrap().unwrap();
    assert_eq!(job.id, queued.id);
    library.require_import(&job, "a").unwrap();
    assert_eq!(
        library.require_import(&job, "other"),
        Err(UpdateReason::ImportIncomplete.into())
    );
    let claim = job.claim();
    let cancel = Cancel::default();
    let item = |id: &str| VerifiedItem {
        account_id: "a".into(),
        item_id: id.into(),
        kind: Some(Kind::Photo),
        document: 1,
        route: 1,
    };
    let a = item("item-a");
    let b = item("item-b");
    let request = |step| Request {
        claim: &claim,
        step,
        cancel: &cancel,
    };
    let first = || PreparedStep {
        suppression_revision: 0,
        previous: None,
        item: &a,
        details: Some(Details {
            filename: Some("image.webp".into()),
            dimensions: Some((1, 1)),
            instant_ms: Some(60_000),
            ..Details::default()
        }),
        image: Image::Bytes(include_bytes!("../../tests/fixtures/pixel.webp").to_vec()),
        suppression_only: false,
    };
    FAULT.set(Some(Fault::CommitReplyLost));
    let one = library.commit(&request(1), first()).unwrap();
    assert_eq!((one.added, one.matched, one.failed), (1, 0, 0));
    assert!(!library.needs_image(&a, None).unwrap());
    let browse = fixture.browse(42);
    let preview = browse.viewer_preview("a", &a.item_id).unwrap().unwrap();
    assert!(preview.thumbnail.is_some());
    assert!(
        browse
            .viewer_preview("other", &a.item_id)
            .unwrap()
            .is_none()
    );
    assert_eq!(library.commit(&request(1), first()), Ok(one.clone()));
    assert_eq!(
        library.commit(&request(2), first()),
        Err(UpdateReason::RepeatedItem.into())
    );
    let two = library
        .commit(
            &request(2),
            PreparedStep {
                suppression_revision: 0,
                previous: Some(&one),
                item: &b,
                details: None,
                image: Image::Unavailable,
                suppression_only: false,
            },
        )
        .unwrap();
    assert_eq!((two.added, two.matched, two.failed), (2, 0, 1));
    assert_eq!(fixture.query(
        "MATCH (a:AGRSource)-[:AGR_NEXT]->(b:AGRSource) RETURN a.viewer_item, b.viewer_item, a.viewer_head IS NOT NULL"
    ), [vec![json!("item-a"), json!("item-b"), json!(true)]]);
    FAULT.set(Some(Fault::CommitReplyLost));
    library.finish(&request(3), &two).unwrap();
    assert_eq!(jobs.job("update").unwrap().unwrap().state, State::Done);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN count(m), count(m.digest), count(m.thumbnail)"),
        [[json!(2), json!(0), json!(1)]]
    );
    reuse_viewer_during_import(&fixture, &library);

    let following = jobs
        .add(&JobRequest {
            id: "following".into(),
            account: job.account.clone(),
            payload: Payload::Update {
                account_id: "a".into(),
                start_item: "item-b".into(),
            },
            limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
    let claimed = jobs.claim().unwrap().unwrap();
    assert_eq!(claimed.id, following.id);
    let claim = claimed.claim();
    let request = |step| Request {
        claim: &claim,
        step,
        cancel: &cancel,
    };
    let c = item("item-c");
    let commit = |step, item, previous| {
        library
            .commit(
                &request(step),
                PreparedStep {
                    suppression_revision: 0,
                    item,
                    previous,
                    details: Some(Details::default()),
                    image: Image::Unavailable,
                    suppression_only: false,
                },
            )
            .unwrap()
    };
    let one = commit(1, &b, None);
    let two = commit(2, &c, Some(&one));
    let three = commit(3, &a, Some(&two));
    assert_eq!(
        fixture.query("MATCH (a)-[:AGR_NEXT_PENDING]->(b) RETURN a.viewer_item, b.viewer_item"),
        [[json!("item-c"), json!("item-a")]]
    );
    library.finish(&request(4), &three).unwrap();
    assert_eq!(
        fixture.query(
            "MATCH (a)-[:AGR_NEXT]->(b) RETURN a.viewer_item, b.viewer_item ORDER BY a.viewer_item"
        ),
        [
            [json!("item-b"), json!("item-c")],
            [json!("item-c"), json!("item-a")]
        ]
    );
    assert_eq!(
        fixture.query("MATCH ()-[p:AGR_NEXT_PENDING]->() RETURN count(p)"),
        [[json!(0)]]
    );

    let start = |name: &str, id: &str| {
        jobs.add(&JobRequest {
            id: name.into(),
            account: job.account.clone(),
            payload: Payload::Update {
                account_id: "a".into(),
                start_item: id.into(),
            },
            limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
        jobs.claim().unwrap().unwrap().claim()
    };
    let claim = start("with-removal", "item-b");
    let request = |step| Request {
        claim: &claim,
        step,
        cancel: &cancel,
    };
    let prepared = |item, previous, suppression_revision| PreparedStep {
        item,
        previous,
        suppression_revision,
        details: None,
        image: Image::Unavailable,
        suppression_only: false,
    };
    let first = library.commit(&request(1), prepared(&b, None, 0)).unwrap();
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    let c_id = fixture
        .query("MATCH (:AGRSource {viewer_item: 'item-c'})-[:AGR_SOURCE_OF]->(m) RETURN m.id")[0]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    let removal = library
        .remove(&Remove {
            command_id: "remove-in-update".into(),
            library_id: library.library_id.clone(),
            media_id: c_id.clone(),
            revision,
        })
        .unwrap();
    let suppressed = library
        .commit(&request(2), prepared(&c, Some(&first), 0))
        .unwrap();
    assert_eq!(
        (suppressed.suppressed, suppressed.occurrence.as_deref()),
        (1, None)
    );
    let after_gap = library
        .commit(&request(3), prepared(&a, Some(&suppressed), 1))
        .unwrap();
    library.finish(&request(4), &after_gap).unwrap();
    assert_eq!(
        fixture.query("MATCH ()-[p:AGR_NEXT|AGR_NEXT_PENDING]->() RETURN count(p)"),
        [[json!(0)]]
    );
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-in-update".into(),
            library_id: library.library_id.clone(),
            group_id: removal.group_id,
        })
        .unwrap();
    let claim = start("run-after-allow", "item-c");
    let request = Request {
        claim: &claim,
        step: 1,
        cancel: &cancel,
    };
    assert_eq!(
        library.commit(&request, prepared(&c, None, 1)),
        Err(Stop::SuppressionChanged)
    );
    assert_eq!(
        library
            .commit(&request, prepared(&c, None, 2))
            .unwrap()
            .added,
        1
    );
    assert_ne!(
        fixture
            .query("MATCH (:AGRSource {viewer_item: 'item-c'})-[:AGR_SOURCE_OF]->(m) RETURN m.id"),
        [[json!(c_id)]]
    );
    browse_viewer_order(&fixture, &library);
    drive_update_through_queue(&fixture, &library);
    saves_a_stored_photo_through_the_foreground_port(&fixture, &library);
    recovers_when_desktop_worker_closes(&fixture, &library);
    places_viewer_metadata_on_the_capture_timeline(&fixture, &library);
    reconciles_a_qualified_id_during_reimport(&fixture, &library);
    preserves_verified_order_on_interrupted_playback(&fixture, &library);
    suppresses_marked_viewer_slides(&fixture, &library);
    relinks_survivors_after_removal(&fixture, &library);
}

fn save_order_steps(
    library: &Arc<Writable>,
    id: &str,
    account: &str,
    address: &str,
    items: &[&str],
) -> Job {
    let jobs = Jobs(library.clone());
    let (job, _) = jobs
        .begin_update(
            JobRequest {
                id: id.into(),
                account: Account::new(address).unwrap(),
                payload: Payload::Update {
                    account_id: account.into(),
                    start_item: items[0].into(),
                },
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap();
    let claim = job.claim();
    let cancel = Cancel::default();
    let mut saved = None;
    for (index, item_id) in items.iter().enumerate() {
        let step = index as u64 + 1;
        saved = Some(
            library
                .commit(
                    &Request {
                        claim: &claim,
                        step,
                        cancel: &cancel,
                    },
                    PreparedStep {
                        suppression_revision: library.suppression_revision().unwrap(),
                        previous: saved.as_ref(),
                        item: &VerifiedItem {
                            account_id: account.into(),
                            item_id: (*item_id).into(),
                            kind: Some(Kind::Video),
                            document: 1,
                            route: step,
                        },
                        details: Some(Details::default()),
                        image: Image::Unavailable,
                        suppression_only: false,
                    },
                )
                .unwrap(),
        );
    }
    jobs.job(&job.id).unwrap().unwrap()
}

fn preserves_verified_order_on_interrupted_playback(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use agentic_graph_rag_core::{
        jobs::Reason,
        update::{Next, Operation, Playback, Reply, ViewerPort},
    };
    use std::time::Duration;
    let _owner = library.lock_playback().unwrap();
    let jobs = Jobs(library.clone());
    let scan = |id: &str, items: &[&str]| {
        save_order_steps(library, id, "a", "fixture@example.invalid", items)
    };
    let pause_scan = |id, items: &[&str]| {
        let job = scan(id, items);
        jobs.interrupt_update(&job, Reason::Owner).unwrap();
    };
    let active = || {
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})-[:AGR_NEXT]->(t)
         WHERE s.viewer_item STARTS WITH 'order-'
         RETURN s.viewer_item, t.viewer_item ORDER BY s.viewer_item",
        )
    };
    let edges = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(left, right)| {
                vec![
                    json!(format!("order-{left}")),
                    json!(format!("order-{right}")),
                ]
            })
            .collect::<Vec<_>>()
    };
    pause_scan(
        "order-initial",
        &["order-a", "order-b", "order-c", "order-d", "order-e"],
    );
    pause_scan("order-insert", &["order-a", "order-x", "order-b"]);
    assert_eq!(
        active(),
        edges(&[("a", "x"), ("b", "c"), ("c", "d"), ("d", "e"), ("x", "b")])
    );
    pause_scan("order-move", &["order-b", "order-d"]);
    assert_eq!(
        active(),
        edges(&[("a", "x"), ("b", "d"), ("d", "e"), ("x", "b")])
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'order-c'})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN count(m)"
        ),
        [[json!(1)]]
    );
    let order = || {
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})-[r:AGR_NEXT|AGR_NEXT_PENDING|AGR_NEXT_PAST]->(t)
         WHERE s.viewer_item STARTS WITH 'order-'
         RETURN s.viewer_item, t.viewer_item, type(r), properties(r)
         ORDER BY s.viewer_item, t.viewer_item, type(r)",
        )
    };
    let before = order();
    let current = VerifiedItem {
        account_id: "a".into(),
        item_id: "order-b".into(),
        kind: Some(Kind::Video),
        document: 1,
        route: 1,
    };
    for (id, next, reason) in [
        (
            "order-inconclusive",
            Err(UpdateReason::ViewerUnavailable.into()),
            UpdateReason::ViewerUnavailable,
        ),
        (
            "order-manual-jump",
            Ok(Reply::Next(Next::Item(VerifiedItem {
                item_id: "order-e".into(),
                route: 3,
                ..current.clone()
            }))),
            UpdateReason::ViewerMoved,
        ),
        (
            "order-wraparound",
            Ok(Reply::Next(Next::Item(VerifiedItem {
                route: 2,
                ..current.clone()
            }))),
            UpdateReason::RepeatedItem,
        ),
    ] {
        let job = scan(id, &["order-b"]);
        let port = ViewerPort::default();
        let viewer = port.attach();
        std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                update::run_foreground(
                    library.as_ref(),
                    &port,
                    &job,
                    &Playback::default(),
                    Duration::ZERO,
                    |_| {},
                )
            });
            let timeout = Duration::from_secs(5);
            let call = viewer.recv_timeout(timeout).unwrap();
            assert!(
                matches!(&call.operation, Operation::Current { item, .. } if item == "order-b")
            );
            call.finish(Ok(Reply::Item(current.clone())));
            let call = viewer.recv_timeout(timeout).unwrap();
            assert!(matches!(&call.operation, Operation::Verify(item) if item == &current));
            call.finish(Ok(Reply::Item(current.clone())));
            let call = viewer.recv_timeout(timeout).unwrap();
            assert!(matches!(&call.operation, Operation::Next(item) if item == &current));
            call.finish(next);
            assert_eq!(run.join().unwrap(), Outcome::UpdateInterrupted(reason));
        });
        jobs.interrupt_update(&job, Reason::Update(reason)).unwrap();
        assert_eq!(order(), before);
    }
    let job = scan("order-verified-end", &["order-b"]);
    let request = Request {
        claim: &job.claim(),
        step: 2,
        cancel: &Cancel::default(),
    };
    let saved = job.checkpoint.as_deref().unwrap();
    let busy = library.lock_files().unwrap();
    assert_eq!(
        library.finish(&request, saved),
        Err(UpdateReason::LibraryBusy.into())
    );
    assert_eq!(order(), before);
    drop(busy);
    library.finish(&request, saved).unwrap();
    assert_eq!(active(), edges(&[("a", "x"), ("d", "e"), ("x", "b")]));
}

fn reconciles_a_qualified_id_during_reimport(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    let account = Account::new("fixture@example.invalid").unwrap();
    let jobs = Jobs(library.clone());
    let export = fixtures::TempDirectory::new();
    let mut files = vec![];
    let original = fixtures::jpeg(901);
    fixtures::pair(
        &mut files,
        fixtures::ENGLISH,
        "qualified.jpg",
        original.clone(),
    );
    fixtures::pair(
        &mut files,
        fixtures::ENGLISH,
        "qualified-alias.jpg",
        original.clone(),
    );
    fixtures::pair(
        &mut files,
        fixtures::ENGLISH,
        "qualified-conflict.jpg",
        fixtures::jpeg(902),
    );
    for (name, id) in [
        ("qualified.jpg", "fixture-qualified-id"),
        ("qualified-alias.jpg", "fixture-qualified-alias"),
    ] {
        let path = format!("{}/{name}.supplemental-metadata.json", fixtures::ENGLISH);
        let (_, bytes) = files.iter_mut().find(|(entry, _)| entry == &path).unwrap();
        *bytes = fixtures::sidecar(
            name,
            1_777_863_600,
            &format!(r#","url":"https://photos.google.com/photo/{id}""#),
        );
    }
    fixtures::write_folder(&export.0, &files);
    let cancel = Cancel::default();
    let import = |id: &str| {
        let queued = jobs
            .add(&JobRequest {
                id: id.into(),
                account: account.clone(),
                payload: Payload::import(Selection::Folder(
                    export.0.to_string_lossy().into_owned(),
                )),
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            })
            .unwrap();
        let job = jobs.claim().unwrap().unwrap();
        assert_eq!(job.id, queued.id);
        assert_eq!(
            ImportRunner(library.clone()).run(&job, &cancel, &|_, _| {}),
            Outcome::Finished
        );
    };
    import("qualified-initial");
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {kind: 'takeout', account_id: 'a'})
             WHERE s.viewer_item STARTS WITH 'fixture-qualified-'
             RETURN s.viewer_item ORDER BY s.viewer_item"
        ),
        [
            [json!("fixture-qualified-alias")],
            [json!("fixture-qualified-id")]
        ]
    );
    fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', title: 'qualified.jpg'})
         REMOVE s.viewer_item, s.title, s.match_utc, s.match_local",
    );

    let owner = library.lock_playback().unwrap();
    let update = |id: &str, item_id: &str, details| {
        let item = VerifiedItem {
            account_id: "a".into(),
            item_id: item_id.into(),
            kind: Some(Kind::Photo),
            document: 1,
            route: 1,
        };
        let (job, _) = jobs
            .begin_update(
                JobRequest {
                    id: id.into(),
                    account: account.clone(),
                    payload: Payload::Update {
                        account_id: "a".into(),
                        start_item: item_id.into(),
                    },
                    limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
                },
                None,
                15,
            )
            .unwrap();
        let claim = job.claim();
        let request = |step| Request {
            claim: &claim,
            step,
            cancel: &cancel,
        };
        let saved = library
            .commit(
                &request(1),
                PreparedStep {
                    suppression_revision: library.suppression_revision().unwrap(),
                    previous: None,
                    item: &item,
                    details,
                    image: Image::StoredPhoto(original.clone().into()),
                    suppression_only: false,
                },
            )
            .unwrap();
        library.finish(&request(2), &saved).unwrap();
        saved
    };
    let fallback = Details {
        local_time: Some("2026-05-04T12:07:00".into()),
        ..Details::default()
    };
    let first = update("qualified-viewer", "fixture-qualified-id", Some(fallback));
    assert_eq!(first.added, 1);
    let bindings = || {
        fixture.query(
            "MATCH (s:AGRSource {viewer_item: 'fixture-qualified-id'})-[:AGR_SOURCE_OF]->(m)
         RETURN s.kind, m.id, m.digest ORDER BY s.kind, m.id",
        )
    };
    let before = fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', account_id: 'a'})-[:AGR_SOURCE_OF]->(m)
         WHERE s.path ENDS WITH '/qualified.jpg'
         RETURN s.kind, m.id, m.digest",
    );
    assert_eq!(before.len(), 1);
    assert_ne!(before[0][1], bindings()[0][1]);
    drop(owner);
    let counts = || {
        fixture.query("MATCH (m:AGRMedia) RETURN count(m), sum(COUNT { (m)<-[:AGR_SOURCE_OF]-(:AGRSource {kind: 'takeout'}) })")
    };
    let before_counts = counts();
    import("qualified-reimport");
    assert_eq!(
        bindings(),
        [
            before[0].clone(),
            vec![json!("viewer"), before[0][1].clone(), before[0][2].clone()]
        ]
    );
    let after_counts = counts();
    assert_eq!(
        after_counts[0][0].as_u64(),
        before_counts[0][0].as_u64().map(|n| n - 1)
    );
    assert_eq!(after_counts[0][1], before_counts[0][1]);
    assert_eq!(fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', viewer_item: 'fixture-qualified-id'})-[:AGR_SOURCE_OF]->(m)
         RETURN s.title, s.match_utc IS NOT NULL, m.local_time,
                m.viewer_local IS NOT NULL"
    ), [[json!("qualified.jpg"), json!(true), json!("2026-05-04T12:07:00"), json!(true)]]);

    fixture.query(
        "MATCH (account:AGRAccount {key: 'second@example.invalid'}), (s:AGRSource {kind: 'takeout'})
         WHERE s.account_id = account.id
         SET s.viewer_item = 'fixture-qualified-alias'",
    );
    let owner = library.lock_playback().unwrap();
    let alias = update("qualified-alias-viewer", "fixture-qualified-alias", None);
    assert_eq!((alias.added, alias.matched), (0, 1));
    drop(owner);
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {kind: 'viewer', account_id: 'a'})-[:AGR_SOURCE_OF]->(m)
         WHERE s.viewer_item IN ['fixture-qualified-id', 'fixture-qualified-alias']
         RETURN count(s), count(DISTINCT m)"
        ),
        [[json!(2), json!(1)]]
    );

    fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', title: 'qualified-conflict.jpg'})
         SET s.viewer_item = 'fixture-qualified-id'",
    );
    let conflicts = bindings();
    let same_counts = counts();
    import("qualified-conflicting-reimport");
    assert_eq!(bindings(), conflicts);
    assert_eq!(counts(), same_counts);
    assert_eq!(
        fixture.query(
            "MATCH (run:AGRImport {request_id: 'qualified-conflicting-reimport'})
         MATCH (i:AGRIssue {import_id: run.id, code: 'ambiguous_media'})
         WHERE i.locator CONTAINS 'qualified-conflict.jpg'
         RETURN count(DISTINCT run), count(i)"
        ),
        [[json!(1), json!(1)]]
    );
    fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', account_id: 'a'})
         WHERE s.title IN ['qualified-alias.jpg', 'qualified-conflict.jpg']
         SET s.viewer_item = 'fixture-qualified-ambiguous'",
    );
    let _owner = library.lock_playback().unwrap();
    let ambiguous = update(
        "qualified-ambiguous-viewer",
        "fixture-qualified-ambiguous",
        None,
    );
    assert_eq!((ambiguous.added, ambiguous.matched), (1, 0));
    let issues = library
        .viewer_issues("qualified-ambiguous-viewer", false, None, 48)
        .unwrap();
    assert_eq!(
        issues
            .iter()
            .map(|issue| issue.code.as_str())
            .collect::<Vec<_>>(),
        ["ambiguous_media"]
    );
}

fn places_viewer_metadata_on_the_capture_timeline(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use agentic_graph_rag_core::{
        browse::Located,
        import::{Origin, Place},
    };

    let jobs = Jobs(library.clone());
    let account = Account::new("fixture@example.invalid").unwrap();
    let item = |name: &str, kind, route| VerifiedItem {
        account_id: "a".into(),
        item_id: name.into(),
        kind: Some(kind),
        document: 1,
        route,
    };
    let photo = item("metadata-photo", Kind::Photo, 1);
    let video = item("metadata-video", Kind::Video, 2);
    let observation_missing = item("metadata-unreadable", Kind::Video, 3);
    let start = |name: &str, item: &VerifiedItem| {
        jobs.begin_update(
            JobRequest {
                id: name.into(),
                account: account.clone(),
                payload: Payload::Update {
                    account_id: item.account_id.clone(),
                    start_item: item.item_id.clone(),
                },
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap()
        .0
    };
    let cancel = Cancel::default();
    let revision = library.suppression_revision().unwrap();
    let save = |claim: &_, previous: Option<&UpdateCheckpoint>, item, details, image| {
        library
            .commit(
                &Request {
                    claim,
                    step: previous.map_or(1, |saved| saved.step + 1),
                    cancel: &cancel,
                },
                PreparedStep {
                    suppression_revision: revision,
                    previous,
                    item,
                    details,
                    image,
                    suppression_only: false,
                },
            )
            .unwrap()
    };
    let owner = library.lock_playback().unwrap();
    let job = start("metadata-update", &photo);
    let claim = job.claim();
    let instant = 1_777_863_600_000;
    let original = fixtures::jpeg(318);
    let place = Place::new(-33.5, 126.5, None);
    let first = save(
        &claim,
        None,
        &photo,
        Some(Details {
            filename: Some("metadata.jpg".into()),
            dimensions: Some((32, 64)),
            instant_ms: Some(instant),
            caption: Some("Synthetic viewer caption".into()),
            place,
            ..Details::default()
        }),
        Image::StoredPhoto(original.clone().into()),
    );
    let local_details = |time: &str| {
        Some(Details {
            local_time: Some(time.into()),
            ..Details::default()
        })
    };
    let second = save(
        &claim,
        Some(&first),
        &video,
        local_details("2026-05-04T12:00:00"),
        Image::Unavailable,
    );
    let third = save(
        &claim,
        Some(&second),
        &observation_missing,
        None,
        Image::Unavailable,
    );
    library
        .finish(
            &Request {
                claim: &claim,
                step: 4,
                cancel: &cancel,
            },
            &third,
        )
        .unwrap();

    let browse = fixture.browse(76);
    let preview = |item: &VerifiedItem| browse.viewer_preview("a", &item.item_id).unwrap().unwrap();
    let photo_id = preview(&photo).media_id().to_owned();
    let video_id = preview(&video).media_id().to_owned();
    let details = |id: &str| match browse.details(Some("a"), id).unwrap() {
        Located::Found(details) => details,
        other => panic!("missing Browse details: {other:?}"),
    };
    let shown = details(&photo_id);
    assert_eq!(shown.row.position.instant_ms, Some(instant));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    assert_eq!(shown.caption.as_deref(), Some("Synthetic viewer caption"));
    assert_eq!(shown.location, place);
    assert!(shown.location_from_viewer);
    let thumbnail = shown.row.thumbnail.unwrap();
    assert!(thumbnail.bytes <= crate::takeout_import::media::THUMBNAIL_BYTES as u64);
    let shown = details(&video_id);
    assert_eq!(shown.row.position.instant_ms, None);
    assert_eq!(shown.row.local_time.as_deref(), Some("2026-05-04T12:00:00"));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    assert_eq!(shown.row.kind, "video");
    assert!(shown.row.thumbnail.is_none());
    for (id, expected) in [(&photo_id, Some(instant)), (&video_id, None)] {
        let Located::Found(page) = browse.around(Some("a"), id).unwrap() else {
            panic!("missing capture page for {id}");
        };
        assert_eq!(
            page.rows
                .iter()
                .find(|row| row.media_id() == id)
                .unwrap()
                .position
                .instant_ms,
            expected
        );
        assert!(
            page.rows
                .windows(2)
                .all(|pair| pair[0].position > pair[1].position)
        );
    }
    let missing = preview(&observation_missing);
    assert_eq!(missing.filename, "Google Photos item");
    assert!(missing.thumbnail.is_none());
    let issues = library.viewer_issues(&job.id, true, None, 48).unwrap();
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "image_unavailable" && issue.item.media_id() == video_id)
    );
    assert!(issues.iter().any(
        |issue| issue.code == "item_unreadable" && issue.item.media_id() == missing.media_id()
    ));

    let revise = |name, item, revised| {
        let corrected = start(name, item);
        let claim = corrected.claim();
        let saved = save(&claim, None, item, revised, Image::Retained);
        library
            .finish(
                &Request {
                    claim: &claim,
                    step: 2,
                    cancel: &cancel,
                },
                &saved,
            )
            .unwrap();
    };
    revise(
        "metadata-partial",
        &video,
        Some(Details {
            caption: Some("Synthetic video caption".into()),
            ..Details::default()
        }),
    );
    assert_eq!(
        details(&video_id).row.local_time.as_deref(),
        Some("2026-05-04T12:00:00")
    );
    revise(
        "metadata-correction",
        &video,
        local_details("2026-05-04T12:07:00"),
    );
    let shown = details(&video_id);
    assert_eq!(shown.row.local_time.as_deref(), Some("2026-05-04T12:07:00"));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    revise(
        "metadata-photo-partial",
        &photo,
        Some(Details {
            caption: Some("A later caption without a time".into()),
            ..Details::default()
        }),
    );
    let shown = details(&photo_id);
    assert_eq!(shown.row.position.instant_ms, Some(instant));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    assert_eq!(
        fixture.query(&format!(
            "MATCH (:AGRMedia {{id: '{photo_id}'}})<-[:AGR_COPY_OF]-(copy)
             RETURN copy.capture_ms, copy.capture_unknown"
        )),
        [[json!(instant), Value::Null]],
    );
    drop(owner);

    let export = fixtures::TempDirectory::new();
    let imported_seconds = instant / 1_000 + 42;
    let files = vec![
        (format!("{}/metadata(1).jpg", fixtures::ENGLISH), original),
        (
            format!(
                "{}/metadata.jpg.supplemental-metadata(1).json",
                fixtures::ENGLISH
            ),
            fixtures::sidecar(
                "metadata.jpg",
                imported_seconds,
                r#","description":"Synthetic Takeout caption""#,
            ),
        ),
    ];
    fixtures::write_folder(&export.0, &files);
    let import = jobs
        .add(&JobRequest {
            id: "metadata-takeout".into(),
            account,
            payload: Payload::import(Selection::Folder(export.0.to_string_lossy().into_owned())),
            limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
    let claimed = jobs.claim().unwrap().unwrap();
    assert_eq!(claimed.id, import.id);
    assert_eq!(
        ImportRunner(library.clone()).run(&claimed, &cancel, &|_, _| {}),
        Outcome::Finished
    );
    assert_eq!(preview(&photo).media_id(), photo_id);
    let shown = details(&photo_id);
    assert_eq!(
        shown.row.position.instant_ms,
        Some(imported_seconds * 1_000)
    );
    assert_eq!(shown.capture_origin, Some(Origin::Sidecar));
    assert_eq!(shown.caption.as_deref(), Some("Synthetic Takeout caption"));
    assert_eq!(shown.row.thumbnail, Some(thumbnail));
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'metadata-photo'})<-[:AGR_OBSERVED_IN]-(o:AGRObservation {origin: 'viewer'})
             RETURN o.instant_ms, o.caption ORDER BY o.instant_ms"
        ),
        [
            [json!(instant), json!("Synthetic viewer caption")],
            [Value::Null, json!("A later caption without a time")],
        ],
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{photo_id}'}})<-[:AGR_COPY_OF]-(copy)
             RETURN copy.capture_ms, copy.capture_unknown"
        )),
        [[json!(imported_seconds * 1_000), Value::Null]],
    );
}

fn saves_a_stored_photo_through_the_foreground_port(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use agentic_graph_rag_core::update::{Next, Operation, Playback, Reply, ViewerPort};
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    let jobs = Jobs(library.clone());
    let legacy_id = "legacy-active";
    jobs.add(&JobRequest {
        id: legacy_id.into(),
        account: Account::new("fixture@example.invalid").unwrap(),
        payload: Payload::Update {
            account_id: "a".into(),
            start_item: "item-a".into(),
        },
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
    })
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    assert_eq!(claim.job_id, legacy_id);
    library
        .commit(
            &Request {
                claim: &claim,
                step: 1,
                cancel: &Cancel::default(),
            },
            PreparedStep {
                suppression_revision: library.suppression_revision().unwrap(),
                previous: None,
                item: &VerifiedItem {
                    account_id: "a".into(),
                    item_id: "item-a".into(),
                    kind: Some(Kind::Photo),
                    document: 1,
                    route: 1,
                },
                details: None,
                image: Image::Retained,
                suppression_only: false,
            },
        )
        .unwrap();
    let legacy = jobs.job(legacy_id).unwrap().unwrap();
    let finished = jobs.job("update").unwrap().unwrap();
    let receipts = || {
        fixture.query(
            "MATCH (r:AGRReceipt) WHERE r.key STARTS WITH 'update:legacy-active:'
             RETURN properties(r) ORDER BY r.key",
        )
    };
    let legacy_receipts = receipts();
    assert_eq!(legacy_receipts.len(), 1);
    let owner = library.lock_playback().unwrap();
    assert_eq!(jobs.recover_updates(None), Err(Failure::Busy));
    assert_eq!(jobs.job(legacy_id).unwrap(), Some(legacy.clone()));
    drop(owner);

    jobs.recover_updates(None).unwrap();
    let stopped = jobs.job(legacy_id).unwrap().unwrap();
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(
        stopped.reason,
        Some(agentic_graph_rag_core::jobs::Reason::AppClosed)
    );
    assert_eq!(stopped.generation, legacy.generation + 1);
    assert_eq!(stopped.account, legacy.account);
    assert_eq!(stopped.payload, legacy.payload);
    assert_eq!(stopped.checkpoint, legacy.checkpoint);
    assert_eq!(receipts(), legacy_receipts);
    assert_eq!(
        fixture.query(
            "MATCH (j:AGRUpdateSession {id: 'legacy-active'}) RETURN j:AGRJob, j.interval_seconds"
        ),
        [[json!(false), json!(15)]]
    );
    jobs.recover_updates(None).unwrap();
    assert_eq!(jobs.job(legacy_id).unwrap(), Some(stopped));
    assert_eq!(jobs.job("update").unwrap(), Some(finished));
    assert_eq!(receipts(), legacy_receipts);

    let owner = library.lock_playback().unwrap();
    let item = VerifiedItem {
        account_id: "a".into(),
        item_id: "foreground-photo".into(),
        kind: Some(Kind::Photo),
        document: 2,
        route: 1,
    };
    let retained = VerifiedItem {
        item_id: "item-a".into(),
        route: 2,
        ..item.clone()
    };
    assert!(!library.needs_image(&retained, None).unwrap());
    let request = JobRequest {
        id: "foreground-stored".into(),
        account: Account::new("fixture@example.invalid").unwrap(),
        payload: Payload::Update {
            account_id: item.account_id.clone(),
            start_item: item.item_id.clone(),
        },
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
    };
    let (mut job, seconds) = jobs.begin_update(request.clone(), None, 24).unwrap();
    assert_eq!(seconds, 24);
    let bytes = fixtures::jpeg(81);
    let digest = Digest::of(&bytes);
    let mut large = fixtures::jpeg(82);
    large.resize(17 * 1024 * 1024, 0);
    let large_digest = Digest::of(&large);
    let port = ViewerPort::default();
    let viewer = port.attach();
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Attempt {
        InvalidPhoto,
        StorageFailure,
        LibraryFailure,
        Finish,
    }
    let run_session = |job: &Job, attempt: Attempt| {
        let reject_photo = attempt == Attempt::InvalidPhoto;
        let playback = Playback::default();
        let timeout = Duration::from_secs(5);
        let (committing, at_commit) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let (reported, receipt) = mpsc::channel();
        std::thread::scope(|scope| {
            let controls = &playback;
            let view_port = &port;
            let run = scope.spawn(move || {
                if reject_photo {
                    FAULT.set(Some(Fault::CommitReplyLost));
                    STEP_COMMIT.with(|hook| {
                        hook.replace(Some(Box::new(move || {
                            committing.send(()).unwrap();
                            released.recv_timeout(timeout).unwrap();
                        })));
                    });
                } else if attempt == Attempt::LibraryFailure {
                    FAULT.set(Some(Fault::BeforeCommit));
                }
                let result = update::run_foreground(
                    library.as_ref(),
                    view_port,
                    job,
                    controls,
                    Duration::ZERO,
                    |step| reported.send(step.step).unwrap(),
                );
                assert!(FAULT.get().is_none());
                result
            });
            let mut downloaded_start = false;
            let mut stop_after_download = false;
            loop {
                let call = viewer.recv_timeout(timeout).unwrap();
                let reply = match &call.operation {
                    Operation::Current {
                        account,
                        item: target,
                    } if account == &item.account_id && target == &item.item_id => {
                        Reply::Item(item.clone())
                    }
                    Operation::Verify(expected) if expected == &item || expected == &retained => {
                        if downloaded_start {
                            assert_eq!(expected, &item);
                            downloaded_start = false;
                            call.finish(Ok(Reply::Item(item.clone())));
                            at_commit.recv_timeout(timeout).unwrap();
                            playback.pause();
                            assert_eq!(playback.status(), "pausing");
                            release.send(()).unwrap();
                            assert_eq!(receipt.recv_timeout(timeout).unwrap(), 1);
                            let deadline = Instant::now() + timeout;
                            while playback.status() == "pausing" && Instant::now() < deadline {
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            assert_eq!(playback.status(), "paused");
                            assert!(viewer.try_recv().is_none());
                            playback.resume();
                            continue;
                        }
                        if stop_after_download {
                            assert_eq!(expected, &retained);
                            call.finish(Ok(Reply::Item(retained.clone())));
                            break;
                        }
                        Reply::Item(expected.clone())
                    }
                    Operation::Read(expected) if expected == &item || expected == &retained => {
                        Reply::Details(Some(Details::default()))
                    }
                    Operation::Download(expected)
                        if expected == &item && job.checkpoint.is_none() =>
                    {
                        downloaded_start = true;
                        Reply::Download(bytes.clone())
                    }
                    Operation::Download(expected) if expected == &retained => {
                        stop_after_download = attempt != Attempt::Finish;
                        Reply::Download(if reject_photo {
                            b"not a stored photo".to_vec()
                        } else if attempt == Attempt::Finish {
                            large.clone()
                        } else {
                            bytes.clone()
                        })
                    }
                    Operation::Next(expected) if expected == &item => {
                        Reply::Next(Next::Item(retained.clone()))
                    }
                    Operation::Next(expected) if expected == &retained => {
                        call.finish(Ok(Reply::Next(Next::End(retained.clone()))));
                        // The terminal observation is verified again before committing the end.
                        let verified = viewer.recv_timeout(timeout).unwrap();
                        assert!(
                            matches!(&verified.operation, Operation::Verify(expected) if expected == &retained)
                        );
                        verified.finish(Ok(Reply::Item(retained.clone())));
                        break;
                    }
                    _ => panic!("unexpected request in the foreground fixture"),
                };
                call.finish(Ok(reply));
            }
            run.join().unwrap()
        })
    };
    let reason = UpdateReason::PhotoDownloadUnavailable;
    assert_eq!(
        run_session(&job, Attempt::InvalidPhoto),
        Outcome::UpdateInterrupted(reason)
    );
    jobs.interrupt_update(&job, agentic_graph_rag_core::jobs::Reason::Update(reason))
        .unwrap();
    let stopped = jobs.job(&job.id).unwrap().unwrap();
    assert_eq!(stopped.state, State::Stopped);
    let checkpoint = stopped.checkpoint.unwrap();
    assert_eq!(
        (checkpoint.step, checkpoint.anchor.as_str()),
        (1, item.item_id.as_str())
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {account_id: 'a', viewer_item: 'foreground-photo'})-[link:AGR_NEXT|AGR_NEXT_PENDING]->()
             RETURN count(link)"
        ),
        [[json!(0)]],
    );
    let resume = || {
        let (resumed, interval) = jobs
            .begin_update(request.clone(), Some(&request.id), 15)
            .unwrap();
        assert_eq!(interval, 24);
        assert_eq!(resumed.checkpoint.as_deref(), Some(checkpoint.as_ref()));
        resumed
    };
    for (attempt, outcome, reason) in [
        (
            Attempt::StorageFailure,
            Outcome::Storage,
            agentic_graph_rag_core::jobs::Reason::Storage,
        ),
        (
            Attempt::LibraryFailure,
            Outcome::LibraryLost,
            agentic_graph_rag_core::jobs::Reason::LibraryUnavailable,
        ),
    ] {
        job = resume();
        let staging = library.browse_assets().join("staging");
        let moved = library.browse_assets().join("staging-held-by-fixture");
        if attempt == Attempt::StorageFailure {
            std::fs::rename(&staging, &moved).unwrap();
        }
        let observed = run_session(&job, attempt);
        if attempt == Attempt::StorageFailure {
            std::fs::rename(&moved, &staging).unwrap();
        }
        assert_eq!(observed, outcome);
        assert!(viewer.try_recv().is_none());
        jobs.interrupt_update(&job, reason).unwrap();
        let stopped = jobs.job(&job.id).unwrap().unwrap();
        assert_eq!(stopped.state, State::Stopped);
        assert_eq!(stopped.reason, Some(reason));
        assert_eq!(stopped.checkpoint.as_deref(), Some(checkpoint.as_ref()));
        assert_eq!(
            fixture.query(
                "MATCH (:AGRSource {account_id: 'a', viewer_item: 'foreground-photo'})-[link:AGR_NEXT|AGR_NEXT_PENDING]->()
                 RETURN count(link)"
            ),
            [[json!(0)]],
        );
    }
    job = resume();
    assert_eq!(run_session(&job, Attempt::Finish), Outcome::Finished);
    drop(owner);
    let saved = jobs.job(&job.id).unwrap().unwrap();
    assert_eq!(saved.state, State::Done);
    assert_eq!(saved.checkpoint.unwrap().step, 2);
    assert_eq!(
        fixture.query(
            "MATCH (r:AGRReceipt) WHERE r.key STARTS WITH 'update:foreground-stored:'
             RETURN count(r)"
        ),
        [[json!(2)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'}) WHERE s.viewer_item IN ['foreground-photo', 'item-a']
             RETURN s.stored_photo_digest, s.stored_photo_format, s.stored_photo_width,
                    s.stored_photo_height ORDER BY s.viewer_item"
        ),
        [digest, large_digest].map(|digest| [
            json!(digest.to_string()), json!("public.jpeg"), json!(32), json!(64),
        ]),
    );
}

/// Stage 4 foreground suppression: a marked slide advances without any
/// acquisition for it, a cleared marker forces fresh verified acquisition, and
/// a removal marking an unavailable slide settles without evidence or a visible
/// endpoint. The writer's marker rules also reach a migrated legacy record.
fn suppresses_marked_viewer_slides(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use agentic_graph_rag_core::update::{Call, Next, Operation, Playback, Reply, ViewerPort};
    use std::{cell::Cell, time::Duration};

    /// Runs one foreground session, handing every viewer call to `handle`,
    /// which returns true after answering the session's final call.
    fn drive(
        library: &Arc<Writable>,
        job: &Job,
        timeout: Duration,
        mut handle: impl FnMut(Call) -> bool,
    ) -> Outcome {
        let port = ViewerPort::default();
        let viewer = port.attach();
        std::thread::scope(|scope| {
            let running = scope.spawn(|| {
                update::run_foreground(
                    library.as_ref(),
                    &port,
                    job,
                    &Playback::default(),
                    Duration::ZERO,
                    |_| {},
                )
            });
            loop {
                let call = viewer
                    .recv_timeout(timeout)
                    .expect("the foreground session stalled");
                if handle(call) {
                    return running.join().unwrap();
                }
            }
        })
    }

    let jobs = Jobs(library.clone());
    let owner = library.lock_playback().unwrap();
    let account = Account::new("fixture@example.invalid").unwrap();
    let photo = fixtures::jpeg(731);
    let timeout = Duration::from_secs(5);
    let item = |id: &str, route: u64| VerifiedItem {
        account_id: "a".into(),
        item_id: id.into(),
        kind: Some(Kind::Photo),
        document: 1,
        route,
    };
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    let media_of = |item_id: &str| {
        fixture.query(&format!(
            "MATCH (:AGRSource {{account_id: 'a', viewer_item: '{item_id}'}})-[:AGR_SOURCE_OF]->(m) RETURN m.id"
        ))[0][0]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let sources_of = |item_id: &str| {
        fixture.query(&format!(
            "MATCH (s:AGRSource {{account_id: 'a', viewer_item: '{item_id}'}}) RETURN count(s)"
        ))[0][0]
            .as_u64()
            .unwrap()
    };
    let begin = |id: &str, start: &str| {
        jobs.begin_update(
            JobRequest {
                id: id.into(),
                account: account.clone(),
                payload: Payload::Update {
                    account_id: "a".into(),
                    start_item: start.into(),
                },
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap()
        .0
    };
    let remove = |command_id: &str, item_id: &str| {
        library
            .remove(&Remove {
                command_id: command_id.into(),
                library_id: library.library_id.clone(),
                media_id: media_of(item_id),
                revision: revision(),
            })
            .unwrap()
    };

    // A baseline session records the three slides and their order links.
    let a = item("sup-a", 1);
    let b = item("sup-b", 2);
    let c = item("sup-c", 3);
    let base = begin("suppress-base", "sup-a");
    let ended = Cell::new(false);
    let base_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-a"));
                call.finish(Ok(Reply::Item(a.clone())));
                false
            }
            Operation::Verify(expected) => {
                if expected == &c && ended.get() {
                    let reply = Reply::Item(c.clone());
                    call.finish(Ok(reply));
                    return true;
                }
                assert!(expected == &a || expected == &b || expected == &c);
                let reply = Reply::Item(expected.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Read(expected) => {
                assert!(expected == &a || expected == &b || expected == &c);
                call.finish(Ok(Reply::Details(Some(Details::default()))));
                false
            }
            Operation::Download(expected) => {
                assert!(expected == &a || expected == &b || expected == &c);
                call.finish(Ok(Reply::Download(photo.clone())));
                false
            }
            Operation::Next(expected) => {
                if expected == &a {
                    call.finish(Ok(Reply::Next(Next::Item(b.clone()))));
                } else if expected == &b {
                    call.finish(Ok(Reply::Next(Next::Item(c.clone()))))
                } else {
                    assert_eq!(expected, &c);
                    call.finish(Ok(Reply::Next(Next::End(c.clone()))));
                    ended.set(true);
                }
                false
            }
            _ => panic!("unexpected viewer request in the suppression fixture"),
        }
    };
    assert_eq!(
        drive(library, &base, timeout, base_script),
        Outcome::Finished
    );
    assert_eq!(
        jobs.job("suppress-base").unwrap().unwrap().state,
        State::Done
    );
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})-[p:AGR_NEXT]->(t)
             WHERE s.viewer_item IN ['sup-a', 'sup-b', 'sup-c']
             RETURN s.viewer_item, t.viewer_item ORDER BY s.viewer_item"
        ),
        [
            [json!("sup-a"), json!("sup-b")],
            [json!("sup-b"), json!("sup-c")]
        ]
    );

    // The removal retires the middle slide and marks its viewer key. A stale
    // live successor of sup-a stands in for an earlier link the timeline has
    // moved past.
    let removal = remove("suppress-remove-b", "sup-b");
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRRemovalMarker {{key: '{}', account_id: 'a'}})-[:AGR_MARKED_IN]->(g)
             RETURN g.id = '{}'",
            update::source_key("a", "sup-b"),
            removal.group_id
        )),
        [[json!(true)]]
    );
    fixture.query(&format!(
        "MATCH (s:AGRSource {{key: '{}'}})
         CREATE (d:AGRSource {{key: 'sup-stale', kind: 'viewer', account_id: 'a', viewer_unverified: true}})
         CREATE (s)-[:AGR_NEXT]->(d)",
        update::source_key("a", "sup-a")
    ));

    // The next session advances through the marked slide with zero details,
    // preview and stored-download calls for it.
    let gap = begin("suppress-gap", "sup-a");
    let ended = Cell::new(false);
    let gap_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-a"));
                call.finish(Ok(Reply::Item(a.clone())));
                false
            }
            Operation::Verify(expected) => {
                if expected == &c && ended.get() {
                    let reply = Reply::Item(c.clone());
                    call.finish(Ok(reply));
                    return true;
                }
                assert!(expected == &a || expected == &b || expected == &c);
                let reply = Reply::Item(expected.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Read(expected) => {
                assert!(
                    expected == &a || expected == &c,
                    "the marked slide must not be read"
                );
                call.finish(Ok(Reply::Details(Some(Details::default()))));
                false
            }
            Operation::Download(expected) => {
                assert!(
                    expected == &a || expected == &c,
                    "the marked slide must not download"
                );
                call.finish(Ok(Reply::Download(photo.clone())));
                false
            }
            Operation::Next(expected) => {
                if expected == &a {
                    call.finish(Ok(Reply::Next(Next::Item(b.clone()))));
                } else if expected == &b {
                    call.finish(Ok(Reply::Next(Next::Item(c.clone()))))
                } else {
                    assert_eq!(expected, &c);
                    call.finish(Ok(Reply::Next(Next::End(c.clone()))));
                    ended.set(true);
                }
                false
            }
            _ => panic!("unexpected viewer request in the suppression fixture"),
        }
    };
    assert_eq!(drive(library, &gap, timeout, gap_script), Outcome::Finished);
    let done = jobs.job("suppress-gap").unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    let checkpoint = done.checkpoint.unwrap();
    assert_eq!(
        (
            checkpoint.step,
            checkpoint.anchor.as_str(),
            checkpoint.occurrence.is_some(),
            checkpoint.added,
            checkpoint.matched,
            checkpoint.suppressed,
            checkpoint.failed
        ),
        (3, "sup-c", true, 0, 2, 1, 0)
    );
    // The suppressed step settled once, without a visible endpoint.
    assert_eq!(
        fixture.query(&format!(
            "MATCH (r:AGRReceipt {{key: 'update:suppress-gap:{}'}})
             RETURN r.suppressed, r.occurrence, r.step",
            update::source_key("a", "sup-b")
        )),
        [[json!(1), Value::Null, json!(2)]]
    );
    assert_eq!(sources_of("sup-b"), 0);
    assert!(
        library
            .viewer_issues("suppress-gap", true, None, 48)
            .unwrap()
            .is_empty()
    );
    // The removal gap stays open: no live edge touches the retired slide or
    // its surviving neighbours, and the stale successor was retired.
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource)-[p]->(t)
             WHERE type(p) IN ['AGR_NEXT', 'AGR_NEXT_PENDING']
               AND (s.viewer_item IN ['sup-a', 'sup-b', 'sup-c']
                    OR t.viewer_item IN ['sup-a', 'sup-b', 'sup-c']
                    OR s.key = 'sup-stale' OR t.key = 'sup-stale')
             RETURN count(p)"
        ),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (:AGRSource {{key: '{}'}})-[p:AGR_NEXT_PAST]->(d:AGRSource {{key: 'sup-stale'}})
             RETURN count(p)",
            update::source_key("a", "sup-a")
        )),
        [[json!(1)]]
    );

    // An Allow reimport landing between the acquisition hint and the writer's
    // marker check forces the suppression-only step to retry with fresh
    // verified acquisition.
    let allow_job = begin("suppress-allow", "sup-b");
    let allowed = Cell::new(false);
    let verifies = Cell::new(0);
    let ended = Cell::new(false);
    let allow_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-b"));
                call.finish(Ok(Reply::Item(b.clone())));
                false
            }
            Operation::Verify(expected) => {
                assert_eq!(expected, &b);
                if ended.get() {
                    call.finish(Ok(Reply::Item(b.clone())));
                    return true;
                }
                let count = verifies.get() + 1;
                verifies.set(count);
                if count == 2 {
                    // The pre-commit verification is answered only after the
                    // Allow reimport settles, so the writer sees no marker.
                    library
                        .allow_reimport(&AllowReimport {
                            command_id: "suppress-allow-reimport".into(),
                            library_id: library.library_id.clone(),
                            group_id: removal.group_id.clone(),
                        })
                        .unwrap();
                    allowed.set(true);
                }
                call.finish(Ok(Reply::Item(b.clone())));
                false
            }
            Operation::Read(expected) => {
                assert!(allowed.get(), "the cleared marker must force a fresh read");
                assert_eq!(expected, &b);
                call.finish(Ok(Reply::Details(Some(Details::default()))));
                false
            }
            Operation::Download(expected) => {
                assert_eq!(expected, &b);
                call.finish(Ok(Reply::Download(photo.clone())));
                false
            }
            Operation::Next(expected) => {
                assert_eq!(expected, &b);
                call.finish(Ok(Reply::Next(Next::End(b.clone()))));
                ended.set(true);
                false
            }
            _ => panic!("unexpected viewer request in the allow-reimport fixture"),
        }
    };
    assert_eq!(
        drive(library, &allow_job, timeout, allow_script),
        Outcome::Finished
    );
    let done = jobs.job("suppress-allow").unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    let checkpoint = done.checkpoint.unwrap();
    assert_eq!(
        (
            checkpoint.step,
            checkpoint.anchor.as_str(),
            checkpoint.occurrence.is_some(),
            checkpoint.added,
            checkpoint.suppressed
        ),
        (1, "sup-b", true, 1, 0)
    );
    // The retried step created a fresh record for the reimported slide.
    assert_eq!(sources_of("sup-b"), 1);

    // A removal marking an unavailable slide settles it without evidence or a
    // visible endpoint.
    let u = item("sup-unavail", 1);
    let unavail_base = begin("suppress-unavail-base", "sup-unavail");
    let ended = Cell::new(false);
    let single_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-unavail"));
                call.finish(Ok(Reply::Item(u.clone())));
                false
            }
            Operation::Verify(expected) => {
                if ended.get() {
                    call.finish(Ok(Reply::Item(u.clone())));
                    return true;
                }
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Item(u.clone())));
                false
            }
            Operation::Read(expected) => {
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Details(Some(Details::default()))));
                false
            }
            Operation::Download(expected) => {
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Download(photo.clone())));
                false
            }
            Operation::Next(expected) => {
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Next(Next::End(u.clone()))));
                ended.set(true);
                false
            }
            _ => panic!("unexpected viewer request in the unavailable-slide fixture"),
        }
    };
    assert_eq!(
        drive(library, &unavail_base, timeout, single_script),
        Outcome::Finished
    );

    // The racy session below reads the slide unmarked, and the removal lands
    // while its stored photo is in flight.
    let racy = begin("suppress-unavail-racy", "sup-unavail");
    let removed = Cell::new(false);
    let ended = Cell::new(false);
    let racy_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-unavail"));
                call.finish(Ok(Reply::Item(u.clone())));
                false
            }
            Operation::Verify(expected) => {
                if ended.get() {
                    call.finish(Ok(Reply::Item(u.clone())));
                    return true;
                }
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Item(u.clone())));
                false
            }
            Operation::Read(expected) => {
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Details(Some(Details::default()))));
                false
            }
            Operation::Download(expected) => {
                assert_eq!(expected, &u);
                // The removal commits while the stored photo is in flight, so
                // the slide's key is marked after the acquisition hint read.
                library
                    .remove(&Remove {
                        command_id: "suppress-unavail-racy-remove".into(),
                        library_id: library.library_id.clone(),
                        media_id: media_of("sup-unavail"),
                        revision: revision(),
                    })
                    .unwrap();
                removed.set(true);
                call.finish(Err(Stop::from(UpdateReason::PhotoDownloadUnavailable)));
                false
            }
            Operation::Next(expected) => {
                assert_eq!(expected, &u);
                call.finish(Ok(Reply::Next(Next::End(u.clone()))));
                ended.set(true);
                false
            }
            _ => panic!("unexpected viewer request in the unavailable-slide fixture"),
        }
    };
    assert_eq!(
        drive(library, &racy, timeout, racy_script),
        Outcome::Finished
    );
    assert!(removed.get());
    let done = jobs.job("suppress-unavail-racy").unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    let checkpoint = done.checkpoint.unwrap();
    assert_eq!(
        (
            checkpoint.step,
            checkpoint.anchor.as_str(),
            checkpoint.occurrence,
            checkpoint.added,
            checkpoint.matched,
            checkpoint.suppressed,
            checkpoint.failed
        ),
        (1, "sup-unavail", None, 0, 0, 1, 0)
    );
    // The settled suppression published no evidence: no record, no issue.
    assert_eq!(sources_of("sup-unavail"), 0);
    assert!(
        library
            .viewer_issues("suppress-unavail-racy", true, None, 48)
            .unwrap()
            .is_empty()
    );

    // A legacy queued update record migrates into a foreground session, and
    // the marker rules suppress its marked anchor there.
    let l = item("sup-legacy", 1);
    let legacy_base = begin("suppress-legacy-base", "sup-legacy");
    let ended = Cell::new(false);
    let legacy_base_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-legacy"));
                call.finish(Ok(Reply::Item(l.clone())));
                false
            }
            Operation::Verify(expected) => {
                if ended.get() {
                    call.finish(Ok(Reply::Item(l.clone())));
                    return true;
                }
                assert_eq!(expected, &l);
                call.finish(Ok(Reply::Item(l.clone())));
                false
            }
            Operation::Read(expected) => {
                assert_eq!(expected, &l);
                call.finish(Ok(Reply::Details(Some(Details::default()))));
                false
            }
            Operation::Download(expected) => {
                assert_eq!(expected, &l);
                call.finish(Ok(Reply::Download(photo.clone())));
                false
            }
            Operation::Next(expected) => {
                assert_eq!(expected, &l);
                call.finish(Ok(Reply::Next(Next::End(l.clone()))));
                ended.set(true);
                false
            }
            _ => panic!("unexpected viewer request in the legacy migration fixture"),
        }
    };
    assert_eq!(
        drive(library, &legacy_base, timeout, legacy_base_script),
        Outcome::Finished
    );
    remove("suppress-legacy-remove", "sup-legacy");
    let legacy_request = JobRequest {
        id: "suppress-legacy".into(),
        account: account.clone(),
        payload: Payload::Update {
            account_id: "a".into(),
            start_item: "sup-legacy".into(),
        },
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
    };
    jobs.add(&legacy_request).unwrap();
    drop(owner);
    jobs.recover_updates(None).unwrap();
    assert_eq!(
        fixture.query(
            "MATCH (j:AGRUpdateSession {id: 'suppress-legacy'})
             RETURN j:AGRJob, j.state, j.reason"
        ),
        [[json!(false), json!("stopped"), json!("app_closed")]]
    );
    let (resumed, _) = jobs
        .begin_update(legacy_request.clone(), Some("suppress-legacy"), 15)
        .unwrap();
    let ended = Cell::new(false);
    let legacy_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "sup-legacy"));
                call.finish(Ok(Reply::Item(l.clone())));
                false
            }
            Operation::Verify(expected) => {
                if ended.get() {
                    call.finish(Ok(Reply::Item(l.clone())));
                    return true;
                }
                assert_eq!(expected, &l);
                call.finish(Ok(Reply::Item(l.clone())));
                false
            }
            Operation::Next(expected) => {
                assert_eq!(expected, &l);
                call.finish(Ok(Reply::Next(Next::End(l.clone()))));
                ended.set(true);
                false
            }
            _ => panic!("unexpected viewer request in the legacy migration fixture"),
        }
    };
    assert_eq!(
        drive(library, &resumed, timeout, legacy_script),
        Outcome::Finished
    );
    let done = jobs.job("suppress-legacy").unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    let checkpoint = done.checkpoint.unwrap();
    assert_eq!(
        (
            checkpoint.step,
            checkpoint.anchor.as_str(),
            checkpoint.occurrence,
            checkpoint.suppressed
        ),
        (1, "sup-legacy", None, 1)
    );
    assert_eq!(sources_of("sup-legacy"), 0);

    // The writer settles a marked slide even when its stored bytes never
    // decode, keeps the original failure for an eligible slide, and retries a
    // suppression-only step whose marker is gone.
    fixture.query(&format!(
        "CREATE (m:AGRMedia {{id: 'sup-decode', kind: 'photo', filename: 'synthetic', capture_unknown: true}})
         CREATE (:AGRCopy {{key: 'sup-decode:a', media_id: 'sup-decode', account_id: 'a', viewer_count: 0}})-[:AGR_COPY_OF]->(m)
         CREATE (:AGRSource {{key: '{}', kind: 'viewer', account_id: 'a', viewer_item: 'sup-decode'}})-[:AGR_SOURCE_OF]->(m)",
        update::source_key("a", "sup-decode")
    ));
    remove("suppress-decode-remove", "sup-decode");
    let cancel = Cancel::default();
    let decode_job = begin("suppress-decode", "sup-decode");
    let marked_settled = library
        .commit(
            &Request {
                claim: &decode_job.claim(),
                step: 1,
                cancel: &cancel,
            },
            PreparedStep {
                suppression_revision: library.suppression_revision().unwrap(),
                previous: None,
                item: &item("sup-decode", 1),
                details: None,
                image: Image::StoredPhoto(b"not a stored photo".to_vec().into()),
                suppression_only: false,
            },
        )
        .unwrap();
    assert_eq!(
        (marked_settled.suppressed, marked_settled.occurrence),
        (1, None)
    );
    let eligible_job = begin("suppress-decode-eligible", "sup-eligible");
    assert_eq!(
        library.commit(
            &Request {
                claim: &eligible_job.claim(),
                step: 1,
                cancel: &cancel,
            },
            PreparedStep {
                suppression_revision: library.suppression_revision().unwrap(),
                previous: None,
                item: &item("sup-eligible", 1),
                details: None,
                image: Image::StoredPhoto(b"not a stored photo".to_vec().into()),
                suppression_only: false,
            },
        ),
        Err(Stop::Viewer(UpdateReason::PhotoDownloadUnavailable))
    );
    let retry_job = begin("suppress-decode-retry", "sup-retry");
    assert_eq!(
        library.commit(
            &Request {
                claim: &retry_job.claim(),
                step: 1,
                cancel: &cancel,
            },
            PreparedStep {
                suppression_revision: library.suppression_revision().unwrap(),
                previous: None,
                item: &item("sup-retry", 1),
                details: None,
                image: Image::Unavailable,
                suppression_only: true,
            },
        ),
        Err(Stop::SuppressionChanged)
    );
}

fn recovers_when_desktop_worker_closes(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use crate::job_worker::{Command, JobWorker, Ready, Update};
    use agentic_graph_rag_core::{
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
        },
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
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
            },
            limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
        },
        resume: None,
        seconds: 1,
    });
    wait_for(&|event| matches!(event, Update::Refused("import_incomplete")));
    assert!(jobs.job("worker-no-import").unwrap().is_none());
    assert!(viewer.try_recv().is_none());
    let busy = library.lock_files().unwrap();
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
    let directory = fixtures::TempDirectory::new();
    let mut export = vec![];
    fixtures::pair(
        &mut export,
        fixtures::ENGLISH,
        "writer-valid.jpg",
        fixtures::jpeg(412),
    );
    fixtures::pair(
        &mut export,
        fixtures::ENGLISH,
        "writer-bad.jpg",
        b"invalid image".to_vec(),
    );
    fixtures::write_folder(&directory.0, &export);
    worker
        .commands()
        .send(Command::Start(JobRequest {
            id: "worker-import".into(),
            account,
            payload: Payload::import(Selection::Folder(directory.0.to_str().unwrap().into())),
            limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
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
    let busy = library.lock_files().unwrap();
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
    let busy = library.lock_files().unwrap();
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
    for expected in [
        "verify", "read", "download", "verify", "verify", "end", "verify",
    ] {
        let call = viewer.recv_timeout(timeout).unwrap();
        let (actual, response) = match &call.operation {
            Operation::Verify(item) if item == &source => ("verify", Reply::Item(source.clone())),
            Operation::Read(item) if item == &source => {
                ("read", Reply::Details(Some(Details::default())))
            }
            Operation::Download(item) if item == &source => {
                ("download", Reply::Download(fixtures::jpeg(413)))
            }
            Operation::Next(item) if item == &source => {
                ("end", Reply::Next(Next::End(source.clone())))
            }
            _ => panic!("unexpected operation finishing the resumed update"),
        };
        assert_eq!(actual, expected);
        call.finish(Ok(response));
    }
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

#[test]
#[ignore = "requires a fresh disposable Neo4j service that the test may restart"]
fn disposable_neo4j_recovers_foreground_update_after_restart() {
    use crate::job_worker::{Command, JobWorker, Ready, Update};
    use agentic_graph_rag_core::{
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
        },
        limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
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
    download.finish(Ok(Reply::Download(fixtures::jpeg(982))));
    verify();
    let abandoned = call("pre-advance verification");
    assert!(matches!(&abandoned.operation, Operation::Verify(expected) if expected == &item));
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
        matches!(event, Update::Notice { notice: agentic_graph_rag_core::jobs::Notice::Changed(job), .. }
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

fn drive_update_through_queue(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use crate::library_update::Runner;
    use agentic_graph_rag_core::{
        jobs::JobQueue,
        update::{Next, Operation, Reply, ViewerPort},
    };
    use std::time::Duration;
    let port = ViewerPort::default();
    let viewer = port.attach();
    let queue = JobQueue::open(
        Jobs(library.clone()),
        Runner::new(library.clone(), port),
        false,
        Box::new(|_| {}),
    )
    .unwrap();
    let previous = queue.store().job("run-after-allow").unwrap().unwrap();
    assert_eq!(previous.state, State::Stopped);
    let anchor = previous.checkpoint.as_ref().unwrap().anchor.clone();
    let target = fixture.query("MATCH (:AGRSource {account_id: 'a', viewer_item: 'item-c'})-[:AGR_SOURCE_OF]->(m) RETURN m.id");
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    library
        .remove(&Remove {
            command_id: "remove-stopped-anchor".into(),
            library_id: library.library_id.clone(),
            media_id: target[0][0].as_str().unwrap().into(),
            revision,
        })
        .unwrap();
    let resumed = queue.resume(&previous.id, previous.generation).unwrap();
    assert!(resumed.checkpoint.as_ref().unwrap().occurrence.is_none());
    assert_eq!(resumed.checkpoint.as_ref().unwrap().anchor, anchor);

    let item = VerifiedItem {
        account_id: "a".into(),
        item_id: "fixture-start".into(),
        kind: Some(Kind::Photo),
        document: 2,
        route: 4,
    };
    let suppressed = VerifiedItem {
        item_id: anchor.clone(),
        route: 3,
        ..item.clone()
    };
    std::thread::scope(|scope| {
        let running = scope.spawn(|| queue.run_next());
        let expected = [
            "open",
            "next-from-removed",
            "read",
            "image",
            "verify",
            "next",
        ];
        for kind in expected {
            let call = viewer.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(call.claim.job_id, previous.id);
            let (actual, reply) = match &call.operation {
                Operation::Open {
                    account,
                    item: start,
                } => {
                    assert_eq!((account.as_str(), start.as_str()), ("a", anchor.as_str()));
                    ("open", Reply::Item(suppressed.clone()))
                }
                Operation::Next(expected) if expected == &suppressed => {
                    ("next-from-removed", Reply::Next(Next::Item(item.clone())))
                }
                Operation::Read(expected) => {
                    assert_eq!(expected, &item);
                    ("read", Reply::Details(Some(Details::default())))
                }
                Operation::Current { .. } | Operation::Download(_) => {
                    panic!("unexpected foreground request in the legacy fixture")
                }
                Operation::Fetch(expected) => {
                    assert_eq!(expected, &item);
                    ("image", Reply::Image(None))
                }
                Operation::Verify(expected) => {
                    assert_eq!(expected, &item);
                    ("verify", Reply::Item(item.clone()))
                }
                Operation::Next(expected) => {
                    assert_eq!(expected, &item);
                    ("next", Reply::Next(Next::End(item.clone())))
                }
            };
            assert_eq!(actual, kind);
            call.finish(Ok(reply));
        }
        assert_eq!(running.join().unwrap(), Ok(true));
    });
    let done = queue.store().job(&previous.id).unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    assert_eq!(done.checkpoint.unwrap().step, 2);
    assert_eq!(fixture.query("MATCH (:AGRSource {account_id: 'a', viewer_item: 'fixture-start'})-[:AGR_SOURCE_OF]->(m) RETURN count(m)"), [[json!(1)]]);
    assert_eq!(fixture.query("MATCH (:AGRSource {account_id: 'a', viewer_item: 'fixture-start'})<-[:AGR_NEXT]-() RETURN count(*)"), [[json!(0)]]);
    let issues = library.viewer_issues(&previous.id, true, None, 48).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "image_unavailable");
}

fn browse_viewer_order(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use agentic_graph_rag_core::browse::{Selection, SelectionBase};
    fixture.query("CREATE (:AGRAccount {id: 'timeline', key: 'timeline@example.invalid',
                  address: 'timeline@example.invalid', imported: true})
        WITH 1 AS seed UNWIND range(0, 120) AS i
        CREATE (m:AGRMedia {id: 'm' + toString(i), filename: 'image.jpg', kind: 'photo'})
        CREATE (:AGRCopy {key: m.id + ':timeline', account_id: 'timeline', media_id: m.id,
            viewer_count: CASE WHEN i = 0 THEN 2 WHEN i <= 65 THEN 1 ELSE 0 END})-[:AGR_COPY_OF]->(m)
        FOREACH (_ IN CASE WHEN i <= 65 THEN [1] ELSE [] END |
            CREATE (:AGRSource {key: 'v' + toString(i), kind: 'viewer', account_id: 'timeline',
                viewer_head: CASE i WHEN 0 THEN 2 WHEN 64 THEN 1 END})-[:AGR_SOURCE_OF]->(m))
        FOREACH (_ IN CASE WHEN i = 0 THEN [1] ELSE [] END |
            CREATE (:AGRSource {key: 'isolated', kind: 'viewer', account_id: 'timeline', viewer_unverified: true})-[:AGR_SOURCE_OF]->(m))");
    fixture.query(
        "UNWIND range(0, 64) AS i WITH i WHERE i <> 63
        MATCH (a:AGRSource {key: 'v' + toString(i)}), (b:AGRSource {key: 'v' + toString(i+1)})
        CREATE (a)-[:AGR_NEXT]->(b)",
    );
    fixture.query(
        "MATCH (m:AGRMedia {id: 'm0'})
         CREATE (:AGRAccount {id: 'timeline-other', key: 'timeline-other@example.invalid',
                  address: 'timeline-other@example.invalid', imported: true})
         CREATE (:AGRCopy {key: 'm0:timeline-other', media_id: 'm0', account_id: 'timeline-other',
                  viewer_count: 1})-[:AGR_COPY_OF]->(m)
         CREATE (:AGRSource {key: 'other-occurrence', kind: 'viewer', account_id: 'timeline-other',
                  viewer_unverified: true})-[:AGR_SOURCE_OF]->(m)",
    );
    let browse = fixture.browse(41);
    let account = "timeline";
    let keys = |rows: &[agentic_graph_rag_core::browse::Row]| {
        rows.iter()
            .map(|row| row.position.id.clone())
            .collect::<Vec<_>>()
    };
    let first = browse.viewer_page(account, None).unwrap().unwrap();
    assert_eq!(
        keys(&first.rows),
        (0..48).map(|i| format!("v:v{i}")).collect::<Vec<_>>()
    );
    let mut all = keys(&first.rows);
    let mut tail = first;
    while let Some(cursor) = &tail.earlier {
        tail = browse.viewer_page(account, Some(cursor)).unwrap().unwrap();
        all.extend(keys(&tail.rows));
    }
    assert_eq!(&all[64..67], &["v:v64", "v:v65", "v:isolated"]);
    assert_eq!(all.len(), 122);
    let mut backward = keys(&tail.rows);
    let mut page = tail;
    while let Some(cursor) = &page.later {
        page = browse.viewer_page(account, Some(cursor)).unwrap().unwrap();
        backward.splice(..0, keys(&page.rows));
    }
    assert_eq!(backward, all);
    let first_duplicate = browse
        .viewer_anchor(account, None, Some("m0"))
        .unwrap()
        .unwrap();
    let second_duplicate = browse
        .viewer_anchor(account, Some("v:isolated"), None)
        .unwrap()
        .unwrap();
    assert_eq!(first_duplicate.position.id, "v:v0");
    assert_eq!(first_duplicate.media_id(), second_duplicate.media_id());
    let other = "timeline-other";
    assert!(matches!(
        browse.viewer_page(other, page.earlier.as_ref()),
        Err(Failure::Protocol)
    ));
    assert!(
        browse
            .viewer_anchor(other, Some(&second_duplicate.position.id), None)
            .unwrap()
            .is_none()
    );
    let other_anchor = browse
        .viewer_anchor(
            other,
            Some(&second_duplicate.position.id),
            Some(second_duplicate.media_id()),
        )
        .unwrap()
        .unwrap();
    assert_eq!(other_anchor.position.id, "v:other-occurrence");
    assert_eq!(other_anchor.media_id(), first_duplicate.media_id());

    let count = |selection: &Selection| browse.viewer_count(account, selection).unwrap();
    let mut selection = Selection::single(&first_duplicate.position.id);
    assert_eq!(count(&selection), 1);
    selection.toggle(&second_duplicate.position);
    assert_eq!(count(&selection), 2);
    selection.toggle(&first_duplicate.position);
    assert_eq!(count(&selection), 1);
    assert_eq!(browse.viewer_count(other, &selection).unwrap(), 0);

    // A range across the gap counts occurrence keys in displayed order.
    let across_gap = Selection {
        base: SelectionBase::Explicit,
        overrides: all[62..67].iter().map(|key| (key.clone(), true)).collect(),
    };
    assert_eq!(count(&across_gap), 5);
    let around = browse.viewer_around(account, second_duplicate).unwrap();
    assert!(keys(&around.rows).contains(&"v:isolated".into()));
    let selection = Selection {
        base: SelectionBase::All,
        overrides: [("v:isolated".into(), false)].into(),
    };
    assert_eq!(browse.viewer_count(account, &selection).unwrap(), 121);
    let stale = page.earlier.unwrap();
    let _owner = library.lock_playback().unwrap();
    let added = ["cursor-new-first", "cursor-new-second"];
    let job = save_order_steps(
        library,
        "cursor-link",
        account,
        "timeline@example.invalid",
        &added,
    );
    Jobs(library.clone())
        .interrupt_update(&job, agentic_graph_rag_core::jobs::Reason::Owner)
        .unwrap();
    assert!(browse.viewer_page(account, Some(&stale)).unwrap().is_none());
    let fresh = browse.viewer_page(account, None).unwrap().unwrap();
    assert_eq!(
        &keys(&fresh.rows)[..2],
        &added.map(|item| format!("v:{}", update::source_key(account, item)))
    );
}

fn reuse_viewer_during_import(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    let directory = fixtures::TempDirectory::new();
    let prefix = fixtures::ENGLISH;
    let sidecar = format!("{prefix}/image.webp.supplemental-metadata.json");
    let photo = include_bytes!("../../tests/fixtures/pixel.webp").to_vec();
    fixtures::write_folder(
        &directory.0,
        &vec![(format!("{prefix}/image.webp"), photo.clone())],
    );
    let jobs = Jobs(library.clone());
    let import = |name: &str, owner: &str| {
        let queued = jobs
            .add(&JobRequest {
                id: name.into(),
                account: Account::new(owner).unwrap(),
                payload: Payload::import(Selection::Folder(
                    directory.0.to_string_lossy().into_owned(),
                )),
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            })
            .unwrap();
        let claimed = jobs.claim().unwrap().unwrap();
        assert_eq!(claimed.id, queued.id);
        assert_eq!(
            ImportRunner(library.clone()).run(&claimed, &Cancel::default(), &|_, _| {}),
            Outcome::Finished
        );
    };
    let lookup = || {
        fixture
            .query("MATCH (:AGRSource {viewer_item: 'item-a'})-[:AGR_SOURCE_OF]->(m) RETURN m.id")
    };
    let old = lookup();
    import("original-from-second-account", "second@example.invalid");
    let original = fixture.query("MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL RETURN m.id");
    assert_ne!(old, original);
    fixtures::write_folder(
        &directory.0,
        &vec![(sidecar, fixtures::sidecar("image.webp", 60, ""))],
    );
    // Tasks of the viewer-only item: one moves, one duplicates the kept item's, one is done.
    let (old_id, keep_id) = (
        old[0][0].as_str().unwrap(),
        original[0][0].as_str().unwrap(),
    );
    fixture.query(&format!(
        "CREATE (:AGRTask {{key: 'merge|{old_id}|caption', job_id: 'merge', item: '{old_id}',
             category: 'caption', state: 'leased', lease: 1, attempts: 2}})
         CREATE (:AGRAttempt {{id: 'merge|{old_id}|caption#2', task: 'merge|{old_id}|caption', result: 'x'}})
         CREATE (:AGRTask {{key: 'merge|{old_id}|labels', job_id: 'merge', item: '{old_id}',
             category: 'labels', state: 'waiting', wait: 'call_limit', attempts: 0}})
         CREATE (:AGRTask {{key: 'merge|{keep_id}|labels', job_id: 'merge', item: '{keep_id}',
             category: 'labels', state: 'ready', attempts: 1}})
         CREATE (:AGRTask {{key: 'merge|{old_id}|faces', job_id: 'merge', item: '{old_id}',
             category: 'faces', state: 'done', attempts: 1}})"
    ));
    fixture.query(&format!(
        "MATCH (keep:AGRMedia {{id: '{keep_id}'}})
         UNWIND ['merge-photo-free', 'merge-photo-duplicate', 'merge-photo-settled'] AS job
         CREATE (old:AGRTask {{key: job + '|{old_id}|photo_description', job_id: job, item: '{old_id}',
             category: 'photo_description', attempts: 2, photo_revision: keep.digest}})
         SET old.state = CASE job WHEN 'merge-photo-settled' THEN 'leased' ELSE 'done' END,
             old.photo_stage = CASE job WHEN 'merge-photo-settled' THEN null ELSE job + '#2' END
         CREATE (:AGRAttempt {{id: job + '#2', task: old.key, job_id: job,
             revision: keep.digest, settled: 'used', result: 'staged description'}})
         FOREACH (_ IN CASE job WHEN 'merge-photo-duplicate' THEN [1] ELSE [] END |
             CREATE (:AGRTask {{key: job + '|{keep_id}|photo_description', job_id: job, item: '{keep_id}',
                 category: 'photo_description', state: 'ready', attempts: 1, photo_revision: keep.digest}}))"
    ));
    import("takeout-after-update", "fixture@example.invalid");
    assert_eq!(lookup(), original);
    assert_eq!(
        fixture.query(&format!(
            "MATCH (t:AGRTask {{job_id: 'merge'}}) OPTIONAL MATCH (a:AGRAttempt {{task: t.key}})
             WITH t.item = '{keep_id}' AS kept, t, a
             RETURN kept, t.category, t.state, t.attempts, a.result ORDER BY kept, t.category"
        )),
        [
            [
                json!(false),
                json!("caption"),
                json!("failed"),
                json!(2),
                Value::Null
            ],
            [
                json!(false),
                json!("faces"),
                json!("done"),
                json!(1),
                Value::Null
            ],
            [
                json!(false),
                json!("labels"),
                json!("failed"),
                json!(0),
                Value::Null
            ],
            [
                json!(true),
                json!("caption"),
                json!("ready"),
                json!(2),
                Value::Null
            ],
            [
                json!(true),
                json!("labels"),
                json!("ready"),
                json!(1),
                Value::Null
            ],
        ]
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (t:AGRTask {{item: '{keep_id}'}}) WHERE t.job_id STARTS WITH 'merge-photo-'
             OPTIONAL MATCH (a:AGRAttempt {{task: t.key}})
             RETURN t.job_id, t.state, t.attempts, a.result ORDER BY t.job_id"
        )),
        [
            [
                json!("merge-photo-duplicate"),
                json!("ready"),
                json!(1),
                Value::Null
            ],
            [
                json!("merge-photo-free"),
                json!("ready"),
                json!(2),
                json!("staged description")
            ],
            [
                json!("merge-photo-settled"),
                json!("ready"),
                json!(2),
                json!("staged description")
            ],
        ]
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (t:AGRTask {{item: '{old_id}'}}) WHERE t.job_id STARTS WITH 'merge-photo-'
             OPTIONAL MATCH (a:AGRAttempt {{task: t.key}}) RETURN count(t.photo_stage), count(a.result)"
        )),
        [[json!(0), json!(0)]]
    );
    fixture.query("MATCH (n:AGRTask|AGRAttempt) WHERE n.job_id = 'merge' OR n.id STARTS WITH 'merge|' DETACH DELETE n");
    fixture.query(
        "MATCH (n:AGRTask|AGRAttempt) WHERE n.job_id STARTS WITH 'merge-photo-' DETACH DELETE n",
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'item-a'})-[:AGR_NEXT]->(b) RETURN b.viewer_item"
        ),
        [[json!("item-b")]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL RETURN COUNT { (m)<-[:AGR_COPY_OF]-() }"
        ),
        [[json!(2)]]
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN count(m)"),
        [[json!(2)]]
    );
    let capture_values = || {
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'item-a'})-[:AGR_SOURCE_OF]->(m)<-[:AGR_COPY_OF]-(c)
             RETURN c.capture_ms, c.capture_unknown ORDER BY c.account_id",
        )
    };
    assert_eq!(capture_values(), vec![vec![json!(60_000), Value::Null]; 2]);
    let session = "shared-capture-correction";
    {
        let _owner = library.lock_playback().unwrap();
        let (job, _) = jobs
            .begin_update(
                JobRequest {
                    id: session.into(),
                    account: Account::new("fixture@example.invalid").unwrap(),
                    payload: Payload::Update {
                        account_id: "a".into(),
                        start_item: "item-a".into(),
                    },
                    limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
                },
                None,
                15,
            )
            .unwrap();
        let saved = library
            .commit(
                &Request {
                    claim: &job.claim(),
                    step: 1,
                    cancel: &Cancel::default(),
                },
                PreparedStep {
                    suppression_revision: 0,
                    previous: None,
                    item: &VerifiedItem {
                        account_id: "a".into(),
                        item_id: "item-a".into(),
                        kind: Some(Kind::Photo),
                        document: 1,
                        route: 1,
                    },
                    details: Some(Details {
                        filename: Some("image.webp".into()),
                        dimensions: Some((1, 1)),
                        instant_ms: Some(180_000),
                        ..Details::default()
                    }),
                    image: Image::StoredPhoto(photo.into()),
                    suppression_only: false,
                },
            )
            .unwrap();
        assert_eq!((saved.added, saved.matched), (0, 1));
        Jobs(library.clone())
            .interrupt_update(&job, agentic_graph_rag_core::jobs::Reason::Owner)
            .unwrap();
    }
    assert_eq!(capture_values(), vec![vec![json!(180_000), Value::Null]; 2]);
    let confirmed = library
        .update_copies(session, false, None, 48)
        .unwrap()
        .unwrap();
    assert_eq!(confirmed.total, 1);
    assert_eq!(confirmed.rows[0].row.accounts.len(), 2);
    assert_eq!(
        library
            .update_copies(session, true, None, 48)
            .unwrap()
            .unwrap()
            .total,
        0
    );
    fixture.query("MATCH (source:AGRSource {viewer_item: 'item-a'}), (account:AGRAccount {key: 'second@example.invalid'})
         CREATE (candidate:AGRMedia {id: 'likely-copy', filename: 'likely.jpg', kind: 'photo'})
         CREATE (:AGRSource {key: 'likely-copy-source', account_id: account.id, match_utc: source.match_utc})-[:AGR_SOURCE_OF]->(candidate)
         CREATE (:AGRCopy {key: candidate.id + ':' + account.id, account_id: account.id, media_id: candidate.id, viewer_count: 0})-[:AGR_COPY_OF]->(candidate)");
    let likely = library
        .update_copies(session, true, None, 48)
        .unwrap()
        .unwrap();
    assert_eq!(likely.total, 1);
    assert_eq!(likely.rows[0].row.media_id(), "likely-copy");
    fixture.query("MATCH (m:AGRMedia {id: 'likely-copy'}) SET m.digest = 'different'");
    assert_eq!(
        library
            .update_copies(session, true, None, 48)
            .unwrap()
            .unwrap()
            .total,
        0
    );
}

/// A fresh library holding the account the umbrella run creates first.
/// Stage 6 "Shared removal" addition: after a removal retires the middle of a
/// verified chain, an independent observation of the surviving occurrences
/// links them with fresh verified evidence and revives nothing the removal
/// retired.
fn relinks_survivors_after_removal(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use agentic_graph_rag_core::update::{Call, Next, Operation, Playback, Reply, ViewerPort};
    use std::{cell::Cell, time::Duration};

    /// Runs one foreground session, handing every viewer call to `handle`,
    /// which returns true after answering the session's final call.
    fn drive(
        library: &Arc<Writable>,
        job: &Job,
        timeout: Duration,
        mut handle: impl FnMut(Call) -> bool,
    ) -> Outcome {
        let port = ViewerPort::default();
        let viewer = port.attach();
        std::thread::scope(|scope| {
            let running = scope.spawn(|| {
                update::run_foreground(
                    library.as_ref(),
                    &port,
                    job,
                    &Playback::default(),
                    Duration::ZERO,
                    |_| {},
                )
            });
            loop {
                let call = viewer
                    .recv_timeout(timeout)
                    .expect("the foreground session stalled");
                if handle(call) {
                    return running.join().unwrap();
                }
            }
        })
    }

    let jobs = Jobs(library.clone());
    let _owner = library.lock_playback().unwrap();
    let account = Account::new("fixture@example.invalid").unwrap();
    let photo = fixtures::jpeg(732);
    let timeout = Duration::from_secs(5);
    let item = |id: &str, route: u64| VerifiedItem {
        account_id: "a".into(),
        item_id: id.into(),
        kind: Some(Kind::Photo),
        document: 1,
        route,
    };
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    let media_of = |item_id: &str| {
        fixture.query(&format!(
            "MATCH (:AGRSource {{account_id: 'a', viewer_item: '{item_id}'}})-[:AGR_SOURCE_OF]->(m) RETURN m.id"
        ))[0][0]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let begin = |id: &str, start: &str| {
        jobs.begin_update(
            JobRequest {
                id: id.into(),
                account: account.clone(),
                payload: Payload::Update {
                    account_id: "a".into(),
                    start_item: start.into(),
                },
                limit: agentic_graph_rag_core::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap()
        .0
    };
    let live_edges = || {
        fixture.query(
            "MATCH (s:AGRSource)-[p]->(t)
             WHERE type(p) IN ['AGR_NEXT', 'AGR_NEXT_PENDING']
               AND (s.viewer_item IN ['rel-a', 'rel-b', 'rel-c']
                    OR t.viewer_item IN ['rel-a', 'rel-b', 'rel-c'])
             RETURN type(p), s.viewer_item, t.viewer_item
             ORDER BY type(p), s.viewer_item",
        )
    };

    // A baseline session records the three slides and their order links.
    let a = item("rel-a", 1);
    let b = item("rel-b", 2);
    let c = item("rel-c", 3);
    let base = begin("relink-base", "rel-a");
    let ended = Cell::new(false);
    let base_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "rel-a"));
                call.finish(Ok(Reply::Item(a.clone())));
                false
            }
            Operation::Verify(expected) => {
                if expected == &c && ended.get() {
                    call.finish(Ok(Reply::Item(c.clone())));
                    return true;
                }
                assert!(expected == &a || expected == &b || expected == &c);
                let reply = Reply::Item(expected.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Read(expected) => {
                assert!(expected == &a || expected == &b || expected == &c);
                let reply = Reply::Details(Some(Details::default()));
                call.finish(Ok(reply));
                false
            }
            Operation::Download(expected) => {
                assert!(expected == &a || expected == &b || expected == &c);
                let reply = Reply::Download(photo.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Next(expected) => {
                if expected == &a {
                    let reply = Reply::Next(Next::Item(b.clone()));
                    call.finish(Ok(reply));
                } else if expected == &b {
                    let reply = Reply::Next(Next::Item(c.clone()));
                    call.finish(Ok(reply));
                } else {
                    assert_eq!(expected, &c);
                    let reply = Reply::Next(Next::End(c.clone()));
                    call.finish(Ok(reply));
                    ended.set(true);
                }
                false
            }
            _ => panic!("unexpected viewer request in the relink fixture"),
        }
    };
    assert_eq!(
        drive(library, &base, timeout, base_script),
        Outcome::Finished
    );
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})-[p:AGR_NEXT]->(t)
             WHERE s.viewer_item IN ['rel-a', 'rel-b', 'rel-c']
             RETURN s.viewer_item, t.viewer_item ORDER BY s.viewer_item"
        ),
        [
            [json!("rel-a"), json!("rel-b")],
            [json!("rel-b"), json!("rel-c")]
        ]
    );

    // The removal retires the middle slide, marks its viewer key and cuts
    // its edges.
    let removal = library
        .remove(&Remove {
            command_id: "relink-remove-b".into(),
            library_id: library.library_id.clone(),
            media_id: media_of("rel-b"),
            revision: revision(),
        })
        .unwrap();
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRRemovalMarker {{key: '{}', account_id: 'a'}})-[:AGR_MARKED_IN]->(g)
             RETURN g.id = '{}'",
            update::source_key("a", "rel-b"),
            removal.group_id
        )),
        [[json!(true)]]
    );
    assert!(live_edges().is_empty());

    // An independent observation of the survivors links them with fresh
    // verified evidence. The removal vacated rel-b's page slot, so the next
    // page after rel-a meets rel-c there.
    let gap = begin("relink-gap", "rel-a");
    let ended = Cell::new(false);
    let c_now = || VerifiedItem {
        account_id: "a".into(),
        item_id: "rel-c".into(),
        kind: Some(Kind::Photo),
        document: 1,
        route: 2,
    };
    let gap_script = |call: Call| -> bool {
        match &call.operation {
            Operation::Current { account, item } => {
                assert_eq!((account.as_str(), item.as_str()), ("a", "rel-a"));
                let reply = Reply::Item(a.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Verify(expected) => {
                if expected.item_id == "rel-c" && ended.get() {
                    let reply = Reply::Item(expected.clone());
                    call.finish(Ok(reply));
                    return true;
                }
                assert!(expected.item_id == "rel-a" || expected.item_id == "rel-c");
                let reply = Reply::Item(expected.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Read(expected) => {
                assert!(expected.item_id == "rel-a" || expected.item_id == "rel-c");
                let reply = Reply::Details(Some(Details::default()));
                call.finish(Ok(reply));
                false
            }
            Operation::Download(expected) => {
                assert!(expected.item_id == "rel-a" || expected.item_id == "rel-c");
                let reply = Reply::Download(photo.clone());
                call.finish(Ok(reply));
                false
            }
            Operation::Next(expected) => {
                if expected.item_id == "rel-a" {
                    let reply = Reply::Next(Next::Item(c_now()));
                    call.finish(Ok(reply));
                } else {
                    assert_eq!(expected.item_id, "rel-c");
                    let reply = Reply::Next(Next::End(c_now()));
                    call.finish(Ok(reply));
                    ended.set(true);
                }
                false
            }
            _ => panic!("unexpected viewer request in the relink fixture"),
        }
    };
    assert_eq!(drive(library, &gap, timeout, gap_script), Outcome::Finished);
    let done = jobs.job("relink-gap").unwrap().unwrap();
    assert_eq!(done.state, State::Done);
    let checkpoint = done.checkpoint.unwrap();
    assert_eq!(
        (
            checkpoint.step,
            checkpoint.anchor.as_str(),
            checkpoint.occurrence.is_some(),
            checkpoint.added,
            checkpoint.matched,
            checkpoint.suppressed,
            checkpoint.failed
        ),
        (2, "rel-c", true, 0, 2, 0, 0)
    );
    // The fresh verified evidence links the survivors directly.
    assert_eq!(
        live_edges(),
        [[json!("AGR_NEXT"), json!("rel-a"), json!("rel-c")]]
    );
    // The retired slide stays retired: no record, no source, no link.
    assert_eq!(
        fixture
            .query("MATCH (s:AGRSource {account_id: 'a', viewer_item: 'rel-b'}) RETURN count(s)"),
        [[json!(0)]]
    );
    // The survivors keep exactly one source each, reverified in place.
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {account_id: 'a'})
             WHERE s.viewer_item IN ['rel-a', 'rel-c']
             RETURN s.viewer_item, count(s) ORDER BY s.viewer_item"
        ),
        [[json!("rel-a"), json!(1)], [json!("rel-c"), json!(1)]]
    );
}

fn seeded() -> (FixtureLibrary, Arc<Writable>) {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    fixture.query("CREATE (:AGRAccount {id: 'a', key: 'fixture@example.invalid', address: 'fixture@example.invalid', imported: true})");
    (fixture, library)
}

/// One scenario of `disposable_neo4j_updates_the_library` on its own fresh instance.
/// Scenarios that build on earlier steps run only in the full test.
macro_rules! focused_update {
    ($($name:ident => $scenario:ident),* $(,)?) => {$(
        #[test]
        #[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
        fn $name() {
            let (fixture, library) = seeded();
            $scenario(&fixture, &library);
        }
    )*};
}

focused_update! {
    disposable_neo4j_update_browses_viewer_order => browse_viewer_order,
    disposable_neo4j_update_recovers_when_worker_closes => recovers_when_desktop_worker_closes,
    disposable_neo4j_update_places_viewer_metadata => places_viewer_metadata_on_the_capture_timeline,
    disposable_neo4j_update_reconciles_qualified_ids => reconciles_a_qualified_id_during_reimport,
    disposable_neo4j_update_preserves_interrupted_order => preserves_verified_order_on_interrupted_playback,
    disposable_neo4j_update_suppresses_marked_slides => suppresses_marked_viewer_slides,
    disposable_neo4j_update_relinks_after_removal => relinks_survivors_after_removal,
}
