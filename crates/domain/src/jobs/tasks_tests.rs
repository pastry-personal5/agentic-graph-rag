use super::*;
use crate::{
    ai::{self, Grants, Kind, Preferences, Support, Unsupported},
    import::Account,
    jobs::{Calls, Event, Payload, Reason, Request, Selection},
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};

/// One job with its tasks and attempts, changed as the Neo4j adapter does.
struct Memory {
    inner: Mutex<Inner>,
}

struct Inner {
    job: Job,
    /// Whether every task is at a web search.
    search: bool,
    /// Item ID to its input revision. Removal deletes the entry.
    items: BTreeMap<String, String>,
    tasks: BTreeMap<String, AiTask>,
    attempts: BTreeMap<String, Attempt>,
}

impl Memory {
    fn new(limit: u32, items: &[&str]) -> Self {
        let request = Request {
            id: "job".into(),
            account: Account::new("owner@example.com").unwrap(),
            payload: Payload::import(Selection::Folder("/export".into())),
            limit,
        };
        let mut job = Job::new(request, None, 1);
        job.apply(0, &Event::Claim, None, 2).unwrap();
        let memory = Self {
            inner: Mutex::new(Inner {
                job,
                search: false,
                items: items
                    .iter()
                    .map(|item| (item.to_string(), format!("{item}-v1")))
                    .collect(),
                tasks: BTreeMap::new(),
                attempts: BTreeMap::new(),
            }),
        };
        let items: Vec<String> = items.iter().map(|item| item.to_string()).collect();
        memory
            .plan(&memory.claim(), Task::BuildTriples, &items)
            .unwrap();
        memory
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
    }

    fn claim(&self) -> Claim {
        self.lock().job.claim()
    }

    fn calls(&self) -> Calls {
        self.lock().job.calls
    }

    fn event(&self, event: Event) {
        let mut inner = self.lock();
        let generation = inner.job.generation;
        inner.job.apply(generation, &event, None, 3).unwrap();
        if event == Event::Cancel {
            inner.attempts.values_mut().for_each(|a| a.result = None);
        }
    }

    fn states(&self) -> Vec<TaskState> {
        self.lock().tasks.values().map(|task| task.state).collect()
    }

    /// What the app does when it first reopens the library.
    fn reopen(&self) {
        let mut inner = self.lock();
        let Inner { job, attempts, .. } = &mut *inner;
        attempts
            .values_mut()
            .filter(|attempt| attempt.settled.is_none())
            .for_each(|attempt| abandon(attempt, &mut job.calls));
    }
}

impl TaskStore for Memory {
    fn plan(&self, claim: &Claim, category: Task, items: &[String]) -> Result<(), StoreError> {
        let mut inner = self.lock();
        for item in items {
            let task = AiTask {
                job_id: claim.job_id.clone(),
                item: item.clone(),
                category,
                state: TaskState::Ready,
                attempts: 0,
                frame: None,
            };
            inner.tasks.entry(task.key()).or_insert(task);
        }
        Ok(())
    }

    fn wake(&self, _: &Claim) -> Result<(), StoreError> {
        for task in self.lock().tasks.values_mut() {
            if let TaskState::Waiting(_) = task.state {
                task.state = TaskState::Ready;
            }
        }
        Ok(())
    }

    fn lease(&self, claim: &Claim, limit: usize) -> Result<Vec<Lease>, StoreError> {
        let mut inner = self.lock();
        if inner.job.claim() != *claim || inner.job.state != State::Running {
            return Err(StoreError::Rejected);
        }
        let Inner {
            tasks,
            attempts,
            items,
            search,
            ..
        } = &mut *inner;
        Ok(tasks
            .values_mut()
            .filter(|task| match task.state {
                TaskState::Ready => true,
                TaskState::Leased(generation) => generation != claim.generation,
                _ => false,
            })
            .take(limit)
            .map(|task| {
                task.state = TaskState::Leased(claim.generation);
                let key = task.key();
                Lease {
                    task: task.clone(),
                    generation: claim.generation,
                    revision: items[&task.item].clone(),
                    held: attempts
                        .values()
                        .find(|attempt| attempt.task == key && attempt.result.is_some())
                        .map(|attempt| attempt.id.clone()),
                    search: *search,
                }
            })
            .collect())
    }

