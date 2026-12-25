use super::*;

pub(super) fn reconciles_a_qualified_id_during_reimport(
    fixture: &FixtureLibrary,
    library: &Arc<Writable>,
) {
    let account = Account::new("fixture@example.invalid").unwrap();
    let jobs = Jobs(library.clone());
    let export = agr_takeout::testing::TempDirectory::new();
    let mut files = vec![];
    let original = agr_takeout::testing::jpeg(901);
    agr_takeout::testing::pair(
        &mut files,
        agr_takeout::testing::ENGLISH,
        "qualified.jpg",
        original.clone(),
    );
    agr_takeout::testing::pair(
        &mut files,
        agr_takeout::testing::ENGLISH,
        "qualified-alias.jpg",
        original.clone(),
    );
    agr_takeout::testing::pair(
        &mut files,
        agr_takeout::testing::ENGLISH,
        "qualified-conflict.jpg",
        agr_takeout::testing::jpeg(902),
    );
    for (name, id) in [
        ("qualified.jpg", "fixture-qualified-id"),
        ("qualified-alias.jpg", "fixture-qualified-alias"),
    ] {
        let path = format!(
            "{}/{name}.supplemental-metadata.json",
            agr_takeout::testing::ENGLISH
        );
        let (_, bytes) = files.iter_mut().find(|(entry, _)| entry == &path).unwrap();
        *bytes = agr_takeout::testing::sidecar(
            name,
            1_777_863_600,
            &format!(r#","url":"https://photos.google.com/photo/{id}""#),
        );
    }
    agr_takeout::testing::write_folder(&export.0, &files);
    std::fs::write(
        export.0.join("account.yaml"),
        format!("account: {}\n", account.address),
    )
    .unwrap();
    let cancel = Cancel::default();
    let import = |id: &str| {
        let queued = jobs
            .add(&JobRequest {
                id: id.into(),
                account: account.clone(),
                payload: Payload::import(Selection::Folder(
                    export.0.to_string_lossy().into_owned(),
                )),
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
            })
            .unwrap();
        let job = jobs.claim().unwrap().unwrap();
        assert_eq!(job.id, queued.id);
        assert_eq!(
            Runner(crate::library_tests::services(library)).run(&job, &cancel, &|_, _| {}),
            Outcome::Finished
        );
    };
    import("qualified-initial");
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {kind: 'takeout', account_id: 'a'})
             WHERE s.viewer_item STARTS WITH 'fixture-qualified-'
             RETURN s.viewer_item ORDER BY s.viewer_item"
        ),
        [
            [json!("fixture-qualified-alias")],
            [json!("fixture-qualified-id")]
        ]
    );
    fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', title: 'qualified.jpg'})
         REMOVE s.viewer_item, s.title, s.match_utc, s.match_local",
    );

    let owner = library.lock_playback().unwrap();
    let update = |id: &str, item_id: &str, details| {
        let item = VerifiedItem {
            account_id: "a".into(),
            item_id: item_id.into(),
            kind: Some(Kind::Photo),
            document: 1,
            route: 1,
        };
        let (job, _) = jobs
            .begin_update(
                JobRequest {
                    id: id.into(),
                    account: account.clone(),
                    payload: Payload::Update {
                        account_id: "a".into(),
                        start_item: item_id.into(),
                        follow_up: None,
                    },
                    limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
                },
                None,
                15,
            )
            .unwrap();
        let claim = job.claim();
        let request = |step| Request {
            claim: &claim,
            step,
            cancel: &cancel,
        };
        let saved = writer(library)
            .commit(
                &request(1),
                PreparedStep {
                    suppression_revision: library.suppression_revision().unwrap(),
                    previous: None,
                    item: &item,
                    details,
                    image: Image::StoredPhoto(original.clone().into()),
                    suppression_only: false,
                },
            )
            .unwrap();
        writer(library).finish(&request(2), &saved).unwrap();
        saved
    };
    let fallback = Details {
        local_time: Some("2026-05-04T12:07:00".into()),
        ..Details::default()
    };
    let first = update("qualified-viewer", "fixture-qualified-id", Some(fallback));
    assert_eq!(first.added, 1);
    let bindings = || {
        fixture.query(
            "MATCH (s:AGRSource {viewer_item: 'fixture-qualified-id'})-[:AGR_SOURCE_OF]->(m)
         RETURN s.kind, m.id, m.digest ORDER BY s.kind, m.id",
        )
    };
    let before = fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', account_id: 'a'})-[:AGR_SOURCE_OF]->(m)
         WHERE s.path ENDS WITH '/qualified.jpg'
         RETURN s.kind, m.id, m.digest",
    );
    assert_eq!(before.len(), 1);
    assert_ne!(before[0][1], bindings()[0][1]);
    drop(owner);
    let counts = || {
        fixture.query("MATCH (m:AGRMedia) RETURN count(m), sum(COUNT { (m)<-[:AGR_SOURCE_OF]-(:AGRSource {kind: 'takeout'}) })")
    };
    let before_counts = counts();
    import("qualified-reimport");
    assert_eq!(
        bindings(),
        [
            before[0].clone(),
            vec![json!("viewer"), before[0][1].clone(), before[0][2].clone()]
        ]
    );
    let after_counts = counts();
    assert_eq!(
        after_counts[0][0].as_u64(),
        before_counts[0][0].as_u64().map(|n| n - 1)
    );
    assert_eq!(after_counts[0][1], before_counts[0][1]);
    assert_eq!(fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', viewer_item: 'fixture-qualified-id'})-[:AGR_SOURCE_OF]->(m)
         RETURN s.title, s.match_utc IS NOT NULL, m.local_time,
                m.viewer_local IS NOT NULL"
    ), [[json!("qualified.jpg"), json!(true), json!("2026-05-04T12:07:00"), json!(true)]]);

    fixture.query(
        "MATCH (account:AGRAccount {key: 'second@example.invalid'}), (s:AGRSource {kind: 'takeout'})
         WHERE s.account_id = account.id
         SET s.viewer_item = 'fixture-qualified-alias'",
    );
    let owner = library.lock_playback().unwrap();
    let alias = update("qualified-alias-viewer", "fixture-qualified-alias", None);
    assert_eq!((alias.added, alias.matched), (0, 1));
    drop(owner);
    assert_eq!(
        fixture.query(
            "MATCH (s:AGRSource {kind: 'viewer', account_id: 'a'})-[:AGR_SOURCE_OF]->(m)
         WHERE s.viewer_item IN ['fixture-qualified-id', 'fixture-qualified-alias']
         RETURN count(s), count(DISTINCT m)"
        ),
        [[json!(2), json!(1)]]
    );

    fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', title: 'qualified-conflict.jpg'})
         SET s.viewer_item = 'fixture-qualified-id'",
    );
    let conflicts = bindings();
    let same_counts = counts();
    import("qualified-conflicting-reimport");
    assert_eq!(bindings(), conflicts);
    assert_eq!(counts(), same_counts);
    assert_eq!(
        fixture.query(
            "MATCH (run:AGRImport {request_id: 'qualified-conflicting-reimport'})
         MATCH (i:AGRIssue {import_id: run.id, code: 'ambiguous_media'})
         WHERE i.locator CONTAINS 'qualified-conflict.jpg'
         RETURN count(DISTINCT run), count(i)"
        ),
        [[json!(1), json!(1)]]
    );
    fixture.query(
        "MATCH (s:AGRSource {kind: 'takeout', account_id: 'a'})
         WHERE s.title IN ['qualified-alias.jpg', 'qualified-conflict.jpg']
         SET s.viewer_item = 'fixture-qualified-ambiguous'",
    );
    let _owner = library.lock_playback().unwrap();
    let ambiguous = update(
        "qualified-ambiguous-viewer",
        "fixture-qualified-ambiguous",
        None,
    );
    assert_eq!((ambiguous.added, ambiguous.matched), (1, 0));
    let issues = library
        .viewer_issues("qualified-ambiguous-viewer", false, None, 48)
        .unwrap();
    assert_eq!(
        issues
            .iter()
            .map(|issue| issue.code.as_str())
            .collect::<Vec<_>>(),
        ["ambiguous_media"]
    );
}
