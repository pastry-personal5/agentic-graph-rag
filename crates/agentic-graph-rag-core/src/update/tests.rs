use super::*;
use crate::{import::Account, jobs::Request as JobRequest};
use std::{cell::RefCell, collections::VecDeque};

fn item(id: &str, route: u64) -> VerifiedItem {
    VerifiedItem {
        account_id: "library-account".into(),
        item_id: id.into(),
        kind: Some(Kind::Photo),
        document: 1,
        route,
    }
}

fn checkpoint(step: u64, id: &str) -> UpdateCheckpoint {
    UpdateCheckpoint {
        step,
        anchor: id.into(),
        occurrence: Some(id.into()),
        added: step,
        matched: 0,
        suppressed: 0,
        failed: 0,
    }
}

fn job() -> Job {
    Job::new(
        JobRequest {
            id: "job".into(),
            account: Account::new("fixture@example.invalid").unwrap(),
            payload: Payload::Update {
                account_id: "library-account".into(),
                start_item: "a".into(),
            },
        },
        None,
        0,
    )
}

struct Viewer {
    first: VerifiedItem,
    moves: RefCell<VecDeque<Next>>,
    cancel_on_verify: bool,
    stored_photo: Option<Vec<u8>>,
}

impl ViewerSource for Viewer {
    fn open(&self, _: &Request<'_>, account: &str, id: &str) -> Result<VerifiedItem, Stop> {
        assert_eq!(
            (account, id),
            (self.first.account_id.as_str(), self.first.item_id.as_str())
        );
        Ok(self.first.clone())
    }

    fn current(
        &self,
        request: &Request<'_>,
        account: &str,
        id: &str,
    ) -> Result<VerifiedItem, Stop> {
        self.open(request, account, id)
    }

    fn verify(&self, request: &Request<'_>, item: &VerifiedItem) -> Result<VerifiedItem, Stop> {
        if self.cancel_on_verify {
            request.cancel.set();
        }
        Ok(item.clone())
    }

    fn read(&self, _: &Request<'_>, _: &VerifiedItem) -> Result<Option<Details>, Stop> {
        Ok(Some(Details::default()))
    }

    fn fetch(&self, _: &Request<'_>, _: &VerifiedItem) -> Result<Option<Vec<u8>>, Stop> {
        panic!("a retained image should not be downloaded")
    }

    fn download(&self, _: &Request<'_>, _: &VerifiedItem) -> Result<Vec<u8>, Stop> {
        self.stored_photo
            .clone()
            .ok_or_else(|| UpdateReason::PhotoDownloadUnavailable.into())
    }

    fn next(&self, _: &Request<'_>, _: &VerifiedItem) -> Result<Next, Stop> {
        Ok(self.moves.borrow_mut().pop_front().expect("scripted Next"))
    }
}

#[derive(Default)]
struct Store {
    steps: RefCell<Vec<UpdateCheckpoint>>,
    ended: RefCell<Option<UpdateCheckpoint>>,
}

impl UpdateStore for Store {
    fn suppression_revision(&self) -> Result<u64, Stop> {
        Ok(0)
    }
    fn require_import(&self, _: &Job, account: &str) -> Result<(), Stop> {
        assert_eq!(account, "library-account");
        Ok(())
    }

    fn needs_image(&self, _: &VerifiedItem, _: Option<&Details>) -> Result<bool, Stop> {
        Ok(false)
    }

    fn commit(
        &self,
        request: &Request<'_>,
        step: PreparedStep<'_>,
    ) -> Result<UpdateCheckpoint, Stop> {
        match step.image {
            Image::Retained => {}
            Image::StoredPhoto(bytes) => assert_eq!(bytes, b"fixture stored photo"),
            _ => panic!("unexpected image input"),
        }
        assert_eq!(
            step.previous.map_or(0, |saved| saved.step) + 1,
            request.step
        );
        let saved = checkpoint(request.step, &step.item.item_id);
        self.steps.borrow_mut().push(saved.clone());
        Ok(saved)
    }

    fn finish(&self, _: &Request<'_>, saved: &UpdateCheckpoint) -> Result<(), Stop> {
        *self.ended.borrow_mut() = Some(saved.clone());
        Ok(())
    }
}

#[test]
fn resumes_at_the_saved_item_without_committing_it_again() {
    let store = Store::default();
    let mut job = job();
    job.checkpoint = Some(Box::new(checkpoint(2, "b")));
    let next = item("c", 10);
    let viewer = Viewer {
        first: item("b", 9),
        moves: RefCell::new([Next::Item(next.clone()), Next::End(next)].into()),
        cancel_on_verify: false,
        stored_photo: Some(b"fixture stored photo".to_vec()),
    };
    assert_eq!(
        run_foreground(
            &store,
            &viewer,
            &job,
            &Playback::default(),
            Duration::ZERO,
            |_| {}
        ),
        Outcome::Finished
    );
    assert_eq!(*store.steps.borrow(), [checkpoint(3, "c")]);
    assert_eq!(*store.ended.borrow(), Some(checkpoint(3, "c")));
}

