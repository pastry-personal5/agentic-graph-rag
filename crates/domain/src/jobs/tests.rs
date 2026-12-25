use super::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

fn request(id: &str) -> Request {
    Request {
        id: id.into(),
        account: Account::new(&format!("{id}@example.com")).unwrap(),
        payload: Payload::import(Selection::Folder(format!("/exports/{id}"))),
        limit: crate::ai::DEFAULT_CALL_LIMIT,
    }
}

#[derive(Default)]
struct Memory {
    jobs: Mutex<Vec<Job>>,
    lost: AtomicBool,
    clock: Mutex<u64>,
    /// Delay the reply to Resume, so a claim can come first.
    slow: AtomicBool,
}

impl Memory {
    fn jobs(&self) -> Result<std::sync::MutexGuard<'_, Vec<Job>>, StoreError> {
        if self.lost.load(Ordering::Relaxed) {
            return Err(StoreError::Unavailable);
        }
        Ok(self.jobs.lock().unwrap())
    }

    fn now(&self) -> u64 {
        let mut clock = self.clock.lock().unwrap();
        *clock += 1;
        *clock
    }
}

fn queued(jobs: &[Job]) -> Queued {
    let sequences = || {
        jobs.iter()
            .filter(|job| job.state == State::Queued)
            .map(|job| job.sequence)
    };
    Some((sequences().min()?, sequences().max()?))
}

impl JobStore for &Memory {
    fn recover(&self, app_closed: bool) -> Result<Vec<Job>, StoreError> {
        let mut changed = vec![];
        for job in self.jobs()?.iter_mut() {
            if let Some(event) = job.leftover(app_closed) {
                job.apply(job.generation, &event, None, self.now())?;
                changed.push(job.clone());
            }
        }
        Ok(changed)
    }

    fn add(&self, request: &Request) -> Result<Job, StoreError> {
        let mut jobs = self.jobs()?;
        if let Some(job) = jobs.iter().find(|job| job.id == request.id) {
            return Ok(job.clone());
        }
        let job = Job::new(request.clone(), queued(&jobs), self.now());
        jobs.push(job.clone());
        Ok(job)
    }

    fn apply(&self, id: &str, generation: u64, event: &Event) -> Result<Job, StoreError> {
        let mut jobs = self.jobs()?;
        let ends = queued(&jobs);
        let now = self.now();
        let job = jobs
            .iter_mut()
            .find(|job| job.id == id)
            .ok_or(StoreError::Rejected)?;
        job.apply(generation, event, ends, now)?;
        // A real store adds the follow-up in the commit that marks a run done.
        let limit = job.payload.follow_up();
        if let (Event::Finish, Some(limit)) = (event, limit) {
            job.follow_up_items = Some(1);
            let mut request = request(&follow_up_id(&job.id));
            request.limit = limit;
            let job = job.clone();
            jobs.push(Job::new(request, ends, now));
            return Ok(job);
        }
        let job = job.clone();
        drop(jobs);
        if *event == Event::Resume && self.slow.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(50));
        }
        Ok(job)
    }

    fn claim(&self) -> Result<Option<Job>, StoreError> {
        let next = {
            let jobs = self.jobs()?;
            if jobs.iter().any(|job| job.state == State::Running) {
                return Ok(None);
            }
            jobs.iter()
                .filter(|job| job.state == State::Queued)
                .min_by_key(|job| job.sequence)
                .cloned()
        };
        next.map(|job| self.apply(&job.id, job.generation, &Event::Claim))
            .transpose()
    }

    fn job(&self, id: &str) -> Result<Option<Job>, StoreError> {
        Ok(self.jobs()?.iter().find(|job| job.id == id).cloned())
    }

    fn active(&self) -> Result<Vec<Job>, StoreError> {
        let mut jobs: Vec<_> = self
            .jobs()?
            .iter()
            .filter(|job| matches!(job.state, State::Queued | State::Running | State::Stopped))
            .cloned()
            .collect();
        jobs.sort_by_key(|job| match job.state {
            State::Running => (0, 0),
            State::Queued => (1, job.sequence),
            _ => (2, 0),
        });
        Ok(jobs)
    }

    fn latest(&self) -> Result<Vec<Job>, StoreError> {
        let mut jobs: Vec<_> = self
            .jobs()?
            .iter()
            .filter(|job| matches!(job.state, State::Done | State::Failed))
            .cloned()
            .collect();
        jobs.sort_by_key(|job| std::cmp::Reverse(job.settled_ms));
        let mut seen = std::collections::HashSet::new();
        jobs.retain(|job| seen.insert((job.account.key.clone(), job.payload.kind())));
        Ok(jobs)
    }

    fn history(
        &self,
        kind: Kind,
        _: Option<(u64, &str)>,
        _: usize,
    ) -> Result<Vec<Job>, StoreError> {
        Ok(self
            .jobs()?
            .iter()
            .filter(|job| job.payload.kind() == kind)
            .cloned()
            .collect())
    }

    fn missing_thumbnails(&self) -> Result<u64, StoreError> {
        Ok(0)
    }
}

