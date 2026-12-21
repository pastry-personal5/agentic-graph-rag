use super::*;

pub(super) fn formats_and_accounts(library: &Writable, root: &Path) {
    let mut files = vec![];
    let album = format!("{KOREAN}/여행");
    pair(&mut files, &album, "a.jpg", OFFSET_JPEG.to_vec());
    pair(&mut files, &album, "b.heic", LOCAL_HEIC.to_vec());
    pair(&mut files, &album, "c.mp4", CLIP_MP4.to_vec());
    pair(&mut files, &album, "d.mov", CLIP_MOV.to_vec());
    file(&mut files, format!("{album}/e.jpg"), jpeg(90));
    let directory = folder(root, "formats", "folder@example.com", &files);
    let zip = root.join("formats.zip");
    write_zip(&zip, &files);
    // The sidecar of `c.mp4` starts the second part.
    let tgz: Vec<_> = files
        .chunks(5)
        .enumerate()
        .map(|(index, files)| {
            let path = root.join(format!("takeout-20260101T000000Z-{:03}.tgz", index + 1));
            write_tgz(&path, &files.to_vec());
            path
        })
        .collect();
    let mut ids: Vec<BTreeSet<String>> = vec![];
    for (owner, selection) in [
        ("folder@example.com", directory.clone()),
        ("zip@example.com", Selection::Archives(vec![zip])),
        ("tgz@example.com", Selection::Archives(tgz)),
    ] {
        let mut attempt = begin(library, owner, owner, &selection);
        let done = run(library, &mut attempt, 2);
        let created = if ids.is_empty() { 5 } else { 0 };
        assert_eq!(done.totals, counts(created, 5 - created, 0, 2));
        assert_eq!(
            codes(library, &attempt),
            ["completeness_unknown", "sidecar_missing"]
        );
        let media = media_by_path(library, &attempt.session.account_id);
        ids.push(media.into_values().collect());
        assert_eq!(
            library.fixture_rows(&format!(
                "MATCH (:AGRCopy {{account_id: '{}'}})-[:AGR_COPY_OF]->(m) RETURN m.filename, m.kind, m.format, m.width, m.height, m.duration_ms, m.capture_ms, m.local_time, m.thumbnail_frame_ms, m.viewer_position ORDER BY m.filename",
                attempt.session.account_id
            )),
            [
                json!(["a.jpg", "photo", "public.jpeg", 32, 64, null, TAKEN * 1000, null, null, "unverified"]),
                json!(["b.heic", "photo", "public.heic", 64, 32, null, TAKEN * 1000, "2026-05-04T12:00:00", null, "unverified"]),
                json!(["c.mp4", "video", "public.mpeg-4", 64, 32, 1000, TAKEN * 1000, null, 0, "unverified"]),
                json!(["d.mov", "video", "com.apple.quicktime-movie", 32, 64, 1000, TAKEN * 1000, null, 0, "unverified"]),
                json!(["e.jpg", "photo", "public.jpeg", 32, 64, null, TAKEN * 1000 + 250, null, null, "unverified"]),
            ]
            .map(|row| row.as_array().unwrap().clone())
        );
    }
    // Every account holds the same five records.
    assert!(ids.iter().all(|found| found.len() == 5 && *found == ids[0]));
}

pub(super) fn identity(library: &Writable, root: &Path) {
    let mut groups = vec![];
    for (owner, entries) in [
        ("one@example.com", 1),
        ("three@example.com", 3),
        (OWNER, 50),
    ] {
        // Every export names its own account; the identical bytes still group.
        let selection = folder(
            root,
            &format!("identity-{entries}"),
            owner,
            &identity_files(),
        );
        let mut attempt = begin(library, &format!("identity-{entries}"), owner, &selection);
        let done = run(library, &mut attempt, entries);
        assert_eq!(done.totals.usable(), 7);
        // Only the first account adds values that were not recorded yet.
        let conflicts = if groups.is_empty() { 2 } else { 0 };
        let mut expected = vec!["completeness_unknown"];
        expected.extend(vec!["observation_conflict"; conflicts]);
        assert_eq!(codes(library, &attempt), expected);
        groups.push(grouping(&media_by_path(
            library,
            &attempt.session.account_id,
        )));
    }
    assert!(groups.windows(2).all(|pair| pair[0] == pair[1]));
    let first: Vec<_> = groups[0]
        .iter()
        .map(|(_, group)| group.split('/').rev().nth(1).unwrap())
        .collect();
    assert_eq!(first, ["1", "1", "1", "1", "5", "5", "5"]);

    let account = Account::new(OWNER).unwrap();
    // The reused copy added its caption and location. Zero latitude is valid.
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (a:AGRAccount {{key: '{}'}}) MATCH (:AGRCopy {{account_id: a.id}})-[:AGR_COPY_OF]->(m) WHERE m.caption IN ['First', 'Second'] RETURN a.address, a.imported, m.latitude, m.longitude, m.local_time",
            account.key
        )),
        [[json!(OWNER), json!(true), json!(0.0), json!(12.5), json!("2026-05-04T12:00:00")]]
    );
    // Both origins stay recorded for every source.
    assert_eq!(
        library.fixture_rows(&format!(
            "MATCH (a:AGRAccount {{key: '{}'}}) MATCH (s:AGRSource {{account_id: a.id}})<-[:AGR_OBSERVED_IN]-(o) RETURN o.origin, count(o) ORDER BY o.origin",
            account.key
        )),
        [[json!("embedded"), json!(7)], [json!("sidecar"), json!(7)]]
    );

    // An overlapping export reuses the compatible record and keeps provenance.
    let mut overlap = vec![];
    copy(&mut overlap, "8", "late.heic", LOCAL_HEIC, TAKEN, "");
    copy(&mut overlap, "8", "new.jpg", &jpeg(2), TAKEN, "");
    let selection = folder(root, "overlap", "late@example.com", &overlap);
    let before = revision(library);
    let mut attempt = begin(library, "overlap", "late@example.com", &selection);
    run(library, &mut attempt, 50);
    assert_ne!(revision(library), before);
    let first = media_by_path(library, &attempt.session.account_id);
    let mut wider = overlap.clone();
    copy(&mut wider, "9", "late.heic", LOCAL_HEIC, TAKEN, "");
    let selection = folder(root, "wider", "late@example.com", &wider);
    let mut attempt = begin(library, "wider", " LATE@example.com ", &selection);
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals, counts(0, 3, 0, 1));
    let all = media_by_path(library, &attempt.session.account_id);
    assert_eq!(
        all.values().collect::<BTreeSet<_>>(),
        first.values().collect::<BTreeSet<_>>()
    );
}
