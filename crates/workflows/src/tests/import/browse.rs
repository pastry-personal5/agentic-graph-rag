use super::*;

pub(super) fn browse_committed_batches(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    // An empty box makes these files differ from the ones in other cases.
    let unique = |bytes: &[u8]| [bytes, b"\0\0\0\x08free"].concat();
    let (late, clip) = (unique(LOCAL_HEIC), unique(CLIP_MOV));
    let mut files = vec![];
    file(&mut files, format!("{ENGLISH}/1/late.heic"), late.clone());
    copy(&mut files, "2", "late.heic", &late, TAKEN, "");
    copy(&mut files, "3", "clip.mov", &clip, TAKEN, "");
    let owner = "browse-batches@example.com";
    let selection = folder(root, "browse-batches", owner, &files);
    let mut attempt = begin(library, "browse-batches", owner, &selection);
    let account_id = attempt.session.account_id.clone();
    let scope = Some(account_id.as_str());
    let browse = fixture.browse(1);
    let previous = browse.revision().unwrap();
    let imported_status = || {
        browse
            .accounts()
            .unwrap()
            .iter()
            .find(|item| item.id == account_id)
            .map(|item| item.imported)
    };
    assert_eq!(imported_status(), None);

    let first = attempt.run_batch(library, 0, "one", 1).unwrap();
    assert_eq!(first.cursor, 1);
    assert_eq!(imported_status(), Some(false));
    let page = browse.page(scope, None).unwrap();
    assert_eq!(page.rows.len(), 1);
    let id = page.rows[0].position.id.clone();
    let Located::Found(local) = browse.details(scope, &id).unwrap() else {
        panic!("local details")
    };
    assert_eq!(local.row.position.instant_ms, None);
    assert_eq!(local.row.local_time.as_deref(), Some("2026-05-04T12:00:00"));
    assert_eq!(
        local.capture_origin,
        Some(agr_domain::import::Origin::Embedded)
    );
    assert!(local.capture_source.unwrap().ends_with("/1/late.heic"));

    attempt.run_batch(library, 1, "two", 1).unwrap();
    assert!(browse.revision().unwrap() > previous);
    let page = browse.page(scope, None).unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].position.id, id);
    assert_eq!(page.rows[0].position.instant_ms, Some(TAKEN * 1000));
    let Located::Found(dated) = browse.details(scope, &id).unwrap() else {
        panic!("dated details")
    };
    assert_eq!(
        dated.capture_origin,
        Some(agr_domain::import::Origin::Sidecar)
    );
    assert!(
        dated
            .capture_source
            .unwrap()
            .ends_with("supplemental-metadata.json")
    );
    assert!(thumbnail_bytes(browse.root(), dated.row.thumbnail.as_ref().unwrap()).is_some());

    let last = attempt.run_batch(library, 2, "three", 1).unwrap();
    assert_eq!(last.cursor, attempt.session.total);
    let before_finish = browse.revision().unwrap();
    assert_eq!(imported_status(), Some(false));
    attempt.finish(library, last.cursor, "finish").unwrap();
    // The browser can poll the new revision and eligibility without loading Browse.
    assert_eq!(browse.revision(), Ok(before_finish + 1));
    assert_eq!(imported_status(), Some(true));

    let page = browse.page(scope, None).unwrap();
    assert_eq!(page.rows.len(), 2);
    let video = page.rows.iter().find(|row| row.kind == "video").unwrap();
    assert_eq!(video.filename, "clip.mov");
    let Located::Found(video) = browse.details(scope, &video.position.id).unwrap() else {
        panic!("video details")
    };
    assert_eq!(video.duration_ms, Some(1000));
    assert_eq!(video.poster_ms, Some(0));
    assert!(thumbnail_bytes(browse.root(), video.row.thumbnail.as_ref().unwrap()).is_some());
}
