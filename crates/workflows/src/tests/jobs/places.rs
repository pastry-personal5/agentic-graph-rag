use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos"]
fn disposable_neo4j_resumes_capture_place() {
    use jobs::PlaceBlock;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let root = inputs.0.join("photos");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "gps.jpg",
        include_bytes!("../../../../../tests/fixtures/offset.jpg").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "no-gps.heic",
        include_bytes!("../../../../../tests/fixtures/local.heic").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "gps-zero.heic",
        include_bytes!("../../../../../tests/fixtures/gps-zero.heic").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "no-gps.jpg",
        include_bytes!("../../../../../tests/fixtures/no-gps.jpg").to_vec(),
    );
    let invalid_gps = agr_platform::testing::invalid_gps_jpeg();
    pair(&mut files, ENGLISH, "invalid-gps.jpg", invalid_gps);
    write_folder(&root, &files);
    fs::write(
        root.join(ENGLISH)
            .join("gps.jpg.supplemental-metadata.json"),
        sidecar(
            "gps.jpg",
            1_700_000_000,
            r#", "geoDataExif": {"latitude": 70.0, "longitude": 20.0}"#,
        ),
    )
    .unwrap();
    fs::write(
        root.join("account.yaml"),
        "account: places@example.invalid\n",
    )
    .unwrap();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Codex);
    backend.alias = "fixture-describe".into();
    preferences.put_backend(backend);
    let task = Task::PhotoDescription;
    preferences.assign(task, "fixture-place");
    preferences.set_model(task, task.id(), None);
    preferences.set_effort(task, ai::Effort::Low);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    assert_eq!(agr_ai::preferences::load(&prefs).0, preferences);

    static REQUESTS: AtomicUsize = AtomicUsize::new(0);
    static BLOCK_NEXT: AtomicBool = AtomicBool::new(false);
    static REMOVE_DURING: AtomicBool = AtomicBool::new(false);
    let open_library = || {
        let mut library = fixture.open("app").unwrap();
        let ai = Some(agr_ai::execution::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            |_| {
                Reply::Answer(
                    json!({"title":"Photo","description":"A synthetic photo."}).to_string(),
                )
            },
        ));
        library.places = Some(Arc::new(agr_places::Service::scripted(
            prefs.clone(),
            |url| {
                assert!(url.contains("lat=-33.5&lon=126.5") || url.contains("lat=0&lon=0"));
                let attempt = REQUESTS.fetch_add(1, Ordering::SeqCst);
                if attempt == 1 {
                    FAULT.set(Some(Fault::CommitReplyLost));
                } else if attempt == 2 {
                    FAULT.set(Some(Fault::BeforeCommit));
                }
                if attempt < 3 || BLOCK_NEXT.load(Ordering::SeqCst) {
                    return Err(PlaceBlock::Rejected);
                }
                if url.contains("lat=0&lon=0") {
                    return Ok(br#"{"results":[]}"#.to_vec());
                }
                if REMOVE_DURING.swap(false, Ordering::SeqCst) {
                    use agr_domain::removal::{RemovalStore, Remove};
                    let fixture = FixtureLibrary::new();
                    let rows = fixture.query(&format!("MATCH (m:AGRMedia {{photo_input:'{}'}}),(l:AGRLibrary) RETURN m.id,l.revision", Digest::of(OFFSET_JPEG)));
                    let library = fixture.open("app").unwrap();
                    library
                        .remove(&Remove {
                            command_id: "remove-during-place-request".into(),
                            library_id: library.library_id.clone(),
                            media_id: rows[0][0].as_str().unwrap().into(),
                            revision: rows[0][1].as_u64().unwrap(),
                        })
                        .unwrap();
                }
                Ok(r#"{"results":[{"city":"Fixture locality","country":"Fixture country","result_type":"city","datasource":{"attribution":"© OpenStreetMap contributors"}}]}"#.as_bytes().to_vec())
            },
        )));
        crate::tests::services(library, ai)
    };

    let services = open_library();
    let library = services.library.clone();
    let queue = open(&services, true);
    let request = request("capture-place-fixture", "places@example.invalid", &root);
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &request.id);
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    assert_eq!(stopped.calls.described, 5);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 1);
    let titles =
        fixture.query("MATCH (m:AGRMedia) RETURN m.id,m.current_description_id ORDER BY m.id");
    assert!(
        titles.iter().all(|row| row[1].is_string()),
        "job: {stopped:?}; text tasks: {:?}",
        fixture.query("MATCH (t:AGRTask) RETURN t.category,t.state,t.wait,t.attempts")
    );

    drop(queue);
    drop(library);

    let services = open_library();
    let library = services.library.clone();
    let queue = open(&services, true);
    queue.resume(&request.id, stopped.generation).unwrap();
    queue.run_next().unwrap();
    let blocked_again = job(&queue, &request.id);
    assert_eq!(blocked_again.state, State::Stopped);
    assert_eq!(blocked_again.reason, stopped.reason);
    assert_eq!(blocked_again.progress, stopped.progress);
    assert_eq!(blocked_again.calls.used, stopped.calls.used);
    queue.resume(&request.id, blocked_again.generation).unwrap();
    assert_eq!(queue.run_next(), Err(StoreError::Unavailable));
    drop(queue);
    drop(library);
    let services = open_library();
    let library = services.library.clone();
    let queue = open(&services, true);
    let recovered = job(&queue, &request.id);
    assert_eq!(recovered.state, State::Stopped);
    assert_eq!(recovered.reason, stopped.reason);
    assert_eq!(recovered.calls.used, stopped.calls.used);
    assert_eq!(recovered.progress, stopped.progress);
    queue.resume(&request.id, recovered.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, &request.id);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.calls.used, stopped.calls.used);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN m.id,m.current_description_id ORDER BY m.id"),
        titles
    );
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL RETURN m.capture_place"),
        [[json!("Fixture locality, Fixture country")]]
    );
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
    assert_eq!(fixture.query("MATCH (m:AGRMedia) WHERE m.capture_place IS NULL AND m.capture_place_lookup_ms IS NOT NULL RETURN count(m)"), [[json!(1)]]);
    assert_eq!(fixture.query("MATCH (m:AGRMedia) WHERE m.capture_place_revision=m.photo_input AND m.capture_place_lookup_ms IS NULL RETURN count(m)"), [[json!(3)]]);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 5);

    let revisit = Request {
        id: "capture-place-revisit".into(),
        ..request.clone()
    };
    queue.start(&revisit).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &revisit.id).state, State::Done);
    assert_eq!(job(&queue, &revisit.id).calls.used, 0);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 5);
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN m.id,m.current_description_id ORDER BY m.id"),
        titles
    );

    use agr_domain::removal::{AllowReimport, RemovalStore, Remove};
    let rows = fixture.query("MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL MATCH (l:AGRLibrary) RETURN m.id,m.capture_place_cache,l.revision");
    let row = &rows[0];
    let key = row[1].as_str().unwrap();
    let cache =
        rusqlite::Connection::open(library.browse_assets().join("capture-places-v1.sqlite3"))
            .unwrap();
    let cached = || {
        cache
            .query_row("SELECT count(*) FROM exact WHERE key=?1", [key], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    assert_eq!(cached(), 1);
    let (label, expires, accessed) = cache
        .query_row(
            "SELECT result,until,accessed FROM exact WHERE key=?1",
            [key],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .unwrap();
    cache
        .execute("DELETE FROM exact WHERE key=?1", [key])
        .unwrap();
    let agr_domain::browse::Located::Found(details) = fixture
        .browse(1)
        .details(None, row[0].as_str().unwrap())
        .unwrap()
    else {
        panic!("published place remains in Browse after cache eviction")
    };
    assert_eq!(
        details.capture_place.as_deref(),
        Some("Fixture locality, Fixture country")
    );
    assert_eq!(
        details.capture_place_attribution.as_deref(),
        Some("© OpenStreetMap contributors")
    );
    assert_eq!(details.description.as_deref(), Some("A synthetic photo."));
    cache
        .execute(
            "INSERT INTO exact VALUES(?1,?2,?3,?4)",
            rusqlite::params![key, label, expires, accessed],
        )
        .unwrap();
    let removed = library
        .remove(&Remove {
            command_id: "remove-resolved-place".into(),
            library_id: library.library_id.clone(),
            media_id: row[0].as_str().unwrap().into(),
            revision: row[2].as_u64().unwrap(),
        })
        .unwrap();
    assert_eq!(cached(), 0);
    assert_eq!(
        fixture.query("MATCH (d:AGRPlaceCacheRemoval) RETURN count(d)"),
        [[json!(0)]]
    );
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-resolved-place".into(),
            library_id: library.library_id.clone(),
            group_id: removed.group_id,
        })
        .unwrap();
    BLOCK_NEXT.store(true, Ordering::SeqCst);
    let canceled = Request {
        id: "capture-place-canceled".into(),
        ..request.clone()
    };
    queue.start(&canceled).unwrap();
    queue.run_next().unwrap();
    let blocked = job(&queue, &canceled.id);
    assert_eq!(blocked.state, State::Stopped);
    let reader = fixture.browse(1);
    let before = reader.consistent(|db| db.status_coverage()).unwrap();
    assert!(before.value.unique.pending_place > 0);
    queue.cancel(&canceled.id, blocked.generation).unwrap();
    assert_eq!(job(&queue, &canceled.id).state, State::Canceled);
    let after = reader.consistent(|db| db.status_coverage()).unwrap();
    assert!(after.observed > before.observed);
    assert_eq!(after.value.unique.total, before.value.unique.total);
    assert_eq!(after.value.unique.pending_place, 0);
    assert_eq!(
        after.value.unique.skipped_place,
        before.value.unique.skipped_place
    );
    assert!(after.value.unique.unknown_place > before.value.unique.unknown_place);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.current_description_id IS NOT NULL RETURN count(m)"),
        [[json!(5)]]
    );
    BLOCK_NEXT.store(false, Ordering::SeqCst);
    REMOVE_DURING.store(true, Ordering::SeqCst);
    let retired = Request {
        id: "capture-place-removed-during-request".into(),
        ..request
    };
    queue.start(&retired).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &retired.id).state, State::Done);
    assert_eq!(job(&queue, &retired.id).calls.used, 0);
    assert_eq!(cached(), 0);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos"]
