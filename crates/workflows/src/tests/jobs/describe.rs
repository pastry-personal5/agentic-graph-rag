use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_publishes_photo_pairs() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    photo_pair(&fixture, &library);
}

fn photo_pair(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    fixture.query("CREATE (:AGRSource {key: 'pair-source'})-[:AGR_SOURCE_OF]->
        (m:AGRMedia {id: 'pair-item', filename: 'synthetic.jpg', kind: 'photo', digest: 'pair-digest'})
        CREATE (:AGRSource {key: 'other-account-source'})-[:AGR_SOURCE_OF]->(m)
        CREATE (:AGRSource {key: 'pair-video-source'})-[:AGR_SOURCE_OF]->
        (:AGRMedia {id: 'pair-video', kind: 'video', digest: 'video-digest'})");
    let jobs = Jobs(library.clone());
    jobs.add(&request(
        "pair-job",
        "pair@example.invalid",
        Path::new("/synthetic"),
    ))
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    let photos = &[
        json!({"source": "pair-source", "digest": "pair-digest", "position": 4}),
        json!({"source": "other-account-source", "digest": "pair-digest", "position": 5}),
        json!({"source": "pair-video-source", "digest": "video-digest", "position": 6}),
    ];
    jobs.fixture_plan_photos(&claim, photos).unwrap();
    jobs.fixture_plan_photos(&claim, photos).unwrap();
    assert_eq!(
        fixture.query("MATCH (t:AGRTask {job_id: 'pair-job'}) RETURN count(t)"),
        [[json!(1)]]
    );

    let interrupted = jobs.lease(&claim, 1).unwrap().remove(0);
    jobs.recover(true).unwrap();
    assert_eq!(jobs.fail(&interrupted), Err(StoreError::Rejected));
    assert_eq!(
        jobs.park(&interrupted, Wait::CallLimit),
        Err(StoreError::Rejected)
    );
    let stopped = jobs.job(&claim.job_id).unwrap().unwrap();
    jobs.apply(&claim.job_id, stopped.generation, &Event::Resume)
        .unwrap();
    let resumed = jobs.claim().unwrap().unwrap().claim();
    let leases = jobs.lease(&resumed, 10).unwrap();
    assert_eq!(leases.len(), 1);
    let other = &leases[0];
    let answer_other = jobs.reserve(other, true, 5).unwrap().unwrap();
    jobs.settle(
        &answer_other.id,
        Some(
            r#"{"title":"A cup","description":"Tea in a cup","language":"en",
                "preparation_version":3,"connector_version":"6.0.0"}"#,
        ),
    )
    .unwrap();
    // The app restarts as a newer version before it publishes the reply.
    jobs.recover(true).unwrap();
    let stopped = jobs.job(&claim.job_id).unwrap().unwrap();
    jobs.apply(&claim.job_id, stopped.generation, &Event::Resume)
        .unwrap();
    let resumed = jobs.claim().unwrap().unwrap().claim();
    let leases = jobs.lease(&resumed, 10).unwrap();
    assert_eq!(leases.len(), 1);
    let other = &leases[0];
    assert_eq!(other.held.as_deref(), Some(answer_other.id.as_str()));
    FAULT.set(Some(Fault::CommitReplyLost));
    assert_eq!(
        jobs.publish(other, &answer_other.id),
        Err(StoreError::Unavailable)
    );
    assert!(jobs.publish(other, &answer_other.id).unwrap());
    assert_eq!(
        fixture.query(
            "MATCH (g:AGRGeneratedText)-[:AGR_TEXT_OF]->(m:AGRMedia {id:'pair-item'})
        RETURN g.kind, g.text, g.source_digest, g.language,
            g.id IN [m.current_title_id, m.current_description_id],
            g.preparation_version, g.connector_version ORDER BY g.kind"
        ),
        [
            [
                json!("photo_description"),
                json!("Tea in a cup"),
                json!("pair-digest"),
                json!("en"),
                json!(true),
                json!(3),
                json!("6.0.0")
            ],
            [
                json!("photo_title"),
                json!("A cup"),
                json!("pair-digest"),
                json!("en"),
                json!(true),
                json!(3),
                json!("6.0.0")
            ]
        ]
    );
    jobs.apply(&resumed.job_id, resumed.generation, &Event::Finish)
        .unwrap();
    let finished = jobs.job(&resumed.job_id).unwrap().unwrap();
    assert_eq!(
        (
            finished.calls.used,
            finished.calls.described,
            finished.calls.waiting_analysis
        ),
        (1, 1, 1)
    );

    jobs.add(&request(
        "pair-replacement",
        "pair@example.invalid",
        Path::new("/synthetic"),
    ))
    .unwrap();
    let replacement = jobs.claim().unwrap().unwrap().claim();
    jobs.fixture_plan_photos(
        &replacement,
        &[json!({
            "source": "pair-source", "digest": "replacement-digest", "position": 4,
        })],
    )
    .unwrap();
    let leases = jobs.lease(&replacement, 2).unwrap();
    assert_eq!(leases.len(), 1);
    let later = jobs.reserve(&leases[0], true, 5).unwrap().unwrap();
    jobs.apply(&replacement.job_id, replacement.generation, &Event::Cancel)
        .unwrap();
    assert_eq!(
        jobs.settle(&later.id, Some("Late result")).unwrap().result,
        None
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia {id: 'pair-item'}) RETURN m.described_input, COUNT {
            (m)<-[:AGR_TEXT_OF]-(:AGRGeneratedText)
        }"
        ),
        [[json!("pair-digest"), json!(2)]],
    );
    assert_eq!(
        fixture.query(
            "MATCH (a:AGRAttempt {job_id: 'pair-replacement'})
            RETURN count(a.result), count(a)"
        ),
        [[json!(0), json!(1)]],
    );

    // Another verified observation can restore the original bytes while a
    // replacement is in flight. The current pair then satisfies the new job.
    let start = |id| {
        jobs.add(&request(
            id,
            "pair@example.invalid",
            Path::new("/synthetic"),
        ))
        .unwrap();
        jobs.claim().unwrap().unwrap().claim()
    };
    let stale = start("pair-stale");
    jobs.fixture_plan_photos(
        &stale,
        &[json!({"source": "pair-source", "digest": "replacement-digest", "position": 4})],
    )
    .unwrap();
    let leases = jobs.lease(&stale, 2).unwrap();
    assert_eq!(leases.len(), 1);
    let dispatched = jobs.reserve(&leases[0], true, 5).unwrap().unwrap();
    let observation = library.fixture_claim("pair-original-observed");
    jobs.fixture_plan_photos(&observation, photos).unwrap();
    assert!(jobs.lease(&observation, 2).unwrap().is_empty());
    assert_eq!(
        jobs.settle(&dispatched.id, Some("Superseded result"))
            .unwrap()
            .result,
        None
    );
    assert!(jobs.publish(&leases[0], &dispatched.id).unwrap());
    assert!(!jobs.pending_photos(&stale).unwrap());
    assert_eq!(jobs.job(&stale.job_id).unwrap().unwrap().calls.used, 1);
    jobs.apply(&stale.job_id, stale.generation, &Event::Finish)
        .unwrap();
    jobs.apply(&observation.job_id, observation.generation, &Event::Finish)
        .unwrap();

    fixture.query(
        "MATCH (m:AGRMedia {id: 'pair-item'}) SET m.analyzed_description_id = m.current_description_id",
    );
    let analyzed = jobs.job(&resumed.job_id).unwrap().unwrap();
    assert_eq!(
        (analyzed.calls.described, analyzed.calls.waiting_analysis),
        (1, 0)
    );

    // A library from before the combined request: a staged description waits
    // for its separate title task. App start removes the title task and sends
    // the photo again.
    fixture.query(
        "CREATE (:AGRTask {key: 'legacy|pair-item|photo_title', job_id: 'legacy', item: 'pair-item',
            category: 'photo_title', state: 'ready', attempts: 1, photo_revision: 'pair-digest'}),
         (:AGRAttempt {id: 'legacy|pair-item|photo_title#1', task: 'legacy|pair-item|photo_title',
            job_id: 'legacy', settled: 'used', result: 'title'}),
         (:AGRTask {key: 'legacy|pair-item|photo_description', job_id: 'legacy', item: 'pair-item',
            category: 'photo_description', state: 'done', attempts: 1, photo_revision: 'pair-digest',
            photo_stage: 'legacy|pair-item|photo_description#1'}),
         (:AGRAttempt {id: 'legacy|pair-item|photo_description#1',
            task: 'legacy|pair-item|photo_description', job_id: 'legacy', settled: 'used',
            result: 'description'}),
         (:AGRAttempt {id: 'legacy|pair-item|photo_description#0',
            task: 'legacy|pair-item|photo_description', job_id: 'legacy', settled: 'used',
            result: '{\"text\":\"description only\"}'})",
    );
    for _ in 0..2 {
        jobs.recover(true).unwrap();
        assert_eq!(
            fixture.query(
                "MATCH (t:AGRTask {job_id: 'legacy'}) RETURN t.category, t.state, t.photo_stage"
            ),
            [[json!("photo_description"), json!("ready"), json!(null)]]
        );
        assert_eq!(
            fixture.query(
                "MATCH (a:AGRAttempt {job_id: 'legacy'}) RETURN a.id, a.settled, a.result ORDER BY a.id"
            ),
            [
                [json!("legacy|pair-item|photo_description#0"), json!("used"), json!(null)],
                [json!("legacy|pair-item|photo_description#1"), json!("used"), json!(null)],
                [json!("legacy|pair-item|photo_title#1"), json!("used"), json!(null)],
            ]
        );
    }
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified Ollama Local image inference"]
fn disposable_neo4j_describes_original_takeout_with_ollama() {
    original_source_jobs(None, true, ai::Kind::Ollama);
}

