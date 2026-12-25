//! Takeout video Describe, frame evidence and Analyze citations.

use super::*;
use std::{
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicBool, Ordering},
};

static FRAMES: Mutex<Vec<(u32, String, String)>> = Mutex::new(vec![]);
static PHOTOS: Mutex<u32> = Mutex::new(0);
static LEGACY_RESUME: AtomicBool = AtomicBool::new(false);
static STOP_AT_FRAME: AtomicBool = AtomicBool::new(false);
static REPAIR_VIDEO: AtomicBool = AtomicBool::new(false);
static ANALYZED: Mutex<Vec<String>> = Mutex::new(vec![]);

fn reply(call: &Call) -> Reply {
    match call {
        Call::Frame {
            png,
            ordinal,
            offset,
            profile,
            preparation_version,
            ..
        } => {
            assert_eq!(profile.task, Task::VideoDescription);
            if LEGACY_RESUME.load(Ordering::SeqCst) && *ordinal >= 4 {
                assert_eq!(*preparation_version, 1);
            }
            FRAMES
                .lock()
                .unwrap()
                .push((*ordinal, offset.label(), Digest::of(png).to_string()));
            // Stop the job while the fourth frame of the opening is in flight.
            if *ordinal == 3 && STOP_AT_FRAME.swap(false, Ordering::SeqCst) {
                let fixture = FixtureLibrary::new();
                let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
                let job = jobs.job("videos").unwrap().unwrap();
                jobs.apply("videos", job.generation, &Event::Interrupt(Reason::Owner))
                    .unwrap();
            }
            Reply::Answer(
                json!({"title": format!("Frame {ordinal} title"),
                    "observation": format!("Window {ordinal} at {} shows a white box.", offset.label())})
                .to_string(),
            )
        }
        Call::Photo { .. } => {
            *PHOTOS.lock().unwrap() += 1;
            Reply::Answer(
                json!({"title": "Photo", "description": "A synthetic photo."}).to_string(),
            )
        }
        Call::Analysis {
            prompt, signature, ..
        } => {
            ANALYZED.lock().unwrap().push(prompt.clone());
            let mut claims = if prompt.contains("\"field\":\"observation\"") {
                // The same words occur in every frame. Cite the second one.
                assert!(!prompt.contains("\"field\":\"description\""));
                json!([{"predicate": "depicts", "type": "thing", "value": "white box",
                    "evidence": [{"input": 1, "quote": "shows a white box"}]}])
            } else {
                json!([])
            };
            if REPAIR_VIDEO.load(Ordering::SeqCst) && prompt.contains("\"field\":\"observation\"") {
                let bad = json!({"predicate": "depicts", "type": "thing", "value": "boat",
                    "evidence": [{"input": 0, "quote": "a boat"}]});
                if prompt.contains("Your previous reply was rejected") {
                    // Repairs never recover the bad claim. The earlier verified
                    // frame citation should remain available for publication.
                    claims = json!([bad]);
                } else {
                    claims.as_array_mut().unwrap().push(bad);
                }
            }
            Reply::Answer(
                json!({"signature": signature, "reply": json!({"claims": claims}).to_string(),
                    "model": "fixture-analysis"})
                .to_string(),
            )
        }
        _ => Reply::UnsentPermanent,
    }
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_describes_takeout_videos() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    for task in [
        Task::PhotoDescription,
        Task::VideoDescription,
        Task::BuildTriples,
    ] {
        preferences.assign(task, "fixture-omlx");
        preferences.set_model(task, "fixture-model", None);
    }
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    assert_eq!(agr_ai::preferences::load(&prefs).0, preferences);
    let services = || {
        let library = fixture.open("app").unwrap();
        let ai = Some(agr_ai::execution::Service::with_fixture(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            reply,
        ));
        crate::tests::services(library, ai)
    };
    let inputs = TempDirectory::new();
    let root = inputs.0.join("videos");
    let mut files = vec![];
    for (name, bytes) in [
        (
            "opening.mp4",
            include_bytes!("../../../../../tests/fixtures/frames/opening.mp4").to_vec(),
        ),
        (
            "short.mp4",
            include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
        ),
        (
            "blank.mp4",
            include_bytes!("../../../../../tests/fixtures/frames/blank.mp4").to_vec(),
        ),
        ("broken.mp4", agr_platform::testing::broken_video()),
        ("photo.jpg", OFFSET_JPEG.to_vec()),
    ] {
        pair(&mut files, ENGLISH, name, bytes);
    }
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: videos@example.invalid\n",
    )
    .unwrap();

    // Stop mid-sequence, then resume.
    STOP_AT_FRAME.store(true, Ordering::SeqCst);
    let services = services();
    let queue = open(&services, true);
    let request = request("videos", "videos@example.invalid", &root);
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, "videos");
    assert_eq!(stopped.state, State::Stopped, "{stopped:?}");
    let sent = FRAMES.lock().unwrap().len();
    assert!(sent >= 4, "{sent}");
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/opening.mp4'
             RETURN m.current_description_id IS NULL, COUNT { (m)<-[:AGR_TEXT_OF]-() }"
        ),
        [[json!(true), json!(0)]],
        "the stopped video has no partial publication"
    );
    // Simulate the version-1 manifest left by the previous app. The small
    // fixtures produce identical PNGs at both targets, and the outstanding
    // frames must use the persisted recipe on resume.
    fixture.query("MATCH (p:AGRTask {job_id: 'videos', category:'video_description', state:'framed'}) SET p.preparation_version = 1 RETURN p.key");
    LEGACY_RESUME.store(true, Ordering::SeqCst);
    queue.resume("videos", stopped.generation).unwrap();
    queue.run_next().unwrap();
    LEGACY_RESUME.store(false, Ordering::SeqCst);
    let done = job(&queue, "videos");
    assert_eq!(done.state, State::Done, "{done:?}");
    // oMLX is unmetered. The blank and unreadable openings failed without an attempt.
    assert_eq!((done.calls.used, done.calls.failed), (0, 2));

    let activity = services.library.import_activity("videos").unwrap();
    let shown = activity.photo.unwrap();
    let text = activity.text.unwrap();
    let saved = fixture.query(
        "MATCH (j:AGRJob {id: 'videos'})
         MATCH (d:AGRGeneratedText {id: j.latest_description})-[:AGR_TEXT_OF]->(m:AGRMedia)
         RETURN d.id, m.id, m.kind",
    );
    assert_eq!(
        saved,
        [[json!(text.id), json!(shown.position.id), json!(shown.kind)]]
    );
    assert!(!text.title.is_empty() && !text.description.is_empty());
    // Whichever item was described last, its own row comes with its text.
    for kind in ["photo", "video"] {
        fixture.query(&format!(
            "MATCH (d:AGRGeneratedText {{job_id: 'videos', kind: '{kind}_description'}})
             WITH d LIMIT 1 MATCH (j:AGRJob {{id: 'videos'}}) SET j.latest_description = d.id RETURN d.id"
        ));
        let activity = services.library.import_activity("videos").unwrap();
        let (shown, text) = (activity.photo.unwrap(), activity.text.unwrap());
        assert_eq!(shown.kind, kind);
        assert!(text.id.contains(&shown.position.id), "{}", text.id);
    }
    // A removed description falls back to the newest one that is left.
    fixture
        .query("MATCH (j:AGRJob {id: 'videos'}) SET j.latest_description = 'removed' RETURN j.id");
    let activity = services.library.import_activity("videos").unwrap();
    assert!(
        activity
            .text
            .unwrap()
            .id
            .contains(&activity.photo.unwrap().position.id)
    );
    assert!(
        services
            .library
            .import_activity("other-import")
            .unwrap()
            .text
            .is_none()
    );

    let frames = FRAMES.lock().unwrap().clone();
    // Eight frames for the full opening and three for the short clip, each
    // sent once even across the stop.
    assert_eq!(frames.len(), 11, "{frames:?}");
    let mut unique = frames.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 11);
    assert_eq!(*PHOTOS.lock().unwrap(), 1);
    assert_eq!(
        fixture.query(
            "MATCH (t:AGRTask {job_id: 'videos'}) WHERE t.frame IS NOT NULL
             RETURN max(t.attempts), count(t)"
        ),
        [[json!(1), json!(11)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (i:AGRIssue {code: 'video_description_failed'})
             MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia {id: i.media_id})
             RETURN split(s.path, '/')[-1], i.key ENDS WITH ':video_description',
                 m.current_description_id IS NULL, m.thumbnail IS NOT NULL ORDER BY s.path"
        ),
        [
            [json!("blank.mp4"), json!(true), json!(true), json!(true)],
            [json!("broken.mp4"), json!(true), json!(true), json!(false)]
        ]
    );
    let described = |name: &str| {
        fixture.query(&format!(
            "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/{name}'
             MATCH (t:AGRGeneratedText {{id: m.current_title_id}}), (d:AGRGeneratedText {{id: m.current_description_id}})
             RETURN t.text, d.text, COLLECT {{
                 MATCH (d)-[o:AGR_OBSERVES]->(f:AGRVideoFrame {{media_id: m.id, rendition: m.photo_input}})
                 RETURN [f.ordinal, f.offset_value, f.offset_timescale, substring(d.text, o.start, o.end - o.start)]
                 ORDER BY f.ordinal
             }}"
        ))
    };
    let opening = described("opening.mp4");
    assert_eq!(opening[0][0], "Frame 0 title");
    let observations = opening[0][2].as_array().unwrap();
    assert_eq!(observations.len(), 8);
    for (ordinal, observation) in observations.iter().enumerate() {
        assert_eq!(
            observation,
            &json!([
                ordinal,
                ordinal,
                1,
                format!("Window {ordinal} at 0:0{ordinal} shows a white box.")
            ])
        );
    }
    assert_eq!(
        opening[0][1].as_str().unwrap().split("\n\n").count(),
        8,
        "observations in elapsed order"
    );
    assert_eq!(described("short.mp4")[0][2].as_array().unwrap().len(), 3);
    // The job counts the two videos and the photo once each.
    assert_eq!(done.calls.described, 3);
    let problems = services
        .library
        .import_issues("videos", true, None, 100)
        .unwrap();
    assert_eq!(
        problems
            .iter()
            .filter(|issue| issue.code == "video_description_failed")
            .count(),
        2
    );

    // Every published frame keeps a preview for Review, and no task does.
    let library = &services.library;
    let previews = |name: &str| -> Vec<Option<String>> {
        fixture
            .query(&format!(
                "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/{name}'
                 MATCH (f:AGRVideoFrame {{media_id: m.id}}) RETURN f.preview ORDER BY f.ordinal"
            ))
            .iter()
            .map(|row| row[0].as_str().map(str::to_owned))
            .collect()
    };
    let saved = previews("opening.mp4");
    assert_eq!(saved.len(), 8);
    assert!(
        saved
            .iter()
            .chain(&previews("short.mp4"))
            .all(|digest| library.thumbnail_intact(digest.as_ref().unwrap()))
    );
    assert_eq!(
        fixture.query("MATCH (t:AGRTask) WHERE t.preview IS NOT NULL RETURN count(t)"),
        [[json!(0)]]
    );
    // Recovery keeps previews in use and forgets one whose file was lost.
    // One that a restored copy left readable by others is not lost.
    let loose = library
        .root()
        .join(Writable::thumbnail_reference(saved[0].as_ref().unwrap()));
    let mode = |bits| fs::set_permissions(&loose, fs::Permissions::from_mode(bits)).unwrap();
    mode(0o644);
    library.recover().unwrap();
    assert!(loose.exists());
    assert_eq!(previews("opening.mp4"), saved);
    mode(0o600);
    let lost = saved[7].clone().unwrap();
    fs::remove_file(library.root().join(Writable::thumbnail_reference(&lost))).unwrap();
    library.recover().unwrap();
    let recovered = previews("opening.mp4");
    assert_eq!(recovered[7], None);
    assert_eq!(recovered[..7], saved[..7]);
    assert!(library.thumbnail_intact(saved[0].as_ref().unwrap()));
    // An older library has no previews. One frame no longer matches its digest.
    fixture.query("MATCH (f:AGRVideoFrame) REMOVE f.preview, f.preview_bytes");
    fixture.query(
        "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/short.mp4'
         MATCH (:AGRGeneratedText {id: m.current_description_id})-[o:AGR_OBSERVES]->(f:AGRVideoFrame {ordinal: 1})
         SET o.image_digest = 'changed'",
    );

    // Another rendition of the same video in this export is not the described one.
    fixture.query(
        "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/opening.mp4'
         CREATE (:AGRSource {key: 'rendition', account_id: s.account_id, fingerprint: s.fingerprint,
             locator: '', digest: 'other'})-[:AGR_SOURCE_OF]->(m)",
    );

    // A reimport reuses every saved pair and restores the previews.
    let again = Request {
        id: "videos-again".into(),
        ..request.clone()
    };
    // Without the export the job stops, and no preview is restored.
    let moved = root.with_extension("moved");
    fs::rename(&root, &moved).unwrap();
    queue.start(&again).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, "videos-again");
    assert_eq!(
        (stopped.state, stopped.reason),
        (
            State::Stopped,
            Some(Reason::Source(Interruption::SourceUnavailable))
        )
    );
    assert!(previews("opening.mp4").iter().all(Option::is_none));
    fs::rename(&moved, &root).unwrap();
    queue.resume("videos-again", stopped.generation).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "videos-again").state, State::Done);
    assert_eq!(FRAMES.lock().unwrap().len(), 11);
    assert_eq!(previews("opening.mp4"), saved);
    fixture.query("MATCH (s:AGRSource {key: 'rendition'}) DETACH DELETE s");
    assert!(library.thumbnail_intact(&lost));
    let short_previews = previews("short.mp4");
    assert!(short_previews[0].is_some() && short_previews[2].is_some());
    assert_eq!(short_previews[1], None);

    // Analyze cites one observation and resolves it to that frame.
    let store = queue.store();
    assert_eq!(store.analysis_estimate(None).unwrap()["waiting"], 3);
    let analyze = store
        .analysis_request(None, false, "analyze-videos".into(), 100)
        .unwrap();
    queue.start(&analyze).unwrap();
    queue.run_next().unwrap();
    let analyzed = job(&queue, "analyze-videos");
    assert_eq!(analyzed.state, State::Done, "{analyzed:?}");
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/opening.mp4'
             MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {effective: true})-[:AGR_SUPPORTED_BY]->(f:AGRVideoFrame)
             RETURN f.ordinal, f.offset_value, f.offset_timescale"
        ),
        [[json!(1), json!(1), json!(1)]]
    );
    // Browse shows the finding with the cited frame's timestamp.
    let opening_id = fixture.query(
        "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/opening.mp4' RETURN m.id",
    )[0][0]
        .as_str()
        .unwrap()
        .to_owned();
    let agr_domain::browse::Located::Found(details) =
        fixture.browse(1).details(None, &opening_id).unwrap()
    else {
        panic!("described video is missing")
    };
    let stamps: Vec<_> = details
        .findings
        .iter()
        .map(|f| {
            (
                f.value.clone(),
                f.offsets.iter().map(|o| o.label()).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(stamps, [("white box".to_owned(), vec!["0:01".to_owned()])]);
    let prompts = ANALYZED.lock().unwrap().clone();
    assert!(
        prompts
            .iter()
            .all(|prompt| !prompt.contains("videos@example.invalid") && !prompt.contains(".mp4"))
    );

    let estimate = store.analysis_estimate(None).unwrap();
    assert_eq!(estimate["waiting"], 0);
    let account = estimate["accounts"][0]["id"].as_str().unwrap().to_owned();
    let scoped = store.analysis_estimate(Some(&account)).unwrap();
    assert_eq!(
        (scoped["all"].as_u64(), scoped["waiting"].as_u64()),
        (Some(3), Some(0))
    );
    let again = store
        .analysis_request(Some(account), true, "reanalyze-videos".into(), 100)
        .unwrap();
    REPAIR_VIDEO.store(true, Ordering::SeqCst);
    queue.start(&again).unwrap();
    queue.run_next().unwrap();
    REPAIR_VIDEO.store(false, Ordering::SeqCst);
    assert_eq!(job(&queue, "reanalyze-videos").state, State::Done);
    assert_eq!(fixture.query("MATCH (c:AGRClaim {effective: true})-[:AGR_SUPPORTED_BY]->(f:AGRVideoFrame) RETURN count(c), min(f.ordinal), max(f.ordinal)"), [[json!(2), json!(1), json!(1)]]);

    // Removal purges private frame evidence. Allow reimport starts a fresh
    // canonical video and fresh frame evidence from the same export.
    use agr_domain::removal::{AllowReimport, RemovalStore, Remove};
    let short = fixture.query("MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia), (l:AGRLibrary) WHERE s.path ENDS WITH '/short.mp4' RETURN m.id, l.revision LIMIT 1");
    let short_id = short[0][0].as_str().unwrap();
    // The opening shares one preview, so removing the short clip keeps it.
    fixture.query(&format!(
        "MATCH (f:AGRVideoFrame {{media_id: '{opening_id}', ordinal: 7}}) SET f.preview = '{}'",
        short_previews[0].as_ref().unwrap()
    ));
    let removed = library
        .remove(&Remove {
            command_id: "remove-short".into(),
            library_id: library.library_id.clone(),
            media_id: short_id.into(),
            revision: short[0][1].as_u64().unwrap(),
        })
        .unwrap();
    assert_eq!(fixture.query(&format!("RETURN COUNT {{ (:AGRVideoFrame {{media_id: '{short_id}'}}) }}, COUNT {{ (:AGRClaim {{media_id: '{short_id}'}}) }}")), [[json!(0), json!(0)]]);
    assert!(library.thumbnail_intact(short_previews[0].as_ref().unwrap()));
    let only_short = short_previews[2].as_ref().unwrap();
    assert_eq!(
        library.thumbnail_intact(only_short),
        saved.contains(&short_previews[2])
    );
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-short".into(),
            library_id: library.library_id.clone(),
            group_id: removed.group_id,
        })
        .unwrap();
    let again = Request {
        id: "reimport-short".into(),
        ..request.clone()
    };
    queue.start(&again).unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "reimport-short").state, State::Done);
    assert_eq!(FRAMES.lock().unwrap().len(), 14);
    assert_eq!(fixture.query(&format!("MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia) WHERE s.path ENDS WITH '/short.mp4' RETURN m.id <> '{short_id}', COUNT {{ (:AGRVideoFrame {{media_id: m.id}}) }}")), [[json!(true), json!(3)]]);

    // Simulate the source receipt of a newly verified rendition before its
    // replacement frames have been sampled. History survives, but the old
    // description and AI findings stop being current immediately.
    let new_import = Request {
        id: "superseding-video".into(),
        ..request
    };
    store.add(&new_import).unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let source = fixture.query(&format!("MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(:AGRMedia {{id: '{opening_id}'}}) RETURN s.key LIMIT 1"));
    store
        .fixture_plan_videos(
            &claim,
            &[json!({"source": source[0][0], "digest": "new-rendition", "position": 1})],
        )
        .unwrap();
    let agr_domain::browse::Located::Found(details) =
        fixture.browse(1).details(None, &opening_id).unwrap()
    else {
        panic!("video missing")
    };
    assert!(details.row.title.is_none());
    assert!(details.description.is_none());
    assert!(details.findings.is_empty());
    assert_eq!(store.analysis_estimate(None).unwrap()["all"], 2);
    assert_eq!(fixture.query(&format!("MATCH (m:AGRMedia {{id: '{opening_id}'}}) RETURN COUNT {{ (m)<-[:AGR_TEXT_OF]-(:AGRGeneratedText) }}, COUNT {{ (:AGRVideoFrame {{media_id: m.id}}) }}")), [[json!(2), json!(8)]]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_resumes_legacy_frame_recipe() {
    use agr_domain::media::{MediaDecoder, Sampled, testing::RecordedMedia};
    static CALLS: Mutex<Vec<(u32, String)>> = Mutex::new(vec![]);
    fn reply(call: &Call) -> Reply {
        let Call::Frame {
            profile,
            png,
            dimensions,
            ordinal,
            preparation_version,
            sampling_version,
            ..
        } = call
        else {
            panic!("expected a frame")
        };
        assert_eq!(
            (*preparation_version, *sampling_version, *dimensions),
            (1, 1, [1536, 768])
        );
        assert_eq!(profile.model, "legacy-vision");
        assert_eq!(profile.effort, Some(ai::Effort::Low));
        assert_eq!(profile.effort_explicit, None);
        let digest = Digest::of(png).to_string();
        CALLS.lock().unwrap().push((*ordinal, digest.clone()));
        Reply::Answer(json!({"title":"Large frame", "observation":format!("Frame {ordinal}."), "image_digest":digest,
            "preparation_version":1,"sampling_version":1,"connector_version":if *ordinal == 0 {"6.0.0"} else {agr_ai::CONNECTOR_VERSION}}).to_string())
    }
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-codex".into(), ai::Kind::Codex);
    backend.alias = "fixture-codex".into();
    backend.profile_home = "/synthetic/profile".into();
    preferences.put_backend(backend);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let services = || {
        crate::tests::services(
            fixture.open("app").unwrap(),
            Some(agr_ai::Service::with_fixture(
                prefs.clone(),
                prefs.join("global_config.yaml"),
                reply,
            )),
        )
    };
    let inputs = TempDirectory::new();
    let root = inputs.0.join("videos");
    let bytes = include_bytes!("../../../../../tests/fixtures/frames/wide.mp4");
    let mut files = vec![];
    pair(&mut files, ENGLISH, "wide.mp4", bytes.to_vec());
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: videos@example.invalid\n",
    )
    .unwrap();
    let source = inputs.0.join("original.mp4");
    fs::write(&source, bytes).unwrap();
    let media = RecordedMedia::new(agr_platform::testing::media_fixtures());
    let Sampled::Frames(legacy) = media.sample_frames(&source, 1, &|| false, &|_| true) else {
        panic!("legacy recording")
    };
    assert_eq!(legacy.len(), 2);
    let service = services();
    let queue = open(&service, true);
    let mut request = request("legacy-video", "videos@example.invalid", &root);
    request.limit = 1;
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let waiting = job(&queue, "legacy-video");
    assert_eq!((waiting.state, waiting.calls.used), (State::Stopped, 0));
    // Seed the committed recipe-1 manifest that the preceding app would have created.
    for frame in &legacy {
        fixture.query(&format!("MATCH (p:AGRTask {{job_id:'legacy-video',state:'framed'}}) MATCH (f:AGRTask {{parent:p.key,frame:{}}}) SET p.preparation_version=1,f.frame_digest='{}',f.width={},f.height={} RETURN f.key", frame.ordinal, Digest::of(&frame.png), frame.dimensions[0], frame.dimensions[1]));
    }
    preferences.assign(Task::VideoDescription, "fixture-codex");
    preferences.set_model(Task::VideoDescription, "legacy-vision", None);
    preferences.set_effort(Task::VideoDescription, ai::Effort::Low);
    let mut old = ai::candidate(&preferences, Task::VideoDescription).unwrap();
    old.effort_explicit = None;
    let old = agr_ai::encode(&old);
    fixture.query(&format!(
        "MATCH (j:AGRJob {{id:'legacy-video'}}) SET j.video_description_profile='{}' RETURN j.id",
        old
    ));
    preferences.set_model(Task::VideoDescription, "new-vision", None);
    preferences.set_effort(Task::VideoDescription, ai::Effort::Off);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    queue.resume("legacy-video", waiting.generation).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, "legacy-video");
    assert_eq!((stopped.state, stopped.calls.used), (State::Stopped, 1));
    drop(queue);
    drop(service);
    let service = services();
    let queue = open(&service, true);
    let jobs = Jobs(service.library.clone());
    jobs.apply("legacy-video", stopped.generation, &Event::Limit(2))
        .unwrap();
    let raised = job(&queue, "legacy-video");
    queue.resume("legacy-video", raised.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "legacy-video");
    assert_eq!(
        (done.state, done.calls.used, done.calls.failed),
        (State::Done, 2, 0)
    );
    assert_eq!(
        *CALLS.lock().unwrap(),
        legacy
            .iter()
            .map(|frame| (frame.ordinal, Digest::of(&frame.png).to_string()))
            .collect::<Vec<_>>()
    );
    let rows = fixture.query("MATCH (m:AGRMedia {kind:'video'}) MATCH (d:AGRGeneratedText {id:m.current_description_id}) RETURN d.preparation_version,d.sampling_version,d.connector_versions,COUNT { (d)-[:AGR_OBSERVES]->() }");
    assert_eq!(
        rows,
        [[
            json!(1),
            json!(1),
            json!(["6.0.0", agr_ai::CONNECTOR_VERSION]),
            json!(2)
        ]]
    );
}