fn disposable_neo4j_skips_import_capture_places() {
    use agr_domain::removal::{RemovalStore, Remove};
    use jobs::PlaceBlock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Codex);
    backend.alias = "fixture-describe".into();
    preferences.put_backend(backend);
    let task = Task::PhotoDescription;
    preferences.assign(task, "fixture-place");
    preferences.set_model(task, task.id(), None);
    preferences.set_effort(task, ai::Effort::Low);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();

    static REQUESTS: AtomicUsize = AtomicUsize::new(0);
    let gps_zero = include_bytes!("../../../../../tests/fixtures/gps-zero.heic").to_vec();
    let open_library = || {
        let mut library = fixture.open("app").unwrap();
        let ai = Some(agr_ai::execution::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            |_| {
                Reply::Answer(
                    json!({"title":"Photo","description":"A synthetic photo."}).to_string(),
                )
            },
        ));
        library.places = Some(Arc::new(agr_places::Service::scripted(
            prefs.clone(),
            |url| {
                let call = REQUESTS.fetch_add(1, Ordering::SeqCst);
                match call {
                    0 => {
                        assert!(url.contains("lat=-33.5&lon=126.5"));
                        Ok(
                            br#"{"results":[{"city":"Fixture locality","result_type":"city"}]}"#
                                .to_vec(),
                        )
                    }
                    1 | 2 => {
                        assert!(url.contains("lat=0&lon=0"));
                        Err(PlaceBlock::Rejected)
                    }
                    _ => panic!("unexpected Geoapify request"),
                }
            },
        )));
        crate::tests::services(library, ai)
    };
    let owner = "skip-place@example.invalid";
    let off_root = inputs.0.join("off");
    let mut off_files = vec![];
    pair(&mut off_files, ENGLISH, "off.heic", gps_zero.clone());
    write_folder(&off_root, &off_files);
    fs::write(off_root.join("account.yaml"), format!("account: {owner}\n")).unwrap();
    let off = Request {
        payload: Payload::Import {
            selection: selection(&off_root),
            reimport: false,
            look_up_capture_places: false,
            follow_up: None,
        },
        ..request("lookup-off", owner, &off_root)
    };
    let services = open_library();
    let library = services.library.clone();
    let queue = open(&services, true);
    queue.start(&off).unwrap();
    assert_eq!(
        queue.start(&request("lookup-off", owner, &off_root)),
        Err(StoreError::Rejected)
    );
    queue.run_next().unwrap();
    let done = job(&queue, &off.id);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.calls.described, 1);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 0);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );

    let skipped = fixture.browse(1).status_coverage().unwrap().unique;
    assert_eq!(skipped.skipped_place, 1);
    assert_eq!(skipped.described, 1);

    let root = inputs.0.join("blocked");
    let mut files = vec![];
    pair(&mut files, ENGLISH, "00.jpg", jpeg(100));
    pair(&mut files, ENGLISH, "01.heic", gps_zero);
    let no_gps = include_bytes!("../../../../../tests/fixtures/no-gps.jpg");
    for index in 2..MAX_BATCH_ENTRIES {
        pair(
            &mut files,
            ENGLISH,
            &format!("{index:02}.jpg"),
            no_gps.to_vec(),
        );
    }
    pair(&mut files, ENGLISH, "zz.jpg", jpeg(101));
    write_folder(&root, &files);
    fs::write(root.join("account.yaml"), format!("account: {owner}\n")).unwrap();
    let import = request("lookup-blocked", owner, &root);
    queue.start(&import).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &import.id);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    assert_eq!(stopped.progress.unwrap().cursor, MAX_BATCH_ENTRIES);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 2);
    let reader = fixture.browse(1);
    let blocked_revision = reader.revision().unwrap();
    let blocked = reader.status_coverage().unwrap().unique;
    assert_eq!(blocked.saved_place, 1);
    assert_eq!(blocked.pending_place, 1);
    assert_eq!(blocked.skipped_place, 0);
    let published = || {
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL
         RETURN m.id,m.capture_place,m.current_description_id",
        )
    };
    let before = published();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0][1], "Fixture locality");
    assert_eq!(
        queue.continue_without_capture_places(&import.id, stopped.generation - 1),
        Err(StoreError::Rejected)
    );
    FAULT.set(Some(Fault::CommitReplyLost));
    let resumed = queue
        .continue_without_capture_places(&import.id, stopped.generation)
        .unwrap();
    assert_eq!(resumed.state, State::Queued);
    assert_eq!(resumed.calls, stopped.calls);
    assert_eq!(
        queue.continue_without_capture_places(&import.id, stopped.generation),
        Err(StoreError::Rejected)
    );
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );
    let settled = reader.consistent(|db| db.status_coverage()).unwrap();
    assert_eq!(settled.started, settled.observed);
    assert!(settled.observed > blocked_revision);
    assert_eq!(settled.value.unique.total, blocked.total);
    assert_eq!(settled.value.unique.pending_place, 0);
    assert_eq!(settled.value.unique.skipped_place, 1);
    assert_eq!(settled.value.unique.saved_place, 1);
    drop(queue);
    drop(library);

    let services = open_library();
    let library = services.library.clone();
    let queue = open(&services, true);
    let recovered = job(&queue, &import.id);
    assert_eq!(recovered.state, State::Stopped);
    queue.resume(&import.id, recovered.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, &import.id);
    assert_eq!(done.state, State::Done);
    assert_eq!(done.progress.unwrap().cursor, MAX_BATCH_ENTRIES + 1);
    assert_eq!(done.calls.described, stopped.calls.described + 1);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 2);
    assert_eq!(published(), before);
    let resumed = fixture.browse(2).status_coverage().unwrap().unique;
    assert_eq!(resumed.total, settled.value.unique.total + 1);
    assert_eq!(resumed.saved_place, 1);
    assert_eq!(resumed.skipped_place, 2);
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );

    // If the blocked photo is removed while the job is stopped, the owner
    // can still skip the remaining lookups for the export.
    let removed = request("lookup-removed", owner, &off_root);
    queue.start(&removed).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &removed.id);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    let rows = fixture.query(
        "MATCH (l:AGRLibrary), (w:AGRPlaceWork {job_id:'lookup-removed'})
         MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN l.revision,m.id",
    );
    library
        .remove(&Remove {
            command_id: "remove-blocked-photo".into(),
            library_id: library.library_id.clone(),
            media_id: rows[0][1].as_str().unwrap().into(),
            revision: rows[0][0].as_u64().unwrap(),
        })
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork {job_id:'lookup-removed'}) RETURN count(w)"),
        [[json!(0)]]
    );
    queue
        .continue_without_capture_places(&removed.id, stopped.generation)
        .unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &removed.id).state, State::Done);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 3);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos"]
