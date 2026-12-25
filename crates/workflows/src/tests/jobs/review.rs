//! Review jobs against scripted replies. Analyze makes the findings, so their
//! slots and citations are the ones that production saves.

use super::{analysis::configured_analysis, *};
use agr_domain::{
    jobs::{ReviewItem, ReviewScope},
    removal::{RemovalStore as _, Remove},
};
use agr_library::testing::publish_thumbnail;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};

/// Replies by item, or by item and frame offset. The last one repeats.
static SCRIPT: Mutex<Option<HashMap<String, VecDeque<Value>>>> = Mutex::new(None);
static SENT: Mutex<Vec<String>> = Mutex::new(vec![]);

fn script(key: &str, replies: impl IntoIterator<Item = Value>) {
    SCRIPT
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(key.into(), replies.into_iter().collect());
}

fn next(key: &str) -> Option<Value> {
    let mut scripts = SCRIPT.lock().unwrap();
    let replies = scripts.as_mut()?.get_mut(key)?;
    if replies.len() > 1 {
        replies.pop_front()
    } else {
        replies.front().cloned()
    }
}

fn sent(key: &str) -> usize {
    SENT.lock()
        .unwrap()
        .iter()
        .filter(|sent| *sent == key)
        .count()
}

/// Analyze scripts list claims. Review scripts name findings by value, and
/// every finding that a script leaves out is kept.
fn mock(call: &Call) -> Reply {
    let (signature, reply) = match call {
        Call::Analysis {
            signature,
            evidence,
            ..
        } => {
            let claims = next(&format!("analyze:{}", evidence[0].media)).unwrap_or(json!([]));
            (signature, json!({"claims": claims}).to_string())
        }
        Call::Review {
            signature,
            request,
            profile,
            ..
        } => {
            // The request can hold text from the web.
            assert_eq!(profile.grants, ai::Grants::default());
            let mut key = request.inputs[0].media.clone();
            if let Some(offset) = request.offset {
                key = format!("{key}@{}", offset.value);
            }
            SENT.lock().unwrap().push(key.clone());
            let script = next(&key).unwrap_or(json!({}));
            if let Some(raw) = script["raw"].as_str() {
                (signature, raw.to_owned())
            } else {
                (signature, reviewed(&script, request))
            }
        }
        _ => panic!("unexpected call"),
    };
    Reply::Answer(
        json!({"signature": signature, "reply": reply, "model": "fixture-model", "backend": "fixture",
            "prompt_version": agr_domain::review::PROMPT.version, "schema_version": 1, "connector_version": "fixture"})
        .to_string(),
    )
}

fn reviewed(script: &Value, request: &agr_domain::review::Request) -> String {
    let handle = |value: &Value| {
        let at = request
            .claims
            .iter()
            .position(|claim| json!(claim.value) == *value);
        format!(
            "c{}",
            at.unwrap_or_else(|| panic!("no finding {value}: {:?}", request.claims)) + 1
        )
    };
    let default = if script["unseen"] == true {
        "not_shown"
    } else {
        "keep"
    };
    let verdicts: Vec<_> = request
        .claims
        .iter()
        .enumerate()
        .map(|(i, claim)| {
            let mut verdict =
                json!({"claim": format!("c{}", i + 1), "verdict": default, "reason": "Checked."});
            for (key, value) in script["verdicts"][&claim.value]
                .as_object()
                .into_iter()
                .flatten()
            {
                verdict[key] = value.clone();
            }
            // Quote the finding's own web excerpt.
            if let Some(quote) = verdict.as_object_mut().unwrap().remove("web") {
                let excerpts = request.excerpts();
                let (input, _) = excerpts
                    .iter()
                    .find(|(_, page)| page.excerpt.contains(quote.as_str().unwrap()))
                    .unwrap();
                verdict["evidence"] = json!([{"input": input, "quote": quote}]);
            }
            verdict
        })
        .collect();
    let observation = script["observation"].as_str().unwrap_or("A calm lake.");
    let merges: Vec<_> = script["merges"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|pair| {
            let mut evidence = vec![json!({"input": 0, "quote": observation})];
            // A third entry quotes a nearby description too.
            if let Some(quote) = pair[2].as_str() {
                let nearby = |input: &agr_domain::evidence::Evidence| {
                    input.field == "nearby_description" && input.text.contains(quote)
                };
                let at = request.inputs.iter().position(nearby).unwrap();
                evidence.push(json!({"input": at + 1, "quote": quote}));
            }
            json!({"from": handle(&pair[0]), "into": handle(&pair[1]), "reason": "One thing.",
                "evidence": evidence})
        })
        .collect();
    json!({"observation": observation,
        "verdicts": verdicts, "merges": merges, "additions": script["additions"].as_array().cloned().unwrap_or_default()})
    .to_string()
}

fn claim(predicate: &str, kind: &str, value: &str, quote: &str) -> Value {
    let mut claim = json!({"predicate": predicate, "type": kind, "value": value,
        "evidence": [{"input": 0, "quote": quote}]});
    if predicate == "took_place_at" {
        claim["subject"] = json!(quote.split(" at ").next().unwrap());
    }
    claim
}

fn thing(value: &str, quote: &str) -> Value {
    claim("depicts", "thing", value, quote)
}

fn correct(value: &str, quote: &str) -> Value {
    json!({"verdict": "correct", "value": value, "clear": true, "reason": "It shows something else.",
        "evidence": [{"input": 0, "quote": quote}]})
}

fn remove(quote: &str) -> Value {
    json!({"verdict": "remove", "clear": true, "reason": "Contradicted.",
        "evidence": [{"input": 0, "quote": quote}]})
}

/// Also cites the title, which a change to a place or event needs.
fn titled(mut verdict: Value, quote: &str) -> Value {
    let evidence = verdict["evidence"].as_array_mut().unwrap();
    evidence.push(json!({"input": 2, "quote": quote}));
    verdict
}

struct World {
    fixture: FixtureLibrary,
    services: Services,
}

impl World {
    fn new() -> Self {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query(
            "CREATE (:AGRAccount {id: 'a', address: 'one@example.invalid', key: 'one@example.invalid'}),
                    (:AGRAccount {id: 'b', address: 'two@example.invalid', key: 'two@example.invalid'})",
        );
        let services = configured_analysis(&fixture, Some(mock));
        let directory = fixture.root.join("app");
        let (mut preferences, state) = agr_ai::preferences::load(&directory);
        let grants = ai::Grants::default().with_run_commands(true);
        preferences.set_grants("fixture-analysis", grants);
        agr_ai::preferences::save(&directory, &preferences, state).unwrap();
        Self { fixture, services }
    }

    fn preview(&self, seed: &str) -> (String, usize) {
        let bytes = format!("jpeg {seed}").into_bytes();
        let digest = Digest::of(&bytes).to_string();
        publish_thumbnail(&self.services.library, &digest, &bytes).unwrap();
        (digest, bytes.len())
    }

    /// A described photo, captured on a day of June 2026.
    fn photo(&self, id: &str, day: Option<u32>, text: &str, findings: Vec<Value>) {
        let (digest, bytes) = self.preview(id);
        let captured = day.map_or(String::new(), |day| {
            format!(
                ", local_time: '2026-06-{day:02}T12:00:00', capture_ms: {}",
                day * 86_400_000
            )
        });
        self.fixture.query(&format!(
            "MATCH (a:AGRAccount {{id: 'a'}})
             CREATE (m:AGRMedia {{id: '{id}', digest: '{id}', photo_input: '{id}', kind: 'photo',
                 filename: '{id}.jpg', viewer_capture: 'x', viewer_local: 'x',
                 current_description_id: '{id}-text', described_input: '{id}', thumbnail: '{digest}',
                 thumbnail_recipe: 1, thumbnail_bytes: {bytes}{captured}}}),
                 (:AGRGeneratedText {{id: '{id}-text', kind: 'photo_description', text: '{text}'}})-[:AGR_TEXT_OF]->(m),
                 (:AGRCopy {{key: '{id}:a', media_id: '{id}', account_id: 'a'}})-[:AGR_COPY_OF]->(m)"
        ));
        script(&format!("analyze:{id}"), [json!(findings)]);
    }

    fn title(&self, id: &str, text: &str) {
        self.fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{id}'}}) SET m.current_title_id = '{id}-title'
             CREATE (:AGRGeneratedText {{id: '{id}-title', kind: 'photo_title', text: '{text}'}})-[:AGR_TEXT_OF]->(m)"
        ));
    }

    fn analyze(&self, id: &str, all: bool) {
        let queue = open(&self.services, true);
        let request = queue
            .store()
            .analysis_request(None, all, id.into(), 100)
            .unwrap();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        assert_eq!(job(&queue, id).state, State::Done);
    }

    fn start(&self, id: &str, scope: ReviewScope, limit: u32) -> (Queue, Job) {
        let queue = open(&self.services, true);
        let request = queue
            .store()
            .review_request(scope, id.into(), limit)
            .unwrap();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        let job = job(&queue, id);
        (queue, job)
    }

    /// Review exact items to the end.
    fn review(&self, id: &str, items: &[&str]) -> Job {
        let (_, job) = self.start(id, selected(items), 100);
        assert_eq!(job.state, State::Done, "{:?}", job.reason);
        job
    }

    /// Effective findings as `value`, with a mark for each property.
    fn findings(&self, id: &str) -> Vec<String> {
        self.fixture
            .query(&format!(
                "MATCH (:AGRMedia {{id: '{id}'}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v)
                 OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(s)
                 RETURN v.text + CASE WHEN s IS NULL THEN '' ELSE ' of ' + s.text END
                     + CASE WHEN c.rejected THEN ' removed' ELSE '' END
                     + CASE WHEN c.provisional THEN '?' ELSE '' END + ' ' + c.origin AS text ORDER BY text"
            ))
            .iter()
            .map(|row| row[0].as_str().unwrap().to_owned())
            .collect()
    }

    fn changes(&self, job: &str) -> Vec<Value> {
        let page = self.services.library.review_changes(job, None, None, 100);
        serde_json::from_value(page.unwrap()["rows"].take()).unwrap()
    }

    fn change(&self, job: &str, kind: &str) -> Value {
        let changes = self.changes(job);
        changes
            .iter()
            .find(|change| change["kind"] == kind)
            .unwrap_or_else(|| panic!("no {kind} in {changes:?}"))
            .clone()
    }

    fn undo(&self, key: &str, change: &Value) -> agr_library::Undone {
        self.services
            .library
            .undo_review_change(key, change["id"].as_str().unwrap())
            .unwrap()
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

    fn number(&self, statement: &str) -> u64 {
        self.fixture.query(statement)[0][0].as_u64().unwrap()
    }
}

