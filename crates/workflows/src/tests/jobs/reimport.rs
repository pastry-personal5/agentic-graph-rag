use super::*;

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_reimports_removed_photos() {
    use agr_domain::removal::{AllowReimport, RemovalStore, Remove};

    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let reader = fixture.browse(1);
    let coverage = || {
        let snapshot = reader.consistent(|db| db.status_coverage()).unwrap();
        assert_eq!(snapshot.started, snapshot.observed);
        (snapshot.observed, snapshot.value)
    };
    let mut library = Arc::new(fixture.open("app").unwrap());
    let inputs = TempDirectory::new();
    let owner = "reimport@example.invalid";
    let folder = export(&inputs.0, "reimport", owner, 1..3);
    let mut queue = open(&library, true);
    let run = |queue: &Queue, id: &str| {
        assert!(queue.run_next().unwrap());
        let job = job(queue, id);
        assert_eq!(job.state, State::Done);
        job.progress.unwrap().totals
    };
    let remove = |library: &Writable, command: &str, media: &str| {
        let rows = fixture.query("MATCH (l:AGRLibrary) RETURN l.revision");
        library
            .remove(&Remove {
                command_id: command.into(),
                media_id: media.into(),
                library_id: library.library_id.clone(),
                revision: rows[0][0].as_u64().unwrap(),
            })
            .unwrap();
    };
    let media = || {
        fixture.query(
            "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m:AGRMedia)
         RETURN s.locator, m.id ORDER BY s.locator",
        )
    };
    let empty_revision = coverage().0;
    queue.start(&request("original", owner, &folder)).unwrap();
    assert_eq!(run(&queue, "original").created, 2);
    let (imported_revision, imported) = coverage();
    assert!(imported_revision > empty_revision);
    assert_eq!(imported.unique.total, 2);
    assert_eq!(imported.accounts[0].counts.import_only, 2);
    let original = media();
    let first = original[0][1].as_str().unwrap();
    let second = original[1][1].as_str().unwrap();
    remove(&library, "first-removal", first);
    let (removed_revision, removed) = coverage();
    assert!(removed_revision > imported_revision);
    assert_eq!(removed.unique.total, 1);

    queue.start(&request("unchecked", owner, &folder)).unwrap();
    let counts = run(&queue, "unchecked");
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (0, 1, 1)
    );
    assert_eq!(coverage().1.unique.total, 1);

    let checked = Request {
        payload: Payload::Import {
            selection: selection(&folder),
            reimport: true,
            look_up_capture_places: true,
            follow_up: None,
        },
        ..request("checked", owner, &folder)
    };
    queue.start(&checked).unwrap();
    assert_eq!(
        queue.start(&request("checked", owner, &folder)),
        Err(StoreError::Rejected)
    );
    for conflicting in [
        Request {
            limit: checked.limit + 1,
            ..checked.clone()
        },
        Request {
            account: Account::new("different@example.invalid").unwrap(),
            ..checked.clone()
        },
        Request {
            payload: Payload::Import {
                selection: selection(&inputs.0),
                reimport: true,
                look_up_capture_places: true,
                follow_up: None,
            },
            ..checked.clone()
        },
    ] {
        assert_eq!(queue.start(&conflicting), Err(StoreError::Rejected));
    }
    let accepted = job(&queue, "checked");
    queue
        .limit("checked", accepted.generation, checked.limit + 1)
        .unwrap();
    assert_eq!(
        queue.start(&checked).unwrap().calls.limit,
        Some(checked.limit + 1)
    );
    remove(&library, "late-removal", second);
    let (cleared_revision, cleared) = coverage();
    assert!(cleared_revision > removed_revision);
    assert_eq!(cleared.unique.total, 0);
    drop(queue);
    drop(library);

    library = Arc::new(fixture.open("app").unwrap());
    queue = open(&library, true);
    let stopped = job(&queue, "checked");
    assert!(stopped.payload.reimports_removed_photos());
    queue.resume("checked", stopped.generation).unwrap();
    assert_eq!(coverage().0, cleared_revision);
    let counts = run(&queue, "checked");
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (1, 0, 1)
    );
    let (restored_revision, restored_coverage) = coverage();
    assert!(restored_revision > cleared_revision);
    assert_eq!(restored_coverage.unique.total, 1);
    assert_eq!(restored_coverage.accounts[0].counts.import_only, 1);
    let restored = media();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0][0], original[0][0]);
    assert_ne!(restored[0][1], original[0][1]);

    let repeat = Request {
        id: "checked-again".into(),
        ..checked
    };
    queue.start(&repeat).unwrap();
    let claimed = queue.store().claim().unwrap().unwrap();
    assert_eq!(claimed.id, repeat.id);
    let claim = claimed.claim();
    let Opened::Ready(mut attempt) = start(
        &library,
        &claim,
        &claimed.account,
        Selection::from(claimed.payload.export().unwrap()),
        Limits::default(),
        crate::tests::media(),
    )
    .unwrap() else {
        panic!("expected an open reimport");
    };
    let revision = library.suppression_revision().unwrap();
    let items = vec![
        attempt.prepare(&library, 0).unwrap(),
        attempt.prepare(&library, 1).unwrap(),
    ];
    let work = attempt
        .source
        .work
        .iter()
        .fold(Hasher::new("agr-batch-v1"), |hasher, item| {
            item.identify(hasher)
        })
        .finish();
    remove(&library, "removed-again", restored[0][1].as_str().unwrap());
    let stale = Batch {
        claim: &claim,
        session: &attempt.session,
        key: "batch-0",
        from: 0,
        to: 2,
        work,
        items: &items,
        suppression_revision: revision,
        started: std::time::Instant::now(),
    };
    assert_eq!(
        library.commit_batch(&stale),
        Err(ImportError::SuppressionChanged)
    );
    assert_eq!(library.batch_receipt(&stale), Ok(None));
    attempt.prepared = Some((0, 2, revision, items));
    let counts = attempt.run_batch(&library, 0, "batch-0", 2).unwrap().totals;
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (1, 0, 1)
    );
    attempt.finish(&library, 2, "finish").unwrap();

    // Allowing the earlier removal must never clear the later removal.
    let allow = |group: &str| {
        library
            .allow_reimport(&AllowReimport {
                command_id: format!("allow-{group}"),
                library_id: library.library_id.clone(),
                group_id: group.into(),
            })
            .unwrap();
    };
    allow("first-removal");
    queue
        .start(&request("after-old-allow", owner, &folder))
        .unwrap();
    assert_eq!(run(&queue, "after-old-allow").suppressed, 2);

    // Every export names its own account, so this account imports its own
    // copy. The bytes and paths match, keeping the exact keys that connect
    // these entries to the same removals.
    let other_folder = export(&inputs.0, "reimport-other", "other@example.invalid", 1..3);
    let other = request("other-account", "other@example.invalid", &other_folder);
    queue.start(&other).unwrap();
    let counts = run(&queue, "other-account");
    assert_eq!(
        (counts.created, counts.reused, counts.suppressed),
        (1, 1, 0)
    );

    // A different export has new exact keys. Only the account-scoped
    // qualified viewer ID connects its entries to the removal.
    let alias_owner = "alias@example.invalid";
    let alias_export = |name: &str, filename: &str, bytes: Vec<u8>| {
        let root = inputs.0.join(name);
        let files = vec![
            (format!("{ENGLISH}/{filename}"), bytes),
            (
                format!("{ENGLISH}/{filename}.supplemental-metadata.json"),
                sidecar(
                    filename,
                    1_777_863_600,
                    r#","url":"https://photos.google.com/photo/reimport-qualified""#,
                ),
            ),
        ];
        write_folder(&root, &files);
        fs::write(
            root.join("account.yaml"),
            format!("account: {alias_owner}\n"),
        )
        .unwrap();
        root
    };
    let alias_original = alias_export("alias-original", "original.jpg", jpeg(73));
    queue
        .start(&request("alias-original", alias_owner, &alias_original))
        .unwrap();
    assert_eq!(run(&queue, "alias-original").created, 1);
    let alias_media = fixture.query(
        "MATCH (:AGRSource {viewer_item:'reimport-qualified'})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN m.id",
    );
    remove(
        &library,
        "remove-alias",
        alias_media[0][0].as_str().unwrap(),
    );
    let renamed = alias_export("alias-renamed", "renamed.jpg", jpeg(73));
    queue
        .start(&request("alias-unchecked", alias_owner, &renamed))
        .unwrap();
    assert_eq!(run(&queue, "alias-unchecked").suppressed, 1);
    let checked_alias = |id: &str, root: &Path| Request {
        payload: Payload::Import {
            selection: selection(root),
            reimport: true,
            look_up_capture_places: true,
            follow_up: None,
        },
        ..request(id, alias_owner, root)
    };
    let broken = alias_export("alias-broken", "broken.jpg", b"invalid JPEG".to_vec());
    queue
        .start(&checked_alias("alias-broken", &broken))
        .unwrap();
    let counts = run(&queue, "alias-broken");
    assert_eq!((counts.created, counts.suppressed), (0, 1));
    queue
        .start(&checked_alias("alias-checked", &renamed))
        .unwrap();
    let counts = run(&queue, "alias-checked");
    assert_eq!((counts.created, counts.suppressed), (1, 0));
    let alias_media = fixture.query(
        "MATCH (:AGRSource {viewer_item:'reimport-qualified'})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN m.id",
    );
    remove(
        &library,
        "remove-alias-again",
        alias_media[0][0].as_str().unwrap(),
    );
    allow("remove-alias");
    queue
        .start(&request(
            "alias-after-old-allow",
            alias_owner,
            &alias_original,
        ))
        .unwrap();
    assert_eq!(run(&queue, "alias-after-old-allow").suppressed, 1);
    allow("remove-alias-again");
    queue
        .start(&request(
            "alias-after-new-allow",
            alias_owner,
            &alias_original,
        ))
        .unwrap();
    assert_eq!(run(&queue, "alias-after-new-allow").created, 1);
}