enum Step {
    End(Outcome),
    /// Commit Done the way a real runner's last write does.
    Finish,
    /// Report the start, then wait until a command cancels the run.
    Wait(mpsc::Sender<()>),
}

struct Script<'a> {
    store: &'a Memory,
    steps: Mutex<VecDeque<Step>>,
    ran: Mutex<Vec<String>>,
    ready: AtomicBool,
}

impl<'a> Script<'a> {
    fn new(store: &'a Memory, steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            store,
            steps: Mutex::new(steps.into_iter().collect()),
            ran: Mutex::default(),
            ready: AtomicBool::new(true),
        }
    }
}

impl JobRunner for &Script<'_> {
    fn run(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
        self.ran.lock().unwrap().push(job.id.clone());
        report(Phase::Importing, Some(Progress::default()));
        let step = self.steps.lock().unwrap().pop_front();
        match step.unwrap_or(Step::Finish) {
            Step::End(outcome) => outcome,
            Step::Finish => {
                self.store
                    .apply(&job.id, job.generation, &Event::Finish)
                    .unwrap();
                Outcome::Finished
            }
            Step::Wait(started) => {
                started.send(()).unwrap();
                while !cancel.is_set() {
                    thread::sleep(Duration::from_millis(1));
                }
                Outcome::Interrupted(Interruption::NotRunning)
            }
        }
    }

    fn source_ready(&self, _: &Job) -> bool {
        self.ready.load(Ordering::Relaxed)
    }
}

type Queue<'a> = JobQueue<&'a Memory, &'a Script<'a>>;

fn open<'a>(store: &'a Memory, script: &'a Script<'a>, app_closed: bool) -> Queue<'a> {
    JobQueue::open(store, script, app_closed, Box::new(|_| {})).unwrap()
}

fn state(store: &Memory, id: &str) -> (State, Option<Reason>) {
    let job = (&store).job(id).unwrap().unwrap();
    (job.state, job.reason)
}

#[test]
fn a_finished_run_also_announces_its_follow_up() {
    let store = Memory::default();
    let script = Script::new(&store, []);
    let (notices, changed) = mpsc::channel();
    let queue = JobQueue::open(
        &store,
        &script,
        true,
        Box::new(move |notice| {
            if let Notice::Changed(job) = notice {
                notices.send((job.id, job.state)).unwrap();
            }
        }),
    )
    .unwrap();
    let mut first = request("first");
    first.payload = first.payload.with_follow_up(Some(7));
    queue.start(&first).unwrap();
    assert!(queue.run_next().unwrap());
    assert_eq!(
        changed.try_iter().collect::<Vec<_>>(),
        [
            ("first".to_owned(), State::Queued),
            ("first".to_owned(), State::Running),
            ("first".to_owned(), State::Done),
            ("first-follow-up".to_owned(), State::Queued),
        ]
    );
}

