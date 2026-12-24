//! Analyze with scripted web searches and model replies.

use super::{analysis::configured_analysis, *};
use agr_domain::{evidence::Pass, web::Source};
use agr_places::web::{Client, Request as WebRequest, Response};
use serde_json::Value;

type Sent = Arc<Mutex<Vec<String>>>;

/// The pages of one service for the subjects that the tests use.
fn answer(source: Source, query: &str) -> Response {
    let rows: Vec<_> = [
        ("Orsay", "Orsay is a museum in Paris."),
        ("DMG-01", "The DMG-01 is the Game Boy by Nintendo."),
    ]
    .into_iter()
    .filter(|(name, _)| query.contains(name))
    .collect();
    let body = match source {
        Source::Tavily => json!({"results": rows.iter().map(|(name, text)| json!({"title": name,
            "url": format!("https://example.org/{name}"), "content": text})).collect::<Vec<_>>()}),
        Source::Wikipedia => {
            let pages: serde_json::Map<_, _> = rows
                .iter()
                .enumerate()
                .map(|(i, (name, text))| {
                    (
                        i.to_string(),
                        json!({"index": i, "title": name, "extract": text,
                    "fullurl": format!("https://en.wikipedia.org/wiki/{name}")}),
                    )
                })
                .collect();
            json!({"batchcomplete": "", "query": {"pages": pages}})
        }
    };
    status(200, None, body)
}

fn status(status: i64, retry: Option<u64>, body: Value) -> Response {
    Response {
        status,
        retry: retry.map(Duration::from_secs),
        body: body.to_string().into_bytes(),
    }
}

/// Reads saved words as a model would: the known names are things, and each one
/// but the kayak is worth a lookup.
fn model(call: &Call) -> Reply {
    let Call::Analysis {
        signature,
        evidence,
        pass,
        prompt,
        ..
    } = call
    else {
        panic!("a search reached the AI service")
    };
    let text = &evidence[0].text;
    let reply = match pass {
        Pass::Extract { web } => {
            assert_eq!(*web, prompt.contains("lookups"));
            let names: Vec<_> = ["Orsay", "DMG-01", "kayak", "Nothing"]
                .into_iter()
                .filter(|name| text.contains(name))
                .collect();
            let claims: Vec<_> = names
                .iter()
                .map(|name| {
                    json!({"predicate": "depicts", "type": "thing",
                "value": name, "evidence": [{"input": 0, "quote": name}]})
                })
                .collect();
            let mut reply = json!({"claims": claims});
            if *web {
                let lookups = names.iter().filter(|name| **name != "kayak").map(|name| {
                    let question = if *name == "DMG-01" {
                        "identify"
                    } else {
                        "place"
                    };
                    json!({"input": 0, "term": name, "question": question})
                });
                reply["lookups"] = lookups.collect();
            }
            reply
        }
        Pass::Repair { .. } => panic!("nothing to repair"),
        Pass::Read if text.contains("unreadable") => return Reply::Failed { retry: true },
        Pass::Read => {
            assert!(prompt.contains("a museum in Paris") || prompt.contains("the Game Boy"));
            let (mut claims, mut notes) = (vec![], vec![]);
            for excerpt in 0..2 {
                for (predicate, kind, subject, value) in [
                    ("located_in", "place", "Orsay", "Paris"),
                    ("depicts", "thing", "DMG-01", "Game Boy"),
                    ("made_by", "thing", "Game Boy", "Nintendo"),
                    // The web can't place a photo or name a person.
                    ("taken_at", "place", "Orsay", "Paris"),
                ] {
                    claims.push(
                        json!({"predicate": predicate, "type": kind, "subject": subject,
                        "value": value, "excerpt": excerpt}),
                    );
                }
                notes.push(
                    json!({"subject": "Orsay", "excerpt": excerpt, "quote": "a museum in Paris"}),
                );
            }
            json!({"claims": claims, "notes": notes})
        }
    };
    Reply::Answer(
        json!({"signature": signature, "reply": reply.to_string(), "model": "fixture-model"})
            .to_string(),
    )
}

struct World {
    fixture: FixtureLibrary,
    sent: Sent,
}