    fn reserve(
        &self,
        lease: &Lease,
        metered: bool,
        default_limit: u32,
    ) -> Result<Option<Attempt>, StoreError> {
        let mut inner = self.lock();
        let key = lease.task.key();
        if inner.job.generation != lease.generation
            || inner.job.state != State::Running
            || inner.tasks[&key].state != TaskState::Leased(lease.generation)
        {
            return Err(StoreError::Rejected);
        }
        if metered && !inner.job.calls.reserve(default_limit) {
            return Ok(None);
        }
        let task = inner.tasks.get_mut(&key).unwrap();
        task.attempts += 1;
        let attempt = Attempt {
            id: format!("{key}#{}", task.attempts),
            task: key,
            job_id: lease.task.job_id.clone(),
            metered,
            revision: lease.revision.clone(),
            settled: None,
            result: None,
        };
        inner.attempts.insert(attempt.id.clone(), attempt.clone());
        Ok(Some(attempt))
    }

    fn release(&self, attempt_id: &str) -> Result<(), StoreError> {
        let mut inner = self.lock();
        let Inner { job, attempts, .. } = &mut *inner;
        let attempt = attempts.get_mut(attempt_id).ok_or(StoreError::Rejected)?;
        if attempt.settled.is_none() {
            attempt.settled = Some(Settlement::Released);
            if attempt.metered {
                job.calls.settle(false);
            }
        }
        Ok(())
    }

    fn settle(&self, attempt_id: &str, result: Option<&str>) -> Result<Attempt, StoreError> {
        let mut inner = self.lock();
        let Inner {
            job,
            attempts,
            tasks,
            ..
        } = &mut *inner;
        let attempt = attempts.get_mut(attempt_id).ok_or(StoreError::Rejected)?;
        let keep = job.state != State::Canceled
            && tasks
                .get(&attempt.task)
                .is_some_and(|task| task.state != TaskState::Failed);
        if attempt.settle(result, keep) && attempt.metered {
            job.calls.settle(true);
        }
        Ok(attempt.clone())
    }

    fn publish(&self, lease: &Lease, attempt_id: &str) -> Result<bool, StoreError> {
        let mut inner = self.lock();
        let current = inner.items.get(&lease.task.item).cloned();
        let attempt = inner.attempts[attempt_id].clone();
        if !fence(&inner.job, lease, current.as_deref(), &attempt) {
            if current.as_deref() != Some(attempt.revision.as_str()) {
                inner.attempts.get_mut(attempt_id).unwrap().result = None;
                let task = inner.tasks.get_mut(&lease.task.key()).unwrap();
                if task.state == TaskState::Leased(lease.generation) {
                    task.state = TaskState::Ready;
                }
            }
            return Ok(false);
        }
        inner.tasks.get_mut(&lease.task.key()).unwrap().state = TaskState::Done;
        inner.attempts.get_mut(attempt_id).unwrap().result = None;
        Ok(true)
    }

    fn park(&self, lease: &Lease, wait: Wait) -> Result<(), StoreError> {
        let mut inner = self.lock();
        let task = inner.tasks.get_mut(&lease.task.key()).unwrap();
        if task.state == TaskState::Leased(lease.generation) {
            task.state = TaskState::Waiting(wait);
        }
        Ok(())
    }

    fn fail(&self, lease: &Lease) -> Result<(), StoreError> {
        let mut inner = self.lock();
        let task = inner.tasks.get_mut(&lease.task.key()).unwrap();
        if task.state == TaskState::Leased(lease.generation) {
            task.state = TaskState::Failed;
            inner.job.calls.failed += 1;
        }
        Ok(())
    }
}

/// Answers from a script, then from the fallback, and records every send.
struct Script {
    replies: Mutex<VecDeque<Reply>>,
    fallback: Reply,
    sent: Mutex<Vec<String>>,
    slept: Mutex<Vec<Duration>>,
}

impl Script {
    fn new(replies: Vec<Reply>, fallback: Reply) -> Self {
        Self {
            replies: Mutex::new(replies.into()),
            fallback,
            sent: Mutex::default(),
            slept: Mutex::default(),
        }
    }

