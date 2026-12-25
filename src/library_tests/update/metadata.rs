use super::*;

pub(super) fn places_viewer_metadata_on_the_capture_timeline(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    use agr_domain::{
        browse::Located,
        import::{Origin, Place},
    };

    let jobs = Jobs(library.clone());
    let account = Account::new("fixture@example.invalid").unwrap();
    let item = |name: &str, kind, route| VerifiedItem {
        account_id: "a".into(),
        item_id: name.into(),
        kind: Some(kind),
        document: 1,
        route,
    };
    let photo = item("metadata-photo", Kind::Photo, 1);
    let video = item("metadata-video", Kind::Video, 2);
    let observation_missing = item("metadata-unreadable", Kind::Video, 3);
    let start = |name: &str, item: &VerifiedItem| {
        jobs.begin_update(
            JobRequest {
                id: name.into(),
                account: account.clone(),
                payload: Payload::Update {
                    account_id: item.account_id.clone(),
                    start_item: item.item_id.clone(),
                    follow_up: None,
                },
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
            },
            None,
            15,
        )
        .unwrap()
        .0
    };
    let cancel = Cancel::default();
    let revision = library.suppression_revision().unwrap();
    let save = |claim: &_, previous: Option<&UpdateCheckpoint>, item, details, image| {
        writer(library)
            .commit(
                &Request {
                    claim,
                    step: previous.map_or(1, |saved| saved.step + 1),
                    cancel: &cancel,
                },
                PreparedStep {
                    suppression_revision: revision,
                    previous,
                    item,
                    details,
                    image,
                    suppression_only: false,
                },
            )
            .unwrap()
    };
    let owner = library.lock_playback().unwrap();
    let job = start("metadata-update", &photo);
    let claim = job.claim();
    let instant = 1_777_863_600_000;
    let original = agr_takeout::testing::jpeg(318);
    let place = Place::new(-33.5, 126.5, None);
    let first = save(
        &claim,
        None,
        &photo,
        Some(Details {
            filename: Some("metadata.jpg".into()),
            dimensions: Some((32, 64)),
            instant_ms: Some(instant),
            caption: Some("Synthetic viewer caption".into()),
            place,
            ..Details::default()
        }),
        Image::StoredPhoto(original.clone().into()),
    );
    let local_details = |time: &str| {
        Some(Details {
            local_time: Some(time.into()),
            ..Details::default()
        })
    };
    let second = save(
        &claim,
        Some(&first),
        &video,
        local_details("2026-05-04T12:00:00"),
        Image::Unavailable,
    );
    let third = save(
        &claim,
        Some(&second),
        &observation_missing,
        None,
        Image::Unavailable,
    );
    writer(library)
        .finish(
            &Request {
                claim: &claim,
                step: 4,
                cancel: &cancel,
            },
            &third,
        )
        .unwrap();

    let browse = fixture.browse(76);
    let preview = |item: &VerifiedItem| browse.viewer_preview("a", &item.item_id).unwrap().unwrap();
    let photo_id = preview(&photo).media_id().to_owned();
    let video_id = preview(&video).media_id().to_owned();
    let details = |id: &str| match browse.details(Some("a"), id).unwrap() {
        Located::Found(details) => details,
        other => panic!("missing Browse details: {other:?}"),
    };
    let shown = details(&photo_id);
    assert_eq!(shown.row.position.instant_ms, Some(instant));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    assert_eq!(shown.caption.as_deref(), Some("Synthetic viewer caption"));
    assert_eq!(shown.location, place);
    assert!(shown.location_from_viewer);
    let thumbnail = shown.row.thumbnail.unwrap();
    assert!(thumbnail.bytes <= agr_domain::media::THUMBNAIL_BYTES as u64);
    let shown = details(&video_id);
    assert_eq!(shown.row.position.instant_ms, None);
    assert_eq!(shown.row.local_time.as_deref(), Some("2026-05-04T12:00:00"));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    assert_eq!(shown.row.kind, "video");
    assert!(shown.row.thumbnail.is_none());
    for (id, expected) in [(&photo_id, Some(instant)), (&video_id, None)] {
        let Located::Found(page) = browse.around(Some("a"), id).unwrap() else {
            panic!("missing capture page for {id}");
        };
        assert_eq!(
            page.rows
                .iter()
                .find(|row| row.media_id() == id)
                .unwrap()
                .position
                .instant_ms,
            expected
        );
        assert!(
            page.rows
                .windows(2)
                .all(|pair| pair[0].position > pair[1].position)
        );
    }
    let missing = preview(&observation_missing);
    assert_eq!(missing.filename, "Google Photos item");
    assert!(missing.thumbnail.is_none());
    let issues = library.viewer_issues(&job.id, true, None, 48).unwrap();
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "image_unavailable" && issue.item.media_id() == video_id)
    );
    assert!(issues.iter().any(
        |issue| issue.code == "item_unreadable" && issue.item.media_id() == missing.media_id()
    ));

    let revise = |name, item, revised| {
        let corrected = start(name, item);
        let claim = corrected.claim();
        let saved = save(&claim, None, item, revised, Image::Retained);
        writer(library)
            .finish(
                &Request {
                    claim: &claim,
                    step: 2,
                    cancel: &cancel,
                },
                &saved,
            )
            .unwrap();
    };
    revise(
        "metadata-partial",
        &video,
        Some(Details {
            caption: Some("Synthetic video caption".into()),
            ..Details::default()
        }),
    );
    assert_eq!(
        details(&video_id).row.local_time.as_deref(),
        Some("2026-05-04T12:00:00")
    );
    revise(
        "metadata-correction",
        &video,
        local_details("2026-05-04T12:07:00"),
    );
    let shown = details(&video_id);
    assert_eq!(shown.row.local_time.as_deref(), Some("2026-05-04T12:07:00"));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    revise(
        "metadata-photo-partial",
        &photo,
        Some(Details {
            caption: Some("A later caption without a time".into()),
            ..Details::default()
        }),
    );
    let shown = details(&photo_id);
    assert_eq!(shown.row.position.instant_ms, Some(instant));
    assert_eq!(shown.capture_origin, Some(Origin::Viewer));
    assert_eq!(
        fixture.query(&format!(
            "MATCH (:AGRMedia {{id: '{photo_id}'}})<-[:AGR_COPY_OF]-(copy)
             RETURN copy.capture_ms, copy.capture_unknown"
        )),
        [[json!(instant), Value::Null]],
    );
    drop(owner);

    let export = agr_takeout::testing::TempDirectory::new();
    let imported_seconds = instant / 1_000 + 42;
    let files = vec![
        (
            format!("{}/metadata(1).jpg", agr_takeout::testing::ENGLISH),
            original,
        ),
        (
            format!(
                "{}/metadata.jpg.supplemental-metadata(1).json",
                agr_takeout::testing::ENGLISH
            ),
            agr_takeout::testing::sidecar(
                "metadata.jpg",
                imported_seconds,
                r#","description":"Synthetic Takeout caption""#,
            ),
        ),
    ];
    agr_takeout::testing::write_folder(&export.0, &files);
    std::fs::write(
        export.0.join("account.yaml"),
        format!("account: {}\n", account.address),
    )
    .unwrap();
    let import = jobs
        .add(&JobRequest {
            id: "metadata-takeout".into(),
            account,
            payload: Payload::import(Selection::Folder(export.0.to_string_lossy().into_owned())),
            limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
        })
        .unwrap();
    let claimed = jobs.claim().unwrap().unwrap();
    assert_eq!(claimed.id, import.id);
    assert_eq!(
        Runner(crate::library_tests::services(library)).run(&claimed, &cancel, &|_, _| {}),
        Outcome::Finished
    );
    assert_eq!(preview(&photo).media_id(), photo_id);
    let shown = details(&photo_id);
    assert_eq!(
        shown.row.position.instant_ms,
        Some(imported_seconds * 1_000)
    );
    assert_eq!(shown.capture_origin, Some(Origin::Sidecar));
    assert_eq!(shown.caption.as_deref(), Some("Synthetic Takeout caption"));
    assert_eq!(shown.row.thumbnail, Some(thumbnail));
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'metadata-photo'})<-[:AGR_OBSERVED_IN]-(o:AGRObservation {origin: 'viewer'})
             RETURN o.instant_ms, o.caption ORDER BY o.instant_ms"
        ),
        [
            [json!(instant), json!("Synthetic viewer caption")],
            [Value::Null, json!("A later caption without a time")],
        ],
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{photo_id}'}})<-[:AGR_COPY_OF]-(copy)
             RETURN copy.capture_ms, copy.capture_unknown"
        )),
        [[json!(imported_seconds * 1_000), Value::Null]],
    );
}
