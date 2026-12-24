use super::*;

pub(super) fn issues_and_outcomes(library: &Writable, root: &Path) {
    let mut files = vec![];
    file(
        &mut files,
        format!("{ENGLISH}/a.jpg"),
        b"not an image".to_vec(),
    );
    file(&mut files, format!("{ENGLISH}/b.mp4"), broken_video());
    file(&mut files, format!("{ENGLISH}/b.mp4.json"), b"{".to_vec());
    pair(&mut files, &format!("{ENGLISH}/Trash"), "gone.jpg", jpeg(3));
    pair(&mut files, ENGLISH, "z.jpg", jpeg(4));
    let owner = "issues@example.com";
    let selection = folder(root, "issues", owner, &files);
    let mut attempt = begin(library, "issues", owner, &selection);
    let scan = attempt
        .session
        .takeout
        .expect("inventory recorded before the first batch");
    assert_eq!(
        scan.counts,
        agr_domain::import::TakeoutFileCounts {
            photos: 2,
            videos: 1,
            other: 0
        }
    );
    assert!(scan.scanned_ms > 0);
    assert_eq!(session(library, "issues").takeout, Some(scan));
    assert_eq!(attempt.session.progress.cursor, 0);
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals.created, 2);
    assert_eq!(done.totals.skipped, 1);
    let mut found = codes(library, &attempt);
    found.sort();
    assert_eq!(
        found,
        [
            "completeness_unknown",
            "sidecar_malformed",
            "sidecar_missing",
            "sidecar_missing",
            "thumbnail_failed",
            "trash_skipped",
            "unsupported_media",
        ]
    );

    // No usable item finishes the import without completing the account.
    let selection = folder(
        root,
        "unusable",
        "unusable@example.com",
        &vec![(format!("{ENGLISH}/a.jpg"), b"not an image".to_vec())],
    );
    let mut attempt = begin(library, "unusable", "unusable@example.com", &selection);
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals, counts(0, 0, 1, 3));
    let imported = |id: &str| {
        library.fixture_rows(&format!(
            "MATCH (a:AGRAccount {{id: '{id}'}}) RETURN a.imported"
        ))[0][0]
            .clone()
    };
    assert_eq!(imported(&attempt.session.account_id), false);

    // Reused items alone complete the account's first import.
    let owner = "reuse@example.com";
    let selection = folder(root, "reuse", owner, &{
        let mut files = vec![];
        pair(&mut files, ENGLISH, "r.jpg", jpeg(5));
        files
    });
    let mut unfinished = begin(library, "reuse-1", owner, &selection);
    unfinished.run_batch(library, 0, "b", 50).unwrap();
    assert_eq!(imported(&unfinished.session.account_id), false);
    let mut attempt = begin(library, "reuse-2", owner, &selection);
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals, counts(0, 1, 0, 1));
    assert_eq!(imported(&attempt.session.account_id), true);
}

