use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_accounts_for_ai_tasks() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    ai_tasks(&fixture, &library);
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
        effort_explicit: None,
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
        throttle: agr_domain::ai::Throttle::Off,
        workers: 2,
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
