use super::*;

/// Stage 6 "Takeout commits first": the second account attaches its copies
/// after a confirmation was prepared, the prepared confirmation goes stale,
/// and a fresh confirmation removes every committed copy and key, including
/// the new account's provenance.
pub(super) fn commits_before_confirmation(
    fixture: &FixtureLibrary,
    library: &Writable,
    root: &Path,
) {
    let owner = "confirm-owner@example.invalid";
    let late = "confirm-late@example.invalid";
    let qualified = "confirm-ID_1";
    let url = |id: &str| format!(r#","url":"https://photos.google.com/photo/{id}""#);
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    let mut files = vec![];
    copy(
        &mut files,
        "2026",
        "confirm.jpg",
        &jpeg(9101),
        TAKEN,
        &url(qualified),
    );
    copy(&mut files, "2026", "plain.jpg", &jpeg(9102), TAKEN, "");
    // Each account imports its own copy of the export; the identical bytes
    // keep the qualified photo's keys connected across accounts.
    let first_selection = folder(root, "confirmation-first", owner, &files);
    let late_selection = folder(root, "confirmation-late", late, &files);

    // The owner's import commits the two records the race revolves around.
    let mut first = begin(library, "confirm-first", owner, &first_selection);
    assert_eq!(run(library, &mut first, 10).totals.created, 2);
    let account = first.session.account_id.clone();
    let held = |id: &str| media_by_path(library, id);
    let removed_locator = first.source.work[0].locator.clone();
    let survivor_locator = first.source.work[1].locator.clone();
    let confirm_id = held(&account)[removed_locator.as_str()].clone();
    let survivor_id = held(&account)[survivor_locator.as_str()].clone();
    // The Browse confirmation binds the qualified photo's media ID and the
    // revision it was displayed at.
    let snapshot = revision();

    // The second account attaches its copies through Import: the same records
    // gain its provenance and the revision passes the snapshot.
    let mut second = begin(library, "confirm-late", late, &late_selection);
    let done = run(library, &mut second, 10);
    assert_eq!((done.totals.created, done.totals.reused), (0, 2));
    let other = second.session.account_id.clone();
    let mut expected = [&confirm_id, &survivor_id];
    expected.sort_unstable();
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (c:AGRCopy)-[:AGR_COPY_OF]->(m:AGRMedia)
             WHERE m.id = '{confirm_id}' OR m.id = '{survivor_id}'
             RETURN m.id, count(c) ORDER BY m.id"
        )),
        expected.map(|id| [json!(id), json!(2)])
    );
    assert!(revision() > snapshot);

    // The prepared confirmation is stale: the writer's revision check rejects
    // it and writes nothing.
    assert_eq!(
        library.remove(&Remove {
            command_id: "stale-confirm".into(),
            library_id: library.library_id.clone(),
            media_id: confirm_id.clone(),
            revision: snapshot,
        }),
        Err(Problem::Stale)
    );
    assert_eq!(held(&account).len(), 2);

    // A fresh confirmation at the current revision removes the qualified
    // photo for both accounts. The group lists both accounts, and the
    // markers cover both accounts' keys for the removed photo.
    let removed = library
        .remove(&Remove {
            command_id: "fresh-confirm".into(),
            library_id: library.library_id.clone(),
            media_id: confirm_id.clone(),
            revision: revision(),
        })
        .unwrap();
    let group = library.removed(None, 1).unwrap();
    assert_eq!(group[0].position.group_id, removed.group_id);
    assert_eq!(
        group[0]
            .accounts
            .iter()
            .map(|account| account.address.as_str())
            .collect::<Vec<_>>(),
        [late, owner]
    );
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (m:AGRRemovalMarker)-[:AGR_MARKED_IN]->(g) WHERE g.id = '{}'
             RETURN count(m)",
            removed.group_id
        )),
        [[json!(4)]]
    );
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (m:AGRRemovalMarker)-[:AGR_MARKED_IN]->(g) WHERE g.id = '{}'
             RETURN m.account_id = '{other}' AS late, count(m) ORDER BY late",
            removed.group_id
        )),
        [[json!(false), json!(2)], [json!(true), json!(2)]]
    );

    // The survivor keeps its copies, and no issue references the retired
    // record anymore.
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (c:AGRCopy)-[:AGR_COPY_OF]->(m:AGRMedia {{id: '{survivor_id}'}})
             RETURN count(c)"
        )),
        [[json!(2)]]
    );
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (i:AGRIssue) WHERE i.media_id = '{confirm_id}' RETURN count(i)"
        )),
        [[json!(0)]]
    );

    // Both accounts' re-imports suppress the removed photo through their own
    // keys and reuse the survivor.
    for (job, who, selection) in [
        ("confirm-again", owner, &first_selection),
        ("confirm-again-late", late, &late_selection),
    ] {
        let mut again = begin(library, job, who, selection);
        let done = run(library, &mut again, 10);
        assert_eq!(
            (
                done.totals.created,
                done.totals.suppressed,
                done.totals.reused
            ),
            (0, 1, 1)
        );
        let media = media_by_path(library, &again.session.account_id);
        assert!(!media.contains_key(removed_locator.as_str()));
        assert!(media.contains_key(survivor_locator.as_str()));
    }

    // Browse shows the gap for each holding account: the survivor stays and
    // the retired record is missing.
    let browse = fixture.browse(1);
    for holder in [&account, &other] {
        let page = browse.page(Some(holder), None).unwrap();
        let ids: Vec<_> = page
            .rows
            .iter()
            .map(|row| row.position.id.as_str())
            .collect();
        assert_eq!(ids, [survivor_id.as_str()]);
    }
    assert!(matches!(
        browse.find_row(None, &confirm_id).unwrap(),
        Located::Missing
    ));
}

