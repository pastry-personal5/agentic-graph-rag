use super::*;
use agr_domain::transfers::{Change, Command, Decision, Evidence, Outcome, View};

/// The report lists only files that a different account also holds.
pub(super) fn duplicates(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let undated = [LOCAL_HEIC, b"\0\0\0\x09freeA"].concat();
    let shared = |caption: &str| {
        let mut files = vec![];
        let caption = format!(r#","description":"{caption}""#);
        copy(&mut files, "b", "b.jpg", &jpeg(701), TAKEN + 10, &caption);
        copy(&mut files, "c", "c.jpg", &jpeg(702), TAKEN + 5, "");
        file(&mut files, format!("{ENGLISH}/d/d.heic"), undated.clone());
        files
    };
    // Takeout repeats one photo in a year folder and an album folder.
    let mut files = shared("One");
    for album in ["2026", "Album"] {
        copy(&mut files, album, "a.jpg", &jpeg(700), TAKEN, "");
    }
    let first = folder(root, "copies-a", "da@example.com", &files);
    let mut newer = vec![];
    copy(&mut newer, "2026", "a.jpg", &jpeg(700), TAKEN, "");
    copy(&mut newer, "c", "c.jpg", &jpeg(702), TAKEN + 5, "");
    let newer = folder(root, "copies-newer", "da@example.com", &newer);
    let found = |job: &str| library.duplicates(job, None, 100).unwrap();
    let total = |job: &str| found(job).unwrap().total;

    run(
        library,
        &mut begin(library, "copies-a", "da@example.com", &first),
        50,
    );
    run(
        library,
        &mut begin(library, "copies-newer", "da@example.com", &newer),
        50,
    );
    for job in ["copies-a", "copies-newer"] {
        let report = found(job).unwrap();
        assert_eq!((report.total, report.rows.len()), (0, 0));
        assert!(report.other_accounts > 0);
    }

    // Another account's unfinished import adds only what it has committed.
    let second = folder(root, "copies-b", "db@example.com", &shared("Two"));
    let mut other = begin(library, "copies-b", "db@example.com", &second);
    other.run_batch(library, 0, "one", 1).unwrap();
    assert_eq!(total("copies-a"), 1);
    assert_eq!(total("copies-newer"), 0);
    assert_eq!(found("copies-b"), None);
    assert_eq!(found("absent"), None);
    run(library, &mut other, 50);
    let mut third = vec![];
    copy(&mut third, "c", "c.jpg", &jpeg(702), TAKEN + 5, "");
    let third = folder(root, "copies-c", "dc@example.com", &third);
    run(
        library,
        &mut begin(library, "copies-c", "dc@example.com", &third),
        50,
    );

    let report = found("copies-a").unwrap();
    assert_eq!(report.total, 3);
    let shown: Vec<_> = report
        .rows
        .iter()
        .map(|item| {
            let held: Vec<_> = item
                .row
                .accounts
                .iter()
                .map(|a| a.address.as_str())
                .collect();
            (item.row.position.instant_ms, held.join(" "), item.differs)
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                Some((TAKEN + 10) * 1000),
                "da@example.com db@example.com".into(),
                true
            ),
            (
                Some((TAKEN + 5) * 1000),
                "da@example.com db@example.com dc@example.com".into(),
                false
            ),
            (None, "da@example.com db@example.com".into(), false),
        ]
    );
    let Located::Found(details) = fixture
        .browse(1)
        .details(None, &report.rows[0].row.position.id)
        .unwrap()
    else {
        panic!("shared details")
    };
    let captions: Vec<_> = details
        .account_values
        .iter()
        .map(|seen| seen.caption.as_deref())
        .collect();
    assert_eq!(captions, [Some("One"), Some("Two")]);

    // A copy that a move left behind no longer counts on either side.
    let id = &report.rows[0].row.position.id;
    for (moved, listed) in [("da@example.com", (2, 2)), ("db@example.com", (2, 2))] {
        fixture.query(&format!(
            "MATCH (a:AGRAccount {{address: '{moved}'}}) MATCH (c:AGRCopy {{key: '{id}:' + a.id}}) SET c.historical = true"
        ));
        assert_eq!((total("copies-a"), total("copies-b")), listed);
        fixture.query("MATCH (c:AGRCopy) REMOVE c.historical");
    }

    // Small pages return every item once, in the same order.
    for size in [1, 2] {
        let (mut paged, mut after) = (vec![], None);
        loop {
            let page = library
                .duplicates("copies-a", after.as_ref(), size)
                .unwrap()
                .unwrap();
            let Some(last) = page.rows.last() else { break };
            after = Some(last.row.position.clone());
            paged.extend(page.rows);
        }
        assert_eq!(paged, report.rows);
    }
    // A page stays readable when its captions exceed one database response.
    let mut long = vec![];
    for (album, item) in (0..5).flat_map(|album| (0..10).map(move |item| (album, item))) {
        let caption = format!(r#","description":"{item}{}""#, "x".repeat(12_000));
        copy(
            &mut long,
            &format!("{album}"),
            &format!("{item}.jpg"),
            &jpeg(720 + item),
            TAKEN,
            &caption,
        );
    }
    // Each account imports its own copy; the identical bytes keep the list.
    let long_a = folder(root, "copies-long-a", "la@example.com", &long);
    let long_b = folder(root, "copies-long-b", "lb@example.com", &long);
    run(
        library,
        &mut begin(library, "long-a", "la@example.com", &long_a),
        50,
    );
    run(
        library,
        &mut begin(library, "long-b", "lb@example.com", &long_b),
        50,
    );
    let page = found("long-a").unwrap();
    assert_eq!((page.total, page.rows.len()), (10, 10));
    assert!(page.rows.iter().all(|item| !item.differs));

    // A repeated import keeps its original sources and shows the same list.
    run(
        library,
        &mut begin(library, "copies-again", "da@example.com", &first),
        50,
    );
    let repeated = found("copies-again").unwrap();
    assert_eq!(repeated.rows, report.rows);
    assert_eq!(repeated.total, report.total);
    assert_eq!(repeated.other_accounts, report.other_accounts + 2);
    moved_records(fixture, library, root);
}

/// An account that imports the file of a hidden record makes it current. The
/// copy that a move left behind stays historical.
fn moved_records(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let import = |job: &str, address: &str, photo: u64| {
        let mut files = vec![];
        copy(&mut files, "a", "moved.jpg", &jpeg(photo), TAKEN + 20, "");
        let selection = folder(root, job, address, &files);
        run(library, &mut begin(library, job, address, &selection), 50);
    };
    import("moved-old", "ma@example.com", 790);
    import("moved-new", "mb@example.com", 791);
    let db = fixture.browse(1);
    let job = db.transfer_job("moved-new").unwrap().unwrap();
    let (items, _) = db.transfer_items(&job, None).unwrap();
    let view = View {
        incoming: true,
        ..View::default()
    };
    let listed = db.transfer_matches(&job.account, &items, &view).unwrap();
    let found = &listed[0].matches[0];
    assert_eq!(found.evidence, Evidence::Details);
    let moved = library.transfer(&Command {
        library: library.library_id.clone(),
        key: "moved".into(),
        change: Change::Decide {
            decision: Decision::Move,
            job: job.id,
            together: false,
            pairs: vec![found.pair.clone()],
        },
    });
    let outcome = Outcome {
        recorded: 1,
        skipped: 0,
    };
    assert_eq!(moved, Ok(outcome));
    let id = &found.other.media;
    let flags = || {
        fixture.query(&format!(
            "MATCH (m:AGRMedia {{id: '{id}'}}) RETURN [coalesce(m.historical, false), COLLECT {{
                 MATCH (c:AGRCopy {{media_id: m.id}}) RETURN coalesce(c.historical, false) AS old ORDER BY old
             }}]"
        ))
    };
    assert_eq!(flags(), [[json!([true, [true]])]]);
    import("moved-again", "ma@example.com", 790);
    assert_eq!(flags(), [[json!([true, [true]])]]);
    import("moved-third", "mc@example.com", 790);
    assert_eq!(flags(), [[json!([false, [false, true]])]]);
}