fn disposable_neo4j_resumes_update_capture_place() {
    use agr_domain::{
        jobs::PlaceBlock,
        update::{self, Playback, VerifiedItem},
        viewer::Kind,
    };
    use std::sync::atomic::{AtomicBool, Ordering};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let owner = "update-place@example.invalid";
    let root = export(&inputs.0, "seed-account", owner, 3..4);
    let library = Arc::new(fixture.open("app").unwrap());
    let queue = open(&library, true);
    queue
        .start(&request("update-place-import", owner, &root))
        .unwrap();
    queue.run_next().unwrap();
    drop(queue);
    drop(library);

    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Codex);
    backend.alias = "fixture-describe".into();
    preferences.put_backend(backend);
    let task = Task::PhotoDescription;
    preferences.assign(task, "fixture-place");
    preferences.set_model(task, task.id(), None);
    preferences.set_effort(task, ai::Effort::Low);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    assert_eq!(agr_ai::preferences::load(&prefs).0, preferences);

    static BLOCK: AtomicBool = AtomicBool::new(true);
    let mut library = fixture.open("app").unwrap();
    let ai = Some(agr_ai::execution::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |_| Reply::Answer(json!({"title":"Photo","description":"A synthetic photo."}).to_string()),
    ));
    library.places = Some(Arc::new(agr_places::Service::scripted(prefs, |url| {
        assert!(url.contains("lat=-33.5&lon=126.5") || url.contains("lat=0&lon=0"));
        if BLOCK.load(Ordering::SeqCst) {
            return Err(PlaceBlock::Rejected);
        }
        if url.contains("lat=0&lon=0") {
            return Ok(br#"{"results":[]}"#.to_vec());
        }
        Ok(br#"{"results":[{"state":"Fixture region","country":"Fixture country","result_type":"state"}]}"#.to_vec())
    })));
    let services = crate::tests::services(library, ai);
    let library = services.library.clone();
    let store = Jobs(library.clone());
    let response =
        fixture.query("MATCH (a:AGRAccount {address:'update-place@example.invalid'}) RETURN a.id");
    let account_id = response[0][0].as_str().unwrap().to_owned();
    let viewer = PhotoViewer {
        item: VerifiedItem {
            account_id: account_id.clone(),
            item_id: "capture-place-slide".into(),
            document: 1,
            route: 1,
            kind: Some(Kind::Photo),
        },
        original: OFFSET_JPEG,
        advances: Default::default(),
        downloads: Default::default(),
    };
    let request = Request {
        id: "update-place-foreground".into(),
        account: Account::new(owner).unwrap(),
        payload: Payload::Update {
            account_id,
            start_item: viewer.item.item_id.clone(),
            follow_up: None,
        },
        limit: 10,
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, bytes: Option<&[u8]>| {
        crate::describe::describe_slide(&services, &viewer, request, item, bytes)
    };
    let run = |job: &Job| {
        update::run_foreground_describing(
            &crate::tests::writer(&library),
            &viewer,
            job,
            &Playback::default(),
            Duration::ZERO,
            Some(&describe),
            |_| {},
        )
    };
    let (job, _) = store.begin_update(request.clone(), None, 1).unwrap();
    assert_eq!(run(&job), jobs::Outcome::Place(PlaceBlock::Rejected));
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 0);
    store
        .interrupt_update(&job, Reason::Place(PlaceBlock::Rejected))
        .unwrap();
    let stopped = store.job(&job.id).unwrap().unwrap();
    assert_eq!(
        stopped.checkpoint.as_ref().unwrap().anchor,
        viewer.item.item_id
    );
    assert_eq!(
        stopped.calls.described,
        1,
        "job: {stopped:?}; text tasks: {:?}",
        fixture.query("MATCH (t:AGRTask) RETURN t.category,t.state,t.wait,t.attempts")
    );
    let (retry, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    assert_eq!(run(&retry), jobs::Outcome::Place(PlaceBlock::Rejected));
    store.recover_updates(None).unwrap();
    let recovered = store.job(&job.id).unwrap().unwrap();
    assert_eq!(recovered.reason, stopped.reason);
    assert_eq!(recovered.checkpoint, stopped.checkpoint);
    assert_eq!(recovered.calls.used, stopped.calls.used);
    let merged = fixture.query("MATCH (w:AGRPlaceWork {job_id:'update-place-foreground'}),(m:AGRMedia {id:w.item}) RETURN m.id,m.digest,m.current_description_id");
    assert!(merged[0][1].is_null());
    fixture.query(
        "MATCH (w:AGRPlaceWork {job_id:'update-place-foreground'}),(m:AGRMedia {id:w.item})
        CREATE (keep:AGRMedia) SET keep=m{.*,id:'canonical-place',digest:w.revision,
            current_title_id:null,current_description_id:null,described_input:null}",
    );
    library
        .fixture_merge_viewer_media(merged[0][0].as_str().unwrap(), "canonical-place")
        .unwrap();
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork {job_id:'update-place-foreground'}) RETURN w.item"),
        [[json!("canonical-place")]]
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia {id:'canonical-place'}) RETURN m.current_description_id"),
        [[merged[0][2].clone()]]
    );
    let legacy = Request {
        id: "update-place-queued".into(),
        ..request.clone()
    };
    store.add(&legacy).unwrap();
    let queued = store.claim().unwrap().unwrap();
    let run_queued = |claim: &Job| {
        update::run_describing(
            &crate::tests::writer(&library),
            &viewer,
            claim,
            &Default::default(),
            Some(&describe),
            |_| {},
        )
    };
    assert_eq!(
        run_queued(&queued),
        jobs::Outcome::Place(PlaceBlock::Rejected)
    );
    let queued_stop = store
        .apply(
            &queued.id,
            queued.generation,
            &Event::Interrupt(Reason::Place(PlaceBlock::Rejected)),
        )
        .unwrap();
    assert_eq!(queued_stop.calls.used, 0);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 0);
    BLOCK.store(false, Ordering::SeqCst);
    let (resumed, _) = store
        .begin_update(request.clone(), Some(&job.id), 1)
        .unwrap();
    assert_eq!(run(&resumed), jobs::Outcome::Finished);
    assert_eq!(viewer.downloads.load(Ordering::SeqCst), 2);
    assert_eq!(viewer.advances.load(Ordering::SeqCst), 1);
    assert_eq!(
        store.job(&job.id).unwrap().unwrap().calls.used,
        stopped.calls.used
    );
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.capture_place IS NOT NULL RETURN m.capture_place"),
        [[json!("Fixture region, Fixture country")]]
    );
    let agr_domain::browse::Located::Found(details) =
        fixture.browse(1).details(None, "canonical-place").unwrap()
    else {
        panic!("broader place remains readable")
    };
    assert_eq!(
        details.capture_place.as_deref(),
        Some("Fixture region, Fixture country")
    );

    store
        .apply(&legacy.id, queued_stop.generation, &Event::Resume)
        .unwrap();
    let queued = store.claim().unwrap().unwrap();
    assert_eq!(run_queued(&queued), jobs::Outcome::Finished);
    assert_eq!(store.job(&legacy.id).unwrap().unwrap().calls.used, 0);

    let changed = PhotoViewer {
        item: viewer.item.clone(),
        original: include_bytes!("../../../../../tests/fixtures/gps-zero.heic"),
        downloads: Default::default(),
        advances: Default::default(),
    };
    let changed_request = Request {
        id: "update-place-changed-rendition".into(),
        ..legacy
    };
    store.add(&changed_request).unwrap();
    let claimed = store.claim().unwrap().unwrap();
    let describe_changed =
        |request: &update::Request<'_>, item: &VerifiedItem, bytes: Option<&[u8]>| {
            crate::describe::describe_slide(&services, &changed, request, item, bytes)
        };
    assert_eq!(
        update::run_describing(
            &crate::tests::writer(&library),
            &changed,
            &claimed,
            &Default::default(),
            Some(&describe_changed),
            |_| {}
        ),
        jobs::Outcome::Finished
    );
    assert_eq!(fixture.query("MATCH (m:AGRMedia {id:'canonical-place'}) RETURN m.capture_place,m.capture_place_revision"), [[json!(null),json!(Digest::of(changed.original).to_string())]]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic photos and videos"]
fn disposable_neo4j_resolves_sidecar_and_video_places() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    static URLS: Mutex<Vec<String>> = Mutex::new(vec![]);
    static BLOCK_VIDEO: AtomicBool = AtomicBool::new(true);
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let inputs = TempDirectory::new();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-place".into(), ai::Kind::Omlx);
    backend.alias = "fixture-places".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    for task in [Task::PhotoDescription, Task::VideoDescription] {
        preferences.assign(task, "fixture-place");
        preferences.set_model(task, "fixture-model", None);
    }
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    assert_eq!(agr_ai::preferences::load(&prefs).0, preferences);
    let services = || {
        let mut library = fixture.open("app").unwrap();
        let ai = Some(agr_ai::execution::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            |_| {
                Reply::Answer(
                    json!({"title":"Item","description":"A synthetic item.","observation":"A synthetic frame."})
                        .to_string(),
                )
            },
        ));
        library.places = Some(Arc::new(agr_places::Service::scripted(
            prefs.clone(),
            |url| {
                URLS.lock().unwrap().push(url.to_owned());
                if url.contains("lat=60&lon=61") && BLOCK_VIDEO.swap(false, Ordering::SeqCst) {
                    return Err(jobs::PlaceBlock::Rejected);
                }
                let lat = url
                    .split("lat=")
                    .nth(1)
                    .unwrap()
                    .split('&')
                    .next()
                    .unwrap()
                    .to_owned();
                Ok(format!(r#"{{"results":[{{"city":"Near {lat}","country":"Fixture","result_type":"city","datasource":{{"attribution":"© OpenStreetMap contributors"}}}}]}}"#).into_bytes())
            },
        )));
        crate::tests::services(library, ai)
    };
    let geo = |name: &str, field: &str, lat: f64, lon: f64| {
        sidecar(
            name,
            1_777_863_600,
            &format!(
                r#", "{field}": {{"latitude": {lat}, "longitude": {lon}, "altitude": 0.0, "latitudeSpan": 0.0, "longitudeSpan": 0.0}}"#
            ),
        )
    };
    let import = |id: &str, sidecars: Vec<(&str, Vec<u8>)>| {
        let root = inputs.0.join(id);
        let mut files = vec![];
        for (name, bytes) in [
            (
                "plain.jpg",
                include_bytes!("../../../../../tests/fixtures/no-gps.jpg").to_vec(),
            ),
            (
                "exif.heic",
                include_bytes!("../../../../../tests/fixtures/local.heic").to_vec(),
            ),
            ("embedded.jpg", OFFSET_JPEG.to_vec()),
            (
                "xyz.mov",
                include_bytes!("../../../../../tests/fixtures/xyz.mov").to_vec(),
            ),
            (
                "zero.mov",
                include_bytes!("../../../../../tests/fixtures/clip.mov").to_vec(),
            ),
            (
                "invalid.mp4",
                include_bytes!("../../../../../tests/fixtures/clip.mp4").to_vec(),
            ),
            (
                "blank.mp4",
                include_bytes!("../../../../../tests/fixtures/frames/blank.mp4").to_vec(),
            ),
        ] {
            pair(&mut files, ENGLISH, name, bytes);
        }
        write_folder(&root, &files);
        for (name, bytes) in sidecars {
            fs::write(
                root.join(ENGLISH)
                    .join(format!("{name}.supplemental-metadata.json")),
                bytes,
            )
            .unwrap();
        }
        fs::write(
            root.join("account.yaml"),
            "account: places@example.invalid\n",
        )
        .unwrap();
        let services = services();
        let queue = open(&services, true);
        let request = request(id, "places@example.invalid", &root);
        queue.start(&request).unwrap();
        queue.run_next().unwrap();
        let stopped = job(&queue, id);
        if id == "sidecar-places-second" {
            assert_eq!(stopped.state, State::Stopped);
            assert_eq!(
                stopped.reason,
                Some(Reason::Place(jobs::PlaceBlock::Rejected))
            );
            // The video's saved pair survived the blocked place lookup.
            assert_eq!(fixture.query("MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/xyz.mov' WITH DISTINCT m RETURN m.current_description_id IS NOT NULL, m.capture_place IS NULL"), [[json!(true), json!(true)]]);
            queue.resume(id, stopped.generation).unwrap();
            queue.run_next().unwrap();
        }
        let done = job(&queue, id);
        assert_eq!(done.state, State::Done, "{done:?}");
        done
    };
    let place = |name: &str| {
        fixture.query(&format!(
            "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/{name}' WITH DISTINCT m
             RETURN m.capture_place, m.capture_place_origin, m.capture_place_revision = m.place_input,
                 m.current_description_id IS NOT NULL"
        ))
    };

    // The first import has no sidecar location for the plain photo.
    import(
        "sidecar-places-first",
        vec![
            ("exif.heic", geo("exif.heic", "geoDataExif", 20.0, 21.0)),
            ("embedded.jpg", geo("embedded.jpg", "geoData", 30.0, 31.0)),
            (
                "zero.mov",
                sidecar(
                    "zero.mov",
                    1_777_863_600,
                    r#", "geoData": {"latitude":0,"longitude":0,"altitude":0,"latitudeSpan":0,"longitudeSpan":0}, "geoDataExif": {"latitude":55,"longitude":56}"#,
                ),
            ),
            ("invalid.mp4", geo("invalid.mp4", "geoData", 200.0, 10.0)),
            ("blank.mp4", geo("blank.mp4", "geoData", 70.0, 71.0)),
        ],
    );
    let urls = std::mem::take(&mut *URLS.lock().unwrap());
    assert_eq!(urls.len(), 5, "{urls:?}");
    for expected in [
        "lat=20&lon=21",
        "lat=30&lon=31",
        "lat=35.6812&lon=139.7671",
        "lat=33.5&lon=126.5",
        "lat=70&lon=71",
    ] {
        assert!(
            urls.iter().any(|url| url.contains(expected)),
            "{expected} not in {urls:?}"
        );
    }
    assert!(
        urls.iter().all(|url| !url.contains("lat=-33.5")),
        "geoData wins over embedded"
    );
    for (name, origin) in [
        ("exif.heic", "sidecar_geo_data_exif"),
        ("embedded.jpg", "sidecar_geo_data"),
        ("xyz.mov", "embedded"),
        ("zero.mov", "embedded"),
    ] {
        let row = &place(name)[0];
        assert!(row[0].is_string(), "{name}: {row:?}");
        assert_eq!((&row[1], &row[2]), (&json!(origin), &json!(true)), "{name}");
    }
    // A verified absence settles without a lookup.
    assert_eq!(
        place("invalid.mp4")[0][..3],
        [json!(null), json!(null), json!(true)]
    );
    assert_eq!(
        place("plain.jpg")[0][..3],
        [json!(null), json!(null), json!(true)]
    );
    assert!(place("plain.jpg")[0][3] == true);
    assert_eq!(
        place("blank.mp4")[0],
        [
            json!("Near 70, Fixture"),
            json!("sidecar_geo_data"),
            json!(true),
            json!(false)
        ]
    );

    // A later import with a sidecar location gives the described photo a place
    // without describing it again, and an edited geoData supersedes the earlier place.
    let second = import(
        "sidecar-places-second",
        vec![
            ("plain.jpg", geo("plain.jpg", "geoData", 40.0, 41.0)),
            ("exif.heic", geo("exif.heic", "geoDataExif", 20.0, 21.0)),
            ("embedded.jpg", geo("embedded.jpg", "geoData", 50.0, 51.0)),
            (
                "zero.mov",
                sidecar(
                    "zero.mov",
                    1_777_863_600,
                    r#", "geoData": {"latitude":0,"longitude":0,"altitude":0,"latitudeSpan":0,"longitudeSpan":0}, "geoDataExif": {"latitude":55,"longitude":56}"#,
                ),
            ),
            (
                "invalid.mp4",
                sidecar(
                    "invalid.mp4",
                    1_777_863_600,
                    r#", "geoData": {"latitude":200,"longitude":10}, "geoDataExif": {"latitude":80,"longitude":81}"#,
                ),
            ),
            ("blank.mp4", geo("blank.mp4", "geoData", 70.0, 71.0)),
            (
                "xyz.mov",
                sidecar(
                    "xyz.mov",
                    1_777_863_600,
                    r#", "geoData": {"latitude":60,"longitude":61}, "geoDataExif": {"latitude":62,"longitude":63}"#,
                ),
            ),
        ],
    );
    assert_eq!(second.calls.used, 0);
    let urls = std::mem::take(&mut *URLS.lock().unwrap());
    assert_eq!(urls.len(), 5, "{urls:?}");
    assert!(urls.iter().any(|url| url.contains("lat=40&lon=41")));
    assert!(urls.iter().any(|url| url.contains("lat=50&lon=51")));
    assert_eq!(
        urls.iter()
            .filter(|url| url.contains("lat=60&lon=61"))
            .count(),
        2
    );
    assert_eq!(
        place("xyz.mov")[0],
        [
            json!("Near 60, Fixture"),
            json!("sidecar_geo_data"),
            json!(true),
            json!(true)
        ]
    );
    assert_eq!(
        place("invalid.mp4")[0][..3],
        [
            json!("Near 80, Fixture"),
            json!("sidecar_geo_data_exif"),
            json!(true)
        ]
    );
    assert_eq!(
        place("plain.jpg")[0],
        [
            json!("Near 40, Fixture"),
            json!("sidecar_geo_data"),
            json!(true),
            json!(true)
        ]
    );
    assert_eq!(
        place("embedded.jpg")[0][..3],
        [
            json!("Near 50, Fixture"),
            json!("sidecar_geo_data"),
            json!(true)
        ]
    );
    assert_eq!(
        fixture.query("MATCH (w:AGRPlaceWork) RETURN count(w)"),
        [[json!(0)]]
    );

    let off_root = inputs.0.join("video-places-off");
    let mut off_files = vec![];
    pair(
        &mut off_files,
        ENGLISH,
        "off.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    write_folder(&off_root, &off_files);
    fs::write(
        off_root
            .join(ENGLISH)
            .join("off.mp4.supplemental-metadata.json"),
        geo("off.mp4", "geoData", 10.0, 11.0),
    )
    .unwrap();
    fs::write(
        off_root.join("account.yaml"),
        "account: places@example.invalid\n",
    )
    .unwrap();
    let off = Request {
        payload: Payload::Import {
            selection: selection(&off_root),
            reimport: false,
            look_up_capture_places: false,
            follow_up: None,
        },
        ..request("video-places-off", "places@example.invalid", &off_root)
    };
    let services = services();
    let queue = open(&services, true);
    queue.start(&off).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, &off.id).state, State::Done);
    assert!(URLS.lock().unwrap().is_empty());
    assert_eq!(
        place("off.mp4")[0],
        [json!(null), json!(null), json!(null), json!(true)]
    );
    // The embedded QuickTime creation date is citable without attaching a
    // frame. Neither the embedded coordinates nor the chosen place are sent
    // as Analyze evidence.
    let video = fixture.query("MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/zero.mov' RETURN DISTINCT m.id")[0][0].as_str().unwrap().to_owned();
    let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
    jobs.add(
        &jobs
            .analysis_request(None, false, "metadata-video".into(), 10)
            .unwrap(),
    )
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    let lease = jobs
        .lease(&claim, 64)
        .unwrap()
        .into_iter()
        .find(|lease| lease.task.item == video)
        .unwrap();
    let input = jobs.analysis_input(&lease).unwrap().unwrap();
    let (index, date) = input
        .fields
        .iter()
        .enumerate()
        .find(|(_, field)| field.field == "capture_date")
        .expect("video capture date");
    assert_eq!(date.text, "2026-05-04");
    assert!(
        input
            .fields
            .iter()
            .all(|field| !field.text.contains("Near 33.5") && !field.text.contains("126.5"))
    );
    let reply = json!({"claims":[{"predicate":"captured_on", "type":"date", "value":date.text, "evidence":[{"input":index,"quote":date.text}]}]});
    let attempt = jobs.reserve(&lease, false, 10).unwrap().unwrap();
    jobs.settle(
        &attempt.id,
        Some(&json!({"signature":input.signature,"reply":reply.to_string()}).to_string()),
    )
    .unwrap();
    assert!(jobs.publish(&lease, &attempt.id).unwrap());
    let agr_domain::browse::Located::Found(details) =
        fixture.browse(1).details(None, &video).unwrap()
    else {
        panic!("video missing")
    };
    assert_eq!(details.findings.len(), 1);
    assert_eq!(details.findings[0].value, "2026-05-04");
    assert!(details.findings[0].offsets.is_empty());

    use agr_domain::removal::{RemovalStore, Remove};
    let library = fixture.open("app").unwrap();
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    library
        .remove(&Remove {
            command_id: "remove-video-place".into(),
            library_id: library.library_id.clone(),
            media_id: video.clone(),
            revision,
        })
        .unwrap();
    assert_eq!(fixture.query(&format!("RETURN COUNT {{ (:AGRMedia {{id: '{video}'}}) }}, COUNT {{ (:AGRPlaceWork {{item: '{video}'}}) }}, COUNT {{ (:AGRVideoFrame {{media_id: '{video}'}}) }}")), [[json!(0), json!(0), json!(0)]]);
}