/// Stage 6 "Removal commits before Takeout" through the normal runner: a
/// batch prepared before a removal commits writes nothing against the stale
/// revision, the retry suppresses the marked entry once and keeps the other
/// entries' ordinary outcomes, and a fully marked stale batch settles without
/// publishing its prepared images.
pub(super) fn removal_commits_before_takeout(
    fixture: &FixtureLibrary,
    library: &Writable,
    root: &Path,
) {
    let owner = "gate-owner@example.invalid";
    let qualified = "gate-ID_1";
    let url = |id: &str| format!(r#","url":"https://photos.google.com/photo/{id}""#);
    let revision = || {
        fixture.query("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    // The export: a qualified photo, a plain photo and a Trash entry that
    // produces a standalone notice without a record.
    let mut files = vec![];
    copy(
        &mut files,
        "2026",
        "g1.jpg",
        &jpeg(9201),
        TAKEN,
        &url(qualified),
    );
    copy(&mut files, "2026", "g2.jpg", &jpeg(9202), TAKEN, "");
    pair(
        &mut files,
        &format!("{ENGLISH}/Trash"),
        "gone.jpg",
        jpeg(9203),
    );
    let selection = folder(root, "gate-race", owner, &files);

    // The owner's first import commits the records the race removes.
    let mut seeded = begin(library, "gate-seed", owner, &selection);
    assert_eq!(run(library, &mut seeded, 10).totals.created, 2);
    let account = seeded.session.account_id.clone();
    let held = || media_by_path(library, &account);
    let locator_of = |attempt: &Attempt, suffix: &str| {
        attempt
            .source
            .work
            .iter()
            .find(|work| work.locator.ends_with(suffix))
            .unwrap()
            .locator
            .clone()
    };
    let gate_locator = locator_of(&seeded, "g1.jpg");
    let plain_locator = locator_of(&seeded, "g2.jpg");
    let gate_id = held()[gate_locator.as_str()].clone();

    // A second import of the same export prepares the same keys. Its commit
    // is interrupted before it writes, so the attempt caches the prepared
    // batch under the revision current before the race.
    let mut gated = begin(library, "gate-race-run", owner, &selection);
    let import_id = gated.session.id.clone();
    FAULT.set(Some(Fault::BeforeCommit));
    assert_eq!(
        gated.run_batch(library, 0, "gate", 3),
        Err(ImportError::Library(Failure::Unavailable))
    );
    assert_eq!(session(library, "gate-race-run").progress.cursor, 0);
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (r:AGRReceipt {{import_id: '{import_id}'}}) RETURN count(r)"
        )),
        [[json!(0)]]
    );

    // The removal commits after the preparation: it marks the qualified
    // photo's keys for this account and advances the revision.
    library
        .remove(&Remove {
            command_id: "gate-removal".into(),
            library_id: library.library_id.clone(),
            media_id: gate_id.clone(),
            revision: revision(),
        })
        .unwrap();
    assert!(!held().contains_key(gate_locator.as_str()));

    // The cached preparation is stale: the retry suppresses the marked entry
    // once, keeps the ordinary entry's outcome and the standalone Trash
    // notice, and advances a single time.
    let receipt = gated.run_batch(library, 0, "gate", 3).unwrap();
    assert_eq!(
        (
            receipt.cursor,
            receipt.totals.created,
            receipt.totals.suppressed,
            receipt.totals.reused,
            receipt.totals.skipped,
            receipt.failed
        ),
        (3, 0, 1, 1, 0, 0)
    );
    let mut gate_codes = codes(library, &gated);
    gate_codes.sort();
    assert_eq!(gate_codes, ["completeness_unknown", "trash_skipped"]);
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (r:AGRReceipt {{import_id: '{import_id}'}}) RETURN count(r)"
        )),
        [[json!(1)]]
    );
    assert!(!held().contains_key(gate_locator.as_str()));
    assert!(held().contains_key(plain_locator.as_str()));
    gated.finish(library, 3, "finish").unwrap();

    // A fully marked stale batch settles against the old revision without
    // publishing its prepared images.
    let mut all_files = vec![];
    copy(
        &mut all_files,
        "2026",
        "m1.jpg",
        &jpeg(9204),
        TAKEN,
        &url("gate-M1"),
    );
    copy(
        &mut all_files,
        "2026",
        "m2.jpg",
        &jpeg(9205),
        TAKEN,
        &url("gate-M2"),
    );
    let all = folder(root, "gate-race-full", owner, &all_files);
    let mut full_seeded = begin(library, "gate-full-seed", owner, &all);
    assert_eq!(run(library, &mut full_seeded, 10).totals.created, 2);
    let first_full = held()[locator_of(&full_seeded, "m1.jpg").as_str()].clone();
    let second_full = held()[locator_of(&full_seeded, "m2.jpg").as_str()].clone();
    let mut full = begin(library, "gate-full-run", owner, &all);
    let full_import_id = full.session.id.clone();
    FAULT.set(Some(Fault::BeforeCommit));
    assert_eq!(
        full.run_batch(library, 0, "full", 2),
        Err(ImportError::Library(Failure::Unavailable))
    );
    for (command_id, media_id) in [
        ("gate-full-remove-1", first_full),
        ("gate-full-remove-2", second_full),
    ] {
        library
            .remove(&Remove {
                command_id: command_id.into(),
                library_id: library.library_id.clone(),
                media_id,
                revision: revision(),
            })
            .unwrap();
    }
    let settled = full.run_batch(library, 0, "full", 2).unwrap();
    assert_eq!(
        (
            settled.cursor,
            settled.totals.suppressed,
            settled.totals.created,
            settled.failed
        ),
        (2, 2, 0, 0)
    );
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (r:AGRReceipt {{import_id: '{full_import_id}'}}) RETURN count(r)"
        )),
        [[json!(1)]]
    );
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (s:AGRSource {{account_id: '{account}'}})
             WHERE s.locator ENDS WITH 'm1.jpg' OR s.locator ENDS WITH 'm2.jpg'
             RETURN count(s)"
        )),
        [[json!(0)]]
    );
    full.finish(library, 2, "finish").unwrap();
}