#[test]
fn codes_round_trip() {
    for state in State::ALL {
        assert_eq!(State::from_code(state.code()), Some(state));
    }
    let reasons = [
        Reason::AppClosed,
        Reason::Internal,
        Reason::LibraryUnavailable,
        Reason::Owner,
        Reason::Storage,
        Reason::CallLimit,
    ];
    let mut codes = std::collections::HashSet::new();
    for reason in reasons
        .into_iter()
        .chain(Interruption::ALL.map(Reason::Source))
        .chain(UpdateReason::ALL.map(Reason::Update))
        .chain(crate::ai::WaitReason::ALL.map(Reason::Wait))
    {
        assert_eq!(Reason::from_code(&reason.code()), Some(reason));
        assert!(codes.insert(reason.code()), "{} repeats", reason.code());
    }
}

#[test]
fn only_the_documented_transitions_are_allowed() {
    let source = Reason::Source(Interruption::SourceChanged);
    let events = [
        Event::Claim,
        Event::Interrupt(Reason::Owner),
        Event::Interrupt(Reason::AppClosed),
        Event::Resume,
        Event::Cancel,
        Event::Finish,
        Event::Fail(Reason::Internal),
        Event::Choose(Selection::Folder("/other".into())),
    ];
    use State as S;
    for (from, allowed) in [
        (
            S::Queued,
            [
                Some(S::Running),
                None,
                Some(S::Stopped),
                None,
                Some(S::Canceled),
                None,
                None,
                None,
            ],
        ),
        (
            S::Running,
            [
                None,
                Some(S::Stopped),
                Some(S::Stopped),
                None,
                Some(S::Canceled),
                Some(S::Done),
                Some(S::Failed),
                None,
            ],
        ),
        (
            S::Stopped,
            [
                None,
                None,
                None,
                Some(S::Queued),
                Some(S::Canceled),
                None,
                None,
                Some(S::Stopped),
            ],
        ),
        (S::Done, [None; 8]),
        (S::Failed, [None; 8]),
        (S::Canceled, [None; 8]),
    ] {
        for (event, expected) in events.iter().zip(allowed) {
            let mut job = Job::new(request("a"), None, 1);
            (job.state, job.reason) = (from, Some(source));
            let before = job.clone();
            let result = job.apply(0, event, None, 2);
            assert_eq!(result.is_ok(), expected.is_some(), "{from:?} {event:?}");
            match expected {
                Some(state) => {
                    assert_eq!(job.state, state);
                    assert_eq!(job.generation, u64::from(from == S::Running));
                }
                None => assert_eq!(job, before),
            }
        }
    }
    // A command based on an earlier run changes nothing.
    let mut job = Job::new(request("a"), None, 1);
    assert_eq!(job.apply(1, &Event::Claim, None, 2), Err(Rejected));
}

#[test]
fn a_claimed_job_uses_only_phases_reported_by_its_runner() {
    let store = Memory::default();
    let script = Script::new(&store, [Step::Finish]);
    let phases = Arc::new(Mutex::new(Vec::new()));
    let reported = Arc::clone(&phases);
    let queue = JobQueue::open(
        &store,
        &script,
        true,
        Box::new(move |notice| match notice {
            Notice::Snapshot(snapshot) => {
                for view in snapshot.jobs {
                    if view.job.state == State::Running {
                        reported.lock().unwrap().push(view.phase);
                    }
                }
            }
            Notice::Progress { phase, .. } => reported.lock().unwrap().push(Some(phase)),
            _ => {}
        }),
    )
    .unwrap();
    queue.start(&request("a")).unwrap();
    queue.run_next().unwrap();
    assert_eq!(*phases.lock().unwrap(), [None, Some(Phase::Importing)]);
}

