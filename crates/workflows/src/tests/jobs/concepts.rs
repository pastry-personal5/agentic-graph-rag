//! Concepts jobs against scripted replies.

use super::{analysis::configured_analysis, *};
use agr_domain::removal::{RemovalStore as _, Remove};
use agr_library::corrections::Problem;
use serde_json::Value;

type Answer = Box<dyn FnMut(usize, Vec<Value>) -> Reply + Send>;

/// Answers each call from its position and the labels in its prompt.
static ANSWER: Mutex<Option<Answer>> = Mutex::new(None);
static SENT: Mutex<Vec<String>> = Mutex::new(vec![]);

fn answer(reply: impl FnMut(usize, Vec<Value>) -> Reply + Send + 'static) {
    SENT.lock().unwrap().clear();
    *ANSWER.lock().unwrap() = Some(Box::new(reply));
}

fn labels(prompt: &str) -> Vec<Value> {
    let (_, labels) = prompt.split_once(" Labels: ").unwrap();
    let end = labels.find("\nYour previous").unwrap_or(labels.len());
    serde_json::from_str(&labels[..end]).unwrap()
}

fn mock(call: &Call) -> Reply {
    let Call::Concepts {
        profile,
        prompt,
        numbers,
        media,
        ..
    } = call
    else {
        panic!("unexpected call")
    };
    assert_eq!(profile.grants, ai::Grants::default());
    let at = {
        let mut sent = SENT.lock().unwrap();
        sent.push(prompt.clone());
        sent.len() - 1
    };
    let labels = labels(prompt);
    assert_eq!(labels.len(), numbers.len());
    match ANSWER.lock().unwrap().as_mut().unwrap()(at, labels) {
        Reply::Answer(reply) => {
            Reply::Answer(json!({"reply": reply, "numbers": numbers, "media": media}).to_string())
        }
        other => other,
    }
}

/// Every label in one concept.
fn all_in(concept: &str, labels: &[Value]) -> Reply {
    let rows: Vec<_> = labels
        .iter()
        .map(|label| json!({"label": label["label"], "concept": concept}))
        .collect();
    Reply::Answer(json!({ "placements": rows }).to_string())
}

fn texts(at: usize) -> Vec<String> {
    let label = |label: Value| label["text"].as_str().unwrap().to_owned();
    labels(&SENT.lock().unwrap()[at])
        .into_iter()
        .map(label)
        .collect()
}

fn calls() -> usize {
    SENT.lock().unwrap().len()
}

struct World {
    fixture: FixtureLibrary,
    services: Services,
}

impl World {
    /// Photos, each with a finding for each label that cites its description.
    fn new(items: &[(&str, Vec<String>)]) -> Self {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query("CREATE (:AGRAccount {id: 'a', address: 'one@example.invalid', key: 'one@example.invalid'})");
        for (id, labels) in items {
            fixture.query(&format!(
                "CREATE (m:AGRMedia {{id: '{id}', digest: '{id}', photo_input: '{id}', kind: 'photo', filename: '{id}'}}),
                        (:AGRCopy {{key: '{id}:a', media_id: '{id}', account_id: 'a', viewer_count: 0}})-[:AGR_COPY_OF]->(m)
                 WITH m UNWIND {labels:?} AS label
                 CREATE (:AGRGeneratedText {{id: '{id}-' + label, text: 'In {id} there is ' + label + '.'}})-[:AGR_TEXT_OF]->(m),
                        (c:AGRClaim {{id: '{id}-' + label, slot: label, media_id: '{id}', predicate: 'depicts',
                            origin: 'ai', effective: true}})-[:AGR_CLAIM_OF]->(m),
                        (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key: c.id, kind: 'thing', text: label}}),
                        (c)-[:AGR_CITES {{version: c.id, field: 'description', start: 0, end: 1, quote: label}}]->(m)"
            ));
        }
        fixture.label_values();
        let services = configured_analysis(&fixture, Some(mock));
        Self { fixture, services }
    }

    fn start(&self, id: &str, all: bool, limit: u32) -> (Queue, Job) {
        let queue = open(&self.services, true);
        let request = queue
            .store()
            .concepts_request(all, id.into(), limit)
            .unwrap();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        let job = job(&queue, id);
        (queue, job)
    }

    fn place(&self, label: &str, concept: Option<&str>) -> Result<(), Problem> {
        let revision = self.fixture.browse(1).revision().unwrap();
        let library = &self.services.library;
        library.place_label(&[label.into()], concept, revision)
    }

    fn placed(&self) -> Vec<String> {
        let rows = self.fixture.query(
            "MATCH (p:AGRConceptLabel)
             RETURN p.label + ' ' + coalesce(p.concept, 'none') + ' ' + p.origin AS row ORDER BY row",
        );
        rows.iter()
            .map(|row| row[0].as_str().unwrap().into())
            .collect()
    }

    fn work(&self) -> Value {
        self.fixture.query(
            "OPTIONAL MATCH (w:AGRConceptWork)
                 RETURN coalesce(sum(size([label IN w.labels WHERE label <> ''])), 0)",
        )[0][0]
            .clone()
    }

    /// How many AI log runs still hold an excerpt.
    fn logs(&self, job: &str) -> usize {
        let library = &self.services.library;
        library.with_exchange_removals(|| ()).unwrap();
        let exchanges = &self.services.ai.as_ref().unwrap().exchanges;
        let rows = exchanges.inspect(&library.library_id, Some(job), None, true);
        let kept = rows.unwrap().into_iter();
        let kept = kept.filter(|row| row["payload"].to_string().contains("there is word"));
        let runs = kept.map(|row| row["run"].to_string());
        runs.collect::<std::collections::HashSet<_>>().len()
    }

    fn remove(&self, media: &str) {
        let library = &self.services.library;
        let request = Remove {
            command_id: format!("remove-{media}"),
            library_id: library.library_id.clone(),
            media_id: media.into(),
            revision: self.fixture.browse(1).revision().unwrap(),
        };
        library.remove(&request).unwrap();
    }
}