fn selected(items: &[&str]) -> ReviewScope {
    ReviewScope::Selected(
        items
            .iter()
            .map(|id| ReviewItem {
                media_id: (*id).into(),
                analysis: None,
            })
            .collect(),
    )
}

fn filter(account: Option<&str>, all: bool, days: Option<(&str, &str)>) -> ReviewScope {
    ReviewScope::Filter {
        account_id: account.map(str::to_owned),
        all,
        from: days.map(|(from, _)| from.to_owned()),
        to: days.map(|(_, to)| to.to_owned()),
        zone: "UTC".into(),
    }
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_reviews_photos() {
    let world = World::new();
    let fixture = &world.fixture;
    let text = "A red kayak. A canoe. A paddle. Regatta at Lake Blue.";
    world.photo(
        "p1",
        Some(1),
        text,
        vec![
            thing("kayak", "red kayak"),
            thing("canoe", "A canoe"),
            thing("paddle", "A paddle"),
            claim("taken_during", "event", "Regatta", "Regatta at"),
            claim(
                "took_place_at",
                "place",
                "Lake Blue",
                "Regatta at Lake Blue",
            ),
        ],
    );
    world.title("p1", "A harbor festival");
    world.photo("p2", Some(2), "A quiet room.", vec![]);
    world.photo(
        "p3",
        None,
        "A green door.",
        vec![thing("door", "green door")],
    );
    world.photo("p4", Some(4), "A lamp.", vec![thing("lamp", "A lamp")]);
    world.photo("p5", Some(5), "A clock.", vec![thing("clock", "A clock")]);
    world.photo("p6", Some(6), "Not analyzed.", vec![]);
    fixture.query("MATCH (m:AGRMedia {id: 'p6'}) SET m.current_description_id = null");
    world.analyze("seed", false);
    fixture.query("MATCH (m:AGRMedia {id: 'p6'}) SET m.current_description_id = 'p6-text'");
    // p4 lost its thumbnail, p5 left the library with a confirmed move, and a
    // second account shares p1.
    fixture.query("MATCH (m:AGRMedia {id: 'p4'}) REMOVE m.thumbnail");
    fixture.query("MATCH (m:AGRMedia {id: 'p5'}) SET m.historical = true");
    fixture.query(
        "MATCH (m:AGRMedia {id: 'p1'}) CREATE (:AGRCopy {key: 'p1:b', media_id: 'p1', account_id: 'b'})-[:AGR_COPY_OF]->(m)",
    );

    let store = open(&world.services, true).store().0.clone();
    let store = Jobs(store);
    let estimate = |scope: ReviewScope| {
        let e = store.review_estimate(&scope).unwrap();
        [
            "items",
            "eligible",
            "waiting",
            "reviewed",
            "imageless",
            "undated",
            "calls",
        ]
        .map(|key| e[key].as_u64().unwrap())
    };
    assert_eq!(estimate(filter(None, false, None)), [5, 4, 1, 0, 1, 1, 3]);
    assert_eq!(
        estimate(filter(Some("b"), false, None)),
        [1, 1, 0, 0, 0, 0, 1]
    );
    // Day bounds are inclusive and leave out the undated photo.
    let days = Some(("2026-06-01", "2026-06-02"));
    assert_eq!(estimate(filter(None, false, days)), [2, 2, 0, 0, 0, 1, 2]);
    assert_eq!(estimate(selected(&["p1", "p5"])), [1, 1, 0, 0, 0, 0, 1]);
    let days = Some(("2030-01-01", "2030-01-02"));
    assert_eq!(estimate(filter(None, false, days)), [0, 0, 0, 0, 0, 1, 0]);
    // Without a local time, the day depends on the chosen zone.
    fixture.query("MATCH (m:AGRMedia {id: 'p2'}) SET m.saved = m.local_time, m.local_time = null, m.capture_ms = 1780326000000");
    for (zone, count) in [("UTC", 1), ("Asia/Seoul", 0)] {
        let mut scope = filter(None, false, Some(("2026-06-01", "2026-06-01")));
        if let ReviewScope::Filter { zone: chosen, .. } = &mut scope {
            *chosen = zone.into();
        }
        // p1 is on 1 June in both.
        assert_eq!(estimate(scope)[1], 1 + count, "{zone}");
    }
    fixture.query("MATCH (m:AGRMedia {id: 'p2'}) SET m.local_time = m.saved, m.capture_ms = 172800000 REMOVE m.saved");

    script(
        "p1",
        [
            json!({"raw": "{}"}),
            json!({"observation": "A red bicycle leans by a bench. A dog sits at a harbor festival.",
                "verdicts": {
                    "kayak": correct("bicycle", "A red bicycle"),
                    "canoe": remove("leans by a bench"),
                    "paddle": {"verdict": "remove", "clear": false, "reason": "Too small to see."},
                    "Regatta": titled(correct("harbor festival", "harbor festival"), "harbor festival"),
                },
                "additions": [{"predicate": "depicts", "type": "thing", "value": "dog", "reason": "Visible.",
                    "evidence": [{"input": 0, "quote": "A dog"}]}]}),
        ],
    );
    // The call limit stops the job between items, and a changed scope cannot
    // reuse its ID.
    let (queue, stopped) = world.start("review", filter(None, false, None), 2);
    assert_eq!(
        (stopped.state, stopped.reason, stopped.calls.used),
        (State::Stopped, Some(Reason::CallLimit), 2)
    );
    assert_eq!(stopped.analysis.unwrap().total, 4);
    let same = store
        .review_request(filter(None, false, None), "review".into(), 2)
        .unwrap();
    assert_eq!(store.add(&same).unwrap().id, "review");
    let other = store
        .review_request(filter(None, true, None), "review".into(), 2)
        .unwrap();
    assert_eq!(store.add(&other), Err(StoreError::Rejected));
    // p3 left the scope while the job was stopped.
    fixture.query("MATCH (m:AGRMedia {id: 'p3'}) SET m.historical = true");
    queue.limit("review", stopped.generation, 9).unwrap();
    queue.resume("review", stopped.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "review");
    let p = done.analysis.unwrap();
    assert_eq!(
        (
            done.state,
            p.total,
            p.succeeded,
            p.skipped,
            p.failed,
            p.triples
        ),
        (State::Done, 4, 2, 1, 1, 5)
    );
    assert_eq!(
        world.findings("p1"),
        [
            "Lake Blue of harbor festival? review",
            "bicycle review",
            "canoe removed review",
            "dog review",
            "harbor festival? review",
            "paddle? review",
        ]
    );
    let kinds: Vec<_> = world
        .changes("review")
        .iter()
        .map(|change| change["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        kinds,
        ["added", "uncertain", "removed", "corrected", "corrected"]
    );
    let fix = world.change("review", "removed");
    assert_eq!(
        (
            &fix["from"],
            &fix["reason"],
            &fix["current"],
            &fix["replaced"]
        ),
        (
            &json!("canoe"),
            &json!("Contradicted."),
            &json!(1),
            &Value::Null
        )
    );
    // Browse and Traverse tell a removed finding from a current one, and lead to
    // its change.
    let db = fixture.browse(1);
    let agr_domain::browse::Located::Found(details) = db.details(None, "p1").unwrap() else {
        panic!("p1 is visible")
    };
    let removed = details
        .findings
        .iter()
        .find(|finding| finding.value == "canoe")
        .unwrap();
    assert!(removed.rejected && !removed.owner);
    assert_eq!(removed.change.as_deref(), fix["id"].as_str());
    assert_eq!(
        world
            .services
            .library
            .review_change(fix["id"].as_str().unwrap())
            .unwrap()
            .unwrap(),
        fix
    );
    let known = db
        .graph_availability(
            agr_domain::graph::NodeId::Media("p1".into()),
            Default::default(),
            None,
        )
        .unwrap()
        .value
        .unwrap();
    assert_eq!(known.rejected_decisions.len(), 1);
    assert_eq!(
        known.rejected_decisions[0].change.as_deref(),
        fix["id"].as_str()
    );
    let added = fixture.query(
        "MATCH (c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->({text: 'dog'}) RETURN c.id",
    )[0][0]
        .as_str()
        .unwrap()
        .to_owned();
    let evidence = db
        .graph_evidence(
            &agr_domain::graph::RelationId::Claim(added),
            agr_domain::graph::EvidenceGroup::Citations,
            None,
        )
        .unwrap()
        .value
        .unwrap()
        .unwrap();
    let agr_domain::graph::EvidenceItems::Citations(citations) = evidence.items else {
        panic!("citations")
    };
    assert_eq!(
        (citations[0].field.as_str(), citations[0].quote.as_str()),
        ("review_observation", "A dog")
    );
    assert!(citations[0].context.is_some());

    // An item with no findings is reviewed too, and one without its image is not.
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.reviewed_analysis_task = m.analysis_task RETURN m.id ORDER BY m.id"
        ),
        [[json!("p1")], [json!("p2")]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (i:AGRIssue {code: 'review_failed'}) RETURN i.media_id, i.analysis_cause"
        ),
        [[json!("p4"), json!("image_unavailable")]]
    );
    assert_eq!(
        world.number("MATCH (a:AGRAttempt) WHERE a.result IS NOT NULL RETURN count(a)"),
        0
    );
    assert_eq!(estimate(filter(None, false, None))[..4], [4, 1, 1, 2]);

    // The owner's claim is authoritative: a disagreement is saved beside it.
    fixture.query(
        "MATCH (c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {text: 'bicycle'})
         SET c.origin = 'owner'",
    );
    script(
        "p1",
        [json!({"observation": "A scooter by a bench. A canoe.",
            "verdicts": {"bicycle": correct("scooter", "A scooter"), "dog": {"verdict": "uncertain"}},
            "additions": [{"predicate": "depicts", "type": "thing", "value": "canoe", "reason": "Visible.",
                "evidence": [{"input": 0, "quote": "A canoe"}]}]})],
    );
    let second = world.review("second", &["p1"]);
    assert_eq!(second.analysis.unwrap().kept, 1);
    assert_eq!(second.analysis.unwrap().checked, 5);
    let page = world
        .services
        .library
        .review_changes("review", Some("corrected"), None, 1)
        .unwrap();
    assert_eq!(page["rows"].as_array().unwrap().len(), 1);
    assert_eq!(
        page["counts"],
        json!([
            ["added", 1],
            ["corrected", 2],
            ["removed", 1],
            ["uncertain", 1]
        ])
    );
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim {effective: false})-[:AGR_COMPETES_WITH]->(:AGRClaim {origin: 'owner'})
             MATCH (c)-[:AGR_CLAIM_VALUE]->(v) RETURN v.text"
        ),
        [[json!("scooter")]]
    );
    // Uncertain was the only change. A removed finding is not added again.
    assert_eq!(world.changes("second").len(), 1);
    assert!(world.findings("p1").contains(&"dog? review".into()));
    assert!(
        world
            .findings("p1")
            .contains(&"canoe removed review".into())
    );

    // The input changes once: the item is checked again. Twice: a Problem.
    let queue = open(&world.services, true);
    let request = store
        .review_request(selected(&["p2"]), "moving".into(), 9)
        .unwrap();
    queue.start(&request).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    for round in 0..2 {
        let lease = store.lease(&claim, 8).unwrap().remove(0);
        let (attempt, answer) = answered(&store, &lease);
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: 'p2'}}) SET m.analysis_task = 'later-{round}|p2|build_triples'"
        ));
        let attempt = store.settle(&attempt.id, Some(&answer)).unwrap();
        assert!(store.publish(&lease, &attempt.id).unwrap());
    }
    assert!(store.lease(&claim, 8).unwrap().is_empty());
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {media_id: 'p2'}) RETURN i.analysis_cause"),
        [[json!("input_changed")]]
    );
    store.finish_analysis(&claim).unwrap();

    // Findings or evidence that move under the same analysis have their own
    // limit: three more checks, then a Problem.
    world.title("p2", "A room");
    let request = store
        .review_request(selected(&["p2"]), "refreshed".into(), 9)
        .unwrap();
    queue.start(&request).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    for round in 0..4 {
        assert_eq!(
            world.number("MATCH (i:AGRIssue {import_id: 'refreshed'}) RETURN count(i)"),
            0
        );
        let lease = store.lease(&claim, 8).unwrap().remove(0);
        let (attempt, answer) = answered(&store, &lease);
        fixture.query(&format!(
            "MATCH (g:AGRGeneratedText {{id: 'p2-title'}}) SET g.text = 'Room {round}'"
        ));
        let attempt = store.settle(&attempt.id, Some(&answer)).unwrap();
        assert!(store.publish(&lease, &attempt.id).unwrap());
    }
    assert!(store.lease(&claim, 8).unwrap().is_empty());
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {import_id: 'refreshed'}) RETURN i.analysis_cause"),
        [[json!("input_changed")]]
    );
    store.finish_analysis(&claim).unwrap();

    // A lost commit reply publishes once.
    script(
        "p2",
        [
            json!({"observation": "A blue vase.", "additions": [{"predicate": "depicts", "type": "thing",
        "value": "vase", "reason": "Visible.", "evidence": [{"input": 0, "quote": "blue vase"}]}]}),
        ],
    );
    let request = store
        .review_request(selected(&["p2"]), "lost".into(), 9)
        .unwrap();
    queue.start(&request).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&claim, 8).unwrap().remove(0);
    let (attempt, answer) = answered(&store, &lease);
    store.settle(&attempt.id, Some(&answer)).unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(world.findings("p2"), ["vase review"]);
    assert_eq!(world.changes("lost").len(), 1);

    // A scope that names an analysis skips an item that has another.
    let exact = ReviewScope::Selected(vec![
        ReviewItem {
            media_id: "p1".into(),
            analysis: Some("seed|p1|build_triples".into()),
        },
        ReviewItem {
            media_id: "p2".into(),
            analysis: Some("seed|p2|build_triples".into()),
        },
    ]);
    let (_, exact) = world.start("exact", exact, 9);
    let p = exact.analysis.unwrap();
    assert_eq!(
        (exact.state, p.total, p.succeeded, p.skipped),
        (State::Done, 2, 1, 1)
    );
    let (_, empty) = world.start(
        "empty",
        filter(Some("a"), false, Some(("2020-01-01", "2020-01-02"))),
        9,
    );
    assert_eq!(
        (empty.state, empty.analysis.unwrap().total),
        (State::Done, 0)
    );
}

