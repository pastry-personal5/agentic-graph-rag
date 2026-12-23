use super::*;
use agr_domain::ai::{Grants, Kind, Profile, Task};
use agr_platform::testing::TempDirectory;
use std::sync::atomic::{AtomicI64, Ordering};

fn context(library: &str, run: &str, attempt: &str) -> Context {
    let mut context = Context::question(library, run);
    context.attempt = Some(attempt.into());
    context.stage = "plan".into();
    context
}

fn request(text: &str) -> Value {
    json!({"messages":[{"role":"User","parts":[{"type":"text","text":text}]}],"output":{"type":"text"},"profile":{"kind":"omlx"}})
}

#[test]
fn exchange_retention_fences_late_callbacks_and_rollback() {
    static NOW: AtomicI64 = AtomicI64::new(1000);
    fn clock() -> i64 {
        NOW.load(Ordering::SeqCst)
    }
    let root = TempDirectory::new();
    let mut store = Store::local(root.0.clone());
    store.clock = clock;
    let a = context("library-one", "turn", "a");
    let b = context("library-two", "turn", "a");
    let exchange = store
        .begin(&a, &request("개인 텍스트 with newline\n"))
        .unwrap();
    store.append(
        &exchange,
        "stream:000",
        "stream",
        &json!({"text":"partial"}),
    );
    store.append(
        &exchange,
        "terminal",
        "response",
        &json!({"status":"Completed","text":"answer","structured":{"claims":[]}}),
    );
    store
        .feedback(
            "library-one",
            &exchange.id,
            None,
            &json!({"source":"human","kind":"rating","rating":"positive"}),
        )
        .unwrap();
    NOW.store(2000, Ordering::SeqCst);
    store.begin(&b, &request("another library")).unwrap();
    drop(store);
    let mut reopened = Store::local(root.0.clone());
    reopened.clock = clock;
    let rows = reopened
        .inspect("library-one", Some("turn"), None, true)
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().any(
        |row| row["payload"]["messages"][0]["parts"][0]["text"] == "개인 텍스트 with newline\n"
    ));
    assert_eq!(
        reopened.examples("library-one", None, None).unwrap()[0]["feedback"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    NOW.store(1000 + RETENTION_MS, Ordering::SeqCst);
    reopened.maintain().unwrap();
    assert!(
        reopened
            .inspect("library-one", None, None, true)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        reopened
            .inspect("library-two", None, None, true)
            .unwrap()
            .len(),
        1
    );
    reopened.append(&exchange, "late", "response", &json!("late"));
    assert!(reopened.begin(&a, &request("replay")).is_err());
    NOW.store(500, Ordering::SeqCst);
    assert!(
        reopened
            .inspect("library-one", None, None, true)
            .unwrap()
            .is_empty()
    );
    assert!(
        reopened
            .labels("library-one", &exchange.id)
            .unwrap()
            .is_empty()
    );
    assert!(
        !std::fs::read(root.0.join(FILE))
            .unwrap()
            .windows(b"with newline".len())
            .any(|window| window == b"with newline")
    );
    assert!(private_file(&root.0.join(FILE)));
}

#[test]
fn removal_of_contributing_media_fences_entire_turn_and_labels() {
    let root = TempDirectory::new();
    let store = Store::local(root.0.clone());
    let mut a = context("library", "turn", "a");
    let first = store.begin(&a, &request("question")).unwrap();
    store.append(
        &first,
        "terminal",
        "response",
        &json!({"status":"Completed","text":"plan"}),
    );
    a.attempt = Some("b".into());
    a.media.push("nearby-photo".into());
    let second = store.begin(&a, &request("evidence")).unwrap();
    store.append(
        &second,
        "terminal",
        "response",
        &json!({"status":"Completed","text":"answer"}),
    );
    store
        .feedback(
            "library",
            &second.id,
            None,
            &json!({"source":"human","kind":"rating","value":1}),
        )
        .unwrap();
    store.remove_media("library", "nearby-photo", 1).unwrap();
    store.append(&second, "late", "stream", &json!("late"));
    let fresh = context("library", "turn", "c");
    assert!(store.begin(&fresh, &request("late callback")).is_err());
    assert!(
        store
            .inspect("library", None, None, true)
            .unwrap()
            .is_empty()
    );
    assert!(store.labels("library", &second.id).unwrap().is_empty());
    let new = context("library", "new-turn", "new");
    assert!(store.begin(&new, &request("reimport")).is_ok());
}

#[test]
fn preference_requires_comparable_completed_inputs_and_rejects_unavailable_schema() {
    let root = TempDirectory::new();
    let store = Store::local(root.0.clone());
    let a = store
        .begin(&context("l", "first", "a"), &request("same"))
        .unwrap();
    let b = store
        .begin(&context("l", "second", "b"), &request("same"))
        .unwrap();
    let c = store
        .begin(&context("l", "third", "c"), &request("changed"))
        .unwrap();
    for (exchange, text) in [(&a, "chosen"), (&b, "other"), (&c, "different")] {
        store.append(
            exchange,
            "terminal",
            "response",
            &json!({"status":"Completed","text":text}),
        );
    }
    let feedback = json!({"source":"human","kind":"preference","reason":"supported"});
    let label = store.feedback("l", &a.id, Some(&b.id), &feedback).unwrap();
    assert!(store.feedback("l", &a.id, Some(&c.id), &feedback).is_err());
    assert!(store.feedback("l", &a.id, Some(&a.id), &feedback).is_err());
    assert_eq!(store.labels("l", &b.id).unwrap().len(), 1);
    let examples = store.examples("l", Some("first"), None).unwrap();
    assert_eq!(
        examples[0]["preference_pairs"][0]["chosen"]["text"],
        "chosen"
    );
    assert_eq!(
        examples[0]["preference_pairs"][0]["rejected"]["text"],
        "other"
    );
    store
        .feedback(
            "l",
            &a.id,
            None,
            &json!({"source":"human","kind":"retract","supersedes":label}),
        )
        .unwrap();
    assert_eq!(store.labels("l", &b.id).unwrap()[0]["active"], false);
    assert!(
        store.examples("l", Some("first"), None).unwrap()[0]["preference_pairs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let db = store.open().unwrap();
    db.pragma_update(None, "user_version", 99).unwrap();
    drop(db);
    assert!(!store.ready());
    let db = Connection::open(root.0.join(FILE)).unwrap();
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        99
    );
}

#[test]
fn serializer_preserves_ordered_text_schema_options_and_omits_binary() {
    let profile = Profile {
        task: Task::PhotoDescription,
        backend: "backend".into(),
        revision: 7,
        kind: Kind::Omlx,
        profile_home: String::new(),
        endpoint: "127.0.0.1:8000".into(),
        think: false,
        model: "model".into(),
        effort: None,
        effort_explicit: None,
        grants: Grants::default(),
    };
    let mut request = alt_ai::Request::text("private\n日本語");
    request.messages[0].parts.push(alt_ai::Part::Image {
        media_type: "image/png".into(),
        bytes: b"synthetic-original-image-bytes".to_vec(),
    });
    request.output = alt_ai::OutputMode::JsonSchema(json!({"type":"object"}));
    let value = payload::request(&profile, &request, None, 300);
    assert_eq!(value["messages"][0]["parts"][0]["text"], "private\n日本語");
    assert_eq!(value["messages"][0]["parts"][1]["bytes"], 30);
    assert!(value["messages"][0]["parts"][1]["digest"].is_string());
    assert!(!value.to_string().contains("synthetic-original-image-bytes"));
    assert_eq!(value["output"]["schema"], json!({"type":"object"}));
}

#[test]
fn concurrent_writers_keep_distinct_attempts_and_idempotent_events() {
    let root = TempDirectory::new();
    let store = Arc::new(Store::local(root.0.clone()));
    thread::scope(|scope| {
        for ordinal in 0..8 {
            let store = store.clone();
            scope.spawn(move || {
                let ctx = context("l", "run", &format!("attempt-{ordinal}"));
                let exchange = store
                    .begin(&ctx, &request(&format!("input {ordinal}")))
                    .unwrap();
                for _ in 0..2 {
                    store.append(
                        &exchange,
                        "terminal",
                        "response",
                        &json!({"status":"Completed","text":ordinal}),
                    );
                }
            });
        }
    });
    assert_eq!(
        store.inspect("l", Some("run"), None, true).unwrap().len(),
        16
    );
}

#[test]
fn terminal_serializer_keeps_both_forms_and_explicit_overflow() {
    let terminal = alt_ai::Outcome {
        operation_id: 1,
        provider: alt_ai::Provider::Omlx,
        connector: alt_ai::ConnectorId::OmlxChat,
        profile_revision: 7,
        requested_model: "model".into(),
        effective_model: Some("actual".into()),
        usage: alt_ai::Usage {
            input_tokens: Some(10),
            output_tokens: None,
        },
        status: alt_ai::FinalStatus::Incomplete,
        provider_status: Some(alt_ai::FinalStatus::Completed),
        text: "partial\nresponse with malformed JSON {".repeat(4096),
        structured: Some(json!({"claims":[]})),
        diagnostics: vec![alt_ai::Diagnostic::EventOverflow],
        timings: alt_ai::Timings::default(),
        provider_timings: None,
    };
    let value = payload::outcome(&terminal);
    assert_eq!(value["text"], terminal.text);
    assert_eq!(value["structured"], terminal.structured.unwrap());
    assert_eq!(value["status"], "Incomplete");
    assert_eq!(value["provider_status"], "Completed");
    assert_eq!(value["event_overflow"], true);
    assert_eq!(value["usage"]["input_tokens"], 10);
    assert!(value["usage"]["output_tokens"].is_null());
}

#[test]
fn failed_terminal_write_records_a_gap_on_recovery() {
    let root = TempDirectory::new();
    let store = Store::local(root.0.clone());
    let exchange = store
        .begin(&context("l", "r", "a"), &request("synthetic"))
        .unwrap();
    let db = store.open().unwrap();
    db.pragma_update(None, "user_version", 99).unwrap();
    store.append(&exchange, "terminal", "response", &json!("lost"));
    db.pragma_update(None, "user_version", 1).unwrap();
    drop(db);
    store.maintain().unwrap();
    let content = store.inspect("l", None, None, true).unwrap();
    assert!(
        content
            .iter()
            .any(|row| row["kind"] == "capture_gap" && row["payload"]["missing_key"] == "terminal")
    );
    assert!(content.iter().any(|row|row["kind"]=="request"&&row["capture_state"]=="pending_or_interrupted"));
}

#[test]
fn representative_payload_volume_and_latency() {
    let root = TempDirectory::new();
    let store = Store::local(root.0.clone());
    let prompt = request(&"synthetic evidence ".repeat(1000));
    let response = json!({"status":"Completed","text":"synthetic answer ".repeat(200)});
    let mut timings = Vec::new();
    for index in 0..100 {
        let start = std::time::Instant::now();
        let exchange = store
            .begin(
                &context("l", &format!("run-{index}"), &format!("a-{index}")),
                &prompt,
            )
            .unwrap();
        store.append(&exchange, "terminal", "response", &response);
        timings.push(start.elapsed().as_micros());
    }
    timings.sort_unstable();
    let health = store.health().unwrap();
    assert_eq!(health["records"], 200);
    assert_eq!(health["pending_or_interrupted"], 0);
    eprintln!(
        "M42 synthetic 100 exchanges: records={} payload_bytes={} database_bytes={} p50_us={} p95_us={}",
        health["records"],
        health["payload_bytes"],
        health["database_bytes"],
        timings[50],
        timings[95]
    );
}

#[test]
fn idle_timer_expires_records_without_a_reader() {
    static NOW: AtomicI64 = AtomicI64::new(1000);
    fn clock() -> i64 {
        NOW.load(Ordering::SeqCst)
    }
    let root = TempDirectory::new();
    let store = Store::start_with(
        root.0.clone(),
        Weak::new(),
        clock,
        Duration::from_millis(15),
    );
    store
        .begin(&context("l", "r", "a"), &request("idle expiry marker"))
        .unwrap();
    NOW.store(1000 + RETENTION_MS, Ordering::SeqCst);
    let db = Connection::open(root.0.join(FILE)).unwrap();
    db.busy_timeout(Duration::from_secs(1)).unwrap();
    let start = std::time::Instant::now();
    loop {
        let count: i64 = db
            .query_row("SELECT count(*) FROM records", [], |r| r.get(0))
            .unwrap();
        if count == 0 {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn busy_read_snapshot_blocks_cleanup_then_releases_expired_payload() {
    static NOW: AtomicI64 = AtomicI64::new(1000);
    fn clock() -> i64 {
        NOW.load(Ordering::SeqCst)
    }
    let root = TempDirectory::new();
    let mut store = Store::local(root.0.clone());
    store.clock = clock;
    store
        .begin(&context("l", "r", "a"), &request("busy reader marker"))
        .unwrap();
    let db = store.open().unwrap();
    db.execute_batch("BEGIN;").unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM records", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    NOW.store(1000 + RETENTION_MS, Ordering::SeqCst);
    assert!(store.maintain().is_err());
    db.execute_batch("ROLLBACK;").unwrap();
    drop(db);
    store.maintain().unwrap();
    assert!(store.inspect("l", None, None, true).unwrap().is_empty());
    assert!(
        !std::fs::read(root.0.join(FILE))
            .unwrap()
            .windows(b"busy reader marker".len())
            .any(|w| w == b"busy reader marker")
    );
}

#[test]
fn recovers_publication_after_accounting_was_already_recorded() {
    let root = TempDirectory::new();
    let store = Store::local(root.0.clone());
    let mut ctx = context("l", "run", "attempt");
    ctx.job = Some("job".into());
    let exchange = store.begin(&ctx, &request("synthetic")).unwrap();
    store.append(
        &exchange,
        "terminal",
        "response",
        &json!({"status":"Completed","text":"reply"}),
    );
    store
        .record(
            &ctx,
            "settlement:attempt",
            "settlement",
            &json!({"state":"used"}),
        )
        .unwrap();
    assert_eq!(store.pending("l"), vec!["attempt"]);
    store.settled("l", "attempt", "used", Some("done"));
    store.settled("l", "attempt", "used", Some("done"));
    assert!(store.pending("l").is_empty());
    let records = store.inspect("l", Some("run"), None, true).unwrap();
    assert_eq!(
        records
            .iter()
            .filter(|row| row["kind"] == "settlement")
            .count(),
        1
    );
    assert_eq!(
        records
            .iter()
            .filter(|row| row["kind"] == "recovered_publication")
            .count(),
        1
    );
}
