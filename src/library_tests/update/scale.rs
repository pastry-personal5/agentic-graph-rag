use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance for the 100,000-item synthetic chain"]
pub(super) fn disposable_neo4j_measures_update_steps() {
    use agr_domain::jobs::Reason;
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
                    follow_up: None,
                },
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap();
    let claim = job.claim();
    let cancel = Cancel::default();
    let commit = |step, item, previous| {
        writer(&library)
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
            agr_library::testing::STEP_COMMIT.with(|hook| {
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