#[test]
fn account_switch_during_next_leaves_only_the_verified_starting_item() {
    let store = Store::default();
    let mut next = item("b", 2);
    next.account_id = "another-account".into();
    let viewer = Viewer {
        first: item("a", 1),
        moves: RefCell::new([Next::Item(next)].into()),
        cancel_on_verify: false,
        stored_photo: Some(b"fixture stored photo".to_vec()),
    };
    assert_eq!(
        run_foreground(
            &store,
            &viewer,
            &job(),
            &Playback::default(),
            Duration::ZERO,
            |_| {}
        ),
        Outcome::UpdateInterrupted(UpdateReason::ViewerAccount)
    );
    assert_eq!(*store.steps.borrow(), [checkpoint(1, "a")]);
    assert!(store.ended.borrow().is_none());
}

#[test]
fn stop_after_final_probe_discards_the_prepared_item() {
    let store = Store::default();
    let viewer = Viewer {
        first: item("a", 1),
        moves: RefCell::default(),
        cancel_on_verify: true,
        stored_photo: None,
    };
    assert_eq!(
        run(&store, &viewer, &job(), &Cancel::default(), |_| panic!(
            "progress after Stop"
        )),
        Outcome::Interrupted(Interruption::NotRunning)
    );
    assert!(store.steps.borrow().is_empty());
}

#[test]
fn matches_only_complete_source_metadata_and_keeps_utc_and_local_minutes_apart() {
    let dimensions = (640, 480);
    let keys =
        |name, kind, dimensions, instant, local| match_keys(name, kind, dimensions, instant, local);
    let minute = keys(
        "image.jpg",
        Kind::Photo,
        dimensions,
        Some(-1),
        Some("2026-12-13T10:35"),
    );
    let seconds = keys(
        "image.jpg",
        Kind::Photo,
        dimensions,
        Some(-60_000),
        Some("2026-12-13T10:35:59.999"),
    );
    assert_eq!(minute, seconds);
    assert!(minute.utc.is_some() && minute.local.is_some());
    assert_ne!(minute.utc, minute.local);
    for candidate in [
        keys("image(1).jpg", Kind::Photo, dimensions, Some(-1), None),
        keys("image.jpg", Kind::Video, dimensions, Some(-1), None),
        keys("image.jpg", Kind::Photo, (480, 640), Some(-1), None),
        keys("image.jpg", Kind::Photo, dimensions, Some(0), None),
    ] {
        assert_ne!(minute.utc, candidate.utc);
    }
    for invalid in ["2026-12-13", "2026-12-13T10:35:59Z", "2026-02-30T10:35"] {
        assert_eq!(
            keys("image.jpg", Kind::Photo, dimensions, None, Some(invalid)),
            MatchKeys::default()
        );
    }
    assert_ne!(source_key("first", "a"), source_key("second", "a"));
}

#[test]
fn foreground_requires_a_stored_download_even_for_a_photo_with_a_thumbnail() {
    let store = Store::default();
    let first = item("a", 1);
    let mut viewer = Viewer {
        first: first.clone(),
        moves: RefCell::new([Next::End(first)].into()),
        cancel_on_verify: false,
        stored_photo: None,
    };
    let playback = Playback::default();
    assert_eq!(
        run_foreground(&store, &viewer, &job(), &playback, Duration::ZERO, |_| {}),
        Outcome::UpdateInterrupted(UpdateReason::PhotoDownloadUnavailable),
    );
    assert!(store.steps.borrow().is_empty());

    viewer.stored_photo = Some(b"fixture stored photo".to_vec());
    assert_eq!(
        run_foreground(&store, &viewer, &job(), &playback, Duration::ZERO, |_| {}),
        Outcome::Finished,
    );
    assert_eq!(*store.steps.borrow(), [checkpoint(1, "a")]);
}

#[test]
fn stopping_during_a_dwell_keeps_the_checkpoint_without_advancing() {
    let store = Store::default();
    let viewer = Viewer {
        first: item("a", 1),
        moves: RefCell::new(VecDeque::new()),
        cancel_on_verify: false,
        stored_photo: Some(b"fixture stored photo".to_vec()),
    };
    let playback = Playback::default();
    assert_eq!(
        run_foreground(
            &store,
            &viewer,
            &job(),
            &playback,
            Duration::from_secs(15),
            |_| playback.stop()
        ),
        Outcome::Interrupted(Interruption::NotRunning),
    );
    assert_eq!(*store.steps.borrow(), [checkpoint(1, "a")]);
}

