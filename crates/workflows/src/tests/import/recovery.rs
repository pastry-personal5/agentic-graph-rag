use super::*;

pub(super) fn interruptions(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let mut files = vec![];
    for number in 20..24 {
        // Different shapes give each item its own thumbnail file.
        pair(&mut files, ENGLISH, &format!("{number}.jpg"), jpeg(number));
    }
    pair(&mut files, ENGLISH, "90.heic", LOCAL_HEIC.to_vec());
    let owner = "interruptions@example.com";
    let selection = folder(root, "interruptions", owner, &files);
    let recovered = || {
        let library = fixture.open("app").unwrap();
        library.recover().unwrap();
        verify_integrity(&library);
        library
    };

    FAULT.set(Some(Fault::StoppedAfterCommit));
    assert!(open(library, "stopped", owner, &selection).is_err());
    begin(library, "stopped", owner, &selection);
    let sessions =
        library.fixture_rows("MATCH (i:AGRImport {request_id: 'stopped'}) RETURN count(i)");
    assert_eq!(sessions, [[json!(1)]]);

    let attempt = |library: &Writable| ready(reopen(library, "stopped", owner, &selection));
    for fault in [Fault::ThumbnailsPublished, Fault::BeforeCommit] {
        let mut stopped = attempt(library);
        FAULT.set(Some(fault));
        assert_eq!(
            stopped.run_batch(library, 0, "one", 1),
            Err(ImportError::Library(Failure::Unavailable))
        );
        // Nothing was committed, so reopening only removes unused files.
        let library = recovered();
        assert_eq!(session(&library, "stopped").progress.cursor, 0);
    }

    // The reply is lost, but the receipt proves the commit.
    let mut current = attempt(library);
    FAULT.set(Some(Fault::CommitReplyLost));
    let one = current.run_batch(library, 0, "one", 1).unwrap();
    assert_eq!((one.cursor, one.totals.created), (1, 1));

    FAULT.set(Some(Fault::StoppedAfterCommit));
    assert!(current.run_batch(library, 1, "two", 2).is_err());
    let media = media_by_path(library, &current.session.account_id);
    let mut current = attempt(&recovered());
    assert_eq!(current.session.progress.cursor, 3);
    // The stopped batch returns its stored receipt and keeps its IDs.
    let two = current.run_batch(library, 1, "two", 2).unwrap();
    assert_eq!(two, current.session.progress);
    assert_eq!(media_by_path(library, &current.session.account_id), media);
    current.run_batch(library, 3, "three", 50).unwrap();

    FAULT.set(Some(Fault::StoppedAfterCommit));
    assert!(current.finish(library, 5, "finish").is_err());
    let gone = Selection::Folder(root.join("absent"));
    match reopen(library, "stopped", owner, &gone).unwrap() {
        Opened::Finished => assert_eq!(
            session(library, "stopped").progress.totals,
            counts(4, 1, 0, 1)
        ),
        Opened::Ready(_) => panic!("committed finalization was lost"),
    }

    // The server is still committing when recovery starts. Recovery waits and
    // keeps the file that the commit refers to.
    let file = thumbnails(library)[0].clone();
    let digest = file.file_stem().unwrap().to_str().unwrap().to_owned();
    library.fixture_rows(&format!(
        "MATCH (m:AGRMedia {{thumbnail: '{digest}'}}) SET m.held = m.thumbnail REMOVE m.thumbnail"
    ));
    std::thread::scope(|scope| {
        let recovery = library.fixture_delayed_commit(
            "MATCH (m:AGRMedia) WHERE m.held IS NOT NULL SET m.thumbnail = m.held REMOVE m.held",
            || {
                let recovery = scope.spawn(|| fixture.open("app").unwrap().recover());
                let started = Instant::now();
                while started.elapsed() < Duration::from_secs(2) {
                    assert!(!recovery.is_finished(), "recovery ignored the open commit");
                    std::thread::sleep(Duration::from_millis(50));
                }
                recovery
            },
        );
        assert_eq!(recovery.join().unwrap(), Ok(0));
    });
    assert!(file.exists());

    // Recovery removes abandoned files but leaves an active staged file.
    let active = library.stage("part").unwrap();
    let abandoned = library.root().join("staging/abandoned.part");
    fs::write(&abandoned, b"left behind").unwrap();
    let thumbnails = library.root().join("thumbnails");
    let shard = file.parent().unwrap();
    let prefix = shard.file_name().unwrap().to_str().unwrap();
    let orphan = shard.join(format!("{prefix}{}.jpg", "0".repeat(62)));
    fs::write(&orphan, b"unused").unwrap();
    let abandoned_thumbnail = shard.join(".00000000-0000-4000-8000-000000000000.tmp");
    fs::write(&abandoned_thumbnail, b"left behind").unwrap();
    let finder = [thumbnails.join(".DS_Store"), shard.join(".DS_Store")];
    for metadata in &finder {
        fs::write(metadata, b"finder").unwrap();
    }
    let outside = root.join("outside-thumbnails");
    fs::create_dir(&outside).unwrap();
    let other_prefix = (0..=255)
        .map(|byte| format!("{byte:02x}"))
        .find(|name| !thumbnails.join(name).exists())
        .unwrap();
    let sentinel = outside.join(format!("{other_prefix}{}.jpg", "0".repeat(62)));
    fs::write(&sentinel, b"keep").unwrap();
    let link = thumbnails.join(other_prefix);
    symlink(&outside, &link).unwrap();
    library.recover().unwrap();
    assert!(active.path().exists() && !abandoned.exists() && !orphan.exists());
    assert!(!abandoned_thumbnail.exists());
    assert!(finder.iter().all(|metadata| metadata.exists()));
    assert_eq!(fs::read(sentinel).unwrap(), b"keep");
    fs::remove_file(link).unwrap();
    for metadata in finder {
        fs::remove_file(metadata).unwrap();
    }
}