/// Reserve and answer one leased check without the dispatcher.
fn answered(store: &Jobs, lease: &jobs::tasks::Lease) -> (Attempt, String) {
    let check = store.review_input(lease).unwrap().unwrap();
    let attempt = store.reserve(lease, true, 9).unwrap().unwrap();
    let call = Call::Review {
        profile: Profile {
            task: Task::ReviewTriples,
            backend: "fixture".into(),
            revision: 1,
            kind: ai::Kind::Codex,
            profile_home: String::new(),
            endpoint: String::new(),
            think: false,
            model: "fixture".into(),
            effort: None,
            effort_explicit: None,
            grants: ai::Grants::default(),
        },
        jpeg: vec![],
        request: Box::new(check.request),
        feedback: check.feedback,
        signature: check.signature,
        provider_version: None,
    };
    let Reply::Answer(answer) = mock(&call) else {
        unreachable!()
    };
    (attempt, answer)
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_reviews_video_frames() {
    let world = World::new();
    let fixture = &world.fixture;
    let texts = [
        "A red kayak on a lake.",
        "A canoe near a pier.",
        "A dog on the sand.",
    ];
    let video = |id: &str| {
        let text = texts.join("\n");
        fixture.query(&format!(
            "CREATE (m:AGRMedia {{id: '{id}', digest: '{id}', photo_input: '{id}', described_input: '{id}', kind: 'video',
                 current_title_id: '{id}-title', current_description_id: '{id}-text'}}),
                 (:AGRGeneratedText {{id: '{id}-title', kind: 'video_title', text: 'A lake', source_digest: '{id}'}})-[:AGR_TEXT_OF]->(m),
                 (:AGRGeneratedText {{id: '{id}-text', kind: 'video_description', text: '{}', source_digest: '{id}',
                     frames: 3, original_capture_date: '2026-06-01'}})-[:AGR_TEXT_OF]->(m),
                 (:AGRCopy {{key: '{id}:a', media_id: '{id}', account_id: 'a'}})-[:AGR_COPY_OF]->(m)",
            text.replace('\n', "\\n")
        ));
        let mut start = 0;
        for (i, text) in texts.iter().enumerate() {
            let (digest, bytes) = world.preview(&format!("{id}-{i}"));
            fixture.query(&format!(
                "MATCH (d:AGRGeneratedText {{id: '{id}-text'}})
                 CREATE (d)-[:AGR_OBSERVES {{field: 'observation_{i}', start: {start}, end: {}, image_digest: 'x'}}]->
                     (:AGRVideoFrame {{key: '{id}|{i}', media_id: '{id}', rendition: '{id}', ordinal: {i},
                         offset_value: {i}, offset_timescale: 1, preview: '{digest}', preview_bytes: {bytes}}})",
                start + text.len()
            ));
            start += text.len() + 1;
        }
        let input = |mut claim: Value, input: u64| {
            claim["evidence"][0]["input"] = json!(input);
            claim
        };
        script(
            &format!("analyze:{id}"),
            [json!([
                input(thing("kayak", "red kayak"), 0),
                input(thing("canoe", "A canoe"), 1),
                input(thing("dog", "A dog"), 2),
                {"predicate": "captured_on", "type": "date", "value": "2026-06-01",
                    "evidence": [{"input": 4, "quote": "2026-06-01"}]},
            ])],
        );
    };
    video("v1");
    video("v2");
    world.analyze("seed", false);
    assert_eq!(world.findings("v1").len(), 4);
    // The first frame corrects its kayak, the second keeps a canoe that the
    // third contradicts, and no frame shows the dog.
    script(
        "v1@0",
        [
            json!({"unseen": true, "observation": "A red raft. A gull overhead.",
        "verdicts": {"kayak": correct("raft", "A red raft"), "2026-06-01": remove("A gull")},
        "additions": [{"predicate": "depicts", "type": "thing", "value": "gull", "reason": "Visible.",
            "evidence": [{"input": 0, "quote": "A gull"}]}]}),
        ],
    );
    script(
        "v1@1",
        [json!({"unseen": true, "verdicts": {"canoe": {"verdict": "keep"}}})],
    );
    script(
        "v1@2",
        [json!({"unseen": true, "observation": "An empty beach.",
        "verdicts": {"canoe": remove("An empty beach")}})],
    );
    // The limit falls between two frames, and nothing publishes before the last.
    let (queue, stopped) = world.start("video", selected(&["v1"]), 2);
    assert_eq!(
        (stopped.state, stopped.reason),
        (State::Stopped, Some(Reason::CallLimit))
    );
    assert_eq!(world.changes("video").len(), 0);
    drop(queue);
    let queue = open(&world.services, true);
    queue.limit("video", stopped.generation, 3).unwrap();
    queue.resume("video", stopped.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "video");
    assert_eq!((done.state, done.calls.used), (State::Done, 3));
    assert_eq!([sent("v1@0"), sent("v1@1"), sent("v1@2")], [1, 1, 1]);
    assert_eq!(
        world.findings("v1"),
        [
            "2026-06-01 ai",
            "canoe ai",
            "dog ai",
            "gull review",
            "raft review"
        ]
    );
    // Each fix points at the frame that it came from.
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim {origin: 'review'})-[:AGR_SUPPORTED_BY]->(f:AGRVideoFrame)
             RETURN DISTINCT f.key"
        ),
        [[json!("v1|0")]]
    );
    assert_eq!(world.change("video", "corrected")["offset"], json!([0, 1]));

    // Two frames that disagree leave the claim uncertain. A second reviewed
    // round also reads the first fix's frame.
    script(
        "v1@0",
        [
            json!({"unseen": true, "observation": "A red boat.", "verdicts": {"raft": correct("boat", "A red boat")}}),
        ],
    );
    script(
        "v1@1",
        [
            json!({"unseen": true, "observation": "A red ferry.", "verdicts": {"raft": correct("ferry", "A red ferry")}}),
        ],
    );
    script("v1@2", [json!({"unseen": true})]);
    world.review("again", &["v1"]);
    assert!(world.findings("v1").contains(&"raft? review".into()));

    // The owner rejects a finding between two frames. The whole video is
    // checked again instead of waiting for a reply that cannot come.
    video("v3");
    world.analyze("more", false);
    let (queue, stopped) = world.start("moved", selected(&["v3"]), 2);
    assert_eq!(stopped.reason, Some(Reason::CallLimit));
    fixture.query(
        "MATCH (:AGRMedia {id: 'v3'})<-[:AGR_CLAIM_OF]-(c)-[:AGR_CLAIM_VALUE]->({text: 'dog'})
         SET c.origin = 'owner', c.rejected = true",
    );
    queue.limit("moved", stopped.generation, 9).unwrap();
    queue.resume("moved", stopped.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "moved");
    assert_eq!((done.state, done.calls.used), (State::Done, 6));
    assert_eq!(done.analysis.unwrap().succeeded, 1);
    drop(queue);

    // One missing preview fails the whole video without a request.
    fixture.query("MATCH (f:AGRVideoFrame {key: 'v2|1'}) REMOVE f.preview");
    let failed = world.review("missing", &["v2"]);
    assert_eq!((failed.analysis.unwrap().failed, failed.calls.used), (1, 0));
    assert_eq!(world.number("MATCH (m:AGRMedia {id: 'v2'}) WHERE m.reviewed_analysis_task IS NOT NULL RETURN count(m)"), 0);
    // So does a file that is gone, once its frame is asked for.
    let (digest, bytes) = world.preview("v2-1");
    fixture.query(&format!("MATCH (f:AGRVideoFrame {{key: 'v2|1'}}) SET f.preview = '{digest}', f.preview_bytes = {bytes}"));
    fs::remove_file(
        world
            .services
            .library
            .root()
            .join(Writable::thumbnail_reference(&digest)),
    )
    .unwrap();
    script("v2@0", [json!({"unseen": true})]);
    let failed = world.review("gone", &["v2"]);
    assert_eq!(
        (failed.analysis.unwrap().failed, sent("v2@0"), sent("v2@1")),
        (1, 1, 0)
    );
    assert_eq!(world.findings("v2").len(), 4);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_keeps_review_fixes_through_reanalysis() {
    let world = World::new();
    let fixture = &world.fixture;
    let text = "A red kayak by a tent. A canoe. Regatta at Lake Blue. Parade at Main Square.";
    let findings = vec![
        thing("kayak", "red kayak"),
        thing("canoe", "A canoe"),
        claim("taken_during", "event", "Regatta", "Regatta at"),
        claim(
            "took_place_at",
            "place",
            "Lake Blue",
            "Regatta at Lake Blue",
        ),
        claim("taken_during", "event", "Parade", "Parade at"),
    ];
    world.photo("r1", Some(1), text, findings.clone());
    world.title("r1", "A street fair");
    world.photo(
        "r2",
        Some(2),
        "A small pup. A puppy.",
        vec![thing("pup", "small pup"), thing("puppy", "A puppy")],
    );
    world.analyze("seed", false);
    script(
        "r1",
        [
            json!({"observation": "A red raft by a tent. A street fair.",
        "verdicts": {"kayak": correct("raft", "A red raft"), "canoe": remove("A red raft"),
            "Regatta": titled(correct("street fair", "street fair"), "street fair"), "Parade": titled(remove("street fair"), "street fair")},
        "additions": [{"predicate": "depicts", "type": "thing", "value": "tent", "reason": "Visible.",
            "evidence": [{"input": 0, "quote": "a tent"}]}]}),
        ],
    );
    script("r2", [json!({"merges": [["pup", "puppy"]]})]);
    world.review("review", &["r1", "r2"]);
    let fixed = [
        "Lake Blue of street fair? review",
        "Parade removed? review",
        "canoe removed review",
        "raft review",
        "street fair? review",
        "tent review",
    ];
    assert_eq!(world.findings("r1"), fixed);
    let merged = world.findings("r2");
    assert_eq!(merged.len(), 2);
    // One finding moved to the other's value. The survivor stays as Analyze left it.
    assert!(
        merged
            .iter()
            .filter(|text| text.ends_with(" review"))
            .count()
            == 1
            && merged[0].split(' ').next() == merged[1].split(' ').next(),
        "{merged:?}"
    );

    // The same quotes, a shifted quote, the added tent, a new place for both
    // events and a separate passage.
    let mut again = findings;
    again[0] = thing("kayak", "A red kayak by");
    again.push(thing("tent", "by a tent"));
    again.push(claim(
        "took_place_at",
        "place",
        "Main Square",
        "Parade at Main Square",
    ));
    script("analyze:r1", [json!(again)]);
    world.analyze("same", true);
    assert_eq!(world.findings("r1"), fixed);
    assert_eq!(world.findings("r2"), merged);
    assert_eq!(
        world.number(
            "MATCH (m:AGRMedia {id: 'r1'}) WHERE m.reviewed_analysis_task IS NULL RETURN count(m)"
        ),
        1
    );
    // Its place cannot be effective without its event.
    assert_eq!(
        world.number(
            "MATCH (c:AGRClaim {effective: false, origin: 'ai'})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {text: 'Main Square'})
             MATCH (c)-[:AGR_UNRESOLVED_WITH]->(:AGRClaim {origin: 'review', rejected: true}) RETURN count(c)"
        ),
        1
    );
    // A new place for the corrected event belongs to the correction.
    fixture.query("MATCH (c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {text: 'Lake Blue'}) DETACH DELETE c");
    world.analyze("place", true);
    assert!(
        world
            .findings("r1")
            .contains(&"Lake Blue of street fair? ai".into())
    );

    // A new description releases every fix.
    fixture.query(
        "MATCH (m:AGRMedia {id: 'r1'}) SET m.current_description_id = 'r1-new'
         CREATE (:AGRGeneratedText {id: 'r1-new', kind: 'photo_description', text: 'A canoe. A red kayak.'})-[:AGR_TEXT_OF]->(m)",
    );
    script(
        "analyze:r1",
        [json!([
            thing("canoe", "A canoe"),
            thing("kayak", "red kayak")
        ])],
    );
    world.analyze("released", false);
    assert_eq!(world.findings("r1"), ["canoe ai", "kayak ai"]);

    // A held location follows its event to the value of each new analysis, and
    // so does an undo.
    world.photo(
        "e1",
        Some(9),
        "Regatta at Harbor.",
        vec![
            claim("taken_during", "event", "Regatta", "Regatta at"),
            claim("took_place_at", "place", "Harbor", "Regatta at Harbor"),
        ],
    );
    world.title("e1", "Regatta at Marina");
    world.analyze("event", false);
    script(
        "e1",
        [json!({"observation": "Regatta at Marina.", "verdicts":
            {"Harbor": titled(correct("Marina", "Regatta at Marina"), "Regatta at Marina")}})],
    );
    world.review("event-review", &["e1"]);
    let attached = || {
        world.number(
            "MATCH (:AGRMedia {id: 'e1'})<-[:AGR_CLAIM_OF]-(:AGRClaim {effective: true, predicate: 'took_place_at'})
                   -[:AGR_CLAIM_SUBJECT]->(v)<-[:AGR_CLAIM_VALUE]-(:AGRClaim {effective: true, predicate: 'taken_during'})
             RETURN count(v)",
        )
    };
    let corrected = ["Marina of Regatta? review", "Regatta? ai"];
    assert_eq!(
        (world.findings("e1"), attached()),
        (corrected.map(String::from).to_vec(), 1)
    );
    world.analyze("event-again", true);
    assert_eq!(
        (world.findings("e1"), attached()),
        (corrected.map(String::from).to_vec(), 1)
    );
    world.undo("event-undo", &world.change("event-review", "corrected"));
    let restored = ["Harbor of Regatta? owner", "Regatta? ai"];
    assert_eq!(
        (world.findings("e1"), attached()),
        (restored.map(String::from).to_vec(), 1)
    );
    world.analyze("event-owner", true);
    assert_eq!(
        (world.findings("e1"), attached()),
        (restored.map(String::from).to_vec(), 1)
    );

    // The owner's own correction stays as it is.
    fixture.query("MATCH (:AGRMedia {id: 'e1'})<-[:AGR_CLAIM_OF]-(c:AGRClaim {origin: 'owner'}) REMOVE c.restores");
    world.analyze("event-kept", true);
    assert_eq!(attached(), 0);

    // Removal takes the item's own part of a merge, and its observation.
    world.photo("r3", Some(3), "A hound.", vec![thing("hound", "A hound")]);
    world.photo(
        "r4",
        Some(4),
        "A hound. A beagle.",
        vec![thing("hound", "A hound"), thing("beagle", "A beagle")],
    );
    world.analyze("dogs", false);
    // Both photos share one value, as corroborated findings do.
    fixture.query(
        "MATCH (:AGRMedia {id: 'r3'})<-[:AGR_CLAIM_OF]-(c)-[link:AGR_CLAIM_VALUE]->(old {text: 'hound'})
         MATCH (:AGRMedia {id: 'r4'})<-[:AGR_CLAIM_OF]-()-[:AGR_CLAIM_VALUE]->(v {text: 'hound'})
         CREATE (c)-[:AGR_CLAIM_VALUE]->(v) DELETE link",
    );
    fixture.query("MATCH (v:AGRClaimValue {text: 'beagle'}) SET v.owner_name = 'Beagle'");
    script("r4", [json!({"merges": [["hound", "Beagle"]]})]);
    world.review("dogs-review", &["r4"]);
    let merge = world.change("dogs-review", "merged");
    assert_eq!(
        (&merge["affected"], &merge["from"], &merge["to"]),
        (&json!(2), &json!("hound"), &json!("Beagle"))
    );
    assert_eq!(world.findings("r3"), ["beagle review"]);
    let quotes =
        "MATCH (x:AGRReviewChange {job_id: 'dogs-review'}) RETURN size(coalesce(x.quotes, []))";
    assert_eq!(world.number(quotes), 1);
    world.remove("r4");
    assert_eq!(world.number(quotes), 0);
    let left = world.change("dogs-review", "merged");
    assert_eq!(
        (&left["item"], &left["claims"], &left["reason"]),
        (&json!("r3"), &json!(1), &json!(""))
    );
    assert_eq!(world.findings("r3"), ["beagle review"]);
    assert_eq!(world.number("MATCH (g:AGRGeneratedText {kind: 'review_observation', job_id: 'dogs-review'}) RETURN count(g)"), 0);
    assert_eq!(
        world.number("MATCH (w:AGRReviewWork {item: 'r4'}) RETURN count(w)"),
        0
    );

    // A merge that quoted a nearby photo loses that text with the photo, and a
    // check that waits for its next attempt goes on without it.
    world.photo(
        "n1",
        Some(7),
        "A mutt. A mongrel.",
        vec![thing("mutt", "A mutt"), thing("mongrel", "A mongrel")],
    );
    world.photo("n2", Some(7), "A secret desk.", vec![]);
    world.analyze("near", false);
    script(
        "n1",
        [json!({"merges": [["mutt", "mongrel", "secret desk"]]})],
    );
    world.review("near-review", &["n1"]);
    let quoted = world.change("near-review", "merged");
    assert!(
        quoted["quotes"].to_string().contains("secret desk"),
        "{quoted}"
    );
    let merged = world.findings("n1");
    script("n1", [json!({"raw": "{}"}), json!({})]);
    let (queue, stopped) = world.start("near-wait", selected(&["n1"]), 1);
    assert_eq!(stopped.reason, Some(Reason::CallLimit));
    let library = &world.services.library;
    let kept = |job: &str| {
        let exchanges = &world.services.ai.as_ref().unwrap().exchanges;
        let rows = exchanges.inspect(&library.library_id, Some(job), None, true);
        json!(rows.unwrap()).to_string().contains("secret desk")
    };
    assert!(kept("near-review") && kept("near-wait"));
    world.remove("n2");
    library.with_exchange_removals(|| ()).unwrap();
    assert!(!kept("near-review") && !kept("near-wait"));
    let left = world.change("near-review", "merged");
    assert!(
        !left["quotes"].to_string().contains("secret desk"),
        "{left}"
    );
    assert_eq!(
        (&left["reason"], &left["claims"]),
        (&json!(""), &quoted["claims"])
    );
    assert_eq!(world.findings("n1"), merged);
    queue.limit("near-wait", stopped.generation, 9).unwrap();
    queue.resume("near-wait", stopped.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "near-wait").state, State::Done);
    drop(queue);

    // A canonical merge moves unfinished work, frame previews and an undone
    // merge to the kept item. The other queued item is a duplicate.
    for id in ["r5", "r6", "r7", "r8"] {
        world.photo(id, Some(5), "A quiet room.", vec![]);
    }
    world.analyze("rooms", false);
    let (_, stopped) = world.start("rooms-review", selected(&["r5", "r6", "r7", "r8"]), 1);
    assert_eq!(stopped.state, State::Stopped);
    // Which item used the one call is not fixed.
    let waiting: Vec<String> = fixture
        .query("MATCH (w:AGRReviewWork {job_id: 'rooms-review'}) WHERE w.state <> 'done' RETURN w.item ORDER BY w.item")
        .iter()
        .map(|row| row[0].as_str().unwrap().to_owned())
        .collect();
    let [moved, duplicate, kept] = waiting.as_slice() else {
        panic!("{waiting:?}")
    };
    let (digest, bytes) = world.preview("frame");
    let (stale, _) = world.preview("never published");
    fixture.query(&format!(
        "CREATE (:AGRVideoFrame {{key: 'moved', media_id: '{moved}', preview: '{digest}', preview_bytes: {bytes}}}),
                (:AGRTask {{key: 'canceled|{moved}|frame', job_id: 'canceled', item: '{moved}', category: 'video_description',
                    state: 'failed', preview: '{stale}'}}),
                (:AGRReviewChange {{id: 'kept-apart', kind: 'merged', item: '{moved}', undone: true, claims: [], priors: []}})"
    ));
    fixture.query("CREATE (:AGRMedia {id: 'r9', digest: 'r9', photo_input: 'r9', kind: 'photo'})");
    library.fixture_merge_viewer_media(moved, "r9").unwrap();
    library.fixture_merge_viewer_media(duplicate, kept).unwrap();
    assert_eq!(
        fixture.query(
            "MATCH (w:AGRReviewWork {job_id: 'rooms-review'}) WHERE w.state <> 'done' RETURN w.item ORDER BY w.item"
        ),
        [[json!(kept)], [json!("r9")]]
    );
    assert_eq!(
        fixture.query("MATCH (f:AGRVideoFrame {key: 'moved'}), (x:AGRReviewChange {id: 'kept-apart'}) RETURN f.media_id, x.item"),
        [[json!("r9"), json!("r9")]]
    );
    // A preview that no description published goes when the library opens.
    library.recover().unwrap();
    assert!(library.thumbnail_intact(&digest) && !library.thumbnail_intact(&stale));
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_undoes_reviews() {
    let world = World::new();
    let fixture = &world.fixture;
    world.photo(
        "u1",
        Some(1),
        "A red kayak. A canoe. A paddle. Regatta at Lake Blue.",
        vec![
            thing("kayak", "red kayak"),
            thing("canoe", "A canoe"),
            thing("paddle", "A paddle"),
            claim("taken_during", "event", "Regatta", "Regatta at"),
            claim(
                "took_place_at",
                "place",
                "Lake Blue",
                "Regatta at Lake Blue",
            ),
        ],
    );
    world.title("u1", "A street fair");
    world.photo(
        "u2",
        Some(2),
        "A pup. A puppy.",
        vec![thing("pup", "A pup."), thing("puppy", "A puppy")],
    );
    world.photo("u3", Some(3), "A pup.", vec![thing("pup", "A pup")]);
    world.analyze("seed", false);
    fixture.query(
        "MATCH (:AGRMedia {id: 'u3'})<-[:AGR_CLAIM_OF]-(c)-[link:AGR_CLAIM_VALUE]->(old {text: 'pup'})
         MATCH (:AGRMedia {id: 'u2'})<-[:AGR_CLAIM_OF]-()-[:AGR_CLAIM_VALUE]->(v {text: 'pup'})
         CREATE (c)-[:AGR_CLAIM_VALUE]->(v) DELETE link",
    );
    fixture.query("MATCH (v:AGRClaimValue {text: 'puppy'}) SET v.owner_name = 'Puppy'");
    let original = [
        "Lake Blue of Regatta? ai",
        "Regatta? ai",
        "canoe ai",
        "kayak ai",
        "paddle ai",
    ];
    assert_eq!(world.findings("u1"), original);
    let restored = original.map(|text| text.replace(" ai", " owner"));
    let u1 = json!({"observation": "A red raft. A street fair. A dog.",
        "verdicts": {"kayak": correct("raft", "A red raft"), "canoe": remove("A red raft"),
            "paddle": {"verdict": "uncertain"}, "Regatta": titled(correct("street fair", "street fair"), "street fair")},
        "additions": [{"predicate": "depicts", "type": "thing", "value": "dog", "reason": "Visible.",
            "evidence": [{"input": 0, "quote": "A dog"}]}]});
    script("u1", [u1.clone()]);
    script("u2", [json!({"merges": [["pup", "Puppy"]]})]);
    world.review("review", &["u1", "u2"]);
    assert_eq!(world.findings("u3"), ["puppy review"]);

    // One change, repeated: the second command changes nothing.
    let removed = world.change("review", "removed");
    let undone = world.undo("one", &removed);
    assert_eq!((undone.changes, undone.restored, undone.skipped), (1, 1, 0));
    assert_eq!(world.undo("one", &removed), undone);
    assert_eq!(world.undo("two", &removed).restored, 0);
    assert!(world.findings("u1").contains(&"canoe owner".into()));
    assert_eq!(world.change("review", "removed")["undone"], true);
    // Browse labels it as restored, not as a typed value.
    let browse = fixture.browse(1);
    let agr_domain::browse::Located::Found(shown) = browse.details(None, "u1").unwrap() else {
        panic!("u1 is missing")
    };
    let marked = |value: &str| {
        shown
            .findings
            .iter()
            .find(|f| f.value == value)
            .unwrap()
            .restored
    };
    assert!(marked("canoe") && !marked("raft"));
    assert_eq!(
        world.number("MATCH (e:AGROwnerEdit {kind: 'undo_review'}) RETURN count(e)"),
        1
    );
    // The owner replaced one part of the merge since, so the undo is partial.
    fixture.query("MATCH (:AGRMedia {id: 'u3'})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true}) SET c.effective = false");
    let merge = world.undo("merge", &world.change("review", "merged"));
    assert_eq!((merge.restored, merge.skipped), (1, 1));
    assert_eq!(world.findings("u2"), ["pup owner", "puppy ai"]);

    // The rest in one command. A lost reply returns the same result.
    let library = &world.services.library;
    FAULT.set(Some(Fault::BeforeCommit));
    assert!(library.undo_review("all", "review", None).is_err());
    assert!(!world.findings("u1").contains(&"dog removed owner".into()));
    FAULT.set(Some(Fault::CommitReplyLost));
    let all = library.undo_review("all", "review", None).unwrap();
    assert_eq!((all.changes, all.skipped, all.next), (4, 0, None));
    assert_eq!(library.undo_review("all", "review", None).unwrap(), all);
    let mut expected = restored.to_vec();
    expected.insert(3, "dog removed owner".into());
    assert_eq!(world.findings("u1"), expected);

    // Reanalysis and a later review respect every undo, and the merge cannot
    // return in either direction.
    world.analyze("again", true);
    assert_eq!(world.findings("u1"), expected);
    script(
        "u1",
        [json!({"observation": "A red raft.",
        "verdicts": {"kayak": correct("raft", "A red raft")}})],
    );
    let later = world.review("later", &["u1"]);
    assert_eq!(
        (
            later.analysis.unwrap().triples,
            later.analysis.unwrap().kept
        ),
        (0, 1)
    );
    fixture.query("MATCH (c:AGRClaim {origin: 'owner', effective: true})-[:AGR_CLAIM_VALUE]->(v {text: 'pup'}) SET c.origin = 'ai'");
    for (id, pair) in [("m1", ["pup", "puppy"]), ("m2", ["puppy", "pup"])] {
        script("u2", [json!({"merges": [pair]})]);
        assert_eq!(world.review(id, &["u2"]).analysis.unwrap().triples, 0);
    }

    // A fix that was merged later in the same review comes back in two steps.
    world.photo(
        "u4",
        Some(4),
        "A boat. A skiff.",
        vec![thing("boat", "A boat"), thing("skiff", "A skiff")],
    );
    world.analyze("boats", false);
    script(
        "u4",
        [json!({"observation": "A dinghy.", "verdicts": {"boat": correct("dinghy", "A dinghy")}})],
    );
    world.review("first-fix", &["u4"]);
    fixture.query("MATCH (v:AGRClaimValue {text: 'skiff'}) SET v.owner_name = 'Skiff'");
    script("u4", [json!({"merges": [["dinghy", "Skiff"]]})]);
    world.review("then-merge", &["u4"]);
    let first = world.change("first-fix", "corrected");
    assert_eq!(first["replaced"], "review");
    assert_eq!(world.undo("early", &first).restored, 0);
    world.undo("late", &world.change("then-merge", "merged"));
    assert_eq!(world.findings("u4"), ["dinghy owner", "skiff ai"]);
    assert_eq!(
        world
            .undo("now", &world.change("first-fix", "corrected"))
            .restored,
        1
    );
    assert_eq!(world.findings("u4"), ["boat owner", "skiff ai"]);

    // A named person whose name and detail are both in view, and back.
    world.photo("u5", Some(5), "A rower.", vec![thing("rower", "A rower")]);
    world.analyze("rower", false);
    fixture.query(
        "MATCH (:AGRMedia {id: 'u5'})<-[:AGR_CLAIM_OF]-(c)-[:AGR_CLAIM_VALUE]->(v)
         SET c.provisional = true, v.kind = 'people', v.text = 'Alex', v.identity_context = 'Harbor Rowing'",
    );
    script(
        "u5",
        [json!({"observation": "A badge reads Alex, Harbor Rowing.",
            "verdicts": {"Alex": {"verdict": "confirm_identity",
                "evidence": [{"input": 0, "quote": "Alex, Harbor Rowing"}]}}})],
    );
    world.review("identity", &["u5"]);
    assert_eq!(world.findings("u5"), ["Alex review"]);
    let confirmed = world.change("identity", "confirmed");
    assert_eq!(world.undo("doubt", &confirmed).restored, 1);
    assert_eq!(world.findings("u5"), ["Alex? owner"]);

    // A canceled review keeps its changes, and they can be undone. A running
    // one refuses.
    script(
        "u4",
        [
            json!({"observation": "A buoy.", "additions": [{"predicate": "depicts", "type": "thing",
        "value": "buoy", "reason": "Visible.", "evidence": [{"input": 0, "quote": "A buoy"}]}]}),
        ],
    );
    let (queue, stopped) = world.start("canceled", selected(&["u4", "u1"]), 1);
    assert_eq!(stopped.state, State::Stopped);
    queue.cancel("canceled", stopped.generation).unwrap();
    assert_eq!(job(&queue, "canceled").state, State::Canceled);
    let undone = library
        .undo_review("canceled-undo", "canceled", None)
        .unwrap();
    assert_eq!(undone.changes, world.changes("canceled").len() as u64);
    fixture.query("MATCH (j:AGRJob {id: 'canceled'}) SET j.state = 'running'");
    assert_eq!(
        library.undo_review("busy", "canceled", None),
        Err(Failure::Occupied)
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_themes_follow_review_fixes() {
    let world = World::new();
    // Two photos of each label, so that a theme shows when one item leaves it.
    let labels = ["kayak", "canoe", "paddle", "raft", "dog", "pup", "puppy"];
    let text = labels.map(|label| format!("A {label}.")).join(" ");
    let found = |labels: &[&str]| {
        let found = labels
            .iter()
            .map(|label| thing(label, &format!("A {label}.")));
        found.collect::<Vec<_>>()
    };
    world.photo("t0", Some(1), &text, found(&labels));
    world.photo("t1", Some(9), &text, found(&["kayak", "canoe", "paddle"]));
    world.photo("t2", Some(17), &text, found(&["pup", "puppy"]));
    world.photo("t3", Some(25), &text, found(&["pup"]));
    world.photo("t4", None, &text, found(&["puppy"]));
    world.photo("t5", None, &text, found(&["pup"]));
    world.analyze("seed", false);
    // t3 to t5 share the values of t2, so a merge there reaches them.
    world.fixture.query(
        "MATCH (:AGRMedia {id: 't2'})<-[:AGR_CLAIM_OF]-()-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c)-[link:AGR_CLAIM_VALUE]->(own {text: v.text})
         WHERE m.id IN ['t3', 't4', 't5'] AND own <> v
         CREATE (c)-[:AGR_CLAIM_VALUE]->(v) DELETE link",
    );
    world.fixture.query(
        "UNWIND [['kayak', 'boat'], ['canoe', 'boat'], ['dog', 'mammal'], ['pup', 'mammal'], ['puppy', 'mammal']] AS row
         CREATE (:AGRConceptLabel {label: row[0], concept: row[1], origin: 'ai'})",
    );
    let db = world.fixture.browse(1);
    let (boats, mammals) = ("concept:boat", "concept:mammal");
    let concept = |key: &str| {
        let list = std::sync::Arc::new(db.themes(&Default::default()).unwrap().unwrap());
        let page = db.theme_items(&list, key, 48).unwrap()?;
        let ids: Vec<_> = page.rows.iter().map(|row| &*row.position.id).collect();
        Some(ids.join(" "))
    };
    let themes = || {
        let list = std::sync::Arc::new(db.themes(&Default::default()).unwrap().unwrap());
        let themes = list.themes.iter().filter(|theme| !theme.concept);
        let themes = themes.map(|theme| {
            let page = db.theme_items(&list, &theme.key, 48).unwrap().unwrap();
            assert_eq!(page.total as u64, theme.items);
            let ids: Vec<_> = page.rows.iter().map(|row| &*row.position.id).collect();
            format!("{}: {}", theme.name, ids.join(" "))
        });
        let mut themes: Vec<_> = themes.collect();
        themes.sort_unstable();
        themes
    };
    let original = [
        "canoe: t1 t0",
        "kayak: t1 t0",
        "paddle: t1 t0",
        "pup: t3 t2 t0 t5",
        "puppy: t2 t0 t4",
    ];
    assert_eq!(themes(), original);
    assert_eq!(concept(boats).as_deref(), Some("t1 t0"));
    assert_eq!(concept(mammals).as_deref(), Some("t3 t2 t0 t4 t5"));
    world.fixture.assert_labels();

    script(
        "t1",
        [json!({"observation": "A red raft. A dog.",
            "verdicts": {"kayak": correct("raft", "A red raft"), "canoe": remove("A red raft"),
                "paddle": {"verdict": "uncertain"}},
            "additions": [{"predicate": "depicts", "type": "thing", "value": "dog", "reason": "Visible.",
                "evidence": [{"input": 0, "quote": "A dog"}]}]})],
    );
    script("t2", [json!({"merges": [["pup", "puppy"]]})]);
    world.review("review", &["t1", "t2"]);
    world.fixture.assert_labels();
    let uncertain = world.findings("t1");
    assert!(
        uncertain.contains(&"paddle? review".into()),
        "{uncertain:?}"
    );
    // Every photo whose finding used the retired value moves with it. The
    // value that more findings use survives.
    assert_eq!(
        themes(),
        [
            "dog: t1 t0",
            "paddle: t1 t0",
            "pup: t3 t2 t0 t4 t5",
            "raft: t1 t0"
        ]
    );
    // “raft” has no placement yet.
    assert_eq!(concept(boats), None);
    assert_eq!(concept(mammals).as_deref(), Some("t3 t2 t1 t0 t4 t5"));

    for (at, change) in world.changes("review").iter().enumerate() {
        world.undo(&format!("undo-{at}"), change);
    }
    assert_eq!(themes(), original);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_review_never_returns_refused_values() {
    let world = World::new();
    let fixture = &world.fixture;
    // The owner rejected a canoe here, and replaced the dog with a cat.
    world.photo(
        "o1",
        Some(1),
        "A boat. A dog.",
        vec![thing("boat", "A boat"), thing("dog", "A dog")],
    );
    // The owner rejected a kayak on the second of two photos of a canoe.
    world.photo(
        "o2",
        Some(2),
        "A kayak. A canoe.",
        vec![thing("kayak", "A kayak"), thing("canoe", "A canoe")],
    );
    world.photo("o3", Some(3), "A canoe.", vec![thing("canoe", "A canoe")]);
    world.analyze("seed", false);
    let owner = |media: &str, id: &str, value: &str, rejected: bool| {
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{media}'}})
             CREATE (c:AGRClaim {{id: '{id}', media_id: m.id, slot: '{id}', predicate: 'depicts', origin: 'owner',
                 effective: true, rejected: {rejected}, description: m.current_description_id}})-[:AGR_CLAIM_OF]->(m),
                 (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key: '{id}', kind: 'thing', text: '{value}'}})"
        ))
    };
    owner("o1", "no-canoe", "canoe", true);
    owner("o1", "a-cat", "cat", false);
    fixture.query(
        "MATCH (:AGRMedia {id: 'o1'})<-[:AGR_CLAIM_OF]-(old)-[:AGR_CLAIM_VALUE]->({text: 'dog'}), (new:AGRClaim {id: 'a-cat'})
         SET old.effective = false, new.slot = old.slot CREATE (new)-[:AGR_SUPERSEDES]->(old)",
    );
    owner("o3", "no-kayak", "Kayak", true);
    fixture.query(
        "MATCH (:AGRMedia {id: 'o3'})<-[:AGR_CLAIM_OF]-(c {origin: 'ai'})-[link:AGR_CLAIM_VALUE]->({text: 'canoe'})
         MATCH (:AGRMedia {id: 'o2'})<-[:AGR_CLAIM_OF]-()-[:AGR_CLAIM_VALUE]->(v {text: 'canoe'})
         CREATE (c)-[:AGR_CLAIM_VALUE]->(v) DELETE link",
    );
    // The kayak would survive the merge.
    fixture.query("MATCH (v:AGRClaimValue {text: 'kayak'}) SET v.owner_name = 'Kayak'");
    script(
        "o1",
        [
            json!({"observation": "A canoe. A dog.", "verdicts": {"boat": correct("canoe", "A canoe")},
            "additions": [{"predicate": "depicts", "type": "thing", "value": "dog", "reason": "Visible.",
                "evidence": [{"input": 0, "quote": "A dog"}]}]}),
        ],
    );
    script("o2", [json!({"merges": [["canoe", "Kayak"]]})]);
    let done = world.review("review", &["o1", "o2"]);
    assert_eq!(done.analysis.unwrap().kept, 2);
    assert_eq!(
        world.findings("o1"),
        ["boat? review", "canoe removed owner", "cat owner"]
    );
    assert_eq!(world.findings("o2"), ["canoe ai", "kayak ai"]);
    assert_eq!(world.findings("o3"), ["Kayak removed owner", "canoe ai"]);

    // A quote that stays wrong costs only its own finding.
    world.photo(
        "o4",
        Some(4),
        "A lamp. A vase.",
        vec![thing("lamp", "A lamp"), thing("vase", "A vase")],
    );
    world.analyze("more", false);
    let misquoted = json!({"observation": "A candle.",
        "verdicts": {"lamp": correct("candle", "A candle"), "vase": remove("An empty shelf")}});
    script("o4", vec![misquoted; 3]);
    let done = world.review("misquoted", &["o4"]);
    assert_eq!(done.calls.used, 3);
    assert_eq!(world.findings("o4"), ["candle review", "vase? review"]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_reviews_web_findings() {
    let world = World::new();
    let fixture = &world.fixture;
    // A link with the page that supports it, about a finding of the item.
    let link = |item: &str,
                subject: &str,
                predicate: &str,
                kind: &str,
                value: &str,
                excerpt: &str| {
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{item}'}})<-[:AGR_CLAIM_OF]-(shown:AGRClaim {{effective: true}})
                   -[:AGR_CLAIM_VALUE]->(s:AGRClaimValue {{text: '{subject}'}})
             CREATE (c:AGRClaim {{id: '{item}-{value}', slot: '{item}-{value}', media_id: m.id, predicate: '{predicate}',
                     origin: 'ai', effective: true, provisional: true}})-[:AGR_CLAIM_OF]->(m),
                 (c)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {{key: '{item}-{value}', kind: '{kind}', text: '{value}', shared: false}}),
                 (c)-[:AGR_CLAIM_SUBJECT]->(s),
                 (c)-[:AGR_CITES {{version: '{item}-text', field: 'description', start: 3, end: 3 + size('{subject}'), quote: '{subject}'}}]->(m),
                 (w:AGRWebFinding {{key: '{item}-{value}', service: 'wikipedia', title: '{subject}',
                     address: 'https://example.org/{value}', excerpt: '{excerpt}', retrieved_ms: 1}}),
                 (c)-[:AGR_CITES_WEB {{start: 0, end: size('{excerpt}'), quote: '{excerpt}'}}]->(w),
                 (shown)-[:AGR_WEB_NOTE {{start: 0, end: 3, quote: 'The'}}]->(w)"
        ));
    };
    let cited = |item: &str| {
        fixture.query(&format!(
            "MATCH (:AGRMedia {{id: '{item}'}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v)
             MATCH (c)-[link:AGR_CITES_WEB|AGR_WEB_NOTE]->(w)
             RETURN v.text + ' ' + c.origin + ' ' + type(link) + ' ' + link.quote AS text ORDER BY text"
        ))
        .iter()
        .map(|row| row[0].as_str().unwrap().to_owned())
        .collect::<Vec<_>>()
    };
    world.photo(
        "w1",
        Some(1),
        "An Orsay poster and a DMG-01.",
        vec![thing("Orsay", "An Orsay"), thing("DMG-01", "a DMG-01")],
    );
    world.analyze("seed", false);
    link(
        "w1",
        "Orsay",
        "located_in",
        "place",
        "Paris",
        "The Orsay poster was printed in Paris.",
    );
    link(
        "w1",
        "Orsay",
        "made_by",
        "thing",
        "Laloux",
        "The Orsay was designed by Laloux.",
    );
    link(
        "w1",
        "DMG-01",
        "made_by",
        "thing",
        "Nintendo",
        "The DMG-01 is made by Nintendo.",
    );
    script(
        "w1",
        [json!({"observation": "A lamp on a desk.", "verdicts": {
            "Orsay": {"verdict": "uncertain"},
            "Paris": {"verdict": "remove", "clear": true, "reason": "Only the poster was printed there.", "web": "printed in Paris"},
            "Laloux": remove("A lamp"),
            "DMG-01": remove("A lamp"),
        }})],
    );
    world.review("review", &["w1"]);
    // The picture takes the console with its maker, and can't touch the museum's.
    assert_eq!(
        world.findings("w1"),
        [
            "DMG-01 removed review",
            "Laloux of Orsay? ai",
            "Orsay? review",
            "Paris of Orsay removed? review",
        ]
    );
    // Every new version keeps its pages, and the removal cites what it quoted.
    assert_eq!(
        cited("w1"),
        [
            "DMG-01 review AGR_WEB_NOTE The",
            "Laloux ai AGR_CITES_WEB The Orsay was designed by Laloux.",
            "Orsay review AGR_WEB_NOTE The",
            "Orsay review AGR_WEB_NOTE The",
            "Paris review AGR_CITES_WEB printed in Paris",
        ]
    );
    let removed: Vec<_> = world.changes("review");
    let paris = removed
        .iter()
        .find(|change| change["from"] == "Paris")
        .unwrap();
    assert!(
        paris["quotes"]
            .as_array()
            .unwrap()
            .contains(&json!("printed in Paris"))
    );
    world.undo("undo", paris);
    assert!(
        world
            .findings("w1")
            .contains(&"Paris of Orsay? owner".into())
    );
    // Undoing the removal of a thing brings back its links too.
    let console = removed.iter().find(|change| change["from"] == "DMG-01");
    world.undo("undo-console", console.unwrap());
    assert_eq!(
        world.findings("w1"),
        [
            "DMG-01 owner",
            "Laloux of Orsay? ai",
            "Nintendo of DMG-01? ai",
            "Orsay? review",
            "Paris of Orsay? owner",
        ]
    );

    // A merge moves the links of the finding it retires, with their pages.
    world.photo(
        "w2",
        Some(9),
        "A kayak. A canoe.",
        vec![thing("kayak", "A kayak"), thing("canoe", "A canoe")],
    );
    world.analyze("merge-seed", false);
    link(
        "w2",
        "kayak",
        "made_by",
        "thing",
        "Lund",
        "The kayak was built by Lund.",
    );
    link(
        "w2",
        "canoe",
        "located_in",
        "place",
        "Oslo",
        "The canoe is in Oslo.",
    );
    script("w2", [json!({"merges": [["canoe", "kayak"]]})]);
    let merged = world.review("merge-review", &["w2"]);
    assert_eq!(merged.analysis.unwrap().triples, 1);
    let pages = cited("w2");
    for page in ["Lund", "Oslo"] {
        assert_eq!(
            pages
                .iter()
                .filter(|cite| cite.starts_with(page) && cite.contains("AGR_CITES_WEB"))
                .count(),
            1,
            "{pages:?}"
        );
    }
    assert_eq!(
        pages
            .iter()
            .filter(|cite| cite.contains("AGR_WEB_NOTE"))
            .count(),
        2
    );
    let subjects = fixture.query(
        "MATCH (:AGRMedia {id: 'w2'})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})-[:AGR_CLAIM_SUBJECT]->(s)
         RETURN count(c), count(DISTINCT s)",
    );
    assert_eq!(json!(subjects), json!([[2, 1]]));
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_bounds_review_merges() {
    let world = World::new();
    let fixture = &world.fixture;
    let library = &world.services.library;
    world.photo(
        "b1",
        Some(1),
        "A pup. A puppy. A cat. A kitten. A boat. A skiff.",
        ["pup", "puppy", "cat", "kitten", "boat", "skiff"]
            .map(|value| thing(value, &format!("A {value}.")))
            .to_vec(),
    );
    world.photo("far", Some(20), "A quiet room.", vec![]);
    world.analyze("seed", false);
    // Many findings of another photo share each value.
    let share = |values: &str, count: u32| {
        fixture.query(&format!(
            "MATCH (far:AGRMedia {{id: 'far'}}), (v:AGRClaimValue) WHERE v.text IN {values}
             UNWIND range(1, {count}) AS i
             CREATE (c:AGRClaim {{id: v.text + i, slot: v.text + i, predicate: 'depicts', origin: 'ai',
                 effective: true, provisional: false}})-[:AGR_CLAIM_OF]->(far), (c)-[:AGR_CLAIM_VALUE]->(v)"
        ));
    };
    share("['pup', 'puppy', 'cat', 'kitten']", 150);
    share("['boat', 'skiff']", 200);
    script(
        "b1",
        [json!({"merges": [["pup", "puppy"], ["cat", "kitten"], ["boat", "skiff"]]})],
    );
    // 151 findings move with each pair. 201 are too many, which is reported.
    let review = world.review("review", &["b1"]);
    assert_eq!(review.analysis.unwrap().triples, 2);
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {import_id: 'review'}) RETURN i.code, i.media_id"),
        [[json!("review_merge_limit"), json!("b1")]]
    );
    let moved = "MATCH (c:AGRClaim {effective: true, origin: 'review'}) RETURN count(c)";
    assert_eq!(world.number(moved), 302);

    // Both merges do not fit in one batch. The app closes after the first, and
    // a new command finishes the rest.
    let first = library.undo_review("closed", "review", None).unwrap();
    assert_eq!((first.changes, first.restored), (1, 151));
    assert!(first.next.is_some());
    assert_eq!(world.number(moved), 151);
    let rest = library.undo_review("reopened", "review", None).unwrap();
    assert_eq!(
        (rest.changes, rest.restored, rest.skipped, rest.next),
        (1, 151, 0, None)
    );
    assert_eq!(world.number(moved), 0);

    // A fix that cites a nearby photo goes when that record does.
    world.photo("h1", Some(3), "A lamp.", vec![thing("lamp", "A lamp")]);
    world.photo("near", Some(3), "A desk.", vec![]);
    world.analyze("nearby", false);
    script(
        "h1",
        [json!({"observation": "A candle.", "verdicts": {"lamp": correct("candle", "A candle")}})],
    );
    world.review("nearby-review", &["h1"]);
    fixture.query(
        "MATCH (:AGRMedia {id: 'h1'})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true}), (n:AGRMedia {id: 'near'})
         CREATE (c)-[:AGR_CITES {version: 'near-text', field: 'description', start: 0, end: 6, quote: 'A desk'}]->(n)",
    );
    fixture.query(
        "CREATE (:AGRMedia {id: 'kept', digest: 'kept', photo_input: 'kept', kind: 'photo'})",
    );
    library.fixture_merge_viewer_media("near", "kept").unwrap();
    assert_eq!(world.findings("h1"), Vec::<String>::new());
    world.analyze("nearby-again", false);
    assert_eq!(world.findings("h1"), ["lamp ai"]);
    assert_eq!(
        world.change("nearby-review", "corrected")["replaced"],
        "removed"
    );

    // A fix that cites a nearby description goes when that text changes.
    world.photo("h2", Some(9), "A lamp.", vec![thing("lamp", "A lamp")]);
    world.photo("near2", Some(9), "A desk.", vec![]);
    world.analyze("described", false);
    script(
        "h2",
        [json!({"observation": "A candle.", "verdicts": {"lamp": correct("candle", "A candle")}})],
    );
    world.review("described-review", &["h2"]);
    fixture.query(
        "MATCH (:AGRMedia {id: 'h2'})<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true}), (n:AGRMedia {id: 'near2'})
         CREATE (c)-[:AGR_CITES {version: 'near2-text', field: 'nearby_description', start: 0, end: 6, quote: 'A desk'}]->(n)",
    );
    assert_eq!(world.findings("h2"), ["candle review"]);
    // The nearby photo takes a newer description from a merged copy.
    world.photo("newer", Some(9), "A shelf.", vec![]);
    fixture.query(
        "MATCH (n:AGRMedia {id: 'near2'}), (newer:AGRMedia {id: 'newer'})
         SET n.described_input = 'old', newer.described_input = n.digest",
    );
    library
        .fixture_merge_viewer_media("newer", "near2")
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (n:AGRMedia {id: 'near2'}) RETURN n.current_description_id"),
        [[json!("newer-text")]]
    );
    assert_eq!(world.findings("h2"), Vec::<String>::new());
    world.analyze("described-again", false);
    assert_eq!(world.findings("h2"), ["lamp ai"]);
}