#[test]
fn a_resumed_job_goes_ahead_without_interrupting_the_running_one() {
    let store = Memory::default();
    let (started, wait) = mpsc::channel();
    let script = Script::new(
        &store,
        [
            Step::Wait(started.clone()),
            Step::Wait(started),
            Step::Finish,
        ],
    );
    let queue = open(&store, &script, true);
    for id in ["a", "b", "c"] {
        queue.start(&request(id)).unwrap();
    }
    // Repeating a request does not add a job.
    queue.start(&request("a")).unwrap();
    assert_eq!(queue.snapshot().unwrap().jobs.len(), 3);
    thread::scope(|scope| {
        let worker = scope.spawn(|| while queue.run_next().unwrap() {});
        wait.recv().unwrap();
        assert!(!queue.run_next().unwrap(), "only one job runs");
        queue.stop("a", 0).unwrap();
        wait.recv().unwrap();
        assert_eq!(state(&store, "b").0, State::Running);
        queue.resume("a", 1).unwrap();
        assert_eq!(state(&store, "b").0, State::Running);
        let views = queue.snapshot().unwrap().jobs;
        assert_eq!(
            views
                .iter()
                .map(|view| (view.job.id.as_str(), view.position))
                .collect::<Vec<_>>(),
            [("b", None), ("a", Some(1)), ("c", Some(2))]
        );
        assert_eq!(queue.view("c").unwrap().unwrap().position, Some(2));
        assert_eq!(views[0].phase, Some(Phase::Importing));
        queue.cancel("b", 0).unwrap();
        worker.join().unwrap();
    });
    assert_eq!(*script.ran.lock().unwrap(), ["a", "b", "a", "c"]);
    assert_eq!(state(&store, "a").0, State::Done);
    assert_eq!(state(&store, "b").0, State::Canceled);
}

#[test]
fn resuming_never_ends_the_run_it_leads_to() {
    let store = Memory::default();
    let (started, wait) = mpsc::channel();
    let script = Script::new(&store, [Step::Wait(started)]);
    open(&store, &script, true).start(&request("a")).unwrap();
    let queue = open(&store, &script, true);
    store.slow.store(true, Ordering::Relaxed);
    thread::scope(|scope| {
        let worker = scope.spawn(|| while !queue.run_next().unwrap() {});
        queue.resume("a", 0).unwrap();
        wait.recv().unwrap();
        thread::sleep(Duration::from_millis(50));
        let phase = queue.view("a").unwrap().unwrap().phase;
        queue.cancel("a", 0).unwrap();
        worker.join().unwrap();
        assert_eq!(phase, Some(Phase::Importing), "the run is still going");
    });
}

#[test]
fn the_job_resumed_last_runs_first() {
    let store = Memory::default();
    let script = Script::new(&store, []);
    let queue = open(&store, &script, true);
    for id in ["a", "b", "c"] {
        queue.start(&request(id)).unwrap();
    }
    drop(queue);
    let queue = open(&store, &script, true);
    for id in ["a", "b", "c"] {
        assert_eq!(state(&store, id), (State::Stopped, Some(Reason::AppClosed)));
    }
    assert!(!queue.run_next().unwrap(), "nothing runs until resumed");
    queue.resume("a", 0).unwrap();
    queue.resume("b", 0).unwrap();
    while queue.run_next().unwrap() {}
    assert_eq!(*script.ran.lock().unwrap(), ["b", "a"]);
    // App-closed jobs wait in Jobs without counting as problems.
    assert!(queue.snapshot().unwrap().troubles.is_empty());
}

#[test]
fn every_interruption_has_one_outcome() {
    for reason in Interruption::ALL {
        let store = Memory::default();
        let script = Script::new(&store, [Step::End(Outcome::Interrupted(reason))]);
        let queue = open(&store, &script, true);
        queue.start(&request("a")).unwrap();
        assert!(queue.run_next().unwrap());
        use Interruption as I;
        let source = Some(Reason::Source(reason));
        let expected = match reason {
            // A command settles the job first. Without one it stays Running.
            I::NotRunning => (State::Running, None),
            I::MissingPart
            | I::MixedExport
            | I::RepeatedPart
            | I::SourceChanged
            | I::SourceUnavailable
            | I::UnsupportedSource => (State::Stopped, source),
            I::BatchKeyConflict
            | I::RequestConflict
            | I::StaleCursor
            | I::UnknownSession
            | I::WrongAccount => (State::Failed, Some(Reason::Internal)),
            _ => (State::Failed, source),
        };
        assert_eq!(state(&store, "a"), expected, "{reason:?}");
        let snapshot = queue.snapshot().unwrap();
        assert_eq!(
            snapshot.troubles.len(),
            usize::from(reason != I::NotRunning)
        );
    }
}

