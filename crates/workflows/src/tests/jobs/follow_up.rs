//! The one job that a finished import, update or analysis can add. The first
//! runs commit through the calls that production uses, so a test can fail or
//! repeat the last commit. The follow-ups run in the real queue.

use super::{analysis::configured_analysis, *};
use agr_domain::{
    ai::ProfileSnapshots,
    import::TakeoutFileCounts,
    jobs::{Cancel, Claim, Origin, UpdateCheckpoint, follow_up_id},
    removal::{RemovalStore as _, Remove},
    update::{self, UpdateStore as _},
};
use agr_library::{Session, testing::publish_thumbnail};
use std::sync::atomic::{AtomicUsize, Ordering};

const LIMIT: u32 = 7;

fn mock(call: &Call) -> Reply {
    let (signature, reply) = match call {
        Call::Analysis {
            signature,
            evidence,
            ..
        } => {
            if evidence[0].media == "failing" {
                return Reply::Failed { retry: false };
            }
            (signature, json!({"claims": []}))
        }
        Call::Review {
            signature, request, ..
        } => {
            assert!(request.claims.is_empty());
            (
                signature,
                json!({"observation": "A lake.", "verdicts": [], "merges": [], "additions": []}),
            )
        }
        _ => panic!("unexpected call"),
    };
    Reply::Answer(
        json!({"signature": signature, "reply": reply.to_string(), "model": "fixture-model",
            "backend": "fixture", "prompt_version": 1, "schema_version": 1,
            "connector_version": "fixture"})
        .to_string(),
    )
}

/// Counts the checks that a finish makes, since each can contact a backend.
struct Counted(Arc<dyn ProfileSnapshots>, Arc<AtomicUsize>);

impl ProfileSnapshots for Counted {
    fn describe_snapshot(&self) -> Option<String> {
        self.0.describe_snapshot()
    }
    fn video_snapshot(&self) -> Option<String> {
        self.0.video_snapshot()
    }
    fn analysis_snapshot(&self) -> Option<String> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.analysis_snapshot()
    }
    fn analysis_metered(&self) -> Option<bool> {
        self.0.analysis_metered()
    }
    fn review_snapshot(&self) -> Option<String> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.review_snapshot()
    }
    fn review_metered(&self) -> Option<bool> {
        self.0.review_metered()
    }
    fn concepts_snapshot(&self) -> Option<String> {
        self.0.concepts_snapshot()
    }
    fn concepts_metered(&self) -> Option<bool> {
        self.0.concepts_metered()
    }
}

struct World {
    checks: Arc<AtomicUsize>,
    fixture: FixtureLibrary,
    services: Services,
    store: Jobs,
}

/// A started import or update whose items can be described.
enum First {
    Import(Claim, Box<Session>),
    Update(Claim),
}

impl First {
    fn claim(&self) -> &Claim {
        match self {
            Self::Import(claim, _) | Self::Update(claim) => claim,
        }
    }
}

impl World {
    fn new() -> Self {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query(
            "CREATE (:AGRAccount {id: 'a', address: 'one@example.invalid', key: 'one@example.invalid', imported: true}),
                    (:AGRAccount {id: 'b', address: 'two@example.invalid', key: 'two@example.invalid', imported: true})",
        );
        let mut services = configured_analysis(&fixture, Some(mock));
        let checks = Arc::new(AtomicUsize::new(0));
        let library = Arc::get_mut(&mut services.library).unwrap();
        let ai = library.ai.take().unwrap();
        library.ai = Some(Arc::new(Counted(ai, checks.clone())));
        let store = Jobs(services.library.clone());
        Self {
            checks,
            fixture,
            services,
            store,
        }
    }

