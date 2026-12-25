use super::*;

/// A fresh library holding the account the umbrella run creates first.
/// Stage 6 "Shared removal" addition: after a removal retires the middle of a
/// verified chain, an independent observation of the surviving occurrences
/// links them with fresh verified evidence and revives nothing the removal
/// retired.
pub(super) fn relinks_survivors_after_removal(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    use agr_domain::update::{Call, Next, Operation, Playback, Reply, ViewerPort};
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
                    &writer(library),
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
    let photo = agr_takeout::testing::jpeg(732);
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
                    follow_up: None,
                },
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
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
