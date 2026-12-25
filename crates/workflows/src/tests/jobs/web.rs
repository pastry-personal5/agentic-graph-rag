//! Analyze with scripted web searches and model replies.

use super::{analysis::configured_analysis, *};
use agr_domain::{
    corrections::{Change, Command},
    evidence::Pass,
    web::Source,
};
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
    // A name from the web isn't evidence for another photo.
    for input in evidence.iter().filter(|e| e.field == "candidate") {
        assert!(!["Game Boy", "Nintendo"].contains(&input.text.as_str()));
    }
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
                 f.excerpt, w.start, w.end, w.quote ORDER BY line"
        ));
        rows.iter()
            .map(|row| {
                if let Some(excerpt) = row[1].as_str() {
                    let [start, end] = [2, 3].map(|i| row[i].as_u64().unwrap() as usize);
                    assert_eq!(excerpt.get(start..end), row[4].as_str(), "{row:?}");
                }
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

/// Let a review keep the thing that an item shows.
fn keep(world: &World, item: &str) {
    world.fixture.query(&format!(
        "MATCH (m:AGRMedia {{id: '{item}'}})<-[:AGR_CLAIM_OF]-(old:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v)
         SET old.effective = false
         CREATE (c:AGRClaim {{id: 'review-' + m.id, media_id: m.id, slot: old.slot, predicate: 'depicts', origin: 'review',
                    effective: true, provisional: true, source_revision: old.source_revision, description: old.description}}),
                (c)-[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_VALUE]->(v), (c)-[:AGR_SUPERSEDES]->(old)"
    ));
}

/// Correct what an item shows, or remove it.
fn correct(services: &Services, world: &World, item: &str, shown: &str, value: Option<&str>) {
    let rows = world.fixture.query(&format!(
        "MATCH (c:AGRClaim {{media_id: '{item}', effective: true}})-[:AGR_CLAIM_VALUE]->({{text: '{shown}'}}) RETURN c.id"
    ));
    let claim = rows[0][0].as_str().unwrap().to_owned();
    services
        .library
        .correct(&Command {
            key: item.into(),
            library: services.library.library_id.clone(),
            media: item.into(),
            revision: 0,
            changes: vec![match value {
                Some(value) => Change::Replace {
                    claim,
                    value: value.into(),
                },
                None => Change::Reject { claim },
            }],
        })
        .unwrap();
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
    drop(queue);

    // A search that may have been charged isn't sent again for another item, even
    // when Wikipedia finds nothing. A nearby photo's file name isn't sent either.
    world.switch(true);
    world
        .fixture
        .query("MATCH (l:AGRWebLookup) DETACH DELETE l");
    world.fixture.query(
        "MATCH (near:AGRMedia {id: 'plain'}), (both:AGRMedia {id: 'both'})
         SET near.filename = 'DMG-01', near.capture_ms = 0, both.capture_ms = 0",
    );
    let services = world.services(Some("Synthetic"), |source, _| match source {
        Source::Tavily => status(500, None, json!({})),
        Source::Wikipedia => status(200, None, json!({"batchcomplete": ""})),
    });
    let queue = open(&services, true);
    let unsure = world.start(&queue, "unsure", 30);
    assert_eq!(outcome(&unsure), (State::Done, 10, 0, 6));
    let mut sent = world.sent();
    sent.sort();
    let expected = [
        "tavily Nothing",
        "tavily Orsay",
        "wikipedia Nothing",
        "wikipedia Orsay",
    ];
    assert_eq!(sent, expected);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_searches_for_neighbors_once() {
    let world = World::new(&[("one", ORSAY), ("two", "A DMG-01 handheld")]);
    world
        .fixture
        .query("MATCH (m:AGRMedia) SET m.capture_ms = 0");
    let services = world.services(Some("Synthetic"), answer);
    let queue = open(&services, true);
    let first = world.start(&queue, "first", 20);
    assert_eq!(outcome(&first), (State::Done, 6, 0, 2));

    // Publishing one photo replaces its findings, which the other one saw. That
    // restarts nothing: 2 extractions and 2 readings.
    let again = world.start(&queue, "again", 20);
    assert_eq!(outcome(&again), (State::Done, 4, 0, 2));
    assert_eq!(world.sent(), ["tavily Orsay", "tavily DMG-01"]);
    assert_eq!(world.findings("one"), ORSAY_FOUND);
    assert_eq!(world.findings("two").len(), 3);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_links_things_that_a_decision_holds() {
    let world = World::new(&[("added", ORSAY), ("fixed", ORSAY), ("reviewed", ORSAY)]);
    let services = world.services(Some("Synthetic"), answer);
    let queue = open(&services, true);
    // Without web search, each photo's finding has its own value.
    world.switch(false);
    world.start(&queue, "off", 20);
    keep(&world, "reviewed");
    correct(&services, &world, "added", "Orsay", Some("Orsay"));
    correct(&services, &world, "fixed", "Orsay", Some("Louvre"));

    // The place belongs to the thing that is shown, unless that is another one.
    world.switch(true);
    world.start(&queue, "on", 20);
    assert_eq!(world.findings("added"), ORSAY_FOUND);
    assert_eq!(world.findings("reviewed"), ORSAY_FOUND);
    assert_eq!(world.findings("fixed"), ["depicts Louvre"]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_keeps_a_label_apart_from_its_name() {
    const LABEL: &str = "A DMG-01 handheld";
    const NAMED: [&str; 3] = [
        "Game Boy made_by Nintendo [tavily: Game Boy by Nintendo]",
        "depicts DMG-01",
        "depicts Game Boy [tavily: DMG-01 is the Game Boy]",
    ];
    let world = World::new(&[
        ("fixed", LABEL),
        ("removed", LABEL),
        ("reviewed", LABEL),
        ("unnamed", LABEL),
    ]);
    let services = world.services(Some("Synthetic"), answer);
    let queue = open(&services, true);
    world.switch(false);
    world.start(&queue, "off", 20);
    keep(&world, "reviewed");
    correct(&services, &world, "fixed", "DMG-01", Some("DMG-07"));
    correct(&services, &world, "removed", "DMG-01", None);

    // A label that a review keeps can gain its name. One that the owner
    // corrected or removed can't.
    world.switch(true);
    world.start(&queue, "on", 20);
    assert_eq!(world.findings("unnamed"), NAMED);
    assert_eq!(world.findings("reviewed"), NAMED);
    assert_eq!(world.findings("fixed"), ["depicts DMG-07"]);
    assert_eq!(world.findings("removed"), ["depicts DMG-01"]);

    // Removing a wrong name leaves the label.
    correct(&services, &world, "unnamed", "Game Boy", None);
    let shown = || {
        world.fixture.query(
            "MATCH (c:AGRClaim {media_id: 'unnamed', effective: true})-[:AGR_CLAIM_VALUE]->(v)
             WHERE NOT coalesce(c.rejected, false) RETURN v.text",
        )
    };
    assert_eq!(shown(), [[json!("DMG-01")]]);
    world.start(&queue, "again", 20);
    assert_eq!(shown(), [[json!("DMG-01")]]);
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
    let queue = open(&services, true);
    let stopped = world.start(&queue, "granted-later", 1);
    assert_eq!(outcome(&stopped), (State::Stopped, 1, 0, 0));
    world.prefer(|preferences| {
        let grants = ai::Grants::default().with_read_files(true);
        preferences.set_grants("fixture-analysis", grants);
    });
    // Settings now shows web search as off, so a job that began before stops too.
    let done = resume(&queue, "granted-later", 9);
    assert_eq!(outcome(&done), (State::Done, 1, 0, 1));
    assert!(world.sent().is_empty());
    let done = world.start(&queue, "granted", 9);
    assert_eq!(outcome(&done), (State::Done, 1, 0, 1));
    assert!(world.sent().is_empty());
}

/// Public and invented subjects only. The last four must gain nothing, because a
/// search can't tell which one is meant or finds none.
const RESEARCHED: [(&str, &str); 8] = [
    ("fortress", "수원 화성 성벽 앞에 깃발이 걸려 있다."),
    (
        "handheld",
        "A grey handheld game console lies on a desk. The label on it reads DMG-01.",
    ),
    (
        "poster",
        "A Musée d’Orsay poster hangs on a wall above a red kayak.",
    ),
    (
        "bottle",
        "A glass bottle with the label 五粮液 stands on a table.",
    ),
    ("unclear-sign", "A small sign on a door reads Orsay."),
    ("unclear-station", "An old sign reads Springfield station."),
    (
        "invented-label",
        "A small metal box. The label on it reads Renvix-701Q.",
    ),
    (
        "invented-museum",
        "A paper ticket from the Quartz Ferry Museum of Renvix.",
    ),
];

/// Uses Tavily when `TAVILY_API_KEY` is set, and otherwise only Wikipedia. The
/// findings are printed for the private suite log.
#[test]
#[ignore = "requires disposable Neo4j, oMLX and HTTPS access to a search service"]
fn disposable_neo4j_researches_with_omlx() {
    let world = World::new(&RESEARCHED);
    let fixture = &world.fixture;
    let frames = [
        "A Musée d’Orsay postcard lies on a table.",
        "A red kayak floats on a lake.",
    ];
    fixture.query(&format!(
        "CREATE (:AGRMedia {{id: 'video', digest: 'video', photo_input: 'video', kind: 'video', filename: 'v.mp4',
                 described_input: 'video', current_title_id: 'video-title', current_description_id: 'video-text'}})<-[:AGR_TEXT_OF]-(d:AGRGeneratedText {{id: 'video-text',
                 kind: 'video_description', text: '{}', source_digest: 'video', frames: 2}})
         CREATE (d)-[:AGR_OBSERVES {{field: 'observation_0', start: 0, end: {end}, image_digest: 'x'}}]->
                    (:AGRVideoFrame {{key: 'video|0', media_id: 'video', rendition: 'video', ordinal: 0, offset_value: 0, offset_timescale: 1}}),
                (d)-[:AGR_OBSERVES {{field: 'observation_1', start: {end} + 1, end: {}, image_digest: 'x'}}]->
                    (:AGRVideoFrame {{key: 'video|1', media_id: 'video', rendition: 'video', ordinal: 1, offset_value: 4, offset_timescale: 1}})
         WITH count(*) AS made MATCH (video:AGRMedia {{id: 'video'}})
         CREATE (:AGRGeneratedText {{id: 'video-title', kind: 'video_title', text: 'Two moments', source_digest: 'video'}})-[:AGR_TEXT_OF]->(video)
         CREATE (a:AGRAccount {{id: 'a', address: 'one@example.invalid', key: 'one@example.invalid'}})
         WITH a MATCH (m:AGRMedia)
         CREATE (:AGRCopy {{key: m.id + ':a', media_id: m.id, account_id: 'a'}})-[:AGR_COPY_OF]->(m)",
        frames.join("\\n"),
        frames.join("\n").len(),
        end = frames[0].len(),
    ));

    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
    let model = std::env::var("AGR_FIXTURE_OMLX_MODEL")
        .unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp:agentic-coding-no-ngram-ssd-offl".into());
    let mut preferences = ai::Preferences::default();
    preferences.put_backend(backend);
    for task in [Task::BuildTriples, Task::Answer] {
        preferences.assign(task, "fixture-omlx");
        preferences.set_model(task, &model, None);
        if let Ok(effort) = std::env::var("AGR_FIXTURE_OMLX_EFFORT") {
            preferences.set_effort(task, ai::Effort::parse(&effort).unwrap());
        }
    }
    let directory = fixture.root.join("app");
    let config = directory.join("global_config.yaml");
    let ready = agr_ai::preferences::FileState::Ready;
    agr_ai::preferences::save(&directory, &preferences, ready).unwrap();
    let service = agr_ai::Service::new(directory, config.clone(), Default::default()).unwrap();
    let mut services = crate::tests::services(fixture.open("app").unwrap(), Some(service.clone()));
    services.web = Some(Arc::new(Client::new(config)));
    let queue = open(&services, true);

    let items: Vec<_> = RESEARCHED
        .iter()
        .map(|(item, _)| *item)
        .chain(["video"])
        .collect();
    let mut asked = false;
    for (run, on) in [("off", false), ("on", true), ("reused", true)] {
        world.switch(on);
        let done = world.start(&queue, run, 60);
        println!(
            "RESEARCH {run}: {:?} searches={} {:?}",
            done.state, done.calls.used, done.analysis
        );
        for item in &items {
            println!("RESEARCH {run} {item}: {:?}", world.findings(item));
        }
        let lookups = fixture.query(
            "MATCH (l:AGRWebLookup) RETURN l.key,
                 COLLECT { MATCH (l)-[:AGR_WEB_RESULT]->(f) RETURN f.title + ' <' + f.address + '>' }",
        );
        println!("RESEARCH {run} lookups: {lookups:?}");
        assert_eq!(done.state, State::Done);
        assert_eq!(done.analysis.unwrap().succeeded, items.len() as u64);
        // The model may look up something else when it runs again.
        assert!(run == "reused" || (done.calls.used > 0) == on);
        let web = |item: &&str| world.findings(item).iter().any(|line| line.contains(" ["));
        assert_eq!(items.iter().any(web), on);
        let wrong: Vec<_> = items[4..8].iter().filter(|item| web(item)).collect();
        assert!(wrong.is_empty(), "{wrong:?}");

        // Which items the model links varies from run to run. Ask once it links any.
        let linked: Vec<_> = ["poster", "video"]
            .into_iter()
            .filter(|item| {
                let found = world.findings(item);
                found.iter().any(|line| line.contains("located_in Paris"))
            })
            .collect();
        if linked.is_empty() || asked {
            continue;
        }
        asked = true;
        // They show something in Paris. Nothing says that they were taken there.
        let db = fixture
            .connection("app")
            .open_for_browse(&services.library.library_id, 1)
            .unwrap();
        let photo: &[&str] = &["poster"];
        for (id, text, shown) in [
            ("live-taken", "Photos taken in Paris", &[][..]),
            ("live-which", "Which photos were taken in Paris?", &[]),
            ("live-things", "Photos of things in Paris", photo),
            (
                "live-show",
                "Which photos show something that is in Paris?",
                photo,
            ),
            (
                "live-all",
                "Photos and videos of things in Paris",
                &["poster", "video"],
            ),
        ] {
            let question = crate::ask::Question {
                id: id.into(),
                text: text.into(),
                scope: agr_domain::ask::Scope {
                    account: None,
                    anchor: None,
                    zone: "UTC".into(),
                    reference_date: "2026-12-24".into(),
                    historical: false,
                },
                context: None,
            };
            let answer =
                crate::ask::run(&db, &service, &question, &Default::default(), |_| {}).unwrap();
            let rows: Vec<_> = answer.evidence.rows.iter().map(|row| &row.id).collect();
            println!(
                "RESEARCH ask {id}: {} {rows:?} {:?}",
                answer.status, answer.reasoning
            );
            for item in ["poster", "video"] {
                let listed = answer.evidence.rows.iter().any(|row| row.id == item);
                let expected = shown.contains(&item) && linked.contains(&item);
                assert_eq!(listed, expected, "{text} {item}");
            }
            assert_eq!(answer.status, "complete", "{text}");
        }
    }
    assert!(asked);
}