#[test]
fn account_conflict_details_stay_with_the_failed_job() {
    let store = Memory::default();
    let details = crate::import::AccountConflictDetails {
        gui_input: "pastry.personal8".into(),
        account_yaml_input: "another.person@gmail.com".into(),
        gui_match: "pastry.personal8".into(),
        account_yaml_match: "another.person".into(),
    };
    let script = Script::new(
        &store,
        [Step::End(Outcome::AccountConflict(details.clone()))],
    );
    let queue = open(&store, &script, true);
    queue.start(&request("account-conflict")).unwrap();
    assert!(queue.run_next().unwrap());
    let job = (&store).job("account-conflict").unwrap().unwrap();
    assert_eq!(
        job.reason,
        Some(Reason::Source(Interruption::AccountConflict))
    );
    assert_eq!(
        job.reason_detail.as_deref(),
        Some(serde_json::to_string(&details).unwrap().as_str())
    );
    // Stopped, not Failed: the owner can correct the file, choose the export
    // again, and resume this job.
    assert_eq!(job.state, State::Stopped);
    // QML reads camelCase keys from the stored detail.
    let detail = job.reason_detail.unwrap();
    assert!(detail.contains("\"guiInput\""), "{detail}");
    assert!(detail.contains("\"accountYamlInput\""), "{detail}");
}

#[test]
fn a_source_problem_blocks_resume_until_the_source_opens() {
    let store = Memory::default();
    let missing = Outcome::Interrupted(Interruption::SourceUnavailable);
    let script = Script::new(&store, [Step::End(missing), Step::End(Outcome::Storage)]);
    let queue = open(&store, &script, true);
    let mut request = request("a");
    request.payload = Payload::Import {
        selection: request.payload.export().unwrap().clone(),
        reimport: true,
        look_up_capture_places: false,
        follow_up: None,
    };
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    script.ready.store(false, Ordering::Relaxed);
    let actions = || queue.view("a").unwrap().unwrap().actions;
    let mut expected = Actions {
        stop: false,
        resume: false,
        cancel: true,
        choose: true,
    };
    assert_eq!(actions(), expected);
    assert_eq!(queue.resume("a", 1), Err(StoreError::Rejected));
    let other = Selection::Folder("/moved".into());
    assert_eq!(
        queue.choose("a", 1, other.clone()).unwrap().payload,
        Payload::Import {
            selection: other.clone(),
            reimport: true,
            look_up_capture_places: false,
            follow_up: None,
        }
    );
    script.ready.store(true, Ordering::Relaxed);
    expected.resume = true;
    assert_eq!(actions(), expected);
    queue.resume("a", 1).unwrap();
    queue.run_next().unwrap();
    assert_eq!(state(&store, "a"), (State::Stopped, Some(Reason::Storage)));
    assert_eq!(
        queue.choose("a", 2, other),
        Err(StoreError::Rejected),
        "only a source problem takes another export"
    );
}

#[test]
fn a_lost_library_stops_its_job_and_keeps_the_queue() {
    let store = Memory::default();
    let script = Script::new(&store, [Step::End(Outcome::LibraryLost)]);
    let queue = open(&store, &script, true);
    queue.start(&request("a")).unwrap();
    queue.start(&request("b")).unwrap();
    assert_eq!(queue.run_next(), Err(StoreError::Unavailable));
    assert_eq!(state(&store, "a").0, State::Running);
    store.lost.store(true, Ordering::Relaxed);
    assert_eq!(queue.stop("a", 0), Err(StoreError::Unavailable));
    store.lost.store(false, Ordering::Relaxed);
    drop(queue);

    let queue = open(&store, &script, false);
    assert_eq!(
        state(&store, "a"),
        (State::Stopped, Some(Reason::LibraryUnavailable))
    );
    while queue.run_next().unwrap() {}
    assert_eq!(state(&store, "b").0, State::Done);
    assert!(matches!(
        queue.snapshot().unwrap().troubles.as_slice(),
        [Trouble::Stopped(job)] if job.id == "a"
    ));
}

