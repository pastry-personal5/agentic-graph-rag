use super::*;

fn seed_analysis(fixture: &FixtureLibrary) {
    fixture.query(
        "CREATE (:AGRAccount {id: 'a', address: 'one@example.invalid', key: 'one@example.invalid'}),
                (:AGRAccount {id: 'b', address: 'two@example.invalid', key: 'two@example.invalid'}),
                (m:AGRMedia {id: 'first', digest: 'first', kind: 'photo', current_description_id: 'first-text',
                            capture_ms: 10000}),
                (n:AGRMedia {id: 'second', digest: 'second', kind: 'photo', current_description_id: 'second-text',
                            capture_ms: 10100}),
                (:AGRGeneratedText {id: 'first-text', kind:'photo_description', text: '물가의 a red kayak', original_capture_date: '2026-05-04'})
                    -[:AGR_TEXT_OF]->(m),
                (:AGRGeneratedText {id: 'second-text', kind:'photo_description', text: 'Another photo of a red kayak',
                    source_key: 'older-photo', source_digest: 'second'})-[:AGR_TEXT_OF]->(n),
                (source:AGRSource {key: 'older-photo', account_id: 'a', digest: 'second'})-[:AGR_SOURCE_OF]->(n),
                (:AGRObservation {key: 'older-photo:embedded', origin: 'embedded',
                    local_time: '2026-05-05T12:00:00', camera_latitude: 31.123456,
                    caption: 'raw synthetic source caption'})-[:AGR_OBSERVED_IN]->(source),
                (:AGRCopy {key: 'first:a', media_id: 'first', account_id: 'a'})-[:AGR_COPY_OF]->(m),
                (:AGRCopy {key: 'first:b', media_id: 'first', account_id: 'b'})-[:AGR_COPY_OF]->(m),
                (:AGRCopy {key: 'second:a', media_id: 'second', account_id: 'a'})-[:AGR_COPY_OF]->(n)",
    );
}

