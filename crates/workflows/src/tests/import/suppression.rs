use super::*;

pub(super) fn suppress_removed_takeout_aliases(
    fixture: &FixtureLibrary,
    library: &Writable,
    root: &Path,
) {
    let owner = "suppressed@example.invalid";
    let qualified = "suppress-ID_1";
    let url = |id: &str| format!(r#","url":"https://photos.google.com/photo/{id}""#);
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    let markers = |group: &str| {
        fixture
            .query(&format!(
                "MATCH (m:AGRRemovalMarker)-[:AGR_MARKED_IN]->(g) WHERE g.id = '{group}'
                 RETURN m.key, m.kind ORDER BY m.kind"
            ))
            .into_iter()
            .map(|row| {
                (
                    row[0].as_str().unwrap().to_owned(),
                    row[1].as_str().unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };

    // The first export carries the qualified ID in its sidecar.
    let mut files = vec![];
    copy(
        &mut files,
        "2026",
        "removed.jpg",
        &jpeg(9001),
        TAKEN,
        &url(qualified),
    );
    let selection = folder(root, "suppression", owner, &files);
    let mut first = begin(library, "before-removal", owner, &selection);
    assert_eq!(run(library, &mut first, 10).totals.created, 1);
    let account = first.session.account_id.clone();
    let held = || media_by_path(library, &account);
    let removed_locator = first.source.work[0].locator.clone();
    let first_id = media_by_path(library, &account)
        .into_values()
        .next()
        .unwrap();
    let exact = Hasher::new("agr-source-v1")
        .field(account.as_bytes())
        .field(first.session.fingerprint.as_bytes())
        .field(removed_locator.as_bytes())
        .finish()
        .to_string();
    let alias = update::source_key(&account, qualified);
    let removal = library
        .remove(&Remove {
            command_id: "suppress-takeout".into(),
            library_id: library.library_id.clone(),
            media_id: first_id.clone(),
            revision: revision(),
        })
        .unwrap();
    // Removal marks the exact Takeout key and the viewer alias the qualified
    // ID derives, both scoped to this account.
    assert_eq!(
        markers(&removal.group_id),
        [
            (exact.clone(), "takeout".into()),
            (alias.clone(), "viewer".into())
        ]
    );

    // The same export re-imports suppressed through its exact key.
    let mut same = begin(library, "during-removal", owner, &selection);
    let suppressed = run(library, &mut same, 10);
    assert_eq!(
        (
            suppressed.totals.usable(),
            suppressed.totals.suppressed,
            suppressed.failed
        ),
        (0, 1, 0)
    );
    assert!(media_by_path(library, &account).is_empty());
    assert_eq!(codes(library, &same), ["completeness_unknown"]);
    // A fully suppressed re-import keeps the account's existing eligibility.
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (a:AGRAccount {{id: '{}'}}) RETURN a.imported",
            account
        )),
        [[json!(true)]]
    );

    // A different export bearing the same qualified ID suppresses through
    // its alias even though its exact keys are new.
    let mut renamed = vec![];
    copy(
        &mut renamed,
        "2026-new",
        "renamed.jpg",
        &jpeg(9002),
        TAKEN,
        &url(qualified),
    );
    let renamed = folder(root, "suppression-renamed", owner, &renamed);
    let mut renamed_import = begin(library, "alias-export", owner, &renamed);
    let suppressed = run(library, &mut renamed_import, 10);
    assert_eq!(
        (
            suppressed.totals.usable(),
            suppressed.totals.suppressed,
            suppressed.failed
        ),
        (0, 1, 0)
    );
    assert!(media_by_path(library, &account).is_empty());
    assert_eq!(codes(library, &renamed_import), ["completeness_unknown"]);

    // A marked entry whose media fails decoding suppresses without a
    // failure: the alias resolves before any decode outcome.
    let mut broken = vec![];
    copy(
        &mut broken,
        "2026-broken",
        "broken.jpg",
        b"not an image",
        TAKEN,
        &url(qualified),
    );
    let broken = folder(root, "suppression-broken", owner, &broken);
    let mut broken_import = begin(library, "decode-export", owner, &broken);
    let suppressed = run(library, &mut broken_import, 10);
    assert_eq!(
        (
            suppressed.totals.usable(),
            suppressed.totals.suppressed,
            suppressed.failed
        ),
        (0, 1, 0)
    );
    assert!(media_by_path(library, &account).is_empty());
    assert_eq!(codes(library, &broken_import), ["completeness_unknown"]);

    // A fully suppressed first import adds no usable item and leaves the
    // account not imported.
    let fresh = "fresh@example.invalid";
    let fresh_key = Account::new(fresh).unwrap().key;
    let fresh_alias = update::source_key("fresh-account", qualified);
    library.fixture_rows(&format!(
        "CREATE (g:AGRRemoval {{id: 'fresh-group', removed_ms: 1, accounts: []}})
         CREATE (:AGRRemovalMarker {{key: '{fresh_alias}', account_id: 'fresh-account', kind: 'viewer'}})-[:AGR_MARKED_IN]->(g)
         CREATE (:AGRAccount {{id: 'fresh-account', key: '{fresh_key}', address: '{fresh}', imported: false}})"
    ));
    // The fresh account imports its own copy of the same export.
    let fresh_selection = folder(root, "suppression-fresh", fresh, &files);
    let mut fresh_import = begin(library, "fresh-account", fresh, &fresh_selection);
    let done = run(library, &mut fresh_import, 10);
    assert_eq!(
        (done.totals.usable(), done.totals.suppressed, done.failed),
        (0, 1, 0)
    );
    assert_eq!(
        library.fixture_rows("MATCH (a:AGRAccount {id: 'fresh-account'}) RETURN a.imported"),
        [[json!(false)]]
    );
    assert!(media_by_path(library, "fresh-account").is_empty());
    assert_eq!(codes(library, &fresh_import), ["completeness_unknown"]);

    // The revision gate. A batch prepared before a removal commits keeps
    // its cursor until the retry settles it under the current revision.
    let mut doomed_files = vec![];
    copy(
        &mut doomed_files,
        "2026-doomed",
        "doomed.jpg",
        &jpeg(9005),
        TAKEN,
        "",
    );
    let doomed = folder(root, "suppression-doomed", owner, &doomed_files);
    let mut doomed_import = begin(library, "doomed", owner, &doomed);
    assert_eq!(run(library, &mut doomed_import, 10).totals.created, 1);

    let mut gate_files = vec![];
    copy(
        &mut gate_files,
        "2026-gate",
        "g1.jpg",
        &jpeg(9003),
        TAKEN,
        &url(qualified),
    );
    copy(
        &mut gate_files,
        "2026-gate",
        "g2.jpg",
        &jpeg(9004),
        TAKEN,
        "",
    );
    let gate = folder(root, "suppression-gate", owner, &gate_files);
    let mut both_files = vec![];
    copy(
        &mut both_files,
        "2026-both",
        "b1.jpg",
        &jpeg(9006),
        TAKEN,
        &url(qualified),
    );
    copy(
        &mut both_files,
        "2026-both",
        "b2.jpg",
        &jpeg(9007),
        TAKEN,
        &url(qualified),
    );
    let both = folder(root, "suppression-both", owner, &both_files);
    let mut gate = begin(library, "gate-revision", owner, &gate);
    let mut full = begin(library, "all-marked", owner, &both);
    // Preparation carries the qualified ID independently of the decode.
    let gate_items = vec![
        gate.prepare(library, 0).unwrap(),
        gate.prepare(library, 1).unwrap(),
    ];
    let full_items = vec![
        full.prepare(library, 0).unwrap(),
        full.prepare(library, 1).unwrap(),
    ];
    assert_eq!(gate_items[0].viewer_item.as_deref(), Some(qualified));
    assert_eq!(gate_items[1].viewer_item, None);
    assert_eq!(full_items[0].viewer_item.as_deref(), Some(qualified));
    assert_eq!(full_items[1].viewer_item.as_deref(), Some(qualified));
    let work_of = |attempt: &Attempt| {
        attempt.source.work[..2]
            .iter()
            .fold(Hasher::new("agr-batch-v1"), |hasher, work| {
                work.identify(hasher)
            })
            .finish()
    };
    let stale = library.suppression_revision().unwrap();
    let doomed_id = media_by_path(library, &account)
        .into_values()
        .next()
        .unwrap();
    let doomed_removal = library
        .remove(&Remove {
            command_id: "doomed".into(),
            library_id: library.library_id.clone(),
            media_id: doomed_id,
            revision: revision(),
        })
        .unwrap();
    // The doomed removal only moves the revision, so its group clears again.
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-doomed".into(),
            library_id: library.library_id.clone(),
            group_id: doomed_removal.group_id,
        })
        .unwrap();
    // The removal committed after preparation. The mixed batch prepared
    // under the old revision writes nothing.
    let stale_batch = Batch {
        claim: &gate.claim,
        session: &gate.session,
        key: "gate",
        from: 0,
        to: 2,
        work: work_of(&gate),
        items: &gate_items,
        suppression_revision: stale,
        started: std::time::Instant::now(),
    };
    assert_eq!(
        library.commit_batch(&stale_batch),
        Err(ImportError::SuppressionChanged)
    );
    assert_eq!(session(library, "gate-revision").progress.cursor, 0);
    assert_eq!(session(library, "gate-revision").progress.totals.issues, 1);
    assert_eq!(library.batch_receipt(&stale_batch), Ok(None));
    assert!(!held().contains_key(gate.source.work[0].locator.as_str()));
    assert!(!held().contains_key(gate.source.work[1].locator.as_str()));
    // A fully marked batch settles against the stale revision without
    // publishing its prepared images.
    let settled = library
        .commit_batch(&Batch {
            claim: &full.claim,
            session: &full.session,
            key: "full",
            from: 0,
            to: 2,
            work: work_of(&full),
            items: &full_items,
            suppression_revision: stale,
            started: std::time::Instant::now(),
        })
        .unwrap();
    assert_eq!(
        (
            settled.cursor,
            settled.totals.suppressed,
            settled.totals.usable(),
            settled.failed
        ),
        (2, 2, 0, 0)
    );
    assert!(!held().contains_key(full.source.work[0].locator.as_str()));
    assert!(!held().contains_key(full.source.work[1].locator.as_str()));
    assert_eq!(codes(library, &full), ["completeness_unknown"]);
    full.finish(library, 2, "finish").unwrap();
    // The retry of the mixed batch at the current revision suppresses the
    // marked entry once and keeps the other entry's ordinary outcome.
    let receipt = library
        .commit_batch(&Batch {
            claim: &gate.claim,
            session: &gate.session,
            key: "gate",
            from: 0,
            to: 2,
            work: work_of(&gate),
            items: &gate_items,
            suppression_revision: library.suppression_revision().unwrap(),
            started: std::time::Instant::now(),
        })
        .unwrap();
    assert_eq!(
        (
            receipt.cursor,
            receipt.totals.created,
            receipt.totals.suppressed,
            receipt.totals.reused,
            receipt.totals.skipped,
            receipt.totals.issues,
            receipt.failed
        ),
        (2, 1, 1, 0, 0, 1, 0)
    );
    // The retry attached the ordinary entry's thumbnail to its record and
    // created no record for the suppressed entry.
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (s:AGRSource {{locator: '{}'}})-[:AGR_SOURCE_OF]->(m)
             RETURN m.thumbnail IS NOT NULL",
            gate.source.work[1].locator
        )),
        [[json!(true)]]
    );
    assert!(held().contains_key(gate.source.work[1].locator.as_str()));
    assert!(!held().contains_key(gate.source.work[0].locator.as_str()));
    gate.finish(library, 2, "finish").unwrap();

    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-takeout".into(),
            library_id: library.library_id.clone(),
            group_id: removal.group_id.clone(),
        })
        .unwrap();
    // The cleared group leaves only the fresh account's seeded marker.
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRRemovalMarker) RETURN m.key = '{alias}', m.kind"
        )),
        [[json!(false), json!("viewer")]]
    );

    // After Allow reimport the same export imports a fresh record.
    let mut again = begin(library, "after-removal", owner, &selection);
    let done = run(library, &mut again, 10);
    assert_eq!((done.totals.created, done.totals.suppressed), (1, 0));
    let new_id = media_by_path(library, &account)
        .into_iter()
        .find(|(locator, _)| locator == removed_locator.as_str())
        .map(|(_, id)| id)
        .unwrap();
    assert_ne!(new_id, first_id);

    // Removing the reimported record again marks its keys in a later group,
    // and replaying the first Allow command changes nothing.
    let later = library
        .remove(&Remove {
            command_id: "suppress-reimport".into(),
            library_id: library.library_id.clone(),
            media_id: new_id.clone(),
            revision: revision(),
        })
        .unwrap();
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-takeout".into(),
            library_id: library.library_id.clone(),
            group_id: removal.group_id,
        })
        .unwrap();
    assert_eq!(
        markers(&later.group_id),
        [(exact, "takeout".into()), (alias.clone(), "viewer".into())]
    );

    // Another account importing its own copy of the same export is not
    // suppressed by the account-scoped markers.
    let before = media_by_path(library, &account);
    let outsider_selection = folder(
        root,
        "suppression-outsider",
        "outsider@example.invalid",
        &files,
    );
    let mut outsider = begin(
        library,
        "isolation",
        "outsider@example.invalid",
        &outsider_selection,
    );
    let done = run(library, &mut outsider, 10);
    assert_eq!(done.totals.created, 1);
    let outsider_id = media_by_path(library, &outsider.session.account_id)
        .into_values()
        .next()
        .unwrap();
    assert_ne!(outsider_id, new_id);
    assert_eq!(media_by_path(library, &account), before);

    // An Allow reimport that lands after preparation clears the marker the
    // batch would suppress with, so the stale batch retries as ordinary
    // work at the current revision.
    let mut crossing = vec![];
    copy(
        &mut crossing,
        "2026-cross",
        "c1.jpg",
        &jpeg(9008),
        TAKEN,
        &url(qualified),
    );
    copy(
        &mut crossing,
        "2026-cross",
        "c2.jpg",
        &jpeg(9009),
        TAKEN,
        "",
    );
    let crossing = folder(root, "suppression-cross", owner, &crossing);
    let mut cross = begin(library, "allow-cross", owner, &crossing);
    let cross_items = vec![
        cross.prepare(library, 0).unwrap(),
        cross.prepare(library, 1).unwrap(),
    ];
    assert_eq!(cross_items[0].viewer_item.as_deref(), Some(qualified));
    let stale = library.suppression_revision().unwrap();
    library
        .allow_reimport(&AllowReimport {
            command_id: "allow-reimport".into(),
            library_id: library.library_id.clone(),
            group_id: later.group_id,
        })
        .unwrap();
    assert_eq!(
        library.commit_batch(&Batch {
            claim: &cross.claim,
            session: &cross.session,
            key: "cross",
            from: 0,
            to: 2,
            work: work_of(&cross),
            items: &cross_items,
            suppression_revision: stale,
            started: std::time::Instant::now(),
        }),
        Err(ImportError::SuppressionChanged)
    );
    assert_eq!(session(library, "allow-cross").progress.cursor, 0);
    let receipt = library
        .commit_batch(&Batch {
            claim: &cross.claim,
            session: &cross.session,
            key: "cross",
            from: 0,
            to: 2,
            work: work_of(&cross),
            items: &cross_items,
            suppression_revision: library.suppression_revision().unwrap(),
            started: std::time::Instant::now(),
        })
        .unwrap();
    assert_eq!(
        (
            receipt.cursor,
            receipt.totals.created,
            receipt.totals.suppressed,
            receipt.totals.issues,
            receipt.failed
        ),
        (2, 2, 0, 1, 0)
    );
    assert!(held().contains_key(cross.source.work[0].locator.as_str()));
    assert!(held().contains_key(cross.source.work[1].locator.as_str()));
    cross.finish(library, 2, "finish").unwrap();
    // Only the fresh account's seeded marker remains.
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRRemovalMarker) RETURN m.key = '{fresh_alias}', m.account_id"
        )),
        [[json!(true), json!("fresh-account")]]
    );

    // A conflicting alias marker: the qualified ID's alias carries a marker
    // while the exact key still binds to a surviving record, so ordinary
    // matching keeps that binding and reuses both records.
    library.fixture_rows(&format!(
        "CREATE (g:AGRRemoval {{id: 'conflict-group', removed_ms: 2, accounts: []}})
         CREATE (:AGRRemovalMarker {{key: '{alias}', account_id: '{account}', kind: 'viewer'}})-[:AGR_MARKED_IN]->(g)"
    ));
    let before = held();
    let mut conflict = begin(library, "conflicting-reimport", owner, &crossing);
    let done = run(library, &mut conflict, 10);
    assert_eq!(
        (
            done.totals.created,
            done.totals.reused,
            done.totals.suppressed,
            done.failed
        ),
        (0, 2, 0, 0)
    );
    assert_eq!(codes(library, &conflict), ["completeness_unknown"]);
    assert_eq!(held(), before);
    // The two seeded markers are the only ones left.
    assert_eq!(
        fixture.query(&format!(
            "MATCH (m:AGRRemovalMarker)
             RETURN m.key = '{fresh_alias}' AS fresh, m.key = '{alias}' AS conflict,
                    m.account_id
             ORDER BY m.account_id"
        )),
        [
            [json!(false), json!(true), json!(account)],
            [json!(true), json!(false), json!("fresh-account")]
        ]
    );
}