    /// A photo that both accounts hold, without a description.
    fn photo(&self, id: &str) {
        let bytes = format!("jpeg {id}").into_bytes();
        let digest = Digest::of(&bytes).to_string();
        publish_thumbnail(&self.services.library, &digest, &bytes).unwrap();
        self.fixture.query(&format!(
            "CREATE (m:AGRMedia {{id: '{id}', digest: '{id}', kind: 'photo', filename: '{id}.jpg',
                 thumbnail: '{digest}', thumbnail_recipe: 1, thumbnail_bytes: {}}}),
                 (:AGRSource {{key: '{id}-source', account_id: 'a', digest: '{id}'}})-[:AGR_SOURCE_OF]->(m),
                 (:AGRCopy {{key: '{id}:a', media_id: '{id}', account_id: 'a'}})-[:AGR_COPY_OF]->(m),
                 (:AGRCopy {{key: '{id}:b', media_id: '{id}', account_id: 'b'}})-[:AGR_COPY_OF]->(m)",
            bytes.len()
        ));
    }

    /// Give a photo the description of a run that is long done.
    fn described(&self, id: &str) {
        self.photo(id);
        self.redescribe(id, "earlier");
    }

    fn redescribe(&self, id: &str, run: &str) {
        self.fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{id}'}})
             SET m.current_description_id = '{run}|{id}|photo_description', m.described_input = '{id}',
                 m.photo_input = '{id}'
             CREATE (:AGRGeneratedText {{id: '{run}|{id}|photo_description', job_id: '{run}',
                 kind: 'photo_description', text: 'A lake.'}})-[:AGR_TEXT_OF]->(m)"
        ));
    }

    fn begin(&self, kind: Kind, id: &str, follow_up: Option<u32>) -> First {
        let account = Account::new("one@example.invalid").unwrap();
        let limit = ai::DEFAULT_CALL_LIMIT;
        if kind == Kind::Update {
            let request = Request {
                id: id.into(),
                account,
                payload: Payload::Update {
                    account_id: "a".into(),
                    start_item: "start".into(),
                    follow_up,
                },
                limit,
            };
            return First::Update(self.store.begin_update(request, None, 1).unwrap().0.claim());
        }
        let mut request = request(id, "one@example.invalid", Path::new("/synthetic"));
        request.payload = request.payload.with_follow_up(follow_up);
        self.store.add(&request).unwrap();
        self.claim_import(id)
    }

    /// Run an import that is first in the queue. Its export holds no files.
    fn claim_import(&self, id: &str) -> First {
        let claim = self.store.claim().unwrap().unwrap().claim();
        assert_eq!(claim.job_id, id);
        let account = Account::new("one@example.invalid").unwrap();
        let session = self
            .services
            .library
            .start_import(
                &claim,
                &account,
                "takeout",
                Digest::of(b"export"),
                0,
                TakeoutFileCounts::default(),
            )
            .unwrap();
        First::Import(claim, Box::new(session))
    }

    /// Describe photos for a run. One named `failing` gets no text.
    fn describe(&self, first: &First, ids: &[&str]) {
        let photos: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(at, id)| json!({"source": format!("{id}-source"), "digest": id, "position": at}))
            .collect();
        let store = &self.store;
        store.fixture_plan_photos(first.claim(), &photos).unwrap();
        for lease in store.lease(first.claim(), 50).unwrap() {
            if lease.task.item == "failing" {
                store.fail(&lease).unwrap();
                continue;
            }
            let attempt = store.reserve(&lease, true, 100).unwrap().unwrap();
            let reply = r#"{"title":"A lake","description":"A lake.","language":"en"}"#;
            store.settle(&attempt.id, Some(reply)).unwrap();
            assert!(store.publish(&lease, &attempt.id).unwrap());
        }
    }

    /// Make the commit that marks the run done.
    fn finish(&self, first: &First) -> bool {
        let library = &self.services.library;
        match first {
            First::Import(claim, session) => {
                library.finish_import(claim, session, "finish", 0).is_ok()
            }
            First::Update(claim) => {
                self.fixture.query(&format!(
                    "MATCH (j:AGRUpdateSession {{id: '{}'}}) SET j.update_step = 1, j.update_anchor = 'end',
                         j.update_added = 0, j.update_matched = 1, j.update_failed = 0",
                    claim.job_id
                ));
                let request = update::Request {
                    claim,
                    step: 1,
                    cancel: &Cancel::default(),
                };
                let checkpoint = UpdateCheckpoint {
                    step: 1,
                    anchor: "end".into(),
                    occurrence: None,
                    added: 0,
                    matched: 1,
                    suppressed: 0,
                    failed: 0,
                };
                crate::tests::writer(library)
                    .finish(&request, &checkpoint)
                    .is_ok()
            }
        }
    }

    fn job(&self, id: &str) -> Job {
        self.store.job(id).unwrap().unwrap()
    }

    fn follow_up(&self, id: &str) -> Option<Job> {
        self.store.job(&follow_up_id(id)).unwrap()
    }

    fn jobs(&self) -> u64 {
        self.number("MATCH (j:AGRJob|AGRUpdateSession) RETURN count(j)")
    }

    fn number(&self, statement: &str) -> u64 {
        self.fixture.query(statement)[0][0].as_u64().unwrap()
    }

    fn remove(&self, id: &str) {
        let library = &self.services.library;
        library
            .remove(&Remove {
                command_id: format!("remove-{id}"),
                library_id: library.library_id.clone(),
                media_id: id.into(),
                revision: self.number("MATCH (l:AGRLibrary) RETURN l.revision"),
            })
            .unwrap();
    }

    /// Move a photo's texts and work to the record of a verified original.
    fn merge(&self, from: &str, keep: &str) {
        self.fixture.query(&format!(
            "MATCH (old:AGRMedia {{id: '{from}'}}) CREATE (m:AGRMedia {{id: '{keep}', digest: '{from}', kind: 'photo',
                 thumbnail: old.thumbnail, thumbnail_recipe: 1, thumbnail_bytes: old.thumbnail_bytes}}),
                 (:AGRCopy {{key: '{keep}:a', media_id: '{keep}', account_id: 'a'}})-[:AGR_COPY_OF]->(m)"
        ));
        self.services
            .library
            .fixture_merge_viewer_media(from, keep)
            .unwrap();
    }

    fn items(&self, statement: &str) -> Vec<String> {
        self.fixture
            .query(statement)
            .iter()
            .map(|row| row[0].as_str().unwrap().to_owned())
            .collect()
    }

    fn start_analysis(&self, id: &str, account: Option<&str>, follow_up: Option<u32>) {
        let mut request = self
            .store
            .analysis_request(account.map(str::to_owned), false, id.into(), 100)
            .unwrap();
        request.payload = request.payload.with_follow_up(follow_up);
        self.store.add(&request).unwrap();
    }
}