    fn answering() -> Self {
        Self::new(vec![], Reply::Answer("title".into()))
    }
}

impl Provider for Script {
    fn send(&self, attempt: &Attempt, _: &Call) -> Reply {
        self.sent.lock().unwrap().push(attempt.id.clone());
        let next = self.replies.lock().unwrap().pop_front();
        next.unwrap_or_else(|| self.fallback.clone())
    }

    fn slept(&self, _: &Lease, _: &str, time: Duration) {
        self.slept.lock().unwrap().push(time);
    }
}

#[derive(Default)]
struct Steps(Mutex<Vec<Duration>>);

impl Clock for Steps {
    fn sleep(&self, delay: Duration) {
        self.0.lock().unwrap().push(delay);
    }
}

fn profile(kind: Kind) -> Profile {
    Profile {
        task: Task::BuildTriples,
        backend: "backend".into(),
        revision: 1,
        kind,
        profile_home: String::new(),
        endpoint: String::new(),
        think: false,
        model: "model".into(),
        effort: None,
        effort_explicit: None,
        grants: Grants::default(),
    }
}

fn run_with(
    store: &Memory,
    provider: &dyn Provider,
    clock: &Steps,
    resolve: &Resolve<'_>,
) -> Option<Outcome> {
    let cancel = Cancel::default();
    Dispatcher {
        store,
        provider,
        clock,
        profile: resolve,
        default_limit: 5,
        throttle: Throttle::Off,
        workers: 2,
        cancel: &cancel,
    }
    .run(&store.claim())
}

fn run(store: &Memory, provider: &dyn Provider, kind: Kind) -> Option<Outcome> {
    run_with(store, provider, &Steps::default(), &move |_| {
        Ok(profile(kind))
    })
}

#[test]
fn remote_calls_and_searches_consume_units_and_local_calls_do_not() {
    let store = Memory::new(10, &["a", "b"]);
    assert_eq!(run(&store, &Script::answering(), Kind::Codex), None);
    assert_eq!(store.calls().used, 2);
    assert_eq!(store.states(), [TaskState::Done; 2]);

    for kind in [Kind::Ollama, Kind::Omlx] {
        let store = Memory::new(10, &["a"]);
        assert_eq!(run(&store, &Script::answering(), kind), None);
        assert_eq!((store.calls().used, store.calls().reserved), (0, 0));
        assert_eq!(store.lock().attempts.len(), 1, "unmetered still records");
    }

    let store = Memory::new(10, &["a"]);
    let lease = store.lease(&store.claim(), 1).unwrap().remove(0);
    let free = Script::answering();
    let cancel = Cancel::default();
    let dispatcher = Dispatcher {
        store: &store,
        provider: &free,
        clock: &Steps::default(),
        profile: &|_| Ok(profile(Kind::Ollama)),
        default_limit: 5,
        throttle: Throttle::Off,
        workers: 2,
        cancel: &cancel,
    };
    let sent = dispatcher.attempt(&lease, &search_call());
    assert!(matches!(sent, Ok((Sent::Answer(_), None))));
    assert_eq!(store.calls().used, 1);
}

fn search_call() -> Call {
    Call::Search {
        source: crate::web::Source::Wikipedia,
        search: crate::web::Search {
            term: "kayak".into(),
            context: None,
            question: crate::web::Question::Background,
        },
        signature: String::new(),
    }
}

/// Run every task of `store` with `call`, pausing two seconds after AI calls.
fn run_call(
    store: &Memory,
    provider: &dyn Provider,
    clock: &Steps,
    call: &Call,
) -> Option<Outcome> {
    let cancel = Cancel::default();
    Dispatcher {
        store,
        provider,
        clock,
        profile: &|_| Ok(profile(Kind::Codex)),
        default_limit: 5,
        throttle: Throttle::Seconds(2),
        workers: 2,
        cancel: &cancel,
    }
    .run_prepared(&store.claim(), |_, _| {
        Ok(Preparation::Send(Box::new(call.clone())))
    })
}