/// Draws the labeled scenes and returns 512-pixel JPEG previews of some.
fn drawn<const N: usize>(root: &std::path::Path, names: [&str; N]) -> [Vec<u8>; N] {
    let run = |command: &mut std::process::Command| {
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/review/generate.py"
    );
    let out = root.join("review-scenes");
    run(std::process::Command::new("python3").arg(script).arg(&out));
    names.map(|name| {
        let jpeg = out.join(format!("{name}.jpg"));
        run(std::process::Command::new("sips")
            .args(["-Z", "512", "-s", "format", "jpeg"])
            .arg(out.join(format!("scenes/{name}.png")))
            .arg("--out")
            .arg(&jpeg));
        std::fs::read(jpeg).unwrap()
    })
}

#[test]
#[ignore = "requires disposable Neo4j, qualified oMLX image inference and Pillow"]
fn disposable_neo4j_reviews_with_omlx() {
    // Fixed findings, so that only Review depends on the model.
    let mut world = World::new();
    let directory = world.fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
    preferences.put_backend(backend.clone());
    let model = std::env::var("AGR_FIXTURE_OMLX_MODEL")
        .unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp:agentic-coding-no-ngram-ssd-offl".into());
    preferences.assign(Task::ReviewTriples, &backend.id);
    preferences.set_model(Task::ReviewTriples, &model, None);
    let fixture = &world.fixture;
    let previews = drawn(&fixture.root, ["cat_not_dog", "frame_dog", "bike"]);
    let [cat, dog, bike] = previews.map(|bytes| {
        let digest = Digest::of(&bytes).to_string();
        publish_thumbnail(&world.services.library, &digest, &bytes).unwrap();
        (digest, bytes.len())
    });

    // The photo shows a cat. The video shows a dog, then a bicycle.
    world.photo(
        "p",
        Some(1),
        "A large dog is swimming in the middle of the room.",
        vec![
            thing("dog", "A large dog"),
            claim("shows_activity", "activity", "swimming", "is swimming"),
            claim("taken_at", "place", "room", "of the room"),
        ],
    );
    fixture.query(&format!(
        "MATCH (m:AGRMedia {{id: 'p'}}) SET m.thumbnail = '{}', m.thumbnail_bytes = {}",
        cat.0, cat.1
    ));
    let texts = [
        "A dog stands on the grass.",
        "A large elephant is dancing in the middle of the street.",
    ];
    fixture.query(&format!(
        "MATCH (a:AGRAccount {{id: 'a'}})
         CREATE (m:AGRMedia {{id: 'v', digest: 'v', photo_input: 'v', described_input: 'v', kind: 'video',
             filename: 'v.mp4', viewer_capture: 'x', viewer_local: 'x', local_time: '2026-06-20T12:00:00',
             capture_ms: 1781956800000, thumbnail: '{}', thumbnail_recipe: 1, thumbnail_bytes: {},
             current_title_id: 'v-title', current_description_id: 'v-text'}}),
             (:AGRGeneratedText {{id: 'v-title', kind: 'video_title', text: 'A short walk', source_digest: 'v'}})-[:AGR_TEXT_OF]->(m),
             (d:AGRGeneratedText {{id: 'v-text', kind: 'video_description', text: '{}', source_digest: 'v', frames: 2}})-[:AGR_TEXT_OF]->(m),
             (:AGRCopy {{key: 'v:a', media_id: 'v', account_id: 'a'}})-[:AGR_COPY_OF]->(m)",
        dog.0, dog.1, texts.join("\\n")
    ));
    let mut start = 0;
    for (i, (text, preview)) in texts.iter().zip([&dog, &bike]).enumerate() {
        fixture.query(&format!(
            "MATCH (d:AGRGeneratedText {{id: 'v-text'}})
             CREATE (d)-[:AGR_OBSERVES {{field: 'observation_{i}', start: {start}, end: {}, image_digest: 'x'}}]->
                 (:AGRVideoFrame {{key: 'v|{i}', media_id: 'v', rendition: 'v', ordinal: {i},
                     offset_value: {}, offset_timescale: 1, preview: '{}', preview_bytes: {}}})",
            start + text.len(),
            i * 4,
            preview.0,
            preview.1
        ));
        start += text.len() + 1;
    }
    let seen = |mut claim: Value, input: u64| {
        claim["evidence"][0]["input"] = json!(input);
        claim
    };
    script(
        "analyze:v",
        [json!([
            seen(thing("dog", "A dog"), 0),
            seen(claim("taken_at", "place", "grass", "the grass"), 0),
            seen(thing("elephant", "A large elephant"), 1),
            seen(
                claim("shows_activity", "activity", "dancing", "is dancing"),
                1
            ),
            seen(claim("taken_at", "place", "street", "the street"), 1),
        ])],
    );
    world.analyze("seed", false);
    agr_ai::preferences::save(
        &directory,
        &preferences,
        agr_ai::preferences::FileState::Ready,
    )
    .unwrap();
    let service = agr_ai::Service::new(
        directory.clone(),
        directory.join("global_config.yaml"),
        Default::default(),
    )
    .unwrap();
    world.services.ai = Some(service);
    let before = [world.findings("p"), world.findings("v")];
    let review = world.review("live-review", &["p", "v"]);
    let after = [world.findings("p"), world.findings("v")];
    eprintln!("oMLX Review: {:?}\n{before:?}\n{after:?}", review.analysis);
    for change in world.changes("live-review") {
        eprintln!(
            "{} {} -> {}: {}",
            change["kind"], change["from"], change["to"], change["reason"]
        );
    }
    let outcome = review.analysis.unwrap();
    assert_eq!((outcome.succeeded, outcome.failed), (2, 0));
    assert_eq!(review.calls.used, 0);
    let current = |findings: &[String], word: &str| {
        findings
            .iter()
            .any(|text| text.contains(word) && !text.contains(" removed"))
    };
    // The model may leave a wrong finding uncertain, but not confirm it.
    let trusted = |findings: &[String], word: &str| {
        findings
            .iter()
            .any(|text| text.contains(word) && !text.contains(" removed") && !text.contains('?'))
    };
    // Whether it also catches the wrong activities varies, so they are only printed.
    assert!(current(&before[0], "dog") && !trusted(&after[0], "dog"));
    assert!(current(&before[1], "elephant") && !trusted(&after[1], "elephant"));
    for (findings, kept) in [(0, "room"), (1, "dog"), (1, "grass"), (1, "street")] {
        assert!(current(&after[findings], kept), "{kept}");
    }
}