#[test]
fn pause_wakes_an_active_dwell_even_with_a_long_interval() {
    use std::sync::mpsc;

    let playback = Playback::default();
    let (entered, ready) = mpsc::channel();
    std::thread::scope(|scope| {
        let runner = scope.spawn(|| {
            entered.send(()).unwrap();
            playback.wait(Instant::now(), Duration::from_secs(600))
        });
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
        playback.pause();
        let deadline = Instant::now() + Duration::from_secs(2);
        while playback.status() != "paused" && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let paused = playback.status();
        playback.stop();
        assert_eq!(runner.join().unwrap(), Err(Stop::NotRunning));
        assert_eq!(paused, "paused");
    });
}

#[test]
fn pause_preserves_a_verified_in_flight_transition_until_resume() {
    let mut job = job();
    let starting = item("a", 1);
    let destination = item("b", 2);
    job.checkpoint = Some(Box::new(checkpoint(1, "a")));
    let playback = Playback::default();
    let port = ViewerPort::default();
    let viewer = port.attach();
    let timeout = Duration::from_secs(3);
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let store = Store::default();
            let result = run_foreground(&store, &port, &job, &playback, Duration::ZERO, |_| {
                playback.stop();
            });
            (result, store.steps.into_inner())
        });
        let call = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&call.operation, Operation::Current { item, .. } if item == "a"));
        call.finish(Ok(Reply::Item(starting.clone())));
        let call = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&call.operation, Operation::Verify(item) if item == &starting));
        call.finish(Ok(Reply::Item(starting.clone())));
        let advancing = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&advancing.operation, Operation::Next(item) if item == &starting));

        playback.pause();
        advancing.finish(Ok(Reply::Next(Next::Item(destination.clone()))));
        let deadline = Instant::now() + timeout;
        while playback.status() == "pausing" && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let status = playback.status();
        let early_request = viewer.try_recv();
        playback.resume();
        assert_eq!(status, "paused");
        assert!(early_request.is_none());

        let call = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&call.operation, Operation::Verify(item) if item == &destination));
        call.finish(Ok(Reply::Item(destination.clone())));
        let call = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&call.operation, Operation::Read(item) if item == &destination));
        call.finish(Ok(Reply::Details(Some(Details::default()))));
        let call = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&call.operation, Operation::Download(item) if item == &destination));
        call.finish(Ok(Reply::Download(b"fixture stored photo".to_vec())));
        let call = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&call.operation, Operation::Verify(item) if item == &destination));
        call.finish(Ok(Reply::Item(destination)));

        assert_eq!(
            worker.join().unwrap(),
            (
                Outcome::Interrupted(Interruption::NotRunning),
                vec![checkpoint(2, "b")],
            )
        );
        assert!(viewer.try_recv().is_none());
    });
}

#[test]
fn pause_retries_a_read_and_stop_discards_the_in_flight_download() {
    let job = job();
    let source = item("a", 1);
    let playback = Playback::default();
    let port = ViewerPort::default();
    let viewer = port.attach();
    let timeout = Duration::from_secs(3);
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let store = Store::default();
            let result = run_foreground(&store, &port, &job, &playback, Duration::ZERO, |_| {
                panic!("the stopped step reported progress");
            });
            (result, store.steps.into_inner())
        });
        let current = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&current.operation, Operation::Current { item, .. } if item == "a"));
        current.finish(Ok(Reply::Item(source.clone())));
        let verify = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&verify.operation, Operation::Verify(item) if item == &source));
        verify.finish(Ok(Reply::Item(source.clone())));
        let reading = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&reading.operation, Operation::Read(item) if item == &source));
        playback.pause();
        assert!(!reading.is_current());
        reading.finish(Ok(Reply::Details(Some(Details::default()))));
        let deadline = Instant::now() + timeout;
        while playback.status() == "pausing" && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let status = playback.status();
        let early_request = viewer.try_recv();
        playback.resume();
        assert_eq!(status, "paused");
        assert!(early_request.is_none());

        let verify = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&verify.operation, Operation::Verify(item) if item == &source));
        verify.finish(Ok(Reply::Item(source.clone())));
        let retry = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&retry.operation, Operation::Read(item) if item == &source));
        retry.finish(Ok(Reply::Details(Some(Details::default()))));
        let download = viewer.recv_timeout(timeout).unwrap();
        assert!(matches!(&download.operation, Operation::Download(item) if item == &source));
        playback.stop();
        assert!(!download.is_current());
        download.finish(Ok(Reply::Download(b"fixture stored photo".to_vec())));
        assert_eq!(
            worker.join().unwrap(),
            (Outcome::Interrupted(Interruption::NotRunning), vec![])
        );
        assert!(viewer.try_recv().is_none());
    });
}