impl World {
    /// One described photo for each text.
    fn new(texts: &[(&str, &str)]) -> Self {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query(&format!(
            "UNWIND {} AS row
             CREATE (:AGRGeneratedText {{id: row[0] + '-text', kind: 'photo_description', text: row[1]}})
                 -[:AGR_TEXT_OF]->(:AGRMedia {{id: row[0], digest: row[0], kind: 'photo',
                     filename: CASE row[0] WHEN 'named' THEN 'Orsay' ELSE row[0] + '.jpg' END,
                     current_description_id: row[0] + '-text'}})",
            cypher(texts)
        ));
        Self {
            fixture,
            sent: Sent::default(),
        }
    }

    /// Services with web search on, and the scripted search services.
    fn services(
        &self,
        key: Option<&str>,
        script: impl Fn(Source, &str) -> Response + Send + Sync + 'static,
    ) -> Services {
        let mut services = configured_analysis(&self.fixture, Some(model));
        self.switch(true);
        let sent = self.sent.clone();
        services.web = Some(Arc::new(Client::scripted(
            key,
            move |request: &WebRequest| {
                let (source, query) = match &request.post {
                    Some(post) => (Source::Tavily, post),
                    None => (Source::Wikipedia, &request.url),
                };
                let known = ["Orsay", "DMG-01", "Nothing"];
                let name = known.into_iter().find(|name| query.contains(name)).unwrap();
                sent.lock().unwrap().push(format!("{} {name}", source.id()));
                script(source, query)
            },
        )));
        services
    }

    fn switch(&self, on: bool) {
        self.prefer(|preferences| preferences.web_search = on);
    }

    fn prefer(&self, change: impl FnOnce(&mut ai::Preferences)) {
        let directory = self.fixture.root.join("app");
        let (mut preferences, state) = agr_ai::preferences::load(&directory);
        change(&mut preferences);
        agr_ai::preferences::save(&directory, &preferences, state).unwrap();
    }

    fn sent(&self) -> Vec<String> {
        std::mem::take(&mut *self.sent.lock().unwrap())
    }

    /// The effective findings of an item, with the subject and web source.
    fn findings(&self, item: &str) -> Vec<String> {
        let rows = self.fixture.query(&format!(
            "MATCH (:AGRMedia {{id: '{item}'}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v)
             OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(s)
             OPTIONAL MATCH (c)-[w:AGR_CITES_WEB]->(f:AGRWebFinding)
             RETURN coalesce(s.text + ' ', '') + c.predicate + ' ' + v.text
                 + coalesce(' [' + f.service + ': ' + w.quote + ']', '') AS line,
                 w IS NULL OR substring(f.excerpt, w.start, w.end - w.start) = w.quote ORDER BY line"
        ));
        rows.iter()
            .map(|row| {
                assert_eq!(row[1], true, "{row:?}");
                row[0].as_str().unwrap().to_owned()
            })
            .collect()
    }

    fn start(&self, queue: &Queue, id: &str, limit: u32) -> Job {
        let request = queue
            .store()
            .analysis_request(None, true, id.into(), limit)
            .unwrap();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        job(queue, id)
    }
}

fn cypher(texts: &[(&str, &str)]) -> String {
    json!(texts).to_string()
}