pub(super) fn sessions(library: &Writable, root: &Path) {
    let mut files = vec![];
    for number in 10..16 {
        pair(&mut files, ENGLISH, &format!("{number}.jpg"), jpeg(number));
    }
    let owner = "sessions@example.com";
    let selection = folder(root, "sessions", owner, &files);
    let attempt = begin(library, "session", owner, &selection);
    let id = attempt.session.id.clone();
    assert_eq!(begin(library, "session", owner, &selection).session.id, id);
    let other = folder(root, "sessions-other", owner, &files[2..].to_vec());
    // A different account cannot start the import at all: the export's
    // account metadata conflicts before the request is stored.
    match open(library, "session", "else@example.com", &selection) {
        Err(ImportError::AccountConflict(details)) => assert_eq!(
            details,
            AccountConflictDetails {
                gui_input: "else@example.com".into(),
                account_yaml_input: owner.into(),
                gui_match: "else@example.com".into(),
                account_yaml_match: owner.into(),
            }
        ),
        Err(other) => panic!("expected an account conflict, got {other:?}"),
        Ok(_) => panic!("expected an account conflict"),
    }
    // The same account with a different selection conflicts on the request.
    assert_eq!(
        interrupted(open(library, "session", owner, &other)),
        Interruption::RequestConflict
    );

    // This ASCII fixture has the same work under version 2. Seed a legacy
    // session and reopen it again after it has committed its first batch.
    library.fixture_rows(
        "MATCH (i:AGRImport {request_id: 'session'}) SET i.inventory_version = 2 RETURN i.id",
    );
    let importing = |library: &Writable| {
        library.fixture_rows("MATCH (i:AGRImport {request_id: 'session'}) RETURN i.importing_ms")[0]
            [0]
        .as_u64()
    };
    assert_eq!(importing(library), Some(0));
    let mut attempt = ready(reopen(library, "session", owner, &selection));
    let first = attempt.run_batch(library, 0, "first", 2).unwrap();
    assert_eq!((first.cursor, first.totals.created), (2, 2));
    let before = revision(library);
    let spent = importing(library);
    assert!(spent > Some(0));
    assert_eq!(attempt.run_batch(library, 0, "first", 2), Ok(first));
    assert_eq!(importing(library), spent, "a replayed batch counts once");
    let recent = |since| library.recent_imports("session", since).unwrap();
    let timed = (2, spent.unwrap());
    // The newest batch counts even when it is older than every period.
    assert_eq!(
        recent([0, 0, i64::MAX as u64]),
        [timed, timed, (0, 0), timed]
    );
    for (cursor, entries) in [(0, 3), (2, 2)] {
        assert_eq!(
            interrupted(attempt.run_batch(library, cursor, "first", entries)),
            Interruption::BatchKeyConflict
        );
    }
    assert_eq!(
        interrupted(attempt.run_batch(library, 0, "again", 2)),
        Interruption::StaleCursor
    );
    assert_eq!(
        interrupted(attempt.finish(library, 2, "finish")),
        Interruption::StaleCursor
    );
    assert_eq!(revision(library), before);

    let resumed = |owner: &str, selection: &Selection| reopen(library, "session", owner, selection);
    assert_eq!(
        interrupted(resumed("else@example.com", &selection)),
        Interruption::WrongAccount
    );
    assert_eq!(
        interrupted(resumed(owner, &other)),
        Interruption::SourceChanged
    );
    let gone = Selection::Folder(root.join("absent"));
    assert_eq!(
        interrupted(resumed(owner, &gone)),
        Interruption::SourceUnavailable
    );
    assert_eq!(library.import_session("unknown"), Ok(None));

    // Two attempts share the cursor. The one that falls behind cannot write.
    fs::rename(root.join("sessions"), root.join("sessions-moved")).unwrap();
    let moved = Selection::Folder(root.join("sessions-moved"));
    let mut current = ready(resumed(owner, &moved));
    let mut behind = ready(resumed(&owner.to_uppercase(), &moved));
    assert_eq!(current.session.inventory_version, 2);
    assert_eq!(current.session.progress, first);
    // An import from before the time was recorded stays without it.
    library.fixture_rows(
        "MATCH (i:AGRImport {request_id: 'session'}) REMOVE i.importing_ms RETURN i.id",
    );
    current.run_batch(library, 2, "second", 2).unwrap();
    assert_eq!(importing(library), None);
    let both = recent([0; 3]);
    assert_eq!(
        (both[0].0, both[3].0),
        (4, 2),
        "each batch keeps its own time"
    );
    assert_eq!(both[0].1, spent.unwrap() + both[3].1);
    // An entry already in the library leaves the counts with its share of the time.
    let reuse = |by: i64| {
        library.fixture_rows(&format!(
            "MATCH (r:AGRReceipt) WHERE r.key ENDS WITH ':second' SET r.reused = r.reused + {by} RETURN r.key"
        ));
    };
    reuse(1);
    let new = recent([0; 3]);
    assert_eq!(new[3], (1, both[3].1 / 2));
    assert_eq!(new[0], (3, spent.unwrap() + both[3].1 / 2));
    reuse(1);
    assert_eq!(recent([0; 3]), [timed; 4], "the batch has nothing new");
    reuse(-2);
    library.fixture_rows(
        "MATCH (r:AGRReceipt) WHERE r.key ENDS WITH ':second' REMOVE r.committed_ms, r.took_ms RETURN r.key",
    );
    assert_eq!(recent([0; 3]), [timed; 4], "earlier batches have no time");
    assert_eq!(
        interrupted(behind.run_batch(library, 2, "rival", 2)),
        Interruption::StaleCursor
    );

    // Altered bytes block their batch and leave earlier work in place.
    let changed = root.join(format!("sessions-moved/{ENGLISH}/14.jpg"));
    let original = fs::read(&changed).unwrap();
    let mut bytes = original.clone();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&changed, bytes).unwrap();
    assert_eq!(
        interrupted(current.run_batch(library, 4, "third", 2)),
        Interruption::SourceChanged
    );
    assert_eq!(session(library, "session").progress.cursor, 4);
    fs::write(&changed, &original).unwrap();
    let last = current.run_batch(library, 4, "third", 2).unwrap();

    // A change to bytes that were already imported still blocks completion.
    fs::write(&changed, b"changed").unwrap();
    assert_eq!(
        interrupted(current.finish(library, 6, "finish")),
        Interruption::SourceChanged
    );
    assert_eq!(session(library, "session").progress, last);
    fs::write(&changed, &original).unwrap();
    let done = current.finish(library, 6, "finish").unwrap();
    assert_eq!(current.finish(library, 6, "finish"), Ok(done));
    let media = media_by_path(library, &current.session.account_id);

    // A finished import needs no source.
    match resumed(owner, &gone).unwrap() {
        Opened::Finished => assert_eq!(session(library, "session").progress, done),
        Opened::Ready(_) => panic!("finished import reopened"),
    }
    // A deliberate second import maps to the same records and adds nothing.
    let before = revision(library);
    let mut again = begin(library, "session-again", owner, &moved);
    // The new scan is visible even though its media already exist.
    let scanned_revision = revision(library);
    assert_eq!(
        scanned_revision.as_u64(),
        before.as_u64().map(|value| value + 1)
    );
    assert_eq!(again.session.takeout.unwrap().counts.photos, 6);
    assert_ne!(again.session.id, id);
    assert_eq!(run(library, &mut again, 50).totals, counts(0, 6, 0, 1));
    assert_eq!(media_by_path(library, &again.session.account_id), media);
    assert_eq!(revision(library), scanned_revision);
}