fn words(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|number| format!("word{number:02}")).collect()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_place_batches_by_use() {
    let mut first = words(0..45);
    first.extend(names(&["Oaks", "oak", "elms", "elm"]));
    let world = World::new(&[
        ("m1", first),
        ("m2", words(40..45)),
        ("m3", names(&["hidden"])),
        ("m4", names(&["refused"])),
    ]);
    let fixture = &world.fixture;
    fixture.query(
        "MATCH (old:AGRMedia {id: 'm3'}) SET old.historical = true
         WITH old MATCH (c:AGRClaim {media_id: 'm4'}) SET c.rejected = true",
    );
    // A known word needs no call, and an owner's choice stays the owner's.
    fixture.query("CREATE (:AGRConceptLabel {label: 'oak', concept: 'tree', origin: 'ai'})");
    world.place("elm", Some("tree")).unwrap();
    let estimate = Jobs(world.services.library.clone())
        .concepts_estimate()
        .unwrap();
    assert_eq!(
        estimate["waiting"],
        json!({"labels": 47, "known": 2, "calls": 2})
    );
    assert_eq!(
        estimate["all"],
        json!({"labels": 48, "known": 1, "calls": 2})
    );
    assert_eq!(estimate["metered"], true);

    answer(|_, labels| all_in("tool", &labels));
    let (queue, stopped) = world.start("place", false, 1);
    assert_eq!(stopped.reason, Some(Reason::CallLimit));
    let progress = stopped.analysis.unwrap();
    assert_eq!((progress.total, progress.succeeded), (47, 42));
    let sent = texts(0);
    assert_eq!(sent.len(), 40);
    assert_eq!(sent[..5], words(40..45)[..]);
    assert_eq!(sent[5..], words(0..35)[..]);
    let excerpt = &labels(&SENT.lock().unwrap()[0])[0]["excerpt"];
    assert_eq!(*excerpt, "In m1 there is word40.");
    assert_eq!(world.work(), 5);
    let kept = world.placed();
    assert_eq!(kept.len(), 44);
    for row in ["oaks tree ai", "elms tree owner", "word00 tool ai"] {
        assert!(kept.contains(&row.into()), "{row}: {kept:?}");
    }
    assert!(!kept.iter().any(|row| row.starts_with("word39")));

    // A resumed job sends only what is left.
    queue.limit("place", stopped.generation, 2).unwrap();
    let stopped = job(&queue, "place");
    if stopped.state == State::Stopped {
        queue.resume("place", stopped.generation).unwrap();
    }
    queue.run_next().unwrap();
    let done = job(&queue, "place");
    assert_eq!((done.state, done.calls.used, calls()), (State::Done, 2, 2));
    assert_eq!(texts(1), words(35..40));
    assert_eq!(done.analysis.unwrap().succeeded, 47);
    assert_eq!((world.work(), world.placed().len()), (json!(0), 49));

    // Each batch has its own log. Removing an item drops only those that
    // quote it.
    assert_eq!(world.logs("place"), 2);
    world.remove("m2");
    assert_eq!(world.logs("place"), 2);
    world.remove("m1");
    assert_eq!(world.logs("place"), 0);
    assert!(world.placed().is_empty());
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_keep_logs_of_other_batches() {
    // The second batch quotes only the second item.
    let world = World::new(&[("m1", words(0..40)), ("m2", words(40..42))]);
    answer(|_, labels| all_in("tool", &labels));
    let (_, done) = world.start("place", false, 9);
    assert_eq!((done.state, calls()), (State::Done, 2));
    world.remove("m2");
    assert_eq!(world.logs("place"), 1);
    assert_eq!(world.placed().len(), 40);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_forget_an_item_removed_during_its_call() {
    let world = Arc::new(World::new(&[("m1", words(0..2)), ("m2", words(2..43))]));
    let during = Arc::downgrade(&world);
    answer(move |at, labels| {
        if at == 0 {
            during.upgrade().unwrap().remove("m2");
        }
        all_in("tool", &labels)
    });
    let (_, done) = world.start("place", false, 9);
    assert_eq!(done.state, State::Done);
    let progress = done.analysis.unwrap();
    assert_eq!((progress.total, progress.failed), (43, 0));
    assert_eq!((progress.succeeded, progress.skipped), (2, 41));
    assert_eq!(world.placed(), ["word00 tool ai", "word01 tool ai"]);
    assert_eq!(world.work(), 0);
    // No kept log quotes the removed item.
    let library = &world.services.library;
    let exchanges = &world.services.ai.as_ref().unwrap().exchanges;
    let rows = exchanges.inspect(&library.library_id, Some("place"), None, true);
    for row in rows.unwrap() {
        assert!(!row["payload"].to_string().contains("In m2"), "{row}");
    }
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_never_resend_a_removed_item() {
    let world = Arc::new(World::new(&[("m1", words(0..2)), ("m2", words(2..4))]));
    let during = Arc::downgrade(&world);
    answer(move |at, labels| {
        if at == 0 {
            during.upgrade().unwrap().remove("m2");
            return Reply::Failed { retry: true };
        }
        all_in("tool", &labels)
    });
    let (_, done) = world.start("place", false, 9);
    assert_eq!((done.state, calls()), (State::Done, 2));
    let progress = done.analysis.unwrap();
    assert_eq!((progress.succeeded, progress.skipped), (2, 2));
    assert!(!SENT.lock().unwrap()[1].contains("In m2"));
    assert_eq!(world.placed(), ["word00 tool ai", "word01 tool ai"]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_keep_owner_choices() {
    let world = World::new(&[("m1", names(&["oak", "crane", "gate", "sold", "torn"]))]);
    answer(|_, labels| all_in("plant", &labels));
    assert_eq!(world.start("first", false, 9).1.state, State::Done);
    world.place("crane", Some("bird")).unwrap();

    // The owner changes a label while its batch is with the AI model. A lost
    // commit reply doesn't send the batch again.
    let library = world.services.library.clone();
    let db = world.fixture.browse(1);
    answer(move |_, labels| {
        let revision = db.revision().unwrap();
        library
            .place_label(&["gate".into()], None, revision)
            .unwrap();
        FAULT.set(Some(Fault::CommitReplyLost));
        all_in("tree", &labels)
    });
    let (_, done) = world.start("again", true, 9);
    assert_eq!((done.state, done.calls.used, calls()), (State::Done, 1, 1));
    assert!(!texts(0).contains(&"crane".into()));
    let progress = done.analysis.unwrap();
    assert_eq!((progress.succeeded, progress.skipped), (3, 1));
    assert_eq!(
        world.placed(),
        [
            "crane bird owner",
            "gate none owner",
            "oak tree ai",
            "sold tree ai",
            "torn tree ai"
        ]
    );
    // Nothing is left to place, so a job ends without a call.
    let (_, done) = world.start("nothing", false, 9);
    assert_eq!((done.state, done.calls.used), (State::Done, 0));
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_recover_from_bad_replies() {
    let world = World::new(&[("m1", words(0..41)), ("m2", words(0..40))]);
    // The first batch never answers its last label. The second needs a repair.
    answer(|_, labels| match labels.len() {
        1 if calls() == 4 => all_in("nature", &labels),
        1 => all_in("none", &labels),
        _ => all_in("tool", &labels[1..]),
    });
    let (_, done) = world.start("bad", false, 9);
    assert_eq!((done.state, done.calls.used, calls()), (State::Done, 5, 5));
    let progress = done.analysis.unwrap();
    assert_eq!((progress.succeeded, progress.failed), (1, 40));
    assert_eq!(world.placed(), ["word40 none ai"]);
    let sent = SENT.lock().unwrap().clone();
    assert!(!sent[0].contains("previous reply was rejected"));
    assert!(sent[1].contains("label 1 has no answer"));
    assert!(sent[4].contains("label 1 needs the id of a listed concept"));
    assert_eq!(
        world
            .fixture
            .query("MATCH (i:AGRIssue) RETURN i.code, i.import_id"),
        [[json!("concepts_failed"), json!("bad")]]
    );
    let problems = world.services.library.import_issues("bad", true, None, 10);
    let problems = problems.unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(
        problems[0].analysis_cause.as_deref(),
        Some("invalid_response")
    );
    assert_eq!(world.work(), 0);

    // The next job finds the failed labels waiting. The app closes during its
    // call, so the call counts and the batch is sent again.
    answer(|_, labels| all_in("tool", &labels));
    let queue = open(&world.services, true);
    let store = queue.store();
    let request = store.concepts_request(false, "closed".into(), 9).unwrap();
    queue.start(&request).unwrap();
    let running = store.claim().unwrap().unwrap();
    let lease = store.lease(&running.claim(), 4).unwrap().pop().unwrap();
    assert!(store.lease(&running.claim(), 4).unwrap().is_empty());
    store.reserve(&lease, true, 9).unwrap().unwrap();
    let queue = open(&world.services, true);
    let stopped = job(&queue, "closed");
    assert_eq!(stopped.reason, Some(Reason::AppClosed));
    queue.resume("closed", stopped.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "closed");
    assert_eq!((done.state, done.calls.used, calls()), (State::Done, 2, 1));
    assert_eq!(world.placed().len(), 41);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_concepts_stop_and_cancel() {
    let world = World::new(&[("m1", words(0..90))]);
    let queue = Arc::new(open(&world.services, true));
    let request = queue
        .store()
        .concepts_request(false, "stop".into(), 9)
        .unwrap();
    queue.start(&request).unwrap();
    // The reply to the call in flight is kept for the next run.
    let stopping = queue.clone();
    answer(move |at, labels| {
        if at == 1 {
            let running = job(&stopping, "stop");
            stopping.stop("stop", running.generation).unwrap();
        }
        all_in("tool", &labels)
    });
    queue.run_next().unwrap();
    let stopped = job(&queue, "stop");
    assert_eq!((stopped.state, calls()), (State::Stopped, 2));
    assert_eq!(world.placed().len(), 40);
    queue.resume("stop", stopped.generation).unwrap();
    answer(|_, labels| {
        assert_eq!(labels.len(), 10);
        Reply::Unknown
    });
    // An unknown outcome counts as used and fails its batch.
    queue.run_next().unwrap();
    let done = job(&queue, "stop");
    assert_eq!((done.state, done.calls.used, calls()), (State::Done, 3, 1));
    assert_eq!(done.analysis.unwrap().failed, 10);
    assert_eq!(world.placed().len(), 80);

    // Cancel keeps what is saved and drops the frozen labels.
    let request = queue
        .store()
        .concepts_request(true, "cancel".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    answer(|_, labels| all_in("art", &labels));
    queue.run_next().unwrap();
    let stopped = job(&queue, "cancel");
    assert_eq!(stopped.reason, Some(Reason::CallLimit));
    queue.cancel("cancel", stopped.generation).unwrap();
    assert_eq!((world.work(), world.placed().len()), (json!(0), 80));
    let art = world
        .placed()
        .into_iter()
        .filter(|row| row.contains(" art "));
    assert_eq!(art.count(), 40);
}

/// Places the labels of a file in a real job and prints how many match. The
/// default set is public and labeled by hand. For another file, only totals are
/// printed, and `AGR_FIXTURE_LABELS_OUT` names a file for the placements.
#[test]
#[ignore = "requires a fresh disposable Neo4j instance and qualified oMLX text inference"]
fn disposable_neo4j_places_labels_with_omlx() {
    let public =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/concepts/labels.tsv");
    let private = std::env::var("AGR_FIXTURE_LABELS").ok();
    let text = fs::read_to_string(private.as_ref().map_or(&*public, Path::new)).unwrap();
    // A library has one placement for each label, so a second meaning of a word
    // waits for the next round.
    let mut rounds: Vec<std::collections::BTreeMap<String, Vec<&str>>> = vec![];
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 4);
        let label = row[0].to_lowercase();
        match rounds.iter_mut().find(|round| !round.contains_key(&label)) {
            Some(round) => _ = round.insert(label, row),
            None => rounds.push([(label, row)].into()),
        }
    }

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let directory = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx-concepts".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx-concepts".into();
    backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
    preferences.put_backend(backend.clone());
    preferences.assign(Task::PlaceConcepts, &backend.id);
    let model =
        std::env::var("AGR_FIXTURE_OMLX_MODEL").unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp".into());
    preferences.set_model(Task::PlaceConcepts, &model, None);
    let ready = agr_ai::preferences::FileState::Ready;
    agr_ai::preferences::save(&directory, &preferences, ready).unwrap();
    let config = directory.join("global_config.yaml");
    let service = agr_ai::Service::new(directory, config, Default::default()).unwrap();
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(service));

    let (mut total, mut matched, mut calls, mut seconds) = (0, 0, vec![], 0);
    let mut saved = String::new();
    for (number, round) in rounds.iter().enumerate() {
        fixture.query("MATCH (n) WHERE n:AGRMedia OR n:AGRClaim OR n:AGRClaimValue OR n:AGRGeneratedText OR n:AGRConceptLabel DETACH DELETE n");
        let rows: Vec<_> = round.values().map(|row| json!(row)).collect();
        for (at, rows) in rows.chunks(200).enumerate() {
            fixture.query(&format!(
                "WITH {} AS rows UNWIND range(0, size(rows) - 1) AS i
                 WITH rows[i] AS row, 'm{number}-{at}-' + i AS id
                 CREATE (m:AGRMedia {{id: id, digest: id, photo_input: id, kind: 'photo', filename: id}}),
                        (c:AGRClaim {{id: id, slot: id, media_id: id, origin: 'ai', effective: true,
                            predicate: CASE row[1] WHEN 'theme' THEN 'has_theme' WHEN 'activity' THEN 'shows_activity' ELSE 'depicts' END}})
                            -[:AGR_CLAIM_OF]->(m),
                        (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key: id, kind: row[1], text: row[0]}})
                 FOREACH (text IN CASE row[2] WHEN '' THEN [] ELSE [row[2]] END |
                     CREATE (:AGRGeneratedText {{id: id, text: text}})-[:AGR_TEXT_OF]->(m),
                            (c)-[:AGR_CITES {{version: id, field: 'description', start: 0, end: 1, quote: row[0]}}]->(m))",
                json!(rows)
            ));
        }
        fixture.label_values();
        let queue = open(&services, true);
        let id = format!("omlx-concepts-{number}");
        let request = queue
            .store()
            .concepts_request(false, id.clone(), 10_000)
            .unwrap();
        let started = Instant::now();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        seconds += started.elapsed().as_secs();
        let job = job(&queue, &id);
        calls.push(job.calls);
        println!(
            "round {number}: state={:?} reason={:?} labels={}",
            job.state,
            job.reason,
            round.len()
        );
        let placed: std::collections::HashMap<String, String> = fixture
            .query("MATCH (p:AGRConceptLabel) RETURN p.label, coalesce(p.concept, 'none')")
            .iter()
            .map(|row| {
                (
                    row[0].as_str().unwrap().into(),
                    row[1].as_str().unwrap().into(),
                )
            })
            .collect();
        for (label, row) in round {
            let concept = placed.get(label).map_or("unplaced", String::as_str);
            total += 1;
            if row[3].split(' ').any(|accepted| accepted == concept) {
                matched += 1;
            } else if private.is_none() {
                println!("{}: {concept}, not {}", row[0], row[3]);
            }
            saved.push_str(&format!("{}\t{concept}\n", row[0]));
        }
    }
    println!(
        "oMLX concepts: labels={total} matched={matched} calls={calls:?} seconds={seconds} model={model}"
    );
    if let Ok(path) = std::env::var("AGR_FIXTURE_LABELS_OUT") {
        fs::write(path, saved).unwrap();
    }
    assert!(
        private.is_some() || matched * 10 >= total * 9,
        "too few match"
    );
}
