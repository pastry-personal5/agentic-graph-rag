use super::*;

/// Private values belong in the database and nowhere else.
pub(super) fn private_values(fixture: &FixtureLibrary) {
    fn visit(path: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, files);
            } else {
                files.push(path);
            }
        }
    }
    let mut files = vec![];
    for name in ["logs", "libraries", "app"] {
        visit(&fixture.root.join(name), &mut files);
    }
    assert!(files.len() > 5);
    for path in files {
        let bytes = fs::read(&path).unwrap();
        for private in ["example.com", "Google Photos", "supplemental", "same.jpg"] {
            assert!(
                !bytes
                    .windows(private.len())
                    .any(|window| window == private.as_bytes()),
                "{} holds {private}",
                path.display()
            );
        }
    }
}

/// Import a private export. Prints counts only.
#[test]
#[ignore = "deferred to P1-M64; requires a disposable Neo4j instance and AGR_FIXTURE_EXPORT"]
pub(super) fn disposable_neo4j_imports_a_private_export() {
    let export = std::env::var_os("AGR_FIXTURE_EXPORT").expect("export root");
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = fixture.open("app").unwrap();
    let started = Instant::now();
    let path = PathBuf::from(export);
    let selection = if path.is_dir() {
        Selection::Folder(path)
    } else {
        Selection::Archives(vec![path])
    };
    let mut attempt = begin(&library, "acceptance", OWNER, &selection);
    println!(
        "inventory: {} positions, {} bytes, {:?}",
        attempt.session.total,
        attempt.inventory_bytes(),
        started.elapsed()
    );
    let done = run(&library, &mut attempt, 50);
    println!(
        "import: {:?}, staging {} bytes, {:?}",
        done.totals,
        attempt.peak_staging,
        started.elapsed()
    );
    for (name, statement) in [
        (
            "issues",
            "MATCH (i:AGRIssue) RETURN i.code, count(i) ORDER BY i.code",
        ),
        (
            "formats",
            "MATCH (m:AGRMedia) RETURN m.format, count(m), count(m.thumbnail) ORDER BY m.format",
        ),
        (
            "media",
            "MATCH (m:AGRMedia) RETURN count(m), count(m.capture_ms), count(m.local_time), count(m.latitude), count(m.caption)",
        ),
        (
            "observations",
            "MATCH (o:AGRObservation) RETURN o.origin, count(o), count(o.instant_ms), count(o.local_time), count(o.latitude), count(o.camera_latitude), count(o.caption) ORDER BY o.origin",
        ),
    ] {
        println!("{name}: {}", json!(library.fixture_rows(statement)));
    }
    assert_eq!(library.recover(), Ok(0));
    verify_integrity(&library);
}
