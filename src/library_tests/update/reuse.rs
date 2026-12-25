use super::*;

pub(super) fn reuse_viewer_during_import(fixture: &FixtureLibrary, library: &Arc<Writable>) {
    let directory = agr_takeout::testing::TempDirectory::new();
    let prefix = agr_takeout::testing::ENGLISH;
    let sidecar = format!("{prefix}/image.webp.supplemental-metadata.json");
    let photo = include_bytes!("../../../tests/fixtures/pixel.webp").to_vec();
    agr_takeout::testing::write_folder(
        &directory.0,
        &vec![(format!("{prefix}/image.webp"), photo.clone())],
    );
    let jobs = Jobs(library.clone());
    let import = |name: &str, owner: &str| {
        std::fs::write(
            directory.0.join("account.yaml"),
            format!("account: {owner}\n"),
        )
        .unwrap();
        let queued = jobs
            .add(&JobRequest {
                id: name.into(),
                account: Account::new(owner).unwrap(),
                payload: Payload::import(Selection::Folder(
                    directory.0.to_string_lossy().into_owned(),
                )),
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
            })
            .unwrap();
        let claimed = jobs.claim().unwrap().unwrap();
        assert_eq!(claimed.id, queued.id);
        assert_eq!(
            Runner(crate::library_tests::services(library)).run(
                &claimed,
                &Cancel::default(),
                &|_, _| {}
            ),
            Outcome::Finished
        );
    };
    let lookup = || {
        fixture
            .query("MATCH (:AGRSource {viewer_item: 'item-a'})-[:AGR_SOURCE_OF]->(m) RETURN m.id")
    };
    let old = lookup();
    import("original-from-second-account", "second@example.invalid");
    let original = fixture.query("MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL RETURN m.id");
    assert_ne!(old, original);
    agr_takeout::testing::write_folder(
        &directory.0,
        &vec![(sidecar, agr_takeout::testing::sidecar("image.webp", 60, ""))],
    );
    // Tasks of the viewer-only item: one moves, one duplicates the kept item's, one is done.
    let (old_id, keep_id) = (
        old[0][0].as_str().unwrap(),
        original[0][0].as_str().unwrap(),
    );
    fixture.query(&format!(
        "CREATE (:AGRTask {{key: 'merge|{old_id}|caption', job_id: 'merge', item: '{old_id}',
             category: 'caption', state: 'leased', lease: 1, attempts: 2}})
         CREATE (:AGRAttempt {{id: 'merge|{old_id}|caption#2', task: 'merge|{old_id}|caption', result: 'x'}})
         CREATE (:AGRTask {{key: 'merge|{old_id}|labels', job_id: 'merge', item: '{old_id}',
             category: 'labels', state: 'waiting', wait: 'call_limit', attempts: 0}})
         CREATE (:AGRTask {{key: 'merge|{keep_id}|labels', job_id: 'merge', item: '{keep_id}',
             category: 'labels', state: 'ready', attempts: 1}})
         CREATE (:AGRTask {{key: 'merge|{old_id}|faces', job_id: 'merge', item: '{old_id}',
             category: 'faces', state: 'done', attempts: 1}})"
    ));
    fixture.query(&format!(
        "MATCH (keep:AGRMedia {{id: '{keep_id}'}})
         UNWIND ['merge-photo-free', 'merge-photo-duplicate', 'merge-photo-settled'] AS job
         CREATE (old:AGRTask {{key: job + '|{old_id}|photo_description', job_id: job, item: '{old_id}',
             category: 'photo_description', attempts: 2, photo_revision: keep.digest}})
         SET old.state = CASE job WHEN 'merge-photo-settled' THEN 'leased' ELSE 'done' END,
             old.photo_stage = CASE job WHEN 'merge-photo-settled' THEN null ELSE job + '#2' END
         CREATE (:AGRAttempt {{id: job + '#2', task: old.key, job_id: job,
             revision: keep.digest, settled: 'used', result: 'staged description'}})
         FOREACH (_ IN CASE job WHEN 'merge-photo-duplicate' THEN [1] ELSE [] END |
             CREATE (:AGRTask {{key: job + '|{keep_id}|photo_description', job_id: job, item: '{keep_id}',
                 category: 'photo_description', state: 'ready', attempts: 1, photo_revision: keep.digest}}))"
    ));
    import("takeout-after-update", "fixture@example.invalid");
    assert_eq!(lookup(), original);
    assert_eq!(
        fixture.query(&format!(
            "MATCH (t:AGRTask {{job_id: 'merge'}}) OPTIONAL MATCH (a:AGRAttempt {{task: t.key}})
             WITH t.item = '{keep_id}' AS kept, t, a
             RETURN kept, t.category, t.state, t.attempts, a.result ORDER BY kept, t.category"
        )),
        [
            [
                json!(false),
                json!("caption"),
                json!("failed"),
                json!(2),
                Value::Null
            ],
            [
                json!(false),
                json!("faces"),
                json!("done"),
                json!(1),
                Value::Null
            ],
            [
                json!(false),
                json!("labels"),
                json!("failed"),
                json!(0),
                Value::Null
            ],
            [
                json!(true),
                json!("caption"),
                json!("ready"),
                json!(2),
                Value::Null
            ],
            [
                json!(true),
                json!("labels"),
                json!("ready"),
                json!(1),
                Value::Null
            ],
        ]
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (t:AGRTask {{item: '{keep_id}'}}) WHERE t.job_id STARTS WITH 'merge-photo-'
             OPTIONAL MATCH (a:AGRAttempt {{task: t.key}})
             RETURN t.job_id, t.state, t.attempts, a.result ORDER BY t.job_id"
        )),
        [
            [
                json!("merge-photo-duplicate"),
                json!("ready"),
                json!(1),
                Value::Null
            ],
            [
                json!("merge-photo-free"),
                json!("ready"),
                json!(2),
                json!("staged description")
            ],
            [
                json!("merge-photo-settled"),
                json!("ready"),
                json!(2),
                json!("staged description")
            ],
        ]
    );
    assert_eq!(
        fixture.query(&format!(
            "MATCH (t:AGRTask {{item: '{old_id}'}}) WHERE t.job_id STARTS WITH 'merge-photo-'
             OPTIONAL MATCH (a:AGRAttempt {{task: t.key}}) RETURN count(t.photo_stage), count(a.result)"
        )),
        [[json!(0), json!(0)]]
    );
    fixture.query("MATCH (n:AGRTask|AGRAttempt) WHERE n.job_id = 'merge' OR n.id STARTS WITH 'merge|' DETACH DELETE n");
    fixture.query(
        "MATCH (n:AGRTask|AGRAttempt) WHERE n.job_id STARTS WITH 'merge-photo-' DETACH DELETE n",
    );
    assert_eq!(
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'item-a'})-[:AGR_NEXT]->(b) RETURN b.viewer_item"
        ),
        [[json!("item-b")]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL RETURN COUNT { (m)<-[:AGR_COPY_OF]-() }"
        ),
        [[json!(2)]]
    );
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) RETURN count(m)"),
        [[json!(2)]]
    );
    let capture_values = || {
        fixture.query(
            "MATCH (:AGRSource {viewer_item: 'item-a'})-[:AGR_SOURCE_OF]->(m)<-[:AGR_COPY_OF]-(c)
             RETURN c.capture_ms, c.capture_unknown ORDER BY c.account_id",
        )
    };
    assert_eq!(capture_values(), vec![vec![json!(60_000), Value::Null]; 2]);
    let session = "shared-capture-correction";
    {
        let _owner = library.lock_playback().unwrap();
        let (job, _) = jobs
            .begin_update(
                JobRequest {
                    id: session.into(),
                    account: Account::new("fixture@example.invalid").unwrap(),
                    payload: Payload::Update {
                        account_id: "a".into(),
                        start_item: "item-a".into(),
                        follow_up: None,
                    },
                    limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
                },
                None,
                15,
            )
            .unwrap();
        let saved = writer(library)
            .commit(
                &Request {
                    claim: &job.claim(),
                    step: 1,
                    cancel: &Cancel::default(),
                },
                PreparedStep {
                    suppression_revision: 0,
                    previous: None,
                    item: &VerifiedItem {
                        account_id: "a".into(),
                        item_id: "item-a".into(),
                        kind: Some(Kind::Photo),
                        document: 1,
                        route: 1,
                    },
                    details: Some(Details {
                        filename: Some("image.webp".into()),
                        dimensions: Some((1, 1)),
                        instant_ms: Some(180_000),
                        ..Details::default()
                    }),
                    image: Image::StoredPhoto(photo.into()),
                    suppression_only: false,
                },
            )
            .unwrap();
        assert_eq!((saved.added, saved.matched), (0, 1));
        Jobs(library.clone())
            .interrupt_update(&job, agr_domain::jobs::Reason::Owner)
            .unwrap();
    }
    assert_eq!(capture_values(), vec![vec![json!(180_000), Value::Null]; 2]);
    let confirmed = library
        .update_copies(session, false, None, 48)
        .unwrap()
        .unwrap();
    assert_eq!(confirmed.total, 1);
    assert_eq!(confirmed.rows[0].row.accounts.len(), 2);
    assert_eq!(
        library
            .update_copies(session, true, None, 48)
            .unwrap()
            .unwrap()
            .total,
        0
    );
    fixture.query("MATCH (source:AGRSource {viewer_item: 'item-a'}), (account:AGRAccount {key: 'second@example.invalid'})
         CREATE (candidate:AGRMedia {id: 'likely-copy', filename: 'likely.jpg', kind: 'photo'})
         CREATE (:AGRSource {key: 'likely-copy-source', account_id: account.id, match_utc: source.match_utc})-[:AGR_SOURCE_OF]->(candidate)
         CREATE (:AGRCopy {key: candidate.id + ':' + account.id, account_id: account.id, media_id: candidate.id, viewer_count: 0})-[:AGR_COPY_OF]->(candidate)");
    let likely = library
        .update_copies(session, true, None, 48)
        .unwrap()
        .unwrap();
    assert_eq!(likely.total, 1);
    assert_eq!(likely.rows[0].row.media_id(), "likely-copy");
    fixture.query("MATCH (m:AGRMedia {id: 'likely-copy'}) SET m.digest = 'different'");
    assert_eq!(
        library
            .update_copies(session, true, None, 48)
            .unwrap()
            .unwrap()
            .total,
        0
    );
}