#[test]
fn closing_ends_the_run_and_writes_no_state() {
    let store = Memory::default();
    let (started, wait) = mpsc::channel();
    let script = Script::new(&store, [Step::Wait(started)]);
    let queue = open(&store, &script, true);
    queue.start(&request("a")).unwrap();
    queue.start(&request("b")).unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| while queue.run_next().unwrap() {});
        wait.recv().unwrap();
        queue.close();
        worker.join().unwrap();
    });
    assert_eq!(state(&store, "a").0, State::Running);
    assert_eq!(state(&store, "b").0, State::Queued);
}

#[test]
fn only_an_accounts_latest_import_is_a_problem() {
    let store = Memory::default();
    let damaged = Outcome::Interrupted(Interruption::SourceDamaged);
    let script = Script::new(&store, [Step::End(damaged), Step::Finish, Step::Finish]);
    let queue = open(&store, &script, true);
    let again = |id: &str| Request {
        account: request("a").account,
        ..request(id)
    };
    queue.start(&request("a")).unwrap();
    queue.run_next().unwrap();
    assert!(matches!(
        queue.snapshot().unwrap().troubles.as_slice(),
        [Trouble::Failed(_)]
    ));
    queue.start(&again("second")).unwrap();
    queue.run_next().unwrap();
    assert!(queue.snapshot().unwrap().troubles.is_empty());
    queue.start(&again("third")).unwrap();
    queue.run_next().unwrap();
    store.jobs.lock().unwrap()[2].progress = Some(Progress {
        failed: 2,
        ..Progress::default()
    });
    assert!(matches!(
        queue.snapshot().unwrap().troubles.as_slice(),
        [Trouble::FailedEntries(job)] if job.id == "third"
    ));
}

#[test]
fn import_and_update_share_queue_but_keep_separate_history_and_problems() {
    let store = Memory::default();
    let script = Script::new(
        &store,
        [
            Step::End(Outcome::Interrupted(Interruption::SourceDamaged)),
            Step::End(Outcome::UpdateInterrupted(UpdateReason::AccountUnclear)),
            Step::Finish,
        ],
    );
    let queue = open(&store, &script, true);
    let import = request("import");
    let update = Request {
        id: "update".into(),
        account: import.account.clone(),
        payload: Payload::Update {
            account_id: "account".into(),
            start_item: "item".into(),
            follow_up: None,
        },
        limit: crate::ai::DEFAULT_CALL_LIMIT,
    };
    queue.start(&import).unwrap();
    queue.start(&update).unwrap();
    queue.run_next().unwrap();
    queue.run_next().unwrap();
    let stopped = queue.view(&update.id).unwrap().unwrap();
    assert_eq!(
        stopped.job.reason,
        Some(Reason::Update(UpdateReason::AccountUnclear))
    );
    assert!(stopped.actions.resume);
    assert!(!stopped.actions.choose);
    queue.resume(&update.id, stopped.job.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(*script.ran.lock().unwrap(), ["import", "update", "update"]);
    assert!(
        matches!(queue.snapshot().unwrap().troubles.as_slice(), [Trouble::Failed(job)] if job.id == "import")
    );
    assert_eq!(
        queue.history(Kind::Import, None, 10).unwrap()[0].id,
        "import"
    );
    assert_eq!(
        queue.history(Kind::Update, None, 10).unwrap()[0].id,
        "update"
    );
}

#[test]
fn update_run_reasons_round_trip_and_settle_by_kind_of_failure() {
    for reason in UpdateReason::ALL {
        let store = Memory::default();
        let script = Script::new(&store, [Step::End(Outcome::UpdateInterrupted(reason))]);
        let queue = open(&store, &script, true);
        let job = Request {
            payload: Payload::Update {
                account_id: "account".into(),
                start_item: "item".into(),
                follow_up: None,
            },
            ..request("update")
        };
        queue.start(&job).unwrap();
        queue.run_next().unwrap();
        let expected = if matches!(
            reason,
            UpdateReason::ImportIncomplete | UpdateReason::RepeatedItem
        ) {
            State::Failed
        } else {
            State::Stopped
        };
        assert_eq!(
            state(&store, "update"),
            (expected, Some(Reason::Update(reason)))
        );
        assert_eq!(
            Reason::from_code(&Reason::Update(reason).code()),
            Some(Reason::Update(reason))
        );
    }
}