pub(super) fn configured_analysis(
    fixture: &FixtureLibrary,
    mock: Option<fn(&Call) -> Reply>,
) -> Services {
    let directory = fixture.root.join("app");
    let config = directory.join("global_config.yaml");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new(
        "fixture-analysis".into(),
        if mock.is_some() {
            ai::Kind::Codex
        } else {
            ai::Kind::Ollama
        },
    );
    backend.alias = "fixture-analysis".into();
    backend.think = false;
    if mock.is_none() {
        backend.endpoint = std::env::var("AGR_FIXTURE_OLLAMA_ENDPOINT")
            .unwrap_or_else(|_| "http://127.0.0.1:8186".into());
    }
    preferences.put_backend(backend.clone());
    for task in [
        Task::BuildTriples,
        Task::PhotoDescription,
        Task::ReviewTriples,
        Task::PlaceConcepts,
    ] {
        preferences.assign(task, &backend.id);
        preferences.set_model(
            task,
            if mock.is_some() {
                "fixture-model"
            } else {
                "qwen3.6:35b-a3b"
            },
            None,
        );
    }
    agr_ai::preferences::save(
        &directory,
        &preferences,
        agr_ai::preferences::FileState::Ready,
    )
    .unwrap();
    assert_eq!(agr_ai::preferences::load(&directory).0, preferences);
    let library = fixture.open("app").unwrap();
    let ai = match mock {
        Some(mock) => agr_ai::execution::Service::with_fixture(directory, config, mock),
        None => agr_ai::execution::Service::new(directory, config, Default::default()).unwrap(),
    };
    crate::tests::services(library, Some(ai))
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_analyzes_photos() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let mock = |call: &Call| {
        let Call::Analysis {
            prompt, signature, ..
        } = call
        else {
            panic!("expected analysis")
        };
        assert!(!prompt.contains("@example.invalid"));
        assert!(!prompt.contains("31.123456"));
        assert!(!prompt.contains("raw synthetic source caption"));
        if prompt.contains("\"primary\":true,\"text\":\"Another photo of a red kayak\"") {
            assert!(prompt.contains("\"field\":\"capture_date\""));
            assert!(prompt.contains("2026-05-05"));
        }
        let reply = if prompt.contains("\"primary\":true,\"text\":\"물가의 a red kayak\"") {
            json!({"claims": [
                {"predicate": "depicts", "type": "thing", "value": "kayak", "evidence": [
                    {"input": 0, "quote": "a red kayak"}, {"input": 2, "quote": "a red kayak"}]},
                {"predicate": "captured_on", "type": "date", "value": "2026-05-04", "evidence": [
                    {"input": 1, "quote": "2026-05-04"}]}
            ]})
        } else {
            json!({"claims": []})
        };
        Reply::Answer(
            json!({"signature": signature, "reply": reply.to_string(), "model": "fixture-model"})
                .to_string(),
        )
    };
    let library = configured_analysis(&fixture, Some(mock));
    let queue = open(&library, true);
    let store = queue.store();
    assert_eq!(store.analysis_estimate(None).unwrap()["waiting"], 2);
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["waiting"], 1);
    let request = store
        .analysis_request(None, false, "analysis".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let first = job(&queue, "analysis");
    assert_eq!(
        (first.state, first.reason, first.calls.used),
        (State::Stopped, Some(Reason::CallLimit), 1)
    );
    assert_eq!(first.analysis.unwrap().total, 2);
    fixture.query(
        "CREATE (:AGRGeneratedText {id: 'late-text', text: 'A third photo', original_capture_date: '2026-02-31'})
             -[:AGR_TEXT_OF]->(:AGRMedia {id: 'later', digest: 'later', kind: 'photo', current_description_id: 'late-text'})",
    );
    let queue = open(&library, true);
    queue.limit("analysis", first.generation, 2).unwrap();
    queue.resume("analysis", first.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "analysis");
    let p = done.analysis.unwrap();
    assert_eq!(
        (
            done.state,
            done.calls.used,
            done.calls.reserved,
            p.total,
            p.succeeded,
            p.triples
        ),
        (State::Done, 2, 0, 2, 2, 2)
    );
    assert_eq!(queue.store().analysis_estimate(None).unwrap()["waiting"], 1);
    let capture = &library.ai.as_ref().unwrap().exchanges;
    let trace = capture
        .inspect(&library.library.library_id, Some("analysis"), None, true)
        .unwrap();
    assert_eq!(
        trace.iter().filter(|row| row["kind"] == "request").count(),
        2
    );
    assert_eq!(
        trace
            .iter()
            .filter(|row| row["kind"] == "fixture_response")
            .count(),
        2
    );
    assert_eq!(
        trace
            .iter()
            .filter(|row| row["kind"] == "validation")
            .count(),
        2
    );
    assert!(trace.iter().any(|row| {
        row["payload"]["provenance"]["evidence"]
            .as_array()
            .is_some_and(|fields| fields.iter().any(|field| field["media"] == "second"))
    }));
    assert!(trace.iter().any(|row| {
        row["payload"]["result"]["published_findings"]
            .as_array()
            .is_some_and(Vec::is_empty)
    }));

    // Simulate a separate capture database whose terminal accounting committed
    // before its publication notification was lost. Recover from the real receipt.
    let request_record = trace
        .iter()
        .find(|row| row["kind"] == "request" && row["item"] == "first")
        .unwrap();
    let attempt = request_record["attempt"].as_str().unwrap();
    let recovery = Arc::new(agr_ai::exchanges::Store::local(
        fixture.root.join("recovery-capture"),
    ));
    let context = agr_domain::exchanges::Context {
        library: library.library.library_id.clone(),
        run: request_record["run"].as_str().unwrap().into(),
        attempt: Some(attempt.into()),
        stage: "analyze_extract".into(),
        job: Some("analysis".into()),
        item: Some("first".into()),
        media: vec!["second".into()],
        binding: json!({}),
    };
    recovery
        .begin(&context, &json!({"synthetic":"replayed capture"}))
        .unwrap();
    recovery
        .record(
            &context,
            &format!("settlement:{attempt}"),
            "settlement",
            &json!({"state":"used"}),
        )
        .unwrap();
    let recovered = fixture
        .connection("app")
        .with_exchanges(recovery.clone())
        .open_bound_for_browse(1)
        .unwrap();
    recovered.with_exchange_removals(|| ()).unwrap();
    recovered.with_exchange_removals(|| ()).unwrap();
    let records = recovery
        .inspect(&context.library, Some(attempt), None, true)
        .unwrap();
    assert_eq!(
        records
            .iter()
            .filter(
                |row| row["kind"] == "recovered_publication" && row["payload"]["state"] == "done"
            )
            .count(),
        1
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRClaim {predicate: 'depicts'})-[e:AGR_CITES]->(:AGRMedia {id: 'first'})
         RETURN e.version, e.start, e.end, e.quote"
        ),
        [[
            json!("first-text"),
            json!(10),
            json!(21),
            json!("a red kayak")
        ]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRClaim)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue {shared: true}) RETURN count(v)"
        ),
        [[json!(1)]]
    );
    // These replies carry no connector version, so none is recorded.
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {origin: 'ai'}) RETURN DISTINCT c.connector_version"),
        [[json!(null)]]
    );
    // Read the actual published Analyze claims through Ask's scoped executor.
    let db = fixture.browse(1);
    let plan = agr_domain::ask::Plan::parse(r#"{"operation":"count","claims":[{"predicate":"depicts","kind":"thing","value":"kayak"}]}"#).unwrap();
    let scope = agr_domain::ask::Scope {
        account: Some("a".into()),
        anchor: None,
        zone: "UTC".into(),
        reference_date: "2026-12-21".into(),
        historical: false,
    };
    let page = db.ask_page(&plan, &scope, None).unwrap().value;
    assert_eq!(page.coverage.total, 1);
    assert_eq!(page.rows[0].id, "first");
    assert_eq!(page.facts[0].citations[0].quote, "a red kayak");
    let other = agr_domain::ask::Scope {
        account: Some("b".into()),
        ..scope
    };
    assert_eq!(
        db.ask_page(&plan, &other, None)
            .unwrap()
            .value
            .coverage
            .total,
        0
    );
    assert_eq!(
        fixture
            .query("MATCH (:AGRClaim {predicate: 'captured_on'})-[e:AGR_CITES]->() RETURN e.field"),
        [[json!("capture_date")]]
    );

    let store = queue.store();
    for id in ["winning-waiting", "zero-after-claim"] {
        let pending = store.analysis_request(None, false, id.into(), 1).unwrap();
        queue.start(&pending).unwrap();
    }
    queue.run_next().unwrap();
    queue.run_next().unwrap();
    let empty = job(&queue, "zero-after-claim");
    assert_eq!(
        (empty.state, empty.analysis.unwrap().total, empty.calls.used),
        (State::Done, 0, 0)
    );

    let preferences = fixture.root.join("app");
    let (configured, _) = agr_ai::preferences::load(&preferences);
    let mut unresolved = configured.clone();
    unresolved.assignments.remove(&Task::BuildTriples);
    let save = |settings| {
        agr_ai::preferences::save(
            &preferences,
            settings,
            agr_ai::preferences::FileState::Ready,
        )
        .unwrap()
    };
    save(&unresolved);
    let awaiting = store
        .analysis_request(
            Some("b".into()),
            true,
            "analysis-awaiting-backend".into(),
            1,
        )
        .unwrap();
    queue.start(&awaiting).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &awaiting.id);
    assert_eq!(
        stopped.reason,
        Some(Reason::Wait(WaitReason::ChooseBackend))
    );
    assert_eq!(stopped.calls.used, 0);
    assert_eq!(
        fixture.query("MATCH (a:AGRAttempt {job_id: 'analysis-awaiting-backend'}) RETURN count(a)"),
        [[json!(0)]]
    );
    save(&configured);
    // Queue Import first and ensure it keeps its place before the new Analyze job.
    let folder = TempDirectory::new();
    let photos = export(&folder.0, "mix", "mixed@example.invalid", 1..2);
    let import = super::request("analysis-mixed-import", "mixed@example.invalid", &photos);
    queue.start(&import).unwrap();
    let mixed = store
        .analysis_request(Some("b".into()), false, "analysis-mixed-analyze".into(), 1)
        .unwrap();
    queue.start(&mixed).unwrap();
    assert_eq!(store.claim().unwrap().unwrap().id, import.id);
    store
        .apply(&import.id, 0, &Event::Interrupt(Reason::Owner))
        .unwrap();
    assert_eq!(store.claim().unwrap().unwrap().id, mixed.id);
    store
        .finish_analysis(&store.job(&mixed.id).unwrap().unwrap().claim())
        .unwrap();
    queue.cancel(&import.id, 1).unwrap();
    queue.resume(&awaiting.id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &awaiting.id).state, State::Done);

    check_analysis_reanalysis(&fixture, &library.library, mock);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_links_corroborated_people() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    fixture.query(
        "MATCH (d:AGRGeneratedText) WHERE d.id IN ['first-text', 'second-text']
         SET d.text = 'Alex Lee wears Harbor Run bib 1274.'",
    );
    let mock = |call: &Call| {
        let Call::Analysis { signature, .. } = call else {
            panic!("expected analysis");
        };
        let reply = json!({"claims": [
            {"predicate": "depicts", "type": "people", "value": "Alex Lee",
                "identity_context": "Harbor Run bib 1274", "evidence": [
                    {"input": 0, "quote": "Alex Lee wears Harbor Run bib 1274"},
                    {"input": 2, "quote": "Alex Lee wears Harbor Run bib 1274"}]},
            {"predicate": "depicts", "type": "people", "value": "people",
                "evidence": [{"input": 0, "quote": "Alex Lee", "value_prefix": ""}]},
        ]});
        Reply::Answer(
            json!({"signature": signature, "reply": reply.to_string(), "model": "fixture-model"})
                .to_string(),
        )
    };
    let library = configured_analysis(&fixture, Some(mock));
    let queue = open(&library, true);
    let request = queue
        .store()
        .analysis_request(None, false, "people-analysis".into(), 10)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let finished = job(&queue, &request.id);
    assert_eq!(finished.analysis.unwrap().succeeded, 2);
    assert_eq!(finished.calls.used, 2);
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia)<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})
                   -[:AGR_CLAIM_VALUE]->(v:AGRClaimValue {kind: 'people', shared: true})
             WHERE c.provisional
             MATCH (c)-[:AGR_CITES]->(source:AGRMedia)
             RETURN v.text, v.identity_context, count(DISTINCT v), count(DISTINCT m),
                    count(DISTINCT source)",
        ),
        [[
            json!("Alex Lee"),
            json!("Harbor Run bib 1274"),
            json!(1),
            json!(2),
            json!(2)
        ]],
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_repairs_mismatched_claims() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static REPAIR_MODE: AtomicUsize = AtomicUsize::new(0);
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let mock = |call: &Call| {
        let Call::Analysis {
            prompt, signature, ..
        } = call
        else {
            panic!("expected analysis")
        };
        let date = json!({"predicate": "captured_on", "type": "date", "value": "2026-05-04",
            "evidence": [{"input": 1, "quote": "2026-05-04", "start": -1}]});
        let kayak = |value| {
            json!({"predicate": "depicts", "type": "thing", "value": value,
                "evidence": [{"input": 0, "quote": "a red kayak"}]})
        };
        let repair = prompt.contains("Your previous reply was rejected");
        let mode = REPAIR_MODE.load(Ordering::SeqCst);
        if mode == 5 {
            let reply = if prompt.contains("\"primary\":true,\"text\":\"물가의 a red kayak\"") {
                "private-fixture-malformed-reply".to_string()
            } else {
                json!({"claims": [kayak("unsupported fixture value")]}).to_string()
            };
            return Reply::Answer(json!({"signature": signature, "reply": reply}).to_string());
        }
        if repair {
            assert!(prompt.contains("the value is not in quote"));
            assert!(prompt.contains("kayaks"));
            assert!(prompt.contains("cite at least one primary-item input"));
            assert!(prompt.contains("captured_on must cite the primary capture_date"));
            assert!(prompt.contains("choose an allowed predicate and type pair"));
            assert!(
                prompt.contains("supply a subject string equal to an evidenced taken_during claim")
            );
        }
        let primary = prompt.contains("\"primary\":true,\"text\":\"물가의 a red kayak\"");
        if primary && repair && mode == 4 {
            return Reply::Unknown;
        }
        if mode == 3 {
            assert!(!repair);
            assert!(prompt.contains("A new nearby description"));
        }
        let reply = if primary && repair && mode == 2 {
            "{\"claims\":[".to_owned()
        } else if !primary {
            json!({"claims": []}).to_string()
        } else if (repair && mode == 0) || mode == 3 {
            json!({"claims": [kayak("red kayak"), date]}).to_string()
        } else {
            json!({"claims": [
                kayak("kayaks"), date,
                {"predicate": "depicts", "type": "thing", "value": "photo",
                    "evidence": [{"input": 2, "quote": "Another photo"}]},
                {"predicate": "captured_on", "type": "date", "value": "2026-05-04",
                    "evidence": [{"input": 0, "quote": "2026-05-04"}]},
                {"predicate": "depicts", "type": "place", "value": "private fixture place",
                    "evidence": [{"input": 0, "quote": "a red kayak"}]},
                {"predicate": "took_place_at", "type": "place", "value": "kayak",
                    "evidence": [{"input": 0, "quote": "a red kayak"}]},
            ]})
            .to_string()
        };
        Reply::Answer(
            json!({"signature": signature, "reply": reply, "model": "fixture-model"}).to_string(),
        )
    };
    let mut library = configured_analysis(&fixture, Some(mock));
    let logs = fixture.root.join("analysis-logs");
    let logger = Arc::new(
        agr_platform::app_log::AppLog::start_with_level(
            logs.clone(),
            agr_platform::app_log::Level::Trace,
        )
        .unwrap(),
    );
    Arc::get_mut(&mut library.library).unwrap().log = Arc::downgrade(&logger);
    let queue = open(&library, true);
    let values = |job: &str| {
        fixture.query(&format!(
            "MATCH (:AGRMedia {{id: 'first'}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{job_id: '{job}'}})
                   -[:AGR_CLAIM_VALUE]->(v)
             RETURN v.text ORDER BY v.text"
        ))
    };
    let run = |id: &str, all| {
        let request = queue
            .store()
            .analysis_request(None, all, id.into(), 10)
            .unwrap();
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        let done = job(&queue, id);
        let p = done.analysis.unwrap();
        (done.state, done.calls.used, p.succeeded)
    };

    // One repair call fixes the mismatch, and both facts are kept.
    assert_eq!(run("repaired", false), (State::Done, 3, 2));
    assert_eq!(
        values("repaired"),
        [[json!("2026-05-04")], [json!("red kayak")]]
    );

    // When repairs never help, the last attempt keeps the facts that passed.
    REPAIR_MODE.store(1, Ordering::SeqCst);
    assert_eq!(run("kept", true), (State::Done, 4, 2));
    assert_eq!(values("kept"), [[json!("2026-05-04")]]);

    // A malformed repair preserves previously verified claims and their producing attempt.
    REPAIR_MODE.store(2, Ordering::SeqCst);
    assert_eq!(run("malformed-repair", true), (State::Done, 3, 2));
    assert_eq!(values("malformed-repair"), [[json!("2026-05-04")]]);
    assert_eq!(
        fixture.query(
            "MATCH (w:AGRAnalysisWork {job_id: 'malformed-repair', item: 'first'}),
                   (c:AGRClaim {job_id: w.job_id, media_id: w.item})
             RETURN c.attempt <> w.receipt, c.effective"
        ),
        [[json!(true), json!(true)]]
    );

    // An uncertain repair is charged once and preserves the verified finding.
    REPAIR_MODE.store(4, Ordering::SeqCst);
    assert_eq!(run("uncertain-repair", true), (State::Done, 3, 2));
    assert_eq!(values("uncertain-repair"), [[json!("2026-05-04")]]);
    assert_eq!(
        fixture.query(
            "MATCH (w:AGRAnalysisWork {job_id: 'uncertain-repair', item: 'first'}),
                   (c:AGRClaim {job_id: w.job_id, media_id: w.item}),
                   (attempt:AGRAttempt {id: w.receipt})
             RETURN c.attempt <> w.receipt, c.effective, attempt.settled, attempt.result IS NULL"
        ),
        [[
            json!(true),
            json!(true),
            json!("used_without_result"),
            json!(true)
        ]]
    );

    // A nearby description can change while the metered repair waits for a higher limit.
    REPAIR_MODE.store(1, Ordering::SeqCst);
    let request = queue
        .store()
        .analysis_request(Some("b".into()), true, "changed-repair-input".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &request.id);
    assert_eq!(stopped.reason, Some(Reason::CallLimit));
    fixture.query(
        "MATCH (n:AGRMedia {id: 'second'})
         CREATE (:AGRGeneratedText {id: 'second-new-text', text: 'A new nearby description'})
                -[:AGR_TEXT_OF]->(n)
         SET n.current_description_id = 'second-new-text'",
    );
    REPAIR_MODE.store(3, Ordering::SeqCst);
    queue.limit(&request.id, stopped.generation, 2).unwrap();
    queue.resume(&request.id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &request.id).calls.used, 2);
    assert_eq!(
        values(&request.id),
        [[json!("2026-05-04")], [json!("red kayak")]]
    );
    assert_eq!(
        fixture.query("MATCH (t:AGRTask) WHERE t.analysis_feedback IS NOT NULL RETURN count(t)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {code: 'analysis_failed'}) RETURN count(i)"),
        [[json!(0)]]
    );

    fixture.query(
        "MATCH (m:AGRMedia {id: 'first'})
         CREATE (:AGRGeneratedText {id: 'first-title', text: 'Private fixture title'})-[:AGR_TEXT_OF]->(m)
         SET m.current_title_id = 'first-title'",
    );
    REPAIR_MODE.store(5, Ordering::SeqCst);
    assert_eq!(run("classified-failures", true), (State::Done, 4, 0));

    let store = queue.store();
    let request = store
        .analysis_request(Some("b".into()), true, "failed-receipt".into(), 10)
        .unwrap();
    queue.start(&request).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&claim, 1).unwrap().remove(0);
    let input = store.analysis_input(&lease).unwrap().unwrap();
    let attempt = store.reserve(&lease, true, 10).unwrap().unwrap();
    store
        .settle(
            &attempt.id,
            Some(&json!({"signature": input.signature, "reply": "invalid"}).to_string()),
        )
        .unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert!(store.publish_traced(&lease, &attempt.id, Some(42)).unwrap());
    assert!(store.publish_traced(&lease, &attempt.id, Some(42)).unwrap());
    store.finish_analysis(&claim).unwrap();

    let request = store
        .analysis_request(Some("b".into()), true, "job-level-failure".into(), 10)
        .unwrap();
    queue.start(&request).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    store
        .apply(
            &claim.job_id,
            claim.generation,
            &Event::Fail(Reason::Internal),
        )
        .unwrap();

    fixture.query(
        "MATCH (m:AGRMedia {id: 'first'})
         CREATE (:AGRGeneratedText {id: 'new-title', text: 'Later fixture title'})-[:AGR_TEXT_OF]->(m)
         SET m.current_title_id = 'new-title'",
    );
    let reopened = fixture.open("app").unwrap();
    let first = reopened
        .import_issues("classified-failures", true, None, 1)
        .unwrap();
    let next = reopened
        .import_issues("classified-failures", true, first.first(), 1)
        .unwrap();
    let mut causes = [&first[0], &next[0]].map(|issue| issue.analysis_cause.as_deref().unwrap());
    causes.sort_unstable();
    assert_eq!(causes, ["evidence_rejected", "invalid_response"]);
    assert_eq!(
        [&first[0], &next[0]]
            .into_iter()
            .find(|issue| issue.analysis_cause.as_deref() == Some("invalid_response"))
            .unwrap()
            .path
            .as_deref(),
        Some("Private fixture title")
    );

    fixture.query("MATCH (i:AGRIssue {import_id: 'classified-failures'}) REMOVE i.analysis_cause, i.analysis_title");
    let legacy = reopened
        .import_issues("classified-failures", true, None, 10)
        .unwrap();
    assert_eq!(legacy.len(), 2);
    assert!(legacy.iter().all(|issue| issue.analysis_cause.is_none()));
    assert!(
        legacy
            .iter()
            .any(|issue| issue.path.as_deref() == Some("Later fixture title"))
    );

    drop(logger);
    let trace = std::fs::read_dir(logs)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect::<String>();
    assert_eq!(
        trace.matches("component=analyze event=item_failed").count(),
        3
    );
    assert!(trace.contains("stage=response reason=invalid_response"));
    assert_eq!(
        trace
            .matches("component=analyze event=response_rejected stage=response reason=invalid_json")
            .count(),
        3
    );
    assert!(trace.contains(
        "event=response_rejected stage=response reason=invalid_json call_id=42 action=failed"
    ));
    assert!(
        trace
            .contains("event=response_rejected stage=response reason=invalid_json action=fallback")
    );
    assert!(trace.contains("event=response_validated stage=response reason=checked action=repair"));
    assert!(trace.contains("repair_rule=missing_primary_citation repair_claim=2"));
    assert!(
        trace.contains("repair_rule=capture_date_input_mismatch repair_claim=3 repair_citation=0")
    );
    assert!(trace.contains("repair_rule=unsupported_predicate_type repair_claim=4"));
    assert!(trace.contains("repair_rule=missing_event_subject repair_claim=5"));
    assert!(trace.contains("json_category=Eof"));
    assert!(trace.contains("stage=evidence reason=evidence_rejected"));
    assert_eq!(
        trace
            .matches("stage=response reason=invalid_response call_id=42")
            .count(),
        1
    );
    assert_eq!(
        trace
            .matches("component=analyze event=job_blocked stage=queue reason=call_limit")
            .count(),
        1
    );
    assert_eq!(
        trace
            .matches("component=analyze event=job_failed stage=queue reason=internal")
            .count(),
        1
    );
    assert!(!trace.contains("private-fixture-malformed-reply"));
    assert!(!trace.contains("private fixture place"));
    assert!(!trace.contains("unsupported fixture value"));
    assert!(!trace.contains("Private fixture title"));
}