#[test]
#[ignore = "requires a disposable Neo4j library and qualified oMLX Local image inference"]
fn disposable_neo4j_describes_takeout_videos_with_omlx() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("synthetic-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
    preferences.put_backend(backend);
    let model =
        std::env::var("AGR_FIXTURE_OMLX_MODEL").unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp".into());
    preferences.assign(Task::VideoDescription, "synthetic-omlx");
    preferences.set_model(Task::VideoDescription, &model, None);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::execution::Service::new(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        Default::default(),
    )
    .unwrap();
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let root = inputs.0.join("videos");
    let mut files = vec![];
    for (name, bytes) in [
        (
            "opening.mp4",
            include_bytes!("../../../../../tests/fixtures/frames/opening.mp4").to_vec(),
        ),
        (
            "short.mp4",
            include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
        ),
    ] {
        pair(&mut files, ENGLISH, name, bytes);
    }
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: videos@example.invalid\n",
    )
    .unwrap();
    let queue = open(&services, true);
    queue
        .start(&request("live-videos", "videos@example.invalid", &root))
        .unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "live-videos");
    assert_eq!(
        (done.state, done.calls.failed, done.calls.used),
        (State::Done, 0, 0),
        "{done:?}"
    );
    let rows = fixture.query(
        "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'video'})
         MATCH (t:AGRGeneratedText {id: m.current_title_id}), (d:AGRGeneratedText {id: m.current_description_id})
         RETURN split(s.path, '/')[-1], t.text, d.text, COLLECT {
             MATCH (d)-[o:AGR_OBSERVES]->(:AGRVideoFrame {media_id: m.id})
             RETURN [o.start, o.end] ORDER BY o.start
         }, [d.backend, d.model, d.provider_version, d.connector_version, d.prompt_version,
             d.preparation_version, d.schema_version] ORDER BY 1",
    );
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (rows[0][0].as_str(), rows[0][3].as_array().unwrap().len()),
        (Some("opening.mp4"), 8)
    );
    assert_eq!(
        (rows[1][0].as_str(), rows[1][3].as_array().unwrap().len()),
        (Some("short.mp4"), 3)
    );
    for row in &rows {
        let (title, description) = (row[1].as_str().unwrap(), row[2].as_str().unwrap());
        assert!(!title.is_empty() && title.chars().count() <= 160 && !title.contains('\n'));
        assert!(!description.is_empty() && description.chars().count() <= 4000);
        let observed: Vec<_> = row[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|span| {
                let start = span[0].as_u64().unwrap() as usize;
                let end = span[1].as_u64().unwrap() as usize;
                description
                    .get(start..end)
                    .filter(|text| !text.is_empty())
                    .unwrap()
            })
            .collect();
        assert_eq!(observed.join("\n\n"), description);
        assert_eq!(row[4][3], agr_ai::CONNECTOR_VERSION);
        eprintln!(
            "{}: {title}\n{description}\nProvenance: {}\n",
            row[0], row[4]
        );
    }
}