fn resume(queue: &Queue, id: &str, limit: u32) -> Job {
    let stopped = job(queue, id);
    queue.limit(id, stopped.generation, limit).unwrap();
    queue.resume(id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    job(queue, id)
}

/// State, used and reserved units, and finished items.
fn outcome(job: &Job) -> (State, u64, u64, u64) {
    let done = job.analysis.unwrap();
    (
        job.state,
        job.calls.used,
        job.calls.reserved,
        done.succeeded,
    )
}

const ORSAY: &str = "An Orsay poster";
const BOTH: &str = "An Orsay poster and a DMG-01 handheld";
const ORSAY_FOUND: [&str; 2] = [
    "Orsay located_in Paris [tavily: Orsay is a museum in Paris]",
    "depicts Orsay",
];

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_searches_while_analyzing() {
    let world = World::new(&[
        ("both", BOTH),
        ("empty", "A Nothing sign"),
        ("named", ORSAY),
        ("one", ORSAY),
        ("plain", "a red kayak"),
        ("two", ORSAY),
    ]);
    let services = world.services(Some("Synthetic"), answer);
    world.prefer(|preferences| preferences.parallel_requests = 2);
    let queue = open(&services, true);

    // Off: today's requests and findings.
    world.switch(false);
    let off = world.start(&queue, "off", 20);
    assert_eq!(outcome(&off), (State::Done, 6, 0, 6));
    assert!(world.sent().is_empty());
    assert_eq!(world.findings("one"), ["depicts Orsay"]);

    // On: 6 extractions, 3 searches for 5 lookups, and 3 readings. The empty
    // answer needs no reading, and a file name is never searched.
    world.switch(true);
    let on = world.start(&queue, "on", 20);
    assert_eq!(outcome(&on), (State::Done, 12, 0, 6));
    let mut sent = world.sent();
    sent.sort();
    assert_eq!(sent, ["tavily DMG-01", "tavily Nothing", "tavily Orsay"]);
    for item in ["one", "two"] {
        assert_eq!(world.findings(item), ORSAY_FOUND);
    }
    assert_eq!(world.findings("named"), ["depicts Orsay"]);
    assert_eq!(world.findings("empty"), ["depicts Nothing"]);
    assert_eq!(world.findings("plain"), ["depicts kayak"]);
    assert_eq!(
        world.findings("both"),
        [
            "Game Boy made_by Nintendo [tavily: Game Boy by Nintendo]",
            "Orsay located_in Paris [tavily: Orsay is a museum in Paris]",
            "depicts DMG-01",
            "depicts Game Boy [tavily: DMG-01 is the Game Boy]",
            "depicts Orsay",
        ]
    );
    // Photos of one subject connect, web findings are provisional, and each
    // finding names the reply that made it.
    assert_eq!(
        world.fixture.query(
            "MATCH (link:AGRClaim {effective: true, predicate: 'located_in'})-[:AGR_CLAIM_SUBJECT]->(s)
             MATCH (thing:AGRClaim {effective: true, media_id: link.media_id})-[:AGR_CLAIM_VALUE]->(s)
             MATCH (thing)-[note:AGR_WEB_NOTE]->(:AGRWebFinding)
             RETURN count(DISTINCT s), count(DISTINCT link), collect(DISTINCT link.provisional),
                 collect(DISTINCT note.quote), collect(DISTINCT link.attempt = thing.attempt),
                 collect(DISTINCT link.prompt_version = thing.prompt_version)"
        ),
        [[json!(1), json!(3), json!([true]), json!(["a museum in Paris"]), json!([false]), json!([false])]]
    );
    assert_eq!(on.analysis.unwrap().triples, 12);

    // Saved answers cost nothing, and nothing private stays behind.
    let again = world.start(&queue, "again", 20);
    assert_eq!(outcome(&again), (State::Done, 9, 0, 6));
    assert!(world.sent().is_empty());
    assert_eq!(world.findings("two"), ORSAY_FOUND);
    assert_eq!(
        world.fixture.query(
            "RETURN COUNT { MATCH (t:AGRTask) WHERE t.analysis_feedback IS NOT NULL },
                COUNT { MATCH (a:AGRAttempt) WHERE a.result IS NOT NULL }"
        ),
        [[json!(0), json!(0)]]
    );

    // Off again: the web findings go with the next analysis.
    world.switch(false);
    assert_eq!(
        outcome(&world.start(&queue, "last", 20)),
        (State::Done, 6, 0, 6)
    );
    assert_eq!(world.findings("two"), ["depicts Orsay"]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_resumes_every_web_step() {
    let world = World::new(&[("both", BOTH)]);
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let (arrived, waiting) = mpsc::channel();
    let hold = gate.clone();
    let blocked = Mutex::new(Some(arrived));
    let services = world.services(Some("Synthetic"), move |source, query| {
        if let Some(arrived) = blocked.lock().unwrap().take() {
            arrived.send(()).unwrap();
            let mut open = hold.0.lock().unwrap();
            while !*open {
                open = hold.1.wait(open).unwrap();
            }
        }
        answer(source, query)
    });
    let queue = open(&services, true);

    // One call at a time: extract, search, search, read.
    let first = world.start(&queue, "steps", 1);
    assert_eq!(outcome(&first), (State::Stopped, 1, 0, 0));
    assert_eq!(first.reason, Some(Reason::CallLimit));
    assert!(world.findings("both").is_empty());

    // Stop while the first search is out. Its answer is kept and paid for once.
    queue.limit("steps", first.generation, 3).unwrap();
    queue.resume("steps", first.generation).unwrap();
    thread::scope(|scope| {
        let run = scope.spawn(|| queue.run_next().unwrap());
        waiting.recv().unwrap();
        queue
            .stop("steps", job(&queue, "steps").generation)
            .unwrap();
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        run.join().unwrap();
    });
    assert_eq!(outcome(&job(&queue, "steps")), (State::Stopped, 2, 0, 0));
    assert_eq!(world.sent(), ["tavily Orsay"]);

    // A restart keeps the saved steps.
    drop(queue);
    let queue = open(&services, true);
    let third = resume(&queue, "steps", 3);
    assert_eq!(outcome(&third), (State::Stopped, 3, 0, 0));
    assert_eq!(world.sent(), ["tavily DMG-01"]);
    assert!(world.findings("both").is_empty());
    let done = resume(&queue, "steps", 4);
    assert_eq!(outcome(&done), (State::Done, 4, 0, 1));
    assert!(world.sent().is_empty());
    assert_eq!(world.findings("both").len(), 5);
    drop(queue);

    // The app quits while a search is out. It may have been charged, so the
    // lookup goes on with Wikipedia and never returns to Tavily.
    world
        .fixture
        .query("MATCH (l:AGRWebLookup) DETACH DELETE l");
    let queue = open(&services, true);
    let stopped = world.start(&queue, "quit", 1);
    let quit = |generation: u64, limit: u32| {
        queue.limit("quit", generation, limit).unwrap();
        queue.resume("quit", generation).unwrap();
        let store = queue.store();
        let claim = store.claim().unwrap().unwrap().claim();
        store.wake(&claim).unwrap();
        let lease = store.lease(&claim, 1).unwrap().remove(0);
        store.reserve(&lease, true, 1).unwrap().unwrap();
        lease.search
    };
    assert!(quit(stopped.generation, 3));
    drop(queue);
    let queue = open(&services, true);
    let stopped = job(&queue, "quit");
    assert_eq!((stopped.calls.used, stopped.calls.reserved), (2, 0));
    let stopped = resume(&queue, "quit", 4);
    assert_eq!(outcome(&stopped), (State::Stopped, 4, 0, 0));
    assert_eq!(world.sent(), ["wikipedia Orsay", "tavily DMG-01"]);

    // It quits again while the reading request is out. That one is paid for
    // once, so the item keeps what its own text says.
    let quit = |generation: u64, limit: u32| {
        queue.limit("quit", generation, limit).unwrap();
        queue.resume("quit", generation).unwrap();
        let store = queue.store();
        let claim = store.claim().unwrap().unwrap().claim();
        store.wake(&claim).unwrap();
        let lease = store.lease(&claim, 1).unwrap().remove(0);
        store.reserve(&lease, true, 1).unwrap().unwrap();
        lease.search
    };
    assert!(!quit(stopped.generation, 9));
    drop(queue);
    let queue = open(&services, true);
    let done = resume(&queue, "quit", 9);
    assert_eq!(outcome(&done), (State::Done, 5, 0, 1));
    assert!(world.sent().is_empty());
    assert_eq!(world.findings("both"), ["depicts DMG-01", "depicts Orsay"]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_ends_web_steps_safely() {
    let world = World::new(&[("both", BOTH)]);
    let services = world.services(Some("Synthetic"), answer);
    let queue = open(&services, true);
    let private = || {
        world.fixture.query(
            "RETURN COUNT { MATCH (t:AGRTask) WHERE t.analysis_feedback IS NOT NULL }
                + COUNT { MATCH (a:AGRAttempt) WHERE a.result IS NOT NULL }",
        )[0][0]
            .as_u64()
            .unwrap()
    };
    let fresh = || {
        world
            .fixture
            .query("MATCH (l:AGRWebLookup) DETACH DELETE l");
        world.sent();
    };

    // Cancel at the first search, the second one and the reading request.
    for (limit, sent) in [(1, 0), (2, 1), (3, 2)] {
        fresh();
        let id = format!("cancel-{limit}");
        let stopped = world.start(&queue, &id, limit);
        assert_eq!(outcome(&stopped), (State::Stopped, limit.into(), 0, 0));
        assert_eq!((private(), world.sent().len()), (1, sent));
        queue.cancel(&id, stopped.generation).unwrap();
        assert_eq!(
            outcome(&job(&queue, &id)),
            (State::Canceled, limit.into(), 0, 0)
        );
        assert_eq!(private(), 0);
        assert!(world.findings("both").is_empty());
    }

    // The switch goes off between the two searches. The item is read with what
    // was found, and nothing else is searched.
    fresh();
    world.start(&queue, "switched", 2);
    world.sent();
    world.switch(false);
    assert_eq!(
        outcome(&resume(&queue, "switched", 9)),
        (State::Done, 3, 0, 1)
    );
    assert!(world.sent().is_empty());
    assert_eq!(
        world.findings("both"),
        [
            "Orsay located_in Paris [tavily: Orsay is a museum in Paris]",
            "depicts DMG-01",
            "depicts Orsay"
        ]
    );
    // It goes off before the first search.
    fresh();
    world.switch(true);
    world.start(&queue, "switched-early", 1);
    world.switch(false);
    assert_eq!(
        outcome(&resume(&queue, "switched-early", 9)),
        (State::Done, 1, 0, 1)
    );
    assert_eq!(world.findings("both"), ["depicts DMG-01", "depicts Orsay"]);
    world.switch(true);

    // The item gets a new description between two steps.
    fresh();
    world.start(&queue, "changed", 2);
    world.fixture.query(
        "MATCH (m:AGRMedia {id: 'both'}) SET m.current_description_id = 'new-text'
         CREATE (:AGRGeneratedText {id: 'new-text', kind: 'photo_description', text: 'An unreadable Orsay poster'})
             -[:AGR_TEXT_OF]->(m)",
    );
    let changed = resume(&queue, "changed", 9);
    assert_eq!(outcome(&changed), (State::Done, 2, 0, 0));
    assert_eq!((changed.analysis.unwrap().skipped, private()), (1, 0));

    // A reading request that fails is sent once, and the item keeps what its
    // own text says.
    world.sent();
    let unread = world.start(&queue, "unread", 9);
    assert_eq!(outcome(&unread), (State::Done, 2, 0, 1));
    assert_eq!(unread.calls.failed, 0);
    assert!(world.sent().is_empty());
    assert_eq!(world.findings("both"), ["depicts Orsay"]);

    // A nearby photo changes between two steps, so the item starts again.
    fresh();
    world.fixture.query(
        "MATCH (d:AGRGeneratedText {id: 'new-text'}) SET d.text = 'An Orsay poster'
         WITH d MATCH (m:AGRMedia {id: 'both'}) SET m.capture_ms = 1000
         CREATE (:AGRGeneratedText {id: 'near-text', kind: 'photo_description', text: 'A wall'})
             -[:AGR_TEXT_OF]->(:AGRMedia {id: 'near', digest: 'near', kind: 'photo', capture_ms: 2000,
                 current_description_id: 'near-text', analyzed_description_id: 'near-text', historical: false})",
    );
    let request = queue
        .store()
        .analysis_request(None, true, "nearby".into(), 4)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    world.sent();
    let before = job(&queue, "nearby");
    assert_eq!(before.state, State::Done);
    world
        .fixture
        .query("MATCH (l:AGRWebLookup) DETACH DELETE l");
    let stopped = world.start(&queue, "nearby-changed", 2);
    assert_eq!(stopped.state, State::Stopped);
    world
        .fixture
        .query("MATCH (d:AGRGeneratedText {id: 'near-text'}) SET d.text = 'A white wall'");
    let done = resume(&queue, "nearby-changed", 20);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.analysis.unwrap().succeeded, 2);
    assert_eq!(world.findings("both"), ORSAY_FOUND);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_falls_back_to_wikipedia() {
    let world = World::new(&[
        ("a", ORSAY),
        ("b", "A DMG-01 handheld"),
        ("c", "a red kayak"),
    ]);
    let reason = |id: &str| {
        world.fixture.query(&format!(
            "MATCH (j:AGRJob {{id: '{id}'}}) RETURN j.analysis_web_reason"
        ))[0][0]
            .clone()
    };
    let fresh = || {
        world
            .fixture
            .query("MATCH (l:AGRWebLookup) DETACH DELETE l");
        world.sent();
    };
    // Tavily answers with `code`, or Wikipedia does.
    let failing = |failed: Source, code: i64, retry: Option<u64>| {
        world.services(Some("Synthetic"), move |source, query| {
            if source == failed {
                status(code, retry, json!({}))
            } else {
                answer(source, query)
            }
        })
    };

    // Without a key, nothing is sent to Tavily.
    let queue = open(&world.services(None, answer), true);
    let done = world.start(&queue, "no-key", 20);
    assert_eq!(outcome(&done), (State::Done, 7, 0, 3));
    assert_eq!(world.sent(), ["wikipedia Orsay", "wikipedia DMG-01"]);
    assert_eq!(reason("no-key"), "no_key");
    assert_eq!(done.web_reason.as_deref(), Some("no_key"));
    assert_eq!(
        world.findings("a"),
        [
            "Orsay located_in Paris [wikipedia: Orsay is a museum in Paris]",
            "depicts Orsay"
        ]
    );
    drop(queue);

    // A refused key, a used-up plan and a busy service move the rest of the
    // run. The refused search counts, and isn't repeated.
    for (code, retry, why) in [
        (401, None, "refused"),
        (432, None, "exhausted"),
        (429, Some(50), "busy"),
    ] {
        fresh();
        let queue = open(&failing(Source::Tavily, code, retry), true);
        let done = world.start(&queue, why, 20);
        assert_eq!(outcome(&done), (State::Done, 8, 0, 3), "{why}");
        assert_eq!(
            world.sent(),
            ["tavily Orsay", "wikipedia DMG-01", "wikipedia Orsay"]
        );
        assert_eq!(reason(why), why);
    }

    // A server error, and nothing sent at all, move only that lookup. A busy
    // Tavily that is free again at once still isn't asked twice.
    for (id, code, retry, used) in [
        ("error", 500, None, 9),
        ("offline", -1, None, 7),
        ("brief", 429, Some(0), 9),
    ] {
        fresh();
        let queue = open(&failing(Source::Tavily, code, retry), true);
        let done = world.start(&queue, id, 20);
        assert_eq!(outcome(&done), (State::Done, used, 0, 3), "{id}");
        assert_eq!(
            world.sent(),
            [
                "tavily Orsay",
                "tavily DMG-01",
                "wikipedia Orsay",
                "wikipedia DMG-01"
            ]
        );
    }

    // Neither answers: one item parks, the other isn't sent again, and the item
    // without a lookup finishes.
    fresh();
    let down = world.services(Some("Synthetic"), |source, _| match source {
        Source::Tavily => status(401, None, json!({})),
        Source::Wikipedia => status(429, Some(90), json!({})),
    });
    let queue = open(&down, true);
    let stopped = world.start(&queue, "down", 20);
    assert_eq!(outcome(&stopped), (State::Stopped, 5, 0, 1));
    assert_eq!(stopped.reason, Some(Reason::Wait(WaitReason::WebSearch)));
    assert_eq!(world.sent(), ["tavily Orsay", "wikipedia DMG-01"]);
    drop(queue);
    // Resume starts with Tavily again, also for the refused lookup.
    let queue = open(&world.services(Some("Synthetic"), answer), true);
    let done = resume(&queue, "down", 20);
    assert_eq!(outcome(&done), (State::Done, 9, 0, 3));
    assert_eq!(world.sent(), ["tavily Orsay", "tavily DMG-01"]);
    assert_eq!(done.web_reason, None);
    assert_eq!(world.findings("a"), ORSAY_FOUND);
    drop(queue);

    // The owner can also finish without the web.
    fresh();
    let queue = open(&down, true);
    world.start(&queue, "without", 20);
    world.sent();
    world.switch(false);
    let done = resume(&queue, "without", 20);
    assert_eq!(outcome(&done), (State::Done, 5, 0, 3));
    assert!(world.sent().is_empty());
    assert_eq!(world.findings("a"), ["depicts Orsay"]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_never_searches_with_a_backend_that_acts() {
    let world = World::new(&[("one", ORSAY)]);
    let services = world.services(Some("Synthetic"), answer);
    world.prefer(|preferences| {
        let grants = ai::Grants::default().with_read_files(true);
        preferences.set_grants("fixture-analysis", grants);
    });
    let queue = open(&services, true);
    let done = world.start(&queue, "granted", 9);
    assert_eq!(outcome(&done), (State::Done, 1, 0, 1));
    assert!(world.sent().is_empty());
}