#[test]
fn a_search_waits_as_the_service_asks_and_then_parks() {
    let later = |sent, seconds: Option<u64>| Reply::Later {
        sent,
        wait: seconds.map(Duration::from_secs),
    };
    let unavailable = Outcome::Waiting(WaitReason::WebSearch);
    for (replies, state, waited, used, sent) in [
        // An answer after a wait. The Sleep interval is for AI backends.
        (
            vec![later(true, Some(3)), Reply::Answer("pages".into())],
            TaskState::Done,
            3,
            2,
            2,
        ),
        // Three requests are the most, and only sent ones use a unit.
        (
            vec![
                later(true, Some(3)),
                later(false, Some(4)),
                later(true, Some(5)),
            ],
            TaskState::Waiting(Wait::Reason(WaitReason::WebSearch)),
            7,
            2,
            3,
        ),
        // A wait that is too long isn't waited for.
        (
            vec![later(true, None)],
            TaskState::Waiting(Wait::Reason(WaitReason::WebSearch)),
            0,
            1,
            1,
        ),
    ] {
        let store = Memory::new(10, &["a"]);
        let provider = Script::new(replies, Reply::Unknown);
        let clock = Steps::default();
        let ended = run_call(&store, &provider, &clock, &search_call());
        assert_eq!(store.states(), [state]);
        assert_eq!(
            ended,
            (state != TaskState::Done).then_some(unavailable.clone())
        );
        let slept: Duration = clock.0.lock().unwrap().iter().sum();
        assert_eq!(slept, Duration::from_secs(waited));
        assert_eq!((store.calls().used, store.calls().reserved), (used, 0));
        assert_eq!(provider.sent.lock().unwrap().len(), sent);
        assert!(provider.slept.lock().unwrap().is_empty());
    }
}

#[test]
fn a_reading_request_is_sent_once() {
    let store = Memory::new(10, &["a"]);
    let provider = Script::new(vec![], Reply::Failed { retry: true });
    let call = Call::Analysis {
        profile: profile(Kind::Codex),
        prompt: String::new(),
        signature: String::new(),
        evidence: vec![],
        pass: crate::evidence::Pass::Read,
        provider_version: None,
    };
    run_call(&store, &provider, &Steps::default(), &call);
    assert_eq!(store.states(), [TaskState::Failed]);
    assert_eq!(store.calls().used, 1);
}

#[test]
fn searches_run_one_at_a_time() {
    static RUNNING: AtomicUsize = AtomicUsize::new(0);
    static MOST: AtomicUsize = AtomicUsize::new(0);
    struct Slow;
    impl Provider for Slow {
        fn send(&self, _: &Attempt, _: &Call) -> Reply {
            MOST.fetch_max(RUNNING.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(20));
            RUNNING.fetch_sub(1, Ordering::SeqCst);
            Reply::Answer("pages".into())
        }
    }
    let store = Memory::new(10, &["a", "b", "c", "d"]);
    store.lock().search = true;
    assert_eq!(
        run_call(&store, &Slow, &Steps::default(), &search_call()),
        None
    );
    assert_eq!(store.states(), [TaskState::Done; 4]);
    assert_eq!(MOST.load(Ordering::SeqCst), 1);
}

#[test]
fn a_step_without_a_call_uses_nothing() {
    let store = Memory::new(10, &["a"]);
    let cancel = Cancel::default();
    let provider = Script::answering();
    let ended = Dispatcher {
        store: &store,
        provider: &provider,
        clock: &Steps::default(),
        profile: &|_| Ok(profile(Kind::Codex)),
        default_limit: 5,
        throttle: Throttle::Off,
        workers: 1,
        cancel: &cancel,
    }
    .run_prepared(&store.claim(), |_, _| Ok(Preparation::Moved));
    assert_eq!((ended, store.calls().used), (None, 0));
    assert!(provider.sent.lock().unwrap().is_empty());
}