fn check_analysis_reanalysis(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
    mock: fn(&Call) -> Reply,
) {
    use agr_domain::removal::{RemovalStore, Remove};
    let store = Jobs(library.clone());
    let run = |id: &str| {
        store
            .add(
                &store
                    .analysis_request(Some("b".into()), true, id.into(), 2)
                    .unwrap(),
            )
            .unwrap();
        let claim = store.claim().unwrap().unwrap().claim();
        let lease = store.lease(&claim, 1).unwrap().remove(0);
        let input = store.analysis_input(&lease).unwrap().unwrap();
        let attempt = store.reserve(&lease, true, 2).unwrap().unwrap();
        (claim, lease, input, attempt)
    };
    let findings = || {
        fixture.query(
            "MATCH (c:AGRClaim {media_id: 'first', origin: 'ai', effective: true}) RETURN count(c)",
        )[0][0]
            .clone()
    };
    let response = |input: &agr_library::AnalysisInput, reply: &str| {
        json!({"signature": input.signature, "reply": reply}).to_string()
    };

    let (claim, lease, input, attempt) = run("analysis-invalid");
    store
        .settle(&attempt.id, Some(&response(&input, "{\"claims\":[")))
        .unwrap();
    // Repeated settlement cannot change the result or mark the task obsolete.
    store
        .settle(&attempt.id, Some(r#"{"signature":"wrong"}"#))
        .unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(findings(), 2);
    assert_eq!(
        library
            .import_issues(&claim.job_id, true, None, 5)
            .unwrap()
            .len(),
        1
    );

    let (claim, lease, input, attempt) = run("analysis-canceled");
    store
        .apply(&claim.job_id, claim.generation, &Event::Cancel)
        .unwrap();
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(!store.publish(&lease, &attempt.id).unwrap());
    assert_eq!(findings(), 2);

    // Work queued before a move is skipped without a call.
    let request = store
        .analysis_request(Some("b".into()), true, "analysis-moved".into(), 2)
        .unwrap();
    store.add(&request).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&claim, 1).unwrap().remove(0);
    // A moved photo's old record can't support the photo it became.
    let supported = || {
        let input = store.analysis_input(&lease).unwrap().unwrap();
        input.fields.iter().any(|field| field.media == "second")
    };
    assert!(supported());
    fixture.query("MATCH (m:AGRMedia {id: 'second'}) SET m.historical = true");
    assert!(!supported());
    fixture.query("MATCH (m:AGRMedia {id: 'second'}) REMOVE m.historical");
    fixture.query("MATCH (c:AGRCopy {key: 'first:b'}) SET c.historical = true");
    assert!(store.analysis_input(&lease).unwrap().is_none());
    assert!(store.reserve(&lease, true, 2).is_err());
    store.finish_analysis(&claim).unwrap();
    let moved = store.job(&claim.job_id).unwrap().unwrap();
    assert_eq!((moved.calls.used, moved.analysis.unwrap().skipped), (0, 1));
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["photos"], 0);
    fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");

    fixture.query(
        "MATCH (m:AGRMedia {id: 'first'})<-[:AGR_CLAIM_OF]-(old:AGRClaim {predicate: 'depicts', effective: true})
         SET m.reviewed_analysis_task = m.analysis_task
         CREATE (fix:AGRClaim {id: 'review-fix', media_id: m.id, slot: old.slot, description: m.current_description_id,
                    origin: 'review', effective: true, source_revision: m.digest})
                    -[:AGR_CLAIM_OF]->(m),
                (fix)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key: 'fixed', text: 'canoe', kind: 'thing'})",
    );
    let (claim, _lease, input, attempt) = run("analysis-replay");
    let profile = ai::candidate(
        &agr_ai::preferences::load(&fixture.root.join("app")).0,
        Task::BuildTriples,
    )
    .unwrap();
    let Reply::Answer(reply) = mock(&Call::Analysis {
        profile,
        prompt: agr_domain::evidence::prompt(&input.fields, None, false),
        signature: input.signature,
        evidence: Vec::new(),
        pass: agr_domain::evidence::Pass::Extract { web: false },
        provider_version: None,
    }) else {
        panic!("expected fixture reply")
    };
    store.settle(&attempt.id, Some(&reply)).unwrap();
    let stop = store
        .apply(
            &claim.job_id,
            claim.generation,
            &Event::Interrupt(Reason::Owner),
        )
        .unwrap();
    store
        .apply(&claim.job_id, stop.generation, &Event::Resume)
        .unwrap();
    let resumed = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&resumed, 1).unwrap().remove(0);
    assert_eq!(lease.held.as_deref(), Some(attempt.id.as_str()));
    FAULT.set(Some(Fault::CommitReplyLost));
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&resumed).unwrap();
    let saved = store.job(&claim.job_id).unwrap().unwrap();
    assert_eq!((saved.calls.used, saved.analysis.unwrap().triples), (1, 1));
    assert_eq!(findings(), 1);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id: 'first'}) RETURN m.reviewed_analysis_task"),
        [[json!(null)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRClaim)-[:AGR_COMPETES_WITH]->(:AGRClaim {id:'review-fix'}) RETURN count(*)"
        ),
        [[json!(1)]]
    );

    let (claim, lease, input, attempt) = run("analysis-empty");
    store
        .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
        .unwrap();
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(findings(), 0);
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {id:'review-fix'}) RETURN c.effective"),
        [[json!(true)]]
    );

    let (claim, lease, input, attempt) = run("analysis-neighbor-changed");
    fixture.query(
        "MATCH (m:AGRMedia {id: 'second'}) SET m.current_description_id = 'second-replaced'
         CREATE (:AGRGeneratedText {id: 'second-replaced', text: 'Updated nearby evidence'})-[:AGR_TEXT_OF]->(m)",
    );
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        store
            .job(&claim.job_id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );

    let (claim, lease, input, attempt) = run("analysis-description-changed");
    fixture.query(
        "MATCH (m:AGRMedia {id: 'first'}) SET m.current_description_id = 'first-replaced'
         CREATE (:AGRGeneratedText {id: 'first-replaced', text: 'Updated primary evidence'})-[:AGR_TEXT_OF]->(m)",
    );
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        store
            .job(&claim.job_id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["waiting"], 1);

    let (claim, lease, input, attempt) = run("analysis-removed");
    fixture.query(
        "MATCH (removed:AGRMedia {id: 'first'}), (survivor:AGRMedia {id: 'second'})
         CREATE (event:AGRClaimValue {key: 'trip', kind: 'event', text: 'kayak trip'}),
                (claim:AGRClaim {id: 'trip-claim', origin: 'ai', effective: true})-[:AGR_CLAIM_VALUE]->(event),
                (claim)-[:AGR_CITES]->(removed), (claim)-[:AGR_CLAIM_OF]->(survivor),
                (place:AGRClaim {id: 'trip-place-claim', origin: 'ai', effective: true})-[:AGR_CLAIM_SUBJECT]->(event),
                (place)-[:AGR_CLAIM_OF]->(survivor), (place)-[:AGR_CITES]->(survivor),
                (place)-[:AGR_CLAIM_VALUE]->(:AGRClaimValue {key: 'trip-place', kind: 'place', text: 'Lake Blue'}),
                (reject:AGRClaim {id: 'private-rejection', origin: 'review', rejected: true})-[:AGR_CLAIM_OF]->(removed),
                (reject)-[:AGR_CITES {quote: 'private quote'}]->(survivor),
                (unrelated:AGRClaim {id: 'unrelated-claim', origin: 'ai', effective: true})-[:AGR_CLAIM_OF]->(survivor),
                (unrelated)-[:AGR_CITES]->(survivor)",
    );
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    library
        .remove(&Remove {
            command_id: "remove-analysis-photo".into(),
            library_id: library.library_id.clone(),
            media_id: "first".into(),
            revision,
        })
        .unwrap();
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(!store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        store
            .job(&claim.job_id)
            .unwrap()
            .unwrap()
            .analysis
            .unwrap()
            .skipped,
        1
    );
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {media_id: 'first'}) RETURN count(c)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id: 'second'}) RETURN m.current_description_id"),
        [[json!("second-replaced")]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim) WHERE c.id IN ['trip-claim', 'trip-place-claim', 'private-rejection'] RETURN count(c)"
        ),
        [[json!(0)]]
    );
    assert_eq!(
        fixture
            .query("MATCH (v:AGRClaimValue) WHERE v.key IN ['trip', 'trip-place'] RETURN count(v)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {id: 'unrelated-claim'}) RETURN c.effective"),
        [[json!(true)]]
    );

    fixture.query(
        "CREATE (m:AGRMedia {id: 'viewer-before-merge', kind: 'photo', photo_input: 'verified',
                             described_input: 'verified', current_description_id: 'viewer-description'}),
                (:AGRMedia {id: 'kept-after-merge', digest: 'verified', kind: 'photo'}),
                (:AGRGeneratedText {id: 'viewer-description', text: 'A white flower'})-[:AGR_TEXT_OF]->(m),
                (:AGRCopy {key: 'viewer-before-merge:b', media_id: 'viewer-before-merge',
                           account_id: 'b', viewer_count: 0})-[:AGR_COPY_OF]->(m)",
    );
    let (claim, lease, input, attempt) = run("analysis-merged");
    library
        .fixture_merge_viewer_media("viewer-before-merge", "kept-after-merge")
        .unwrap();
    assert!(
        store
            .settle(&attempt.id, Some(&response(&input, "{\"claims\":[]}")))
            .unwrap()
            .result
            .is_none()
    );
    assert!(!store.publish(&lease, &attempt.id).unwrap());
    let kept = store.lease(&claim, 1).unwrap().remove(0);
    assert_eq!(kept.task.item, "kept-after-merge");
    assert_eq!(kept.task.attempts, 1);
    assert!(kept.held.is_none());
    assert_eq!(store.analysis_estimate(Some("b")).unwrap()["waiting"], 1);
    let input = store.analysis_input(&kept).unwrap().unwrap();
    let second = store.reserve(&kept, true, 2).unwrap().unwrap();
    store
        .settle(&second.id, Some(&response(&input, "{\"claims\":[]}")))
        .unwrap();
    assert!(store.publish(&kept, &second.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    let progress = store.job(&claim.job_id).unwrap().unwrap().analysis.unwrap();
    assert_eq!(
        (progress.total, progress.succeeded, progress.skipped),
        (1, 1, 0)
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance and a qualified local Ollama model"]
fn disposable_neo4j_analyzes_with_ollama() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let library = configured_analysis(&fixture, None);
    let queue = open(&library, true);
    let request = queue
        .store()
        .analysis_request(Some("b".into()), false, "seeded-analysis".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let seeded = job(&queue, "seeded-analysis");
    let capture = &library.ai.as_ref().unwrap().exchanges;
    let trace = capture
        .inspect(
            &library.library.library_id,
            Some("seeded-analysis"),
            None,
            true,
        )
        .unwrap();
    let requests = trace.iter().filter(|row| row["kind"] == "request").count();
    let responses = trace.iter().filter(|row| row["kind"] == "response").count();
    let validation: Vec<_> = trace
        .iter()
        .filter(|row| row["kind"] == "validation")
        .map(|row| (&row["payload"]["reason"], &row["payload"]["action"]))
        .collect();
    eprintln!(
        "M42 Analyze capture: requests={requests}, responses={responses}, validation={validation:?}"
    );
    assert!(requests > 0);
    assert_eq!(requests, responses);

    assert_eq!((seeded.state, seeded.reason), (State::Done, None));
    assert_eq!(
        (
            seeded.calls.used,
            seeded.calls.reserved,
            seeded.analysis.unwrap().succeeded
        ),
        (0, 0, 1)
    );
    assert!(seeded.analysis.unwrap().triples > 0);
    let temp = TempDirectory::new();
    let export = temp.0.join("analyze-photos");
    fs::create_dir_all(export.join(ENGLISH)).unwrap();
    fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/local.heic"
        ),
        export.join(ENGLISH).join("original.heic"),
    )
    .unwrap();
    fs::write(
        export.join("account.yaml"),
        "account: photos@example.invalid\n",
    )
    .unwrap();
    queue
        .start(&super::request(
            "photo-input",
            "photos@example.invalid",
            &export,
        ))
        .unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "photo-input").calls.waiting_analysis, 1);
    let account =
        fixture.query("MATCH (a:AGRAccount {address: 'photos@example.invalid'}) RETURN a.id");
    let account = account[0][0].as_str().unwrap();
    let request = queue
        .store()
        .analysis_request(Some(account.into()), false, "heic-analysis".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let heic = job(&queue, "heic-analysis");
    assert_eq!(
        (
            heic.state,
            heic.calls.used,
            heic.calls.reserved,
            heic.analysis.unwrap().succeeded
        ),
        (State::Done, 0, 0, 1)
    );
    assert_eq!(job(&queue, "photo-input").calls.waiting_analysis, 0);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_analyze_respects_owner_correction_races() {
    use agr_domain::corrections::{Change, Command};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let mock = |_: &Call| panic!("this scenario settles scripted attempts explicitly");
    let services = configured_analysis(&fixture, Some(mock));
    let store = Jobs(services.library.clone());
    let run = |name: &str| {
        let request = store
            .analysis_request(Some("b".into()), true, name.into(), 2)
            .unwrap();
        store.add(&request).unwrap();
        let claim = store.claim().unwrap().unwrap().claim();
        let lease = store.lease(&claim, 1).unwrap().remove(0);
        let input = store.analysis_input(&lease).unwrap().unwrap();
        let attempt = store.reserve(&lease, true, 2).unwrap().unwrap();
        (claim, lease, input, attempt)
    };
    let answer = json!({"claims":[
        {"predicate":"depicts", "type":"thing", "value":"kayak",
         "evidence":[{"input":0, "quote":"a red kayak"}]},
        {"predicate":"captured_on", "type":"date", "value":"2026-05-04",
         "evidence":[{"input":1, "quote":"2026-05-04"}]}
    ]});
    let edit = |key: &str, changes| {
        let snapshot = fixture.browse(7).correction("first").unwrap().unwrap();
        services
            .library
            .correct(&Command {
                key: key.into(),
                library: services.library.library_id.clone(),
                media: "first".into(),
                revision: snapshot.revision,
                changes,
            })
            .unwrap();
    };
    let settle = |attempt: &str, signature: &str| {
        store
            .settle(
                attempt,
                Some(&json!({"signature":signature,"reply":answer.to_string()}).to_string()),
            )
            .unwrap();
    };

    let (claim, lease, input, attempt) = run("owner-seed");
    settle(&attempt.id, &input.signature);
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    let prior = fixture
        .browse(8)
        .correction("first")
        .unwrap()
        .unwrap()
        .claims
        .into_iter()
        .find(|claim| claim.predicate == "depicts")
        .unwrap()
        .id;

    let (claim, lease, input, attempt) = run("owner-during-call");
    edit(
        "owner-replace",
        vec![Change::Replace {
            claim: prior,
            value: "canoe".into(),
        }],
    );
    settle(&attempt.id, &input.signature);
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(store.job(&claim.job_id).unwrap().unwrap().calls.used, 1);

    fixture.query(
        "MATCH (m:AGRMedia {id:'first'})
         CREATE (:AGRGeneratedText {id:'first-v2',text:'Near water, a red kayak',original_capture_date:'2026-05-04'})
           -[:AGR_TEXT_OF]->(m)
         SET m.current_description_id = 'first-v2'",
    );
    let (claim, lease, input, attempt) = run("owner-after-rewrite");
    settle(&attempt.id, &input.signature);
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim {origin:'owner',effective:true})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             MATCH (c)<-[:AGR_COMPETES_WITH]-(other)
             RETURN v.text, count(DISTINCT other)"),
        [[json!("canoe"), json!(2)]],
    );
    assert_eq!(fixture.query(
        "MATCH (c:AGRClaim {media_id:'first', effective:true}) RETURN c.predicate, c.origin ORDER BY c.predicate"),
        [[json!("captured_on"), json!("ai")], [json!("depicts"), json!("owner")]]);

    let (claim, lease, input, attempt) = run("owner-obsolete-call");
    edit(
        "owner-redate",
        vec![Change::Capture("2026-12-20T12:00:00Z".into())],
    );
    settle(&attempt.id, &input.signature);
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    let saved = store.job(&claim.job_id).unwrap().unwrap();
    assert_eq!(
        (
            saved.calls.used,
            saved.calls.reserved,
            saved.analysis.unwrap().triples
        ),
        (1, 0, 0)
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id:'first'}) RETURN m.analyzed_description_id"),
        [[json!(null)]]
    );
    let adjusted = fixture
        .browse(8)
        .correction("first")
        .unwrap()
        .unwrap()
        .claims
        .into_iter()
        .find(|claim| claim.owner)
        .unwrap()
        .id;
    edit(
        "owner-agrees",
        vec![Change::Replace {
            claim: adjusted,
            value: "kayak".into(),
        }],
    );
    let (claim, lease, input, attempt) = run("owner-ai-agrees");
    settle(&attempt.id, &input.signature);
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim {origin:'owner',effective:true})
         RETURN COUNT { (c)<-[:AGR_COMPETES_WITH]-(:AGRClaim) }"
        ),
        [[json!(0)]]
    );

    let (claim, lease, input, attempt) = run("owner-empty-rerun");
    store
        .settle(
            &attempt.id,
            Some(&json!({"signature":input.signature, "reply":"{\"claims\":[]}"}).to_string()),
        )
        .unwrap();
    assert!(store.publish(&lease, &attempt.id).unwrap());
    store.finish_analysis(&claim).unwrap();
    assert_eq!(fixture.query(
        "MATCH (c:AGRClaim {media_id:'first',effective:true})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         RETURN c.origin,v.text"), [[json!("owner"), json!("kayak")]]);
}

