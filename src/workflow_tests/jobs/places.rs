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
        include_bytes!("../../../tests/fixtures/offset.jpg").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "no-gps.heic",
        include_bytes!("../../../tests/fixtures/local.heic").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "gps-zero.heic",
        include_bytes!("../../../tests/fixtures/gps-zero.heic").to_vec(),
    );
    pair(
        &mut files,
        ENGLISH,
        "no-gps.jpg",
        include_bytes!("../../../tests/fixtures/no-gps.jpg").to_vec(),
    );
    // The fixture stores latitude as 33 degrees and 30 minutes in EXIF
    // rationals. Keep its image intact while making the latitude invalid.
    let mut invalid_gps = OFFSET_JPEG.to_vec();
    let latitude = [0, 0, 0, 33, 0, 0, 0, 1, 0, 0, 0, 30, 0, 0, 0, 1];
    let offset = invalid_gps
        .windows(latitude.len())
        .position(|bytes| bytes == latitude)
        .unwrap();
    invalid_gps[offset + 3] = 100;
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
        crate::workflow_tests::services(library, ai)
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
    queue.cancel(&canceled.id, blocked.generation).unwrap();
    assert_eq!(job(&queue, &canceled.id).state, State::Canceled);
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
    let gps_zero = include_bytes!("../../../tests/fixtures/gps-zero.heic").to_vec();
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
        crate::workflow_tests::services(library, ai)
    };
    let owner = "skip-place@example.invalid";
    let off_root = inputs.0.join("off");
    let mut off_files = vec![];
    pair(&mut off_files, ENGLISH, "off.heic", gps_zero.clone());
    write_folder(&off_root, &off_files);
    let off = Request {
        payload: Payload::Import {
            selection: selection(&off_root),
            reimport: false,
            look_up_capture_places: false,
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

    let root = inputs.0.join("blocked");
    let mut files = vec![];
    pair(&mut files, ENGLISH, "00.jpg", jpeg(100));
    pair(&mut files, ENGLISH, "01.heic", gps_zero);
    let no_gps = include_bytes!("../../../tests/fixtures/no-gps.jpg");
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
    let import = request("lookup-blocked", owner, &root);
    queue.start(&import).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, &import.id);
    assert_eq!(stopped.reason, Some(Reason::Place(PlaceBlock::Rejected)));
    assert_eq!(stopped.progress.unwrap().cursor, MAX_BATCH_ENTRIES);
    assert_eq!(REQUESTS.load(Ordering::SeqCst), 2);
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
    let root = export(&inputs.0, "seed-account", 3..4);
    let library = Arc::new(fixture.open("app").unwrap());
    let queue = open(&library, true);
    let owner = "update-place@example.invalid";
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
    let services = crate::workflow_tests::services(library, ai);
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
        },
        limit: 10,
    };
    let describe = |request: &update::Request<'_>, item: &VerifiedItem, bytes: Option<&[u8]>| {
        agr_workflows::describe::describe_slide(&services, &viewer, request, item, bytes)
    };
    let run = |job: &Job| {
        update::run_foreground_describing(
            &crate::library_tests::writer(&library),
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
            &crate::library_tests::writer(&library),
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
        original: include_bytes!("../../../tests/fixtures/gps-zero.heic"),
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
            agr_workflows::describe::describe_slide(&services, &changed, request, item, bytes)
        };
    assert_eq!(
        update::run_describing(
            &crate::library_tests::writer(&library),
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