#[test]
fn a_sent_call_pauses_for_the_throttle_and_a_stop_ends_the_pause() {
    let store = Memory::new(10, &["a", "b"]);
    let claim = store.claim();
    let leases = store.lease(&claim, 2).unwrap();
    let steps = Steps::default();
    let provider = Script::new(vec![Reply::Unsent], Reply::Answer("title".into()));
    let cancel = Cancel::default();
    let dispatcher = Dispatcher {
        store: &store,
        provider: &provider,
        clock: &steps,
        profile: &|_| Ok(profile(Kind::Codex)),
        default_limit: 5,
        throttle: Throttle::Seconds(2),
        workers: 2,
        cancel: &cancel,
    };
    let call = Call::Model(profile(Kind::Codex));
    assert!(matches!(
        dispatcher.attempt(&leases[0], &call),
        Ok((Sent::Again, None))
    ));
    assert!(
        provider.slept.lock().unwrap().is_empty(),
        "nothing was sent"
    );
    assert!(matches!(
        dispatcher.attempt(&leases[0], &call),
        Ok((Sent::Answer(_), None))
    ));
    assert_eq!(*steps.0.lock().unwrap(), [Duration::from_secs(1); 2]);

    cancel.set();
    assert!(matches!(
        dispatcher.attempt(&leases[1], &call),
        Ok((Sent::Answer(_), None))
    ));
    assert_eq!(steps.0.lock().unwrap().len(), 2, "a stop skips the pause");
    // Zero is reported too, so that it differs from a call with no report.
    assert_eq!(
        *provider.slept.lock().unwrap(),
        [Duration::from_secs(2), Duration::ZERO]
    );
}

#[test]
fn reports_a_saved_result_while_another_request_is_pending() {
    use std::sync::mpsc::{self, TryRecvError};

    struct Delayed(Mutex<mpsc::Receiver<()>>);
    impl Provider for Delayed {
        fn send(&self, attempt: &Attempt, _: &Call) -> Reply {
            if attempt.task.contains("|second|") {
                self.0
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap();
            }
            Reply::Answer("saved".into())
        }
    }

    let store = Memory::new(3, &["first", "second"]);
    let (resume, waiting) = mpsc::channel();
    let provider = Delayed(Mutex::new(waiting));
    let (notify, settled) = mpsc::channel();
    let resolve = |_| Ok(profile(Kind::Codex));
    thread::scope(|scope| {
        let clock = Steps::default();
        let cancel = Cancel::default();
        let run = scope.spawn(move || {
            let dispatcher = Dispatcher {
                store: &store,
                provider: &provider,
                clock: &clock,
                profile: &resolve,
                default_limit: 3,
                throttle: Throttle::Off,
                workers: 2,
                cancel: &cancel,
            };
            dispatcher.run_reporting_each(
                &store.claim(),
                |_, profile| Ok(Preparation::Send(Box::new(Call::Model(profile)))),
                || {
                    let published = store
                        .lock()
                        .tasks
                        .values()
                        .filter(|task| task.state == TaskState::Done)
                        .count();
                    notify.send(published).unwrap();
                },
            )
        });
        assert_eq!(settled.recv_timeout(Duration::from_secs(3)).unwrap(), 1);
        assert_eq!(settled.try_recv(), Err(TryRecvError::Empty));
        resume.send(()).unwrap();
        assert_eq!(settled.recv_timeout(Duration::from_secs(3)).unwrap(), 2);
        assert_eq!(run.join().unwrap(), None);
    });
}

#[test]
fn concurrent_reservations_stay_within_the_limit_and_local_work_finishes() {
    let store = Memory::new(3, &["a", "b", "c", "d", "e", "f"]);
    let items: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
    store
        .plan(&store.claim(), Task::PhotoDescription, &items)
        .unwrap();
    // Both workers hold a reservation before either reply settles.
    struct Paired(Barrier, AtomicUsize);
    impl Provider for Paired {
        fn send(&self, attempt: &Attempt, _: &Call) -> Reply {
            if attempt.metered && self.1.fetch_add(1, Ordering::SeqCst) < 2 {
                self.0.wait();
            }
            Reply::Answer("text".into())
        }
    }
    let paired = Paired(Barrier::new(2), AtomicUsize::new(0));
    let resolve = |task: Task| {
        Ok(match task {
            Task::BuildTriples => profile(Kind::Codex),
            _ => profile(Kind::Ollama),
        })
    };
    let outcome = run_with(&store, &paired, &Steps::default(), &resolve);
    assert_eq!(outcome, Some(Outcome::CallLimit));
    let calls = store.calls();
    assert_eq!((calls.used, calls.reserved), (3, 0));
    let inner = store.lock();
    let state = |category: Task| {
        inner
            .tasks
            .values()
            .filter(|task| task.category == category)
            .map(|task| task.state)
            .collect::<Vec<_>>()
    };
    assert!(
        state(Task::PhotoDescription)
            .iter()
            .all(|s| *s == TaskState::Done)
    );
    let metered = state(Task::BuildTriples);
    assert_eq!(metered.iter().filter(|s| **s == TaskState::Done).count(), 3);
    assert_eq!(
        metered
            .iter()
            .filter(|s| **s == TaskState::Waiting(Wait::CallLimit))
            .count(),
        3
    );
}