#[test]
#[ignore = "requires disposable Neo4j and a qualified loopback Ollama"]
fn disposable_neo4j_checks_ollama_photo_input() {
    original_source_jobs(None, false, ai::Kind::Ollama);
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified oMLX Local image inference"]
fn disposable_neo4j_describes_original_takeout_with_omlx() {
    original_source_jobs(None, true, ai::Kind::Omlx);
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified oMLX Local image inference"]
fn disposable_neo4j_checks_omlx_webp_input() {
    original_source_jobs(None, false, ai::Kind::Omlx);
}

#[test]
#[ignore = "requires a disposable Neo4j library"]
fn disposable_neo4j_describes_original_sources() {
    let provider =
        |call: &Call| {
            if let Call::Analysis {
                prompt, signature, ..
            } = call
            {
                assert!(prompt.contains("A bottle labeled 茶 (cha)."));
                assert!(prompt.contains("2026-05-04"));
                assert!(!prompt.contains("synthetic private caption"));
                let reply = json!({"claims": [{
                    "predicate": "captured_on", "type": "date", "value": "2026-05-04",
                    "evidence": [{"input": 2, "quote": "2026-05-04"}]
                }]});
                return Reply::Answer(json!({
                "signature": signature, "reply": reply.to_string(), "model": "fixture-analysis"
            }).to_string());
            }
            let Call::Photo {
                profile,
                bytes,
                media_type,
                dimensions,
                metadata,
                ..
            } = call
            else {
                panic!("expected original photo");
            };
            if metadata.format.as_deref() == Some("public.heic") {
                assert_eq!(*media_type, "image/webp");
                assert_eq!(&bytes[8..12], b"WEBP");
            }
            match profile.kind {
                ai::Kind::Ollama => {}
                ai::Kind::Codex => {
                    assert_eq!(profile.model, profile.task.id());
                    assert_eq!(profile.effort, Some(ai::Effort::Low));
                }
                _ => panic!("unexpected photo backend"),
            }
            if *dimensions == [1, 1] {
                return Reply::Failed { retry: false };
            }
            // Each photo's first call fails once and its retry succeeds, so a
            // limit of one call stops between them, as the title call once did.
            static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            if CALLS
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                .is_multiple_of(2)
            {
                return Reply::Failed { retry: true };
            }
            Reply::Answer(
                json!({
                    "title": "Tea", "description": "A bottle labeled 茶 (cha).",
                    "language": "en", "mime": media_type,
                    "width": dimensions[0], "height": dimensions[1],
                    "original_format": metadata.format,
                    "original_capture_date": metadata.capture_date,
                    "original_capture_local_time": metadata.capture_local_time,
                })
                .to_string(),
            )
        };
    original_source_jobs(Some(provider), false, ai::Kind::Ollama);
}

fn original_source_jobs(provider: Option<fn(&Call) -> Reply>, check_labels: bool, kind: ai::Kind) {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let export = inputs.0.join("originals");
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
        export
            .join(ENGLISH)
            .join("original.heic.supplemental-metadata.json"),
        sidecar(
            "original.heic",
            1_700_000_000,
            r#","description":"synthetic private caption""#,
        ),
    )
    .unwrap();
    fs::write(
        export.join("account.yaml"),
        "account: photos@example.invalid\n",
    )
    .unwrap();
    let live = provider.is_none();
    if check_labels {
        for name in ["readable-brand.jpg", "blurred-brand.jpg"] {
            fs::copy(
                Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures")).join(name),
                export.join(ENGLISH).join(name),
            )
            .unwrap();
        }
    }
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("synthetic-local".into(), kind);
    backend.alias = format!("fixture-{}", kind.code());
    backend.think = check_labels;
    let (endpoint_variable, default_endpoint) = match kind {
        ai::Kind::Omlx => ("AGR_FIXTURE_OMLX_ENDPOINT", "http://127.0.0.1:8196"),
        _ => ("AGR_FIXTURE_OLLAMA_ENDPOINT", "http://127.0.0.1:8186"),
    };
    backend.endpoint =
        std::env::var(endpoint_variable).unwrap_or_else(|_| default_endpoint.to_owned());
    if live
        && kind == ai::Kind::Ollama
        && let Ok(alternate) = std::env::var("AGR_FIXTURE_UNQUALIFIED_OLLAMA_ENDPOINT")
    {
        backend.endpoint = alternate;
    }
    preferences.put_backend(backend.clone());
    if live {
        preferences.assign(Task::PhotoDescription, &backend.id);
        let model_variable = match kind {
            ai::Kind::Omlx => "AGR_FIXTURE_OMLX_MODEL",
            _ => "AGR_FIXTURE_OLLAMA_MODEL",
        };
        let default_model = match kind {
            ai::Kind::Omlx => "Qwen4-35B-A3B-oQ6e-mtp",
            _ => "qwen3.6:35b-a3b",
        };
        let model = std::env::var(model_variable).unwrap_or_else(|_| default_model.to_owned());
        preferences.set_model(Task::PhotoDescription, &model, None);
    } else {
        let mut codex = ai::Backend::new("fixture-codex".into(), ai::Kind::Codex);
        codex.alias = "fixture-codex".into();
        preferences.put_backend(codex);
        preferences.assign(Task::BuildTriples, "fixture-codex");
        preferences.set_model(Task::BuildTriples, "fixture-analysis", None);
        let task = Task::PhotoDescription;
        preferences.assign(task, "fixture-codex");
        preferences.set_model(task, task.id(), None);
        preferences.set_effort(task, ai::Effort::Low);
    }
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    assert_eq!(agr_ai::preferences::load(&prefs).0, preferences);
    let library = fixture.open("app").unwrap();
    let ai = Some(match provider {
        Some(provider) => agr_ai::execution::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            provider,
        ),
        None => agr_ai::execution::Service::new(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            Default::default(),
        )
        .unwrap(),
    });
    let services = crate::tests::services(library, ai);
    let queue = open(&services, true);
    let mut job = request("original-photos", "photos@example.invalid", &export);
    if !live {
        job.limit = 1;
    }
    queue.start(&job).unwrap();
    queue.run_next().unwrap();
    if !live {
        let stopped = queue.store().job(&job.id).unwrap().unwrap();
        assert_eq!(
            (stopped.state, stopped.reason),
            (State::Stopped, Some(Reason::CallLimit))
        );
        assert_eq!((stopped.calls.used, stopped.calls.described), (1, 0));
        // Changing the saved assignment must leave the waiting category on
        // the model and effort frozen when the import started.
        let mut changed = preferences.clone();
        changed.set_model(Task::PhotoDescription, "changed-in-settings", None);
        changed.set_effort(Task::PhotoDescription, ai::Effort::High);
        agr_ai::preferences::save(&prefs, &changed, agr_ai::preferences::FileState::Ready).unwrap();
        queue.limit(&job.id, stopped.generation, 2).unwrap();
        queue.resume(&job.id, stopped.generation).unwrap();
        queue.run_next().unwrap();
        agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready)
            .unwrap();
    }
    let settled = queue.store().job(&job.id).unwrap().unwrap();
    assert_eq!((settled.state, settled.reason), (State::Done, None));
    assert_eq!(
        (
            settled.calls.described,
            settled.calls.used,
            settled.calls.waiting_analysis
        ),
        match (live, check_labels) {
            (true, true) => (3, 0, 3),
            (true, false) => (1, 0, 1),
            (false, _) => (1, 2, 1),
        }
    );
    let out = fixture.query(
        "MATCH (g:AGRGeneratedText)-[:AGR_TEXT_OF]->(m:AGRMedia)
        WHERE m.filename = 'original.heic'
        RETURN g.kind, g.mime, g.source_digest = m.digest, g.width = m.width, g.height = m.height,
            size(g.text) > 0, g.original_format, g.original_capture_date, g.original_capture_local_time
        ORDER BY g.kind",
    );
    // One request writes both texts.
    let mime = match (live, kind) {
        (true, ai::Kind::Ollama) => {
            let mime = out[0][1].as_str().unwrap();
            assert!(matches!(mime, "image/png" | "image/webp"));
            mime
        }
        _ => "image/webp",
    };
    assert_eq!(
        out,
        [
            [
                json!("photo_description"),
                json!(mime),
                json!(true),
                json!(true),
                json!(true),
                json!(true),
                json!("public.heic"),
                json!("2026-05-04"),
                json!("2026-05-04T12:00:00")
            ],
            [
                json!("photo_title"),
                json!(mime),
                json!(true),
                json!(true),
                json!(true),
                json!(true),
                json!("public.heic"),
                json!("2026-05-04"),
                json!("2026-05-04T12:00:00")
            ],
        ]
    );
    if check_labels {
        let descriptions = fixture.query(
            "MATCH (g:AGRGeneratedText {kind: 'photo_description'})-[:AGR_TEXT_OF]->(m:AGRMedia)
             WHERE m.filename IN ['readable-brand.jpg', 'blurred-brand.jpg']
             RETURN g.text ORDER BY m.filename",
        );
        let [blurred, readable] = descriptions.as_slice() else {
            panic!("expected a saved description for each label: {descriptions:?}");
        };
        let readable = readable[0].as_str().unwrap();
        let blurred = blurred[0].as_str().unwrap();
        let has_romanization = |text: &str| {
            text.to_ascii_lowercase()
                .split_whitespace()
                .collect::<String>()
                .replace(['\'', '’'], "")
                .contains("haier")
        };
        assert!(
            readable.contains("海尔") && has_romanization(readable),
            "the readable label must keep its source characters and romanization"
        );
        assert!(
            !blurred
                .chars()
                .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
                && !has_romanization(blurred),
            "the blurred label must omit guessed text"
        );
    } else if !live {
        let store = queue.store();
        let analysis = store
            .analysis_request(None, false, "prepared-photo-analysis".into(), 1)
            .unwrap();
        queue.start(&analysis).unwrap();
        queue.run_next().unwrap();
        let analyzed = super::job(&queue, "prepared-photo-analysis");
        assert_eq!(analyzed.state, State::Done);
        let progress = analyzed.analysis.unwrap();
        assert_eq!(
            (progress.total, progress.succeeded, progress.triples),
            (1, 1, 1)
        );

        verify_described_update(&fixture, &services);
        let mixed = inputs.0.join("mixed");
        fs::create_dir_all(mixed.join(ENGLISH)).unwrap();
        fs::copy(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tests/fixtures/pixel.webp"
            ),
            mixed.join(ENGLISH).join("failed.webp"),
        )
        .unwrap();
        fs::write(mixed.join(ENGLISH).join("described.jpg"), jpeg(987654)).unwrap();
        fs::write(
            mixed.join("account.yaml"),
            "account: photos@example.invalid\n",
        )
        .unwrap();
        let mixed_job = request("original-with-failure", "photos@example.invalid", &mixed);
        queue.start(&mixed_job).unwrap();
        queue.run_next().unwrap();
        let result = queue.store().job(&mixed_job.id).unwrap().unwrap();
        assert_eq!(
            (result.state, result.calls.described, result.calls.failed),
            (State::Done, 1, 1)
        );
        assert_eq!(
            fixture.query(
                "MATCH (session:AGRImport {request_id: 'original-with-failure'}),
                       (i:AGRIssue {import_id: session.id, code: 'photo_description_failed'})
                 RETURN count(i)"
            ),
            [[json!(1)]]
        );

        // Of a described photo, a new one and its copy, one still needs text.
        let again = inputs.0.join("again");
        fs::create_dir_all(again.join(ENGLISH)).unwrap();
        for (name, seed) in [("new.jpg", 55), ("new-copy.jpg", 55), ("old.jpg", 987654)] {
            fs::write(again.join(ENGLISH).join(name), jpeg(seed)).unwrap();
        }
        fs::write(
            again.join("account.yaml"),
            "account: photos@example.invalid\n",
        )
        .unwrap();
        let again = request("original-again", "photos@example.invalid", &again);
        queue.start(&again).unwrap();
        queue.run_next().unwrap();
        let result = queue.store().job(&again.id).unwrap().unwrap();
        assert_eq!((result.state, result.calls.described), (State::Done, 1));
        let left = || services.library.import_effort(&again.id).unwrap().2;
        assert_eq!(left(), Some(0));
        fixture.query("MATCH (i:AGRImport {request_id: 'original-again'}) SET i.cursor = 0");
        assert_eq!(left(), Some(1));
    }
}