fn totals(job: &Job) -> (State, u64, u64, u64) {
    let progress = job.analysis.unwrap();
    (
        job.state,
        progress.total,
        progress.succeeded,
        progress.skipped,
    )
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_adds_one_follow_up_to_an_import_or_update() {
    let world = World::new();
    for id in ["described-again", "one", "two", "failing"] {
        world.photo(id);
    }
    // An earlier run described this one, and it still waits for analysis.
    world.described("unchanged");

    for (kind, id, items) in [
        (
            Kind::Import,
            "import",
            ["described-again", "one", "failing"],
        ),
        (
            Kind::Update,
            "update",
            ["described-again", "two", "failing"],
        ),
    ] {
        let first = world.begin(kind, id, Some(LIMIT));
        let ahead = format!("ahead-of-{id}");
        world
            .store
            .add(&request(&ahead, "two@example.invalid", Path::new("/other")))
            .unwrap();
        // The second run finds the shared photo without its description.
        world.fixture.query(
            "MATCH (m:AGRMedia {id: 'described-again'}) REMOVE m.described_input, m.current_description_id",
        );
        world.describe(&first, &items);
        world.redescribe("described-again", &format!("after-{id}"));
        let jobs = world.jobs();

        // A run that was replaced can't finish or add a job.
        let mut stale = first.claim().clone();
        stale.generation += 1;
        let stale = match &first {
            First::Import(_, session) => First::Import(stale, session.clone()),
            First::Update(_) => First::Update(stale),
        };
        assert!(!world.finish(&stale));
        // A commit that failed leaves the run as it was.
        FAULT.set(Some(Fault::BeforeCommit));
        assert!(!world.finish(&first));
        assert_eq!(FAULT.take(), None);
        assert_eq!(world.job(id).state, State::Running);
        assert_eq!(world.jobs(), jobs);

        // The reply is lost, but the commit holds. Repeating it adds nothing.
        FAULT.set(Some(Fault::CommitReplyLost));
        assert!(world.finish(&first));
        assert_eq!(FAULT.take(), None);
        world.finish(&first);
        assert_eq!(world.jobs(), jobs + 1);
        let done = world.job(id);
        assert_eq!((done.state, done.follow_up_items), (State::Done, Some(1)));

        let added = world.follow_up(id).unwrap();
        assert_eq!(added.state, State::Queued);
        assert_eq!(added.account.address, "one@example.invalid");
        assert_eq!(added.calls.limit, Some(LIMIT));
        assert_eq!(
            added.payload,
            Payload::Analyze {
                account_id: Some("a".into()),
                all: false,
                estimated_items: 1,
                follow_up: None,
            }
        );
        assert_eq!(
            added.origin,
            Some(Origin {
                job_id: id.into(),
                kind
            })
        );
        assert!(added.sequence > world.job(&ahead).sequence);
        let ahead = world.job(&ahead);
        world
            .store
            .apply(&ahead.id, ahead.generation, &Event::Cancel)
            .unwrap();
        let queue = open(&world.services, false);
        assert!(queue.run_next().unwrap());
        assert_eq!(
            totals(&world.job(&follow_up_id(id))),
            (State::Done, 1, 1, 0)
        );
        // It starts no further step.
        assert!(!queue.run_next().unwrap());
    }
    assert_eq!(
        world.items(
            "MATCH (m:AGRMedia) WHERE m.analysis_task IS NOT NULL RETURN m.id ORDER BY m.id"
        ),
        ["one", "two"]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_adds_a_follow_up_only_when_a_run_is_done() {
    let world = World::new();
    for n in 0..6 {
        world.photo(&format!("p{n}"));
    }
    // Nothing described.
    let empty = world.begin(Kind::Import, "empty", Some(LIMIT));
    assert!(world.finish(&empty));
    assert_eq!(world.job("empty").follow_up_items, Some(0));
    // The option is off.
    let off = world.begin(Kind::Import, "off", None);
    world.describe(&off, &["p0"]);
    world.checks.store(0, Ordering::Relaxed);
    assert!(world.finish(&off));
    assert_eq!(world.checks.load(Ordering::Relaxed), 0);
    assert_eq!(world.job("off").follow_up_items, None);
    // Canceled and failed runs keep what they saved.
    for (id, item, event) in [
        ("canceled", "p1", Event::Cancel),
        ("failed", "p2", Event::Fail(Reason::Internal)),
    ] {
        let first = world.begin(Kind::Import, id, Some(LIMIT));
        world.describe(&first, &[item]);
        world
            .store
            .apply(id, first.claim().generation, &event)
            .unwrap();
        assert!(!world.finish(&first));
    }
    for id in ["empty", "off", "canceled", "failed"] {
        assert_eq!(world.follow_up(id), None, "{id}");
    }

    // A stopped run adds its job once it is resumed and done, for the items
    // from before and after the stop.
    let first = world.begin(Kind::Import, "stopped", Some(LIMIT));
    world.describe(&first, &["p3"]);
    let stopped = world
        .store
        .apply(
            "stopped",
            first.claim().generation,
            &Event::Interrupt(Reason::Owner),
        )
        .unwrap();
    assert!(!world.finish(&first));
    assert_eq!(world.follow_up("stopped"), None);
    world
        .store
        .apply("stopped", stopped.generation, &Event::Resume)
        .unwrap();
    let resumed = world.claim_import("stopped");
    world.describe(&resumed, &["p4"]);
    assert!(world.finish(&resumed));
    assert_eq!(world.job("stopped").follow_up_items, Some(2));
    // A resumed update keeps the choice that was saved when it started.
    let first = world.begin(Kind::Update, "session", Some(LIMIT));
    world.describe(&first, &["p5"]);
    let running = world.job("session");
    world
        .store
        .interrupt_update(&running, Reason::Owner)
        .unwrap();
    let request = Request {
        id: "unused".into(),
        account: running.account,
        payload: Payload::Update {
            account_id: "a".into(),
            start_item: "start".into(),
            follow_up: None,
        },
        limit: 1,
    };
    let (resumed, _) = world
        .store
        .begin_update(request, Some("session"), 1)
        .unwrap();
    assert!(world.finish(&First::Update(resumed.claim())));
    assert_eq!(world.follow_up("session").unwrap().calls.limit, Some(LIMIT));

    // An import retry must ask for the same follow-up.
    let mut again = request_with("binding", Some(LIMIT));
    world.store.add(&again).unwrap();
    assert!(world.store.add(&again).is_ok());
    again.payload = again.payload.with_follow_up(None);
    assert_eq!(world.store.add(&again), Err(StoreError::Rejected));
}

fn request_with(id: &str, follow_up: Option<u32>) -> Request {
    let mut request = request(id, "one@example.invalid", Path::new("/synthetic"));
    request.payload = request.payload.with_follow_up(follow_up);
    request
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_leaves_changed_items_out_of_a_follow_up() {
    let world = World::new();
    let items = ["again", "by-hand", "kept", "moved", "removed"];
    for id in items {
        world.photo(id);
    }
    let first = world.begin(Kind::Import, "import", Some(LIMIT));
    world.describe(&first, &items);
    assert!(world.finish(&first));
    assert_eq!(world.job("import").follow_up_items, Some(5));
    // Before the analysis first runs.
    world.redescribe("again", "later");
    world.fixture.query(
        "MATCH (m:AGRMedia {id: 'by-hand'}) SET m.analyzed_description_id = m.current_description_id",
    );
    world.merge("moved", "original");
    world.remove("removed");
    let queue = open(&world.services, false);
    assert!(queue.run_next().unwrap());
    let id = follow_up_id("import");
    // The merged photo keeps its description under the kept record.
    assert_eq!(totals(&world.job(&id)), (State::Done, 2, 2, 0));
    let analyzed = format!(
        "MATCH (m:AGRMedia) WHERE m.analysis_task STARTS WITH '{id}|' RETURN m.id ORDER BY m.id"
    );
    assert_eq!(world.items(&analyzed), ["kept", "original"]);

    // Every item can go before the job runs.
    world.photo("only");
    let first = world.begin(Kind::Import, "gone", Some(LIMIT));
    world.describe(&first, &["only"]);
    assert!(world.finish(&first));
    world.remove("only");
    assert!(queue.run_next().unwrap());
    assert_eq!(
        totals(&world.job(&follow_up_id("gone"))),
        (State::Done, 0, 0, 0)
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_adds_one_review_to_an_analysis() {
    let world = World::new();
    world.described("solo");
    let store = &world.store;
    // One item, so the test can hold the last commit.
    world.start_analysis("solo-analysis", None, Some(LIMIT));
    let claim = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&claim, 1).unwrap().remove(0);
    let input = store.analysis_input(&lease).unwrap().unwrap();
    let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
    let reply = json!({"signature": input.signature, "reply": "{\"claims\":[]}"}).to_string();
    store.settle(&attempt.id, Some(&reply)).unwrap();
    assert!(store.publish(&lease, &attempt.id).unwrap());
    let mut stale = claim.clone();
    stale.generation += 1;
    assert_eq!(store.finish_analysis(&stale), Err(StoreError::Rejected));
    FAULT.set(Some(Fault::BeforeCommit));
    assert_eq!(store.finish_analysis(&claim), Err(StoreError::Unavailable));
    assert_eq!(FAULT.take(), None);
    assert_eq!(world.job("solo-analysis").state, State::Running);
    assert_eq!(world.follow_up("solo-analysis"), None);
    FAULT.set(Some(Fault::CommitReplyLost));
    assert_eq!(store.finish_analysis(&claim), Ok(()));
    assert_eq!(FAULT.take(), None);
    assert_eq!(store.finish_analysis(&claim), Err(StoreError::Rejected));
    assert_eq!(world.jobs(), 2);
    let queue = open(&world.services, false);
    assert!(queue.run_next().unwrap());
    let review = world.job(&follow_up_id("solo-analysis"));
    assert_eq!(totals(&review), (State::Done, 1, 1, 0));

    for id in [
        "again",
        "by-hand",
        "failing",
        "kept",
        "left-account",
        "moved",
        "removed",
    ] {
        world.described(id);
    }
    world.start_analysis("analysis", Some("a"), Some(LIMIT));
    assert!(queue.run_next().unwrap());
    let done = world.job("analysis");
    assert_eq!((done.state, done.follow_up_items), (State::Done, Some(6)));
    let review = world.follow_up("analysis").unwrap();
    assert_eq!(review.account, done.account);
    assert_eq!(review.account.address, "one@example.invalid");
    assert_eq!(
        (review.state, review.calls.limit),
        (State::Queued, Some(LIMIT))
    );
    assert_eq!(
        review.payload,
        Payload::Review {
            scope: jobs::ReviewScope::Selected(vec![]),
            estimated_items: 6,
            estimated_calls: 6,
        }
    );
    assert_eq!(
        review.origin,
        Some(Origin {
            job_id: "analysis".into(),
            kind: Kind::Analyze
        })
    );
    world.fixture.query(
        "MATCH (m:AGRMedia {id: 'again'}) SET m.analysis_task = 'later|again|build_triples'",
    );
    world
        .fixture
        .query("MATCH (m:AGRMedia {id: 'by-hand'}) SET m.reviewed_analysis_task = m.analysis_task");
    // Only the other account still holds this one.
    world
        .fixture
        .query("MATCH (c:AGRCopy {key: 'left-account:a'}) SET c.historical = true");
    world.merge("moved", "original");
    world.remove("removed");
    assert!(queue.run_next().unwrap());
    let review = world.job(&review.id);
    // The kept record of a merge waits for an analysis of its own.
    assert_eq!(totals(&review), (State::Done, 5, 1, 4));
    assert_eq!(review.calls.used, 1);
    assert_eq!(
        world.items(&format!(
            "MATCH (m:AGRMedia) WHERE m.review_task STARTS WITH '{}|' RETURN m.id",
            review.id
        )),
        ["kept"]
    );
    assert!(!queue.run_next().unwrap());

    // The merged record gets its own analysis, and then its review.
    world.start_analysis("merged", None, Some(LIMIT));
    assert!(queue.run_next().unwrap());
    assert_eq!(world.job("merged").follow_up_items, Some(1));
    assert!(queue.run_next().unwrap());
    assert_eq!(
        totals(&world.job(&follow_up_id("merged"))),
        (State::Done, 1, 1, 0)
    );
    // Only the failing item is left, so there is nothing to review.
    world.start_analysis("nothing-new", None, Some(LIMIT));
    assert!(queue.run_next().unwrap());
    assert_eq!(world.job("nothing-new").follow_up_items, Some(0));
    assert_eq!(world.follow_up("nothing-new"), None);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_runs_a_follow_up_like_any_job() {
    let world = World::new();
    world.photo("one");
    world.photo("two");
    let first = world.begin(Kind::Import, "import", Some(1));
    world.describe(&first, &["one", "two"]);
    assert!(world.finish(&first));
    let id = follow_up_id("import");
    // A restart stops it until the owner resumes it.
    let queue = open(&world.services, true);
    assert_eq!(
        state(&queue, &id),
        (State::Stopped, Some(Reason::AppClosed))
    );
    assert!(!queue.run_next().unwrap());
    queue.resume(&id, job(&queue, &id).generation).unwrap();
    assert!(queue.run_next().unwrap());
    // It counts its own calls and stops at its own limit.
    let stopped = job(&queue, &id);
    assert_eq!(
        (stopped.state, stopped.reason, stopped.calls.used),
        (State::Stopped, Some(Reason::CallLimit), 1)
    );
    assert_eq!(world.job("import").calls.used, 2);
    queue.limit(&id, stopped.generation, 2).unwrap();
    queue.resume(&id, stopped.generation).unwrap();
    assert!(queue.run_next().unwrap());
    assert_eq!(totals(&job(&queue, &id)), (State::Done, 2, 2, 0));

    // Without a backend for its task it waits, as a job started by hand does.
    let directory = world.fixture.root.join("app");
    let (preferences, saved) = agr_ai::preferences::load(&directory);
    let mut unassigned = ai::Preferences::default();
    unassigned.put_backend(ai::Backend::new("fixture-analysis".into(), ai::Kind::Codex));
    unassigned.assign(Task::PhotoDescription, "fixture-analysis");
    agr_ai::preferences::save(&directory, &unassigned, saved).unwrap();
    world.photo("three");
    let first = world.begin(Kind::Import, "unassigned", Some(LIMIT));
    world.describe(&first, &["three"]);
    assert!(world.finish(&first));
    assert!(queue.run_next().unwrap());
    let waiting = job(&queue, &follow_up_id("unassigned"));
    assert_eq!(waiting.state, State::Stopped);
    assert!(
        matches!(waiting.reason, Some(Reason::Wait(_))),
        "{:?}",
        waiting.reason
    );
    agr_ai::preferences::save(&directory, &preferences, saved).unwrap();
}