#[test]
fn a_raised_limit_resumes_and_a_lower_one_is_rejected() {
    let store = Memory::new(1, &["a", "b"]);
    assert_eq!(
        run(&store, &Script::answering(), Kind::Codex),
        Some(Outcome::CallLimit)
    );
    let mut job = store.lock().job.clone();
    job.apply(
        job.generation,
        &Event::Interrupt(Reason::CallLimit),
        None,
        4,
    )
    .unwrap();
    assert!(!job.has_room());
    assert!(job.apply(job.generation, &Event::Resume, None, 5).is_err());
    assert!(
        job.apply(job.generation, &Event::Limit(0), None, 5)
            .is_err()
    );
    job.apply(job.generation, &Event::Limit(2), None, 5)
        .unwrap();
    assert_eq!(job.calls.limit, Some(2));
    job.apply(job.generation, &Event::Resume, None, 6).unwrap();
    job.apply(job.generation, &Event::Claim, None, 7).unwrap();
    store.lock().job = job;
    assert_eq!(run(&store, &Script::answering(), Kind::Codex), None);
    assert_eq!(store.calls().used, 2);
}

#[test]
fn retries_back_off_and_stop_at_the_bound_with_a_problem() {
    let store = Memory::new(10, &["a"]);
    let clock = Steps::default();
    let failing = Script::new(vec![Reply::Unsent], Reply::Failed { retry: true });
    let outcome = run_with(&store, &failing, &clock, &|_| Ok(profile(Kind::Codex)));
    assert_eq!(outcome, None);
    assert_eq!(store.states(), [TaskState::Failed]);
    // The unsent attempt used nothing but still counts toward the bound.
    let calls = store.calls();
    assert_eq!((calls.used, calls.reserved, calls.failed), (2, 0, 1));
    assert_eq!(failing.sent.lock().unwrap().len(), ATTEMPTS as usize);
    assert_eq!(
        *clock.0.lock().unwrap(),
        [Duration::from_secs(1), Duration::from_secs(2)]
    );

    let store = Memory::new(10, &["a"]);
    let refused = Script::new(vec![], Reply::Failed { retry: false });
    assert_eq!(run(&store, &refused, Kind::Codex), None);
    assert_eq!(refused.sent.lock().unwrap().len(), 1);
    assert_eq!(store.calls().failed, 1);
}

#[test]
fn a_repeated_settlement_returns_the_first() {
    let store = Memory::new(10, &["a"]);
    let lease = store.lease(&store.claim(), 1).unwrap().remove(0);
    let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
    let first = store.settle(&attempt.id, Some("one")).unwrap();
    let second = store.settle(&attempt.id, None).unwrap();
    assert_eq!(first, second);
    assert_eq!(second.result.as_deref(), Some("one"));
    store.release(&attempt.id).unwrap();
    assert_eq!(store.calls().used, 1);
}

/// Holds each reply until the test lets it go.
struct Late {
    sent: Barrier,
    reply: Barrier,
}

impl Provider for Late {
    fn send(&self, _: &Attempt, _: &Call) -> Reply {
        self.sent.wait();
        self.reply.wait();
        Reply::Answer("late".into())
    }
}

fn late_reply_after(event: Event) -> Arc<Memory> {
    let store = Arc::new(Memory::new(10, &["a"]));
    let late = Arc::new(Late {
        sent: Barrier::new(2),
        reply: Barrier::new(2),
    });
    let running = {
        let (store, late) = (store.clone(), late.clone());
        thread::spawn(move || run(&store, late.as_ref(), Kind::Codex))
    };
    late.sent.wait();
    store.event(event);
    late.reply.wait();
    running.join().unwrap();
    assert_eq!(store.calls().used, 1);
    store
}