/// Stage 6 "Replies, repair and files": a repair that carries the pre-removal
/// revision cannot attach to the retired record or to its replacement after a
/// fresh reimport, and the current revision repairs the replacement.
pub(super) fn stale_repair_discards_after_removal(
    fixture: &FixtureLibrary,
    library: &Writable,
    root: &Path,
) {
    let owner = "repair-race@example.invalid";
    let mut files = vec![];
    pair(&mut files, ENGLISH, "race.jpg", jpeg(9301));
    let selection = folder(root, "repair-race", owner, &files);
    let mut attempt = begin(library, "repair-race", owner, &selection);
    // The job stays running so its claim can serve the repair calls.
    assert_eq!(
        attempt
            .run_batch(library, 0, "race", 10)
            .unwrap()
            .totals
            .created,
        1
    );
    let account = attempt.session.account_id.clone();
    let locator = attempt
        .source
        .work
        .iter()
        .find(|work| work.locator.ends_with("race.jpg"))
        .unwrap()
        .locator
        .clone();
    let query = format!(
        "MATCH (:AGRCopy {{account_id: '{account}'}})-[:AGR_COPY_OF]->(m) RETURN m.id, m.thumbnail"
    );
    let row = library.fixture_rows(&query).remove(0);
    let media_id = row[0].as_str().unwrap().to_owned();
    let digest = row[1].as_str().unwrap().to_owned();
    fs::remove_file(library.root().join(Writable::thumbnail_reference(&digest))).unwrap();
    assert!(library.recover().unwrap() > 0);
    let revision = || {
        library.fixture_rows("MATCH (l:AGRLibrary) RETURN l.revision")[0][0]
            .as_u64()
            .unwrap()
    };
    // The repair revalidates against the suppression revision, which recovery
    // leaves behind the visible revision.
    let suppression = || {
        library.fixture_rows("MATCH (l:AGRLibrary) RETURN l.suppression_revision")[0][0]
            .as_u64()
            .unwrap()
    };
    let stale = suppression();

    // The removal retires the record and advances both revisions.
    let removal = library
        .remove(&Remove {
            command_id: "repair-removal".into(),
            library_id: library.library_id.clone(),
            media_id: media_id.clone(),
            revision: revision(),
        })
        .unwrap();
    // The export bytes still supply a thumbnail.
    let written = root.join("repair-race").join(format!("{ENGLISH}/race.jpg"));
    let media = agr_domain::media::MediaDecoder::read(&*crate::tests::media(), &written).unwrap();
    let claim = library.fixture_claim("repair-race");
    let repair_session = session(library, "repair-race");
    // A stale repair cannot attach to the retired ID.
    assert!(
        !library
            .repair_thumbnail(&claim, &repair_session, &media_id, &locator, &media, stale)
            .unwrap()
    );
    assert!(library.fixture_rows(&query).is_empty());

    // A fresh reimport creates the replacement record.
    library
        .allow_reimport(&AllowReimport {
            command_id: "repair-allow".into(),
            library_id: library.library_id.clone(),
            group_id: removal.group_id,
        })
        .unwrap();
    let mut again = begin(library, "repair-again", owner, &selection);
    assert_eq!(
        again
            .run_batch(library, 0, "again", 10)
            .unwrap()
            .totals
            .created,
        1
    );
    let row = library.fixture_rows(&query).remove(0);
    let new_id = row[0].as_str().unwrap().to_owned();
    let new_digest = row[1].as_str().unwrap().to_owned();
    assert_ne!(new_id, media_id);
    // Damage the replacement's thumbnail the same way.
    fs::remove_file(
        library
            .root()
            .join(Writable::thumbnail_reference(&new_digest)),
    )
    .unwrap();
    assert!(library.recover().unwrap() > 0);
    let again_claim = library.fixture_claim("repair-again");
    let again_session = session(library, "repair-again");
    // The stale revision revalidates and refuses against the replacement.
    assert!(
        !library
            .repair_thumbnail(
                &again_claim,
                &again_session,
                &new_id,
                &locator,
                &media,
                stale
            )
            .unwrap()
    );
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (m:AGRMedia {{id: '{new_id}'}}) RETURN m.thumbnail IS NULL"
        )),
        [[json!(true)]]
    );
    // The current revision repairs it.
    assert!(
        library
            .repair_thumbnail(
                &again_claim,
                &again_session,
                &new_id,
                &locator,
                &media,
                suppression()
            )
            .unwrap()
    );
    let browse = fixture.browse(1);
    let Located::Found(repaired) = browse.details(None, &new_id).unwrap() else {
        panic!("repaired details")
    };
    let asset = repaired.row.thumbnail.unwrap();
    assert!(thumbnail_bytes(browse.root(), &asset).is_some());
}