fn verify_described_update(fixture: &FixtureLibrary, services: &Services) {
    let library = &services.library;
    use agr_domain::{
        update::{self, Playback, VerifiedItem},
        viewer::Kind,
    };
    use std::sync::atomic::Ordering;
    let account =
        fixture.query("MATCH (a:AGRAccount {address: 'photos@example.invalid'}) RETURN a.id");
    let account = account[0][0].as_str().unwrap().to_owned();
    let item = VerifiedItem {
        account_id: account.clone(),
        item_id: "test-original".into(),
        document: 1,
        route: 1,
        kind: Some(Kind::Photo),
    };
    let request = Request {
        id: "original-update".into(),
        account: Account::new("photos@example.invalid").unwrap(),
        payload: Payload::Update {
            account_id: account,
            start_item: item.item_id.clone(),
            follow_up: None,
        },
        limit: 1,
    };
    let store = Jobs(library.clone());
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    let viewer = PhotoViewer {
        item,
        original: include_bytes!("../../../../../tests/fixtures/offset.jpg"),
        downloads: Default::default(),
        advances: Default::default(),
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
        crate::describe::describe_slide(services, &viewer, request, item, original)
    };
    let run = |job: &Job| {
        update::run_foreground_describing(
            &crate::tests::writer(library),
            &viewer,
            job,
            &Playback::default(),
            Duration::ZERO,
            Some(&describe),
            |_| {},
        )
    };
    assert_eq!(run(&job), jobs::Outcome::CallLimit);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 0);
    assert_eq!(viewer.downloads.load(Ordering::SeqCst), 1);
    store.interrupt_update(&job, Reason::CallLimit).unwrap();
    let stopped = store.job(&job.id).unwrap().unwrap();
    assert_eq!((stopped.calls.used, stopped.calls.described), (1, 0));
    store
        .apply(&job.id, stopped.generation, &Event::Limit(2))
        .unwrap();
    let (resumed, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    assert_eq!(run(&resumed), jobs::Outcome::Finished);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 1);
    assert_eq!(viewer.downloads.load(Ordering::SeqCst), 2);
    let job = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        (
            job.state,
            job.calls.used,
            job.calls.described,
            job.calls.waiting_analysis
        ),
        (State::Done, 2, 1, 1)
    );
    let out = fixture.query(
        "MATCH (g:AGRGeneratedText {job_id:'original-update'})-[:AGR_TEXT_OF]->(m)
        MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m)
        RETURN g.source_digest = s.stored_photo_digest, g.width, g.height ORDER BY g.id",
    );
    assert_eq!(
        out,
        [
            [json!(true), json!(32), json!(64)],
            [json!(true), json!(32), json!(64)]
        ]
    );

    let viewer = PhotoViewer {
        original: include_bytes!("../../../../../tests/fixtures/readable-brand.jpg"),
        ..viewer
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
        crate::describe::describe_slide(services, &viewer, request, item, original)
    };
    for (id, used, described) in [
        ("original-legacy-update", 2, 1),
        ("already-described-update", 0, 0),
    ] {
        store
            .add(&Request {
                id: id.into(),
                limit: 2,
                ..request.clone()
            })
            .unwrap();
        let legacy = store.claim().unwrap().unwrap();
        assert_eq!(legacy.id, id);
        assert_eq!(
            update::run_describing(
                &crate::tests::writer(library),
                &viewer,
                &legacy,
                &Default::default(),
                Some(&describe),
                |_| {}
            ),
            jobs::Outcome::Finished
        );
        let legacy = store.job(id).unwrap().unwrap();
        assert_eq!(
            (legacy.state, legacy.calls.used, legacy.calls.described),
            (State::Done, used, described)
        );
        assert_eq!(legacy.checkpoint.unwrap().matched, 1);
    }
    assert_eq!(
        store.job(&job.id).unwrap().unwrap().calls.waiting_analysis,
        1
    );
    verify_changed_download(fixture, services, request, viewer);
}

