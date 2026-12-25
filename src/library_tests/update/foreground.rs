use super::*;

pub(super) fn saves_a_stored_photo_through_the_foreground_port(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use agr_domain::update::{Next, Operation, Playback, Reply, ViewerPort};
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
            follow_up: None,
        },
        limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
    })
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    assert_eq!(claim.job_id, legacy_id);
    writer(library)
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
    assert_eq!(stopped.reason, Some(agr_domain::jobs::Reason::AppClosed));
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
    assert!(!writer(library).needs_image(&retained, None).unwrap());
    let request = JobRequest {
        id: "foreground-stored".into(),
        account: Account::new("fixture@example.invalid").unwrap(),
        payload: Payload::Update {
            account_id: item.account_id.clone(),
            start_item: item.item_id.clone(),
            follow_up: None,
        },
        limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
    };
    let (mut job, seconds) = jobs.begin_update(request.clone(), None, 24).unwrap();
    assert_eq!(seconds, 24);
    let bytes = agr_takeout::testing::jpeg(81);
    let digest = Digest::of(&bytes);
    let mut large = agr_takeout::testing::jpeg(82);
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
                    agr_library::testing::STEP_COMMIT.with(|hook| {
                        hook.replace(Some(Box::new(move || {
                            committing.send(()).unwrap();
                            released.recv_timeout(timeout).unwrap();
                        })));
                    });
                } else if attempt == Attempt::LibraryFailure {
                    FAULT.set(Some(Fault::BeforeCommit));
                }
                let result = update::run_foreground(
                    &writer(library),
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
    jobs.interrupt_update(&job, agr_domain::jobs::Reason::Update(reason))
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
            agr_domain::jobs::Reason::Storage,
        ),
        (
            Attempt::LibraryFailure,
            Outcome::LibraryLost,
            agr_domain::jobs::Reason::LibraryUnavailable,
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