#[test]
fn a_late_reply_after_stop_is_kept_and_reused_without_a_reservation() {
    let store = late_reply_after(Event::Interrupt(Reason::Owner));
    assert_eq!(store.states(), [TaskState::Leased(0)]);
    store.event(Event::Resume);
    store.event(Event::Claim);
    let unused = Script::new(vec![], Reply::Failed { retry: false });
    assert_eq!(run(&store, &unused, Kind::Codex), None);
    assert!(unused.sent.lock().unwrap().is_empty());
    assert_eq!(store.states(), [TaskState::Done]);
    assert_eq!(store.calls().used, 1);
}

#[test]
fn a_late_reply_after_cancel_keeps_only_its_settlement() {
    let store = late_reply_after(Event::Cancel);
    let inner = store.lock();
    let attempt = inner.attempts.values().next().unwrap();
    assert_eq!(attempt.settled, Some(Settlement::Used));
    assert_eq!(attempt.result, None);
}

#[test]
fn an_obsolete_result_cannot_pass_the_fence() {
    for removed in [false, true] {
        let store = Memory::new(10, &["a"]);
        let lease = store.lease(&store.claim(), 1).unwrap().remove(0);
        let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
        store.settle(&attempt.id, Some("old")).unwrap();
        match removed {
            true => store.lock().items.clear(),
            false => *store.lock().items.get_mut("a").unwrap() = "a-v2".into(),
        };
        assert!(!store.publish(&lease, &attempt.id).unwrap());
        // The run leases it again with the new revision.
        assert_eq!(store.states(), [TaskState::Ready]);
        let inner = store.lock();
        assert_eq!(inner.attempts[&attempt.id].settled, Some(Settlement::Used));
        assert_eq!(inner.attempts[&attempt.id].result, None);
    }
}

#[test]
fn an_uncertain_attempt_counts_as_used_on_reopen() {
    let store = Memory::new(10, &["a", "b"]);
    let leases = store.lease(&store.claim(), 2).unwrap();
    store.reserve(&leases[0], true, 5).unwrap().unwrap();
    store.reserve(&leases[1], false, 5).unwrap().unwrap();
    assert_eq!(store.calls().reserved, 1);
    store.reopen();
    let calls = store.calls();
    assert_eq!((calls.used, calls.reserved), (1, 0));
    assert!(
        store
            .lock()
            .attempts
            .values()
            .all(|a| a.settled == Some(Settlement::UsedWithoutResult))
    );
}

#[test]
fn waiting_tasks_stop_the_job_with_their_reason_and_resolve_at_each_dispatch() {
    let store = Memory::new(10, &["a", "b"]);
    let asked = AtomicUsize::new(0);
    let waiting = |_| {
        asked.fetch_add(1, Ordering::SeqCst);
        Err(WaitReason::ChooseBackend)
    };
    let outcome = run_with(&store, &Script::answering(), &Steps::default(), &waiting);
    assert_eq!(outcome, Some(Outcome::Waiting(WaitReason::ChooseBackend)));
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    // The next run wakes them and resolves again.
    assert_eq!(run(&store, &Script::answering(), Kind::Codex), None);
}

#[test]
fn dispatch_checks_the_frozen_profile_or_resolves_a_waiting_category() {
    let preferences = Preferences::default();
    let frozen = profile(Kind::Codex);
    let supported = |_: &Profile| Support::Supported;
    let enabled = [Task::BuildTriples];
    assert_eq!(
        ai::dispatch_profile(
            Some(&frozen),
            &preferences,
            Task::BuildTriples,
            supported,
            &enabled
        ),
        Ok(frozen.clone())
    );
    let refused = |_: &Profile| Support::Unsupported(Unsupported::ProfilePolicy);
    assert_eq!(
        ai::dispatch_profile(
            Some(&frozen),
            &preferences,
            Task::BuildTriples,
            refused,
            &enabled
        ),
        Err(WaitReason::Unsupported(Unsupported::ProfilePolicy))
    );
    assert_eq!(
        ai::dispatch_profile(
            Some(&frozen),
            &preferences,
            Task::BuildTriples,
            supported,
            &[]
        ),
        Err(WaitReason::NotEnabled)
    );
    assert_eq!(
        ai::dispatch_profile(None, &preferences, Task::BuildTriples, supported, &enabled),
        Err(WaitReason::ChooseBackend)
    );
}