fn verify_changed_download(
    fixture: &FixtureLibrary,
    services: &Services,
    mut request: Request,
    mut viewer: PhotoViewer,
) {
    use agr_domain::update::{self, Playback, VerifiedItem};

    let library = &services.library;
    let store = Jobs(library.clone());
    let run = |job: &Job, viewer: &PhotoViewer| {
        let describe =
            |request: &update::Request<'_>, item: &VerifiedItem, original: Option<&[u8]>| {
                crate::describe::describe_slide(services, viewer, request, item, original)
            };
        update::run_foreground_describing(
            &crate::tests::writer(library),
            viewer,
            job,
            &Playback::default(),
            Duration::ZERO,
            Some(&describe),
            |_| {},
        )
    };
    let current_pair = || {
        fixture.query(
            "MATCH (g:AGRGeneratedText {job_id: 'original-legacy-update'})-[:AGR_TEXT_OF]->(m)
         WHERE m.current_description_id = g.id RETURN m.current_title_id, g.id",
        )
    };
    let published = current_pair();
    assert_eq!(published.len(), 1);
    request.id = "unreadable-download".into();
    viewer.original = b"Unreadable stored photo";
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&job, &viewer), jobs::Outcome::Finished);
    let unreadable = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        (
            unreadable.calls.used,
            unreadable.calls.described,
            unreadable.calls.failed
        ),
        (0, 0, 1)
    );
    assert_eq!(current_pair(), published);
    assert_eq!(
        fixture.query(
            "MATCH (i:AGRIssue {import_id: 'unreadable-download'}) RETURN i.code ORDER BY i.code"
        ),
        [
            [json!("item_unreadable")],
            [json!("photo_description_failed")]
        ]
    );

    request.id = "changed-download".into();
    request.limit = 1;
    viewer.original = include_bytes!("../../../../../tests/fixtures/offset.jpg");
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&job, &viewer), jobs::Outcome::CallLimit);
    store.interrupt_update(&job, Reason::CallLimit).unwrap();
    let stopped = store.job(&job.id).unwrap().unwrap();
    store
        .apply(&job.id, stopped.generation, &Event::Limit(2))
        .unwrap();
    let (resumed, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    viewer.original = include_bytes!("../../../../../tests/fixtures/blurred-brand.jpg");
    assert_eq!(run(&resumed, &viewer), jobs::Outcome::Finished);
    let failed = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        (
            failed.calls.used,
            failed.calls.described,
            failed.calls.failed
        ),
        (1, 0, 1)
    );
    assert_eq!(current_pair(), published);
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue {import_id: 'changed-download', code: 'photo_description_failed'}) RETURN count(i)"),
        [[json!(1)]]
    );

    request.id = "retry-changed-download".into();
    request.limit = 2;
    let (retry, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&retry, &viewer), jobs::Outcome::Finished);
    assert_eq!(store.job(&retry.id).unwrap().unwrap().calls.described, 1);
    assert!(current_pair().is_empty());

    fixture.query(
        "MATCH (:AGRGeneratedText {job_id: 'retry-changed-download', kind: 'photo_description'})
                 -[:AGR_TEXT_OF]->(m:AGRMedia)
         REMOVE m.current_title_id, m.current_description_id, m.described_input
         CREATE (m)-[:AGRFixtureFact {predicate: 'taken_in'}]->(:AGRFixturePlace {name: 'Seoul'})",
    );
    request.id = "matched-without-text".into();
    let (matched, _) = store.begin_update(request, None, 1).unwrap();
    assert_eq!(run(&matched, &viewer), jobs::Outcome::Finished);
    let matched = store.job(&matched.id).unwrap().unwrap();
    assert_eq!(
        (matched.checkpoint.unwrap().matched, matched.calls.described),
        (1, 1)
    );
    assert_eq!(
        fixture.query(
            "MATCH (g:AGRGeneratedText {job_id: 'matched-without-text', kind: 'photo_description'})
                     -[:AGR_TEXT_OF]->(m:AGRMedia)-[fact:AGRFixtureFact]->(place:AGRFixturePlace)
             WHERE m.current_description_id = g.id
             RETURN fact.predicate, place.name"
        ),
        [[json!("taken_in"), json!("Seoul")]]
    );
}