#[test]
#[ignore = "requires a disposable Neo4j library and authenticated Codex image inference"]
fn disposable_neo4j_describes_takeout_videos_with_codex() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("synthetic-codex".into(), ai::Kind::Codex);
    backend.alias = "fixture-codex".into();
    backend.profile_home =
        std::env::var("AGR_FIXTURE_CODEX_HOME").unwrap_or_else(|_| "~/.codex".into());
    preferences.put_backend(backend);
    let model = std::env::var("AGR_FIXTURE_CODEX_MODEL").unwrap_or_else(|_| "gpt-5.6-luna".into());
    preferences.assign(Task::VideoDescription, "synthetic-codex");
    preferences.set_model(Task::VideoDescription, &model, None);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::Service::new(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        Default::default(),
    )
    .unwrap();
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let root = inputs.0.join("videos");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "short.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: videos@example.invalid\n",
    )
    .unwrap();
    let queue = open(&services, true);
    let mut request = request("live-codex-video", "videos@example.invalid", &root);
    request.limit = 1;
    queue.start(&request).unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, "live-codex-video");
    // The library is removed afterward, so a failure must show the provider's answer.
    let answers = || {
        let exchanges = &services.ai.as_ref().unwrap().exchanges;
        let records = exchanges
            .inspect(
                &services.library.library_id,
                Some("live-codex-video"),
                None,
                true,
            )
            .unwrap();
        let answers = records.iter().filter(|row| row["kind"] == "response");
        answers
            .map(|row| row["payload"].to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (stopped.state, stopped.calls.used),
        (State::Stopped, 1),
        "{stopped:?} {:?}",
        answers()
    );
    let jobs = Jobs(services.library.clone());
    jobs.apply("live-codex-video", stopped.generation, &Event::Limit(6))
        .unwrap();
    let raised = job(&queue, "live-codex-video");
    queue.resume("live-codex-video", raised.generation).unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "live-codex-video");
    assert_eq!(
        (done.state, done.calls.failed, done.calls.used),
        (State::Done, 0, 3),
        "{done:?} {:?}",
        answers()
    );
    let rows = fixture.query("MATCH (m:AGRMedia {kind:'video'}) MATCH (d:AGRGeneratedText {id:m.current_description_id}) RETURN d.backend, d.model, d.connector_version, COUNT { (d)-[:AGR_OBSERVES]->() }");
    assert_eq!(
        rows,
        [[
            json!("codex"),
            json!(model),
            json!(agr_ai::CONNECTOR_VERSION),
            json!(3)
        ]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_waits_for_a_video_assignment_without_holding_photos() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-codex".into(), ai::Kind::Codex);
    backend.alias = "fixture-codex".into();
    preferences.put_backend(backend);
    preferences.assign(Task::PhotoDescription, "fixture-codex");
    preferences.set_model(Task::PhotoDescription, "fixture-model", None);
    preferences.set_effort(Task::PhotoDescription, ai::Effort::Low);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::execution::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |call| match call {
            Call::Photo { .. } => Reply::Answer(
                json!({"title": "Photo", "description": "A synthetic photo."}).to_string(),
            ),
            Call::Frame { .. } => Reply::Answer(
                json!({"title": "Video", "observation": "A synthetic frame."}).to_string(),
            ),
            other => panic!("unexpected call {other:?}"),
        },
    );
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let root = inputs.0.join("mixed");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "short.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    pair(&mut files, ENGLISH, "photo.jpg", OFFSET_JPEG.to_vec());
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: mixed@example.invalid\n",
    )
    .unwrap();
    let queue = open(&services, true);
    queue
        .start(&request("mixed", "mixed@example.invalid", &root))
        .unwrap();
    queue.run_next().unwrap();
    let waiting = job(&queue, "mixed");
    assert_eq!(
        (waiting.state, waiting.reason),
        (
            State::Stopped,
            Some(Reason::Wait(ai::WaitReason::ChooseBackend))
        ),
        "{waiting:?}"
    );
    // The photo is described, and the video waits with no provider attempt.
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia) RETURN m.kind, m.current_description_id IS NOT NULL ORDER BY m.kind"
        ),
        [
            [json!("photo"), json!(true)],
            [json!("video"), json!(false)]
        ]
    );
    assert_eq!(
        fixture.query("MATCH (a:AGRAttempt) WHERE a.task CONTAINS 'video' RETURN count(a)"),
        [[json!(0)]]
    );

    // End the first import, then encounter the existing undescribed video
    // again with a qualified assignment. Its photo already has a pair.
    queue.cancel("mixed", waiting.generation).unwrap();
    let mut backend = ai::Backend::new("fixture-video".into(), ai::Kind::Omlx);
    backend.alias = "fixture-video".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    preferences.assign(Task::VideoDescription, "fixture-video");
    preferences.set_model(Task::VideoDescription, "fixture-model", None);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    queue
        .start(&request("mixed-again", "mixed@example.invalid", &root))
        .unwrap();
    queue.run_next().unwrap();
    let done = job(&queue, "mixed-again");
    assert_eq!(
        (done.state, done.calls.described, done.calls.used),
        (State::Done, 1, 0)
    );
    assert_eq!(fixture.query("MATCH (m:AGRMedia {kind: 'video'}) RETURN m.current_description_id IS NOT NULL, COUNT { (:AGRVideoFrame {media_id: m.id}) }"), [[json!(true), json!(3)]]);
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_meters_and_recovers_video_frames() {
    use agr_domain::media::Offset;
    use agr_library::PlannedFrame;
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    fixture.query(
        "CREATE (:AGRSource {key: 'kept-source'})-[:AGR_SOURCE_OF]->
             (:AGRMedia {id: 'kept', kind: 'video', digest: 'kept-digest'}),
             (:AGRSource {key: 'failed-source'})-[:AGR_SOURCE_OF]->
             (:AGRMedia {id: 'failed', kind: 'video', digest: 'failed-digest'}),
             (:AGRSource {key: 'uncertain-source'})-[:AGR_SOURCE_OF]->
             (:AGRMedia {id: 'uncertain', kind: 'video', digest: 'uncertain-digest'})",
    );
    let jobs = Jobs(library.clone());
    let mut frames_job = request("frames", "frames@example.invalid", Path::new("/synthetic"));
    frames_job.limit = 6;
    jobs.add(&frames_job).unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    jobs.fixture_plan_videos(
        &claim,
        &[
            json!({"source": "kept-source", "digest": "kept-digest", "position": 1}),
            json!({"source": "failed-source", "digest": "failed-digest", "position": 2}),
            json!({"source": "uncertain-source", "digest": "uncertain-digest", "position": 3}),
        ],
    )
    .unwrap();
    let manifest = |count: u32| {
        (0..count)
            .map(|ordinal| PlannedFrame {
                ordinal,
                offset: Offset::new(i64::from(ordinal) * 600 + 300, 600).unwrap(),
                digest: format!("frame-{ordinal}"),
                dimensions: [64, 32],
            })
            .collect::<Vec<_>>()
    };
    for video in jobs.video_work(&claim).unwrap() {
        let count = if video.item == "kept" { 3 } else { 2 };
        jobs.plan_frames(&claim, &video, &manifest(count)).unwrap();
    }
    let answer = |ordinal: u32| {
        json!({"title": format!("Title {ordinal}"), "observation": format!("Observation {ordinal}."),
            "model": "fixture-model"})
        .to_string()
    };
    let frames = |leases: &[jobs::tasks::Lease], item: &str| {
        leases
            .iter()
            .filter(|lease| lease.task.item == item)
            .map(|lease| lease.task.frame.unwrap())
            .collect::<Vec<_>>()
    };

    // One frame of each video is leased at a time.
    let leases = jobs.lease(&claim, 8).unwrap();
    assert_eq!(
        (frames(&leases, "kept"), frames(&leases, "failed")),
        (vec![0], vec![0])
    );
    let failing = leases.iter().find(|l| l.task.item == "failed").unwrap();
    for _ in 0..jobs::tasks::ATTEMPTS {
        let attempt = jobs.reserve(failing, true, 6).unwrap().unwrap();
        jobs.settle(&attempt.id, None).unwrap();
    }
    jobs.fail(failing).unwrap();
    let uncertain = leases.iter().find(|l| l.task.item == "uncertain").unwrap();
    let attempt = jobs.reserve(uncertain, true, 6).unwrap().unwrap();
    let settled = jobs.settle(&attempt.id, None).unwrap();
    assert_eq!(
        settled.settled,
        Some(jobs::tasks::Settlement::UsedWithoutResult)
    );
    assert_eq!(jobs.settle(&attempt.id, None).unwrap(), settled);
    jobs.fail(uncertain).unwrap();
    let kept = leases.iter().find(|l| l.task.item == "kept").unwrap();
    let attempt = jobs.reserve(kept, true, 6).unwrap().unwrap();
    jobs.settle(&attempt.id, Some(&answer(0))).unwrap();
    assert!(jobs.publish(kept, &attempt.id).unwrap());
    let leases = jobs.lease(&claim, 8).unwrap();
    assert_eq!(
        (frames(&leases, "kept"), frames(&leases, "failed")),
        (vec![1], vec![])
    );
    let attempt = jobs.reserve(&leases[0], true, 6).unwrap().unwrap();
    jobs.settle(&attempt.id, Some(&answer(1))).unwrap();
    assert!(jobs.publish(&leases[0], &attempt.id).unwrap());

    // The limit stops the last frame before it is sent.
    let leases = jobs.lease(&claim, 8).unwrap();
    assert_eq!(frames(&leases, "kept"), [2]);
    assert_eq!(jobs.reserve(&leases[0], true, 6).unwrap(), None);
    jobs.park(&leases[0], Wait::CallLimit).unwrap();
    let job = jobs.job("frames").unwrap().unwrap();
    jobs.apply(
        "frames",
        job.generation,
        &Event::Interrupt(Reason::CallLimit),
    )
    .unwrap();
    let stopped = jobs.job("frames").unwrap().unwrap();
    assert_eq!((stopped.calls.used, stopped.state), (6, State::Stopped));
    assert_eq!(
        fixture
            .query("MATCH (m:AGRMedia) WHERE m.current_description_id IS NOT NULL RETURN count(m)"),
        [[json!(0)]]
    );
    // Reopen the task store before raising the allowance, so previously
    // completed frames must be recovered entirely from durable state.
    drop(jobs);
    drop(library);
    let jobs = Jobs(Arc::new(fixture.open("app").unwrap()));
    jobs.recover(true).unwrap();
    jobs.apply("frames", stopped.generation, &Event::Limit(8))
        .unwrap();
    let stopped = jobs.job("frames").unwrap().unwrap();
    jobs.apply("frames", stopped.generation, &Event::Resume)
        .unwrap();
    let resumed = jobs.claim().unwrap().unwrap().claim();
    // As the dispatcher does on start, parked work becomes ready again.
    jobs.wake(&resumed).unwrap();

    // Only the outstanding frame is sent, and a lost publication reply is
    // recovered from the durable result.
    let leases = jobs.lease(&resumed, 8).unwrap();
    assert_eq!((frames(&leases, "kept"), leases.len()), (vec![2], 1));
    // One recoverable provider failure uses one more unit; the retry succeeds.
    let retry = jobs.reserve(&leases[0], true, 6).unwrap().unwrap();
    jobs.settle(&retry.id, None).unwrap();
    let attempt = jobs.reserve(&leases[0], true, 6).unwrap().unwrap();
    jobs.settle(&attempt.id, Some(&answer(2))).unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    assert_eq!(
        jobs.publish(&leases[0], &attempt.id),
        Err(StoreError::Unavailable)
    );
    assert!(jobs.publish(&leases[0], &attempt.id).unwrap());
    assert!(jobs.lease(&resumed, 8).unwrap().is_empty());
    let done = jobs.job("frames").unwrap().unwrap();
    assert_eq!(
        (done.calls.used, done.calls.reserved, done.calls.failed),
        (8, 0, 2)
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia {id: 'kept'})
             MATCH (d:AGRGeneratedText {id: m.current_description_id})
             RETURN d.text, COUNT { (d)-[:AGR_OBSERVES]->(:AGRVideoFrame {media_id: 'kept'}) },
                 COUNT { (m)<-[:AGR_TEXT_OF]-() }"
        ),
        [[
            json!("Observation 0.\n\nObservation 1.\n\nObservation 2."),
            json!(3),
            json!(2)
        ]]
    );
    // The failed video keeps no text, has one Problem, and retires its other frame.
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia {id: 'failed'})
             RETURN m.current_description_id IS NULL, COUNT { (m)<-[:AGR_TEXT_OF]-() },
                 COUNT { MATCH (i:AGRIssue {code: 'video_description_failed', media_id: 'failed'}) },
                 COLLECT { MATCH (t:AGRTask {item: 'failed'}) RETURN t.state ORDER BY t.key }"
        ),
        [[json!(true), json!(0), json!(1), json!(["failed", "failed", "failed"])]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_fences_video_frames_on_removal_and_cancel() {
    use agr_domain::media::Offset;
    use agr_domain::removal::{RemovalStore, Remove};
    use agr_library::PlannedFrame;
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = Arc::new(fixture.open("app").unwrap());
    fixture.query(
        "CREATE (:AGRSource {key: 'removed-source'})-[:AGR_SOURCE_OF]->
             (:AGRMedia {id: 'removed', kind: 'video', digest: 'removed-digest'}),
             (:AGRSource {key: 'canceled-source'})-[:AGR_SOURCE_OF]->
             (:AGRMedia {id: 'canceled', kind: 'video', digest: 'canceled-digest'})",
    );
    let jobs = Jobs(library.clone());
    jobs.add(&request(
        "fenced",
        "fenced@example.invalid",
        Path::new("/synthetic"),
    ))
    .unwrap();
    let claim = jobs.claim().unwrap().unwrap().claim();
    jobs.fixture_plan_videos(
        &claim,
        &[
            json!({"source": "removed-source", "digest": "removed-digest", "position": 1}),
            json!({"source": "canceled-source", "digest": "canceled-digest", "position": 2}),
        ],
    )
    .unwrap();
    let manifest: Vec<_> = (0..2)
        .map(|ordinal| PlannedFrame {
            ordinal,
            offset: Offset::new(i64::from(ordinal), 1).unwrap(),
            digest: format!("frame-{ordinal}"),
            dimensions: [64, 32],
        })
        .collect();
    for video in jobs.video_work(&claim).unwrap() {
        jobs.plan_frames(&claim, &video, &manifest).unwrap();
    }
    let answer = json!({"title": "A title", "observation": "An observation."}).to_string();
    // The first frame of each video is answered and staged.
    for lease in jobs.lease(&claim, 8).unwrap() {
        let attempt = jobs.reserve(&lease, true, 10).unwrap().unwrap();
        jobs.settle(&attempt.id, Some(&answer)).unwrap();
        assert!(jobs.publish(&lease, &attempt.id).unwrap());
    }
    // Both second frames are in flight when the owner removes one video.
    let leases = jobs.lease(&claim, 8).unwrap();
    assert_eq!(leases.len(), 2);
    let attempts: Vec<_> = leases
        .iter()
        .map(|lease| jobs.reserve(lease, true, 10).unwrap().unwrap())
        .collect();
    let revision = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
        .as_u64()
        .unwrap();
    library
        .remove(&Remove {
            command_id: "remove-video".into(),
            library_id: library.library_id.clone(),
            media_id: "removed".into(),
            revision,
        })
        .unwrap();
    let removed = leases
        .iter()
        .position(|l| l.task.item == "removed")
        .unwrap();
    assert_eq!(
        jobs.settle(&attempts[removed].id, Some(&answer))
            .unwrap()
            .result,
        None
    );
    assert!(
        !jobs
            .publish(&leases[removed], &attempts[removed].id)
            .unwrap()
    );

    // Cancel fences the other video's last frame. Its late reply settles only.
    let job = jobs.job("fenced").unwrap().unwrap();
    jobs.apply("fenced", job.generation, &Event::Cancel)
        .unwrap();
    let canceled = 1 - removed;
    assert_eq!(
        jobs.settle(&attempts[canceled].id, Some(&answer))
            .unwrap()
            .result,
        None
    );
    assert!(
        !jobs
            .publish(&leases[canceled], &attempts[canceled].id)
            .unwrap()
    );
    let settled = jobs.job("fenced").unwrap().unwrap();
    assert_eq!(
        (settled.state, settled.calls.used, settled.calls.reserved),
        (State::Canceled, 4, 0)
    );
    assert_eq!(
        fixture.query(
            "RETURN COUNT { (:AGRMedia {id: 'removed'}) }, COUNT { (:AGRVideoFrame) },
                COUNT { (:AGRGeneratedText) },
                COUNT { MATCH (a:AGRAttempt {job_id: 'fenced'}) WHERE a.result IS NOT NULL },
                COUNT { MATCH (m:AGRMedia {id: 'canceled'}) WHERE m.current_description_id IS NULL }"
        ),
        [[json!(0), json!(0), json!(0), json!(0), json!(1)]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_describes_videos_from_archives_once() {
    use std::sync::atomic::AtomicUsize;
    static SENT: AtomicUsize = AtomicUsize::new(0);
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    for task in [Task::PhotoDescription, Task::VideoDescription] {
        preferences.assign(task, "fixture-omlx");
        preferences.set_model(task, "fixture-model", None);
    }
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::execution::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |call| match call {
            Call::Frame { ordinal, .. } => {
                SENT.fetch_add(1, Ordering::SeqCst);
                Reply::Answer(
                    json!({"title": "Archive clip", "observation": format!("Frame {ordinal}.")})
                        .to_string(),
                )
            }
            Call::Photo { .. } => Reply::Answer(
                json!({"title": "Photo", "description": "A synthetic photo."}).to_string(),
            ),
            other => panic!("unexpected call {other:?}"),
        },
    );
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let mut files = vec![];
    pair(&mut files, ENGLISH, "photo.jpg", OFFSET_JPEG.to_vec());
    pair(
        &mut files,
        ENGLISH,
        "short.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    // The video's sidecar starts the second part.
    let parts: Vec<String> = files
        .chunks(3)
        .enumerate()
        .map(|(index, part)| {
            let path = inputs
                .0
                .join(format!("takeout-20260101T000000Z-{:03}.tgz", index + 1));
            write_tgz(&path, &part.to_vec());
            path.to_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(parts.len(), 2);
    let zip = inputs.0.join("second.zip");
    write_zip(&zip, &files);
    let queue = open(&services, true);
    for (id, owner, archives) in [
        ("tgz-videos", "tgz@example.invalid", parts),
        (
            "zip-videos",
            "zip@example.invalid",
            vec![zip.to_str().unwrap().to_owned()],
        ),
    ] {
        let mut started = request(id, owner, inputs.0.as_path());
        started.payload = Payload::import(jobs::Selection::Archives(archives));
        queue.start(&started).unwrap();
        queue.run_next().unwrap();
        let done = job(&queue, id);
        assert_eq!(
            (done.state, done.calls.failed),
            (State::Done, 0),
            "{done:?}"
        );
    }
    // One canonical video, held by both accounts, described once from three frames.
    assert_eq!(SENT.load(Ordering::SeqCst), 3);
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia {kind: 'video'})
             RETURN COUNT { (m)<-[:AGR_COPY_OF]-(:AGRCopy) }, COUNT { (m)<-[:AGR_TEXT_OF]-() },
                 COUNT { (:AGRVideoFrame {media_id: m.id}) }"
        ),
        [[json!(2), json!(2), json!(3)]]
    );
    assert_eq!(
        fixture.query("MATCH (i:AGRIssue) WHERE i.code STARTS WITH 'video' RETURN count(i)"),
        [[json!(0)]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_stops_video_work_when_the_export_changes() {
    use std::sync::atomic::AtomicUsize;
    static SENT: AtomicUsize = AtomicUsize::new(0);
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    preferences.assign(Task::VideoDescription, "fixture-omlx");
    preferences.set_model(Task::VideoDescription, "fixture-model", None);
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::execution::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |call| {
            let Call::Frame { ordinal, .. } = call else {
                panic!("unexpected call {call:?}")
            };
            SENT.fetch_add(1, Ordering::SeqCst);
            // Stop the job while the second frame is in flight.
            if *ordinal == 1 {
                let jobs = Jobs(Arc::new(FixtureLibrary::new().open("app").unwrap()));
                let job = jobs.job("changing").unwrap().unwrap();
                jobs.apply("changing", job.generation, &Event::Interrupt(Reason::Owner))
                    .unwrap();
            }
            Reply::Answer(
                json!({"title": "Clip", "observation": format!("Frame {ordinal}.")}).to_string(),
            )
        },
    );
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let root = inputs.0.join("changing");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "clip.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/opening.mp4").to_vec(),
    );
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: changing@example.invalid\n",
    )
    .unwrap();
    let queue = open(&services, true);
    queue
        .start(&request("changing", "changing@example.invalid", &root))
        .unwrap();
    queue.run_next().unwrap();
    let stopped = job(&queue, "changing");
    assert_eq!(stopped.state, State::Stopped, "{stopped:?}");
    let sent = SENT.load(Ordering::SeqCst);
    assert!((2..8).contains(&sent), "{sent}");

    // The same path now holds other bytes.
    let mut changed = vec![];
    pair(
        &mut changed,
        ENGLISH,
        "clip.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    write_folder(&root, &changed);
    queue.resume("changing", stopped.generation).unwrap();
    queue.run_next().unwrap();
    let again = job(&queue, "changing");
    assert_eq!(
        (again.state, again.reason),
        (
            State::Stopped,
            Some(Reason::Source(Interruption::SourceChanged))
        ),
        "{again:?}"
    );
    assert_eq!(SENT.load(Ordering::SeqCst), sent);
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia {kind: 'video'})
             RETURN m.current_description_id IS NULL, COUNT { (m)<-[:AGR_TEXT_OF]-() },
                 COUNT { (:AGRVideoFrame {media_id: m.id}) }"
        ),
        [[json!(true), json!(0), json!(0)]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_drops_video_evidence_from_a_superseded_rendition() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    for task in [Task::VideoDescription, Task::BuildTriples] {
        preferences.assign(task, "fixture-omlx");
        preferences.set_model(task, "fixture-model", None);
    }
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::execution::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |call| {
            let Call::Frame { ordinal, .. } = call else {
                panic!("unexpected call {call:?}")
            };
            Reply::Answer(
                json!({"title": "Clip", "observation": format!("A white box in frame {ordinal}.")})
                    .to_string(),
            )
        },
    );
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let root = inputs.0.join("stale");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "short.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: stale@example.invalid\n",
    )
    .unwrap();
    let queue = open(&services, true);
    queue
        .start(&request("stale-import", "stale@example.invalid", &root))
        .unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "stale-import").state, State::Done);

    let store = queue.store();
    store
        .add(
            &store
                .analysis_request(None, false, "stale-analysis".into(), 5)
                .unwrap(),
        )
        .unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let lease = store.lease(&claim, 1).unwrap().remove(0);
    let input = store.analysis_input(&lease).unwrap().unwrap();
    // Three citable observations of the selected video at their own offsets, and its title as context.
    let fields: Vec<_> = input
        .fields
        .iter()
        .map(|e| (e.media == lease.task.item, e.field, e.offset))
        .collect();
    assert_eq!(
        fields,
        [
            (true, "observation", 0),
            (true, "observation", 25),
            (true, "observation", 50),
            (true, "video_title", 0)
        ]
    );
    // Eight full observations are longer than one photo description, and the
    // last one is still read.
    let resize = |text: &str, end: usize| {
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{}'}})
             MATCH (d:AGRGeneratedText {{id: m.current_description_id}})-[o:AGR_OBSERVES {{start: 50}}]->(:AGRVideoFrame)
             WITH d, o, d.text AS text, o.end AS end SET d.text = '{text}', o.end = {end} RETURN text, end",
            lease.task.item
        ))
    };
    let long = format!("{}{}", "a".repeat(50), "b".repeat(16_000));
    let saved = resize(&long, long.len());
    let last = &store.analysis_input(&lease).unwrap().unwrap().fields[2];
    assert_eq!((last.offset, last.text.as_str()), (50, &long[50..4050]));
    resize(
        &saved[0][0].as_str().unwrap().replace('\n', "\\n"),
        saved[0][1].as_u64().unwrap() as usize,
    );
    // A missing or foreign frame invalidates the current evidence set even
    // when the description text and revision are otherwise unchanged.
    let frame_key = fixture.query(&format!("MATCH (f:AGRVideoFrame {{media_id: '{}', ordinal: 1}}) SET f.media_id = 'foreign-video' RETURN f.key", lease.task.item))[0][0].as_str().unwrap().to_owned();
    assert!(store.analysis_input(&lease).unwrap().is_none());
    assert_eq!(store.analysis_estimate(None).unwrap()["all"], 0);
    fixture.query(&format!(
        "MATCH (f:AGRVideoFrame {{key: '{frame_key}'}}) SET f.media_id = '{}'",
        lease.task.item
    ));
    assert_eq!(
        store.analysis_input(&lease).unwrap().unwrap().signature,
        input.signature
    );
    let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
    // A later Import verifies other bytes for the video before the reply arrives.
    fixture.query(&format!(
        "MATCH (m:AGRMedia {{id: '{}'}}) SET m.photo_input = 'superseding-digest'",
        lease.task.item
    ));
    let reply = json!({"claims": [{"predicate": "depicts", "type": "thing", "value": "white box",
        "evidence": [{"input": 1, "quote": "white box"}]}]});
    store
        .settle(
            &attempt.id,
            Some(&json!({"signature": input.signature, "reply": reply.to_string()}).to_string()),
        )
        .unwrap();
    // The task settles by skipping the stale input, and nothing is published.
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert_eq!(
        fixture.query(
            "RETURN COUNT { (:AGRClaim) }, COUNT { ()-[:AGR_SUPPORTED_BY]->(:AGRVideoFrame) },
                COUNT { (:AGRAnalysisWork {job_id: 'stale-analysis', state: 'skipped'}) }"
        ),
        [[json!(0), json!(0), json!(1)]]
    );
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic videos"]
fn disposable_neo4j_reuses_verified_video_findings_after_repair() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let prefs = fixture.root.join("app");
    let mut preferences = ai::Preferences::default();
    let mut backend = ai::Backend::new("fixture-omlx".into(), ai::Kind::Omlx);
    backend.alias = "fixture-omlx".into();
    backend.endpoint = "http://127.0.0.1:8196".into();
    preferences.put_backend(backend);
    for task in [Task::VideoDescription, Task::BuildTriples] {
        preferences.assign(task, "fixture-omlx");
        preferences.set_model(task, "fixture-model", None);
    }
    agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready).unwrap();
    let ai = agr_ai::execution::Service::with_fixture(
        prefs.clone(),
        prefs.join("global_config.yaml"),
        |call| {
            let Call::Frame { ordinal, .. } = call else {
                panic!("unexpected call {call:?}")
            };
            Reply::Answer(
                json!({"title": "Clip", "observation": format!("A white box in frame {ordinal}. No people are visible.")})
                    .to_string(),
            )
        },
    );
    let services = crate::tests::services(fixture.open("app").unwrap(), Some(ai));
    let inputs = TempDirectory::new();
    let root = inputs.0.join("repair");
    let mut files = vec![];
    pair(
        &mut files,
        ENGLISH,
        "short.mp4",
        include_bytes!("../../../../../tests/fixtures/frames/short.mp4").to_vec(),
    );
    write_folder(&root, &files);
    fs::write(
        root.join("account.yaml"),
        "account: repair@example.invalid\n",
    )
    .unwrap();
    let queue = open(&services, true);
    queue
        .start(&request("repair-import", "repair@example.invalid", &root))
        .unwrap();
    queue.run_next().unwrap();
    assert_eq!(job(&queue, "repair-import").state, State::Done);

    let store = queue.store();
    store
        .add(
            &store
                .analysis_request(None, false, "repair-analysis".into(), 5)
                .unwrap(),
        )
        .unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let answer = |input: &agr_library::AnalysisInput, claims: serde_json::Value| {
        json!({"signature": input.signature, "reply": json!({"claims": claims}).to_string()})
            .to_string()
    };
    // The second frame supports the box. An exact quote with the negation
    // cropped out still cannot support people in the third frame.
    let lease = store.lease(&claim, 1).unwrap().remove(0);
    let input = store.analysis_input(&lease).unwrap().unwrap();
    let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
    let first = json!([
        {"predicate": "depicts", "type": "thing", "value": "white box",
         "evidence": [{"input": 1, "quote": "white box in frame 1"}]},
        {"predicate": "depicts", "type": "people", "value": "people",
         "evidence": [{"input": 2, "quote": "people are visible"}]}
    ]);
    store
        .settle(&attempt.id, Some(&answer(&input, first)))
        .unwrap();
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert_eq!(
        fixture.query("RETURN COUNT { (:AGRClaim) }"),
        [[json!(0)]],
        "a mismatch asks for repair first"
    );

    // The repair returns nothing usable, so the verified finding is kept.
    let lease = store.lease(&claim, 1).unwrap().remove(0);
    let input = store.analysis_input(&lease).unwrap().unwrap();
    assert!(
        input.feedback.as_ref().unwrap()["problems"][0]
            .as_str()
            .unwrap()
            .contains("explicitly says people are absent")
    );
    let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
    store
        .settle(&attempt.id, Some(&answer(&input, json!([]))))
        .unwrap();
    FAULT.set(Some(Fault::CommitReplyLost));
    // Analyze recovers the lost reply from its committed work receipt.
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert!(store.publish(&lease, &attempt.id).unwrap());
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(v)
             MATCH (c)-[:AGR_SUPPORTED_BY]->(f:AGRVideoFrame)
             RETURN v.text, collect(f.ordinal)"
        ),
        [[json!("white box"), json!([1])]]
    );

    store.finish_analysis(&claim).unwrap();
    store
        .add(
            &store
                .analysis_request(None, true, "empty-video-repair".into(), 5)
                .unwrap(),
        )
        .unwrap();
    let claim = store.claim().unwrap().unwrap().claim();
    let people = json!([{"predicate": "depicts", "type": "people", "value": "people",
        "evidence": [{"input": 2, "quote": "No people are visible"}]}]);
    for claims in [people, json!([])] {
        let lease = store.lease(&claim, 1).unwrap().remove(0);
        let input = store.analysis_input(&lease).unwrap().unwrap();
        let attempt = store.reserve(&lease, true, 5).unwrap().unwrap();
        store
            .settle(&attempt.id, Some(&answer(&input, claims)))
            .unwrap();
        assert!(store.publish(&lease, &attempt.id).unwrap());
    }
    store.finish_analysis(&claim).unwrap();
    assert_eq!(job(&queue, &claim.job_id).analysis.unwrap().succeeded, 1);
    assert_eq!(
        fixture.query("MATCH (c:AGRClaim {effective: true}) RETURN count(c)"),
        [[json!(0)]]
    );
}