#[test]
fn the_estimate_is_zero_without_metered_categories_and_unknown_without_items() {
    assert_eq!(ai::estimate(None, 0), Some(0));
    assert_eq!(ai::estimate(Some(120), 2), Some(240));
    assert_eq!(ai::estimate(None, 1), None);
}

#[test]
fn a_rejected_or_uncertain_photo_has_one_submission() {
    for (reply, used) in [(Reply::UnsentPermanent, 0), (Reply::Unknown, 1)] {
        let store = Memory::new(10, &["photo"]);
        let script = Script::new(vec![reply], Reply::Answer("unwanted retry".into()));
        let cancel = Cancel::default();
        let end = Dispatcher {
            store: &store,
            provider: &script,
            clock: &Steps::default(),
            profile: &|_| Ok(profile(Kind::Codex)),
            default_limit: 5,
            throttle: Throttle::Off,
            workers: 2,
            cancel: &cancel,
        }
        .run_prepared(&store.claim(), |_, profile| {
            Ok(Preparation::Send(Box::new(Call::Photo {
                profile,
                bytes: vec![1],
                media_type: "image/png",
                dimensions: [1, 1],
                metadata: Box::default(),
                conversion: None,
                preparation_version: crate::photo_text::PREPARATION_VERSION,
                provider_version: None,
            })))
        });
        assert_eq!(end, None);
        assert_eq!(script.sent.lock().unwrap().len(), 1);
        assert_eq!(store.states(), [TaskState::Failed]);
        assert_eq!((store.calls().used, store.calls().reserved), (used, 0));
    }
}

/// Holds each request until `together` of them are in flight.
struct Crowd<'a> {
    together: usize,
    stop: Option<&'a Cancel>,
    /// Requests in flight, the most seen at once, and all sent.
    counts: Mutex<(usize, usize, usize)>,
    changed: std::sync::Condvar,
}

impl Provider for Crowd<'_> {
    fn send(&self, _: &Attempt, _: &Call) -> Reply {
        let mut counts = self.counts.lock().unwrap();
        counts.0 += 1;
        counts.1 = counts.1.max(counts.0);
        counts.2 += 1;
        self.changed.notify_all();
        let mut counts = self
            .changed
            .wait_timeout_while(counts, Duration::from_secs(3), |counts| {
                counts.1 < self.together
            })
            .unwrap()
            .0;
        if let Some(cancel) = self.stop {
            cancel.set();
        }
        counts.0 -= 1;
        Reply::Answer("title".into())
    }
}

#[test]
fn sends_as_many_requests_at_once_as_the_setting_allows() {
    let items: Vec<String> = (0..12).map(|index| format!("item-{index:02}")).collect();
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let run = |workers: usize, limit: u32, stop: bool| {
        let store = Memory::new(limit, &items);
        let cancel = Cancel::default();
        let crowd = Crowd {
            together: workers,
            stop: stop.then_some(&cancel),
            counts: Mutex::default(),
            changed: std::sync::Condvar::new(),
        };
        let end = Dispatcher {
            store: &store,
            provider: &crowd,
            clock: &Steps::default(),
            profile: &|_| Ok(profile(Kind::Codex)),
            default_limit: 5,
            throttle: Throttle::Off,
            workers,
            cancel: &cancel,
        }
        .run(&store.claim());
        let (_, most, sent) = *crowd.counts.lock().unwrap();
        (end, most, sent, store.calls().used)
    };
    for workers in 1..=4 {
        assert_eq!(run(workers, 100, false), (None, workers, 12, 12));
        // The limit holds when several workers reserve at once.
        let (end, most, sent, used) = run(workers, 5, false);
        assert_eq!((end, sent, used), (Some(Outcome::CallLimit), 5, 5));
        assert_eq!(most, workers);
        // A stop lets the requests in flight settle and sends no more.
        let (end, _, sent, used) = run(workers, 100, true);
        assert_eq!(end, Some(Outcome::Interrupted(Interruption::NotRunning)));
        assert_eq!((sent, used), (workers, workers as u64));
    }
}
