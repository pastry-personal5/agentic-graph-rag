use super::*;

/// Stage 4 foreground suppression: a marked slide advances without any
/// acquisition for it, a cleared marker forces fresh verified acquisition, and
/// a removal marking an unavailable slide settles without evidence or a visible
/// endpoint. The writer's marker rules also reach a migrated legacy record.
pub(super) fn suppresses_marked_viewer_slides(fixture: &FixtureLibrary, library: &Arc<Writable>) {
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
    let owner = library.lock_playback().unwrap();
    let account = Account::new("fixture@example.invalid").unwrap();
    let photo = agr_takeout::testing::jpeg(731);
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
            follow_up: None,
        },
        limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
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
    let marked_settled = writer(library)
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
        writer(library).commit(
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
        writer(library).commit(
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