pub(super) fn thumbnails_repair(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let mut files = vec![];
    pair(&mut files, ENGLISH, "r.mov", CLIP_MOV.to_vec());
    let owner = "repair@example.com";
    let selection = folder(root, "repair", owner, &files);
    let mut attempt = begin(library, "repair", owner, &selection);
    run(library, &mut attempt, 50);
    let query = format!(
        "MATCH (:AGRCopy {{account_id: '{}'}})-[:AGR_COPY_OF]->(m) RETURN m.id, m.thumbnail",
        attempt.session.account_id
    );
    let before = library.fixture_rows(&query);
    let media_id = before[0][0].as_str().unwrap();
    let digest = before[0][1].as_str().unwrap().to_owned();
    let path = library.root().join(Writable::thumbnail_reference(&digest));
    let browse = fixture.browse(1);
    let Located::Found(initial) = browse.details(None, media_id).unwrap() else {
        panic!("repair details")
    };
    let asset = initial.row.thumbnail.unwrap();
    let unresolved = || {
        library.fixture_rows(
            "MATCH (i:AGRIssue {code: 'thumbnail_missing', resolved: false}) RETURN count(i)",
        )[0][0]
            .as_u64()
            .unwrap()
    };
    for damage in [None, Some(&b"damaged"[..])] {
        match damage {
            None => fs::remove_file(&path).unwrap(),
            Some(bytes) => fs::write(&path, bytes).unwrap(),
        }
        assert!(thumbnail_bytes(browse.root(), &asset).is_none());
        assert!(matches!(
            browse.details(None, media_id).unwrap(),
            Located::Found(_)
        ));
        // Without a source, the repair stays recorded across reopening.
        let broken = library.recover().unwrap();
        assert!(broken > 0);
        assert_eq!(fixture.open("app").unwrap().recover(), Ok(0));
        assert_eq!(unresolved(), broken);
        assert_eq!(
            library.fixture_rows(&query)[0],
            [before[0][0].clone(), Value::Null]
        );
        // A new import of these bytes can supply the thumbnail, whichever
        // account it belongs to.
        let request = format!("repair-{}", damage.is_some());
        if damage.is_none() {
            let mut again = begin(library, &request, owner, &selection);
            assert_eq!(again.repair_thumbnails(library), Ok(1));
            assert_eq!(again.repair_thumbnails(library), Ok(0));
        } else {
            let formats = Selection::Folder(root.join("formats"));
            let mut other = begin(library, &request, "folder@example.com", &formats);
            run(library, &mut other, 50);
        }
        assert_eq!(library.fixture_rows(&query), before);
        assert!(thumbnail_bytes(browse.root(), &asset).is_some());
        assert_eq!(unresolved(), broken - 1);
        library.fixture_rows(&format!(
            "MATCH (i:AGRIssue {{code: 'thumbnail_missing', resolved: false}}) MATCH (m:AGRMedia {{id: i.media_id}}) SET m.thumbnail = '{digest}', i.resolved = true"
        ));
    }
}
