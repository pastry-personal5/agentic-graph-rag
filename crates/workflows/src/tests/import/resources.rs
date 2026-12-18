use super::*;

/// Measure a multipart TGZ import that stops halfway and resumes.
pub(super) fn resources(library: &Writable, root: &Path) {
    let mut files = vec![];
    for number in 0..1000 {
        pair(
            &mut files,
            &format!("{ENGLISH}/{}", number % 10),
            &format!("{number:04}.jpg"),
            jpeg(1000 + number),
        );
    }
    let parts: Vec<_> = files
        .chunks(500)
        .enumerate()
        .map(|(index, files)| {
            let path = root.join(format!("takeout-20260202T000000Z-{:03}.tgz", index + 1));
            write_tgz(&path, &files.to_vec());
            path
        })
        .collect();
    let selection = Selection::Archives(parts.clone());
    let owner = "resources@example.com";
    let mut attempt = begin(library, "resources", owner, &selection);
    for cursor in [0, 50, 100, 150, 200, 250] {
        attempt
            .run_batch(library, cursor, &format!("batch-{cursor}"), 50)
            .unwrap();
    }
    let first = attempt.tar_scans();
    drop(attempt);
    // A damaged archive cannot be listed, so the session keeps its cursor.
    let whole = fs::read(&parts[3]).unwrap();
    fs::write(&parts[3], &whole[..whole.len() / 2]).unwrap();
    assert_eq!(
        interrupted(reopen(library, "resources", owner, &selection)),
        Interruption::SourceDamaged
    );
    assert_eq!(session(library, "resources").progress.cursor, 300);
    fs::write(&parts[3], whole).unwrap();
    let mut attempt = ready(reopen(library, "resources", owner, &selection));
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals, counts(1000, 0, 0, 1));
    println!(
        "resources: inventory {} bytes, staging {} bytes, scans {first} then {}",
        attempt.inventory_bytes(),
        attempt.peak_staging,
        attempt.tar_scans()
    );
    // Four inventory scans and one ingestion scan for each part it touches.
    assert!(first <= 6 && attempt.tar_scans() <= 8);
}