#[test]
#[ignore = "requires disposable Neo4j and qualified oMLX text inference"]
fn disposable_neo4j_captures_analyze_omlx() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    seed_analysis(&fixture);
    let directory = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx-analysis".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx-analysis".into();
    backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
    preferences.put_backend(backend.clone());
    preferences.assign(Task::BuildTriples, &backend.id);
    preferences.set_model(
        Task::BuildTriples,
        &std::env::var("AGR_FIXTURE_OMLX_MODEL")
            .unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp".into()),
        None,
    );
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
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(service.clone()));
    let queue = open(&services, true);
    let request = queue
        .store()
        .analysis_request(None, false, "omlx-capture".into(), 1)
        .unwrap();
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let result = job(&queue, "omlx-capture");
    let outcome = result.analysis.unwrap();
    let trace = service
        .exchanges
        .inspect(
            &services.library.library_id,
            Some("omlx-capture"),
            None,
            true,
        )
        .unwrap();
    let requests = trace.iter().filter(|row| row["kind"] == "request").count();
    let terminal = trace
        .iter()
        .filter(|row| row["kind"] == "response" || row["kind"] == "rejection")
        .count();
    let validation: Vec<_> = trace
        .iter()
        .filter(|row| row["kind"] == "validation")
        .map(|row| (&row["payload"]["reason"], &row["payload"]["action"]))
        .collect();
    eprintln!(
        "oMLX Analyze: state={:?} reason={:?} items={} succeeded={} failed={} triples={} requests={requests} terminal={terminal} validation={validation:?}",
        result.state,
        result.reason,
        outcome.total,
        outcome.succeeded,
        outcome.failed,
        outcome.triples
    );
    assert_eq!(result.state, State::Done);
    assert_eq!(result.calls.used, 0);
    assert_eq!(outcome.succeeded, 2);
    assert_eq!(outcome.failed, 0);
    assert!(outcome.triples > 0);
    assert!(requests >= 2);
    assert_eq!(requests, terminal);
}
