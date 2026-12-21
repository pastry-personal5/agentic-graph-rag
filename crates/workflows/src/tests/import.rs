//! Runs complete imports against a disposable Neo4j instance.

use crate::import::*;
use agr_domain::browse::Located;
use agr_domain::import::Counts;
use agr_domain::import::{Account, AccountConflictDetails, Hasher, Interruption, Issue, Receipt};
use agr_domain::removal::{AllowReimport, Problem, RemovalStore, Remove};
use agr_domain::update;
use agr_library::browse::thumbnail_bytes;
use agr_library::{Batch, ImportError, Session, Writable};
use agr_library::{
    FAULT, Failure, Fault,
    import_fixture::{FixtureLibrary, RECORD_CHECKS},
};
use agr_takeout::source::{Limits, Selection};
use agr_takeout::testing::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const OWNER: &str = "Owner@example.com";
/// The capture instant in `offset.jpg`, in whole seconds.
const TAKEN: i64 = 1_777_863_600;

fn ready(opened: Result<Opened, ImportError>) -> Box<Attempt> {
    match opened.unwrap() {
        Opened::Ready(attempt) => attempt,
        Opened::Finished => panic!("import already finished"),
    }
}

fn interrupted<T>(result: Result<T, ImportError>) -> Interruption {
    match result {
        Err(ImportError::Interrupted(reason)) => reason,
        Err(other) => panic!("unexpected {other:?}"),
        Ok(_) => panic!("expected an interruption"),
    }
}

/// Start the import of a Running job.
fn open(
    library: &Writable,
    job: &str,
    owner: &str,
    selection: &Selection,
) -> Result<Opened, ImportError> {
    let claim = library.fixture_claim(job);
    let account = Account::new(owner)?;
    start(
        library,
        &claim,
        &account,
        selection.clone(),
        Limits::default(),
        crate::tests::media(),
    )
}

/// Resume the import of a job that already has a session.
fn reopen(
    library: &Writable,
    job: &str,
    owner: &str,
    selection: &Selection,
) -> Result<Opened, ImportError> {
    resume(
        &library.fixture_claim(job),
        session(library, job),
        &Account::new(owner)?,
        selection.clone(),
        Limits::default(),
        crate::tests::media(),
    )
}

fn session(library: &Writable, job: &str) -> Session {
    library.import_session(job).unwrap().unwrap()
}

fn begin(library: &Writable, job: &str, owner: &str, selection: &Selection) -> Box<Attempt> {
    ready(open(library, job, owner, selection))
}

fn run(library: &Writable, attempt: &mut Attempt, entries: u64) -> Receipt {
    while attempt.session.progress.cursor < attempt.session.total {
        let cursor = attempt.session.progress.cursor;
        attempt
            .run_batch(library, cursor, &format!("batch-{cursor}"), entries)
            .unwrap();
    }
    attempt
        .finish(library, attempt.session.total, "finish")
        .unwrap()
}

fn counts(created: u64, reused: u64, skipped: u64, issues: u64) -> Counts {
    Counts {
        created,
        reused,
        skipped,
        suppressed: 0,
        issues,
    }
}

/// Every notice, then every file that could not be imported.
fn codes(library: &Writable, attempt: &Attempt) -> Vec<String> {
    let mut found = vec![];
    for failed in [false, true] {
        let mut after = None;
        // A page size of two also proves that paging neither skips nor repeats.
        loop {
            let page = library
                .import_issues(&attempt.claim.job_id, failed, after.as_ref(), 2)
                .unwrap();
            for row in &page {
                assert_eq!(
                    Issue::FAILED.iter().any(|issue| issue.code() == row.code),
                    failed
                );
                assert!(!failed || row.path.is_some());
            }
            found.extend(page.iter().map(|row| row.code.clone()));
            match page.last() {
                Some(last) => after = Some(last.clone()),
                None => break,
            }
        }
    }
    found
}

/// Map each source path to its media ID for one account.
fn media_by_path(library: &Writable, account_id: &str) -> BTreeMap<String, String> {
    library
        .fixture_rows(&format!(
            "MATCH (s:AGRSource {{account_id: '{account_id}'}})-[:AGR_SOURCE_OF]->(m:AGRMedia) RETURN s.locator, m.id"
        ))
        .into_iter()
        .map(|row| {
            (
                row[0].as_str().unwrap().to_owned(),
                row[1].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// Replace IDs with the first path that uses them, so accounts compare equal.
fn grouping(media: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let mut first = BTreeMap::new();
    media
        .iter()
        .map(|(path, id)| {
            let group = first.entry(id).or_insert(path);
            (path.clone(), (*group).clone())
        })
        .collect()
}

fn thumbnails(library: &Writable) -> Vec<PathBuf> {
    let mut found = vec![];
    for directory in fs::read_dir(library.root().join("thumbnails")).unwrap() {
        for file in fs::read_dir(directory.unwrap().path()).unwrap() {
            found.push(file.unwrap().path());
        }
    }
    found.sort();
    found
}

fn revision(library: &Writable) -> Value {
    library.fixture_rows("MATCH (l:AGRLibrary) RETURN l.revision")[0][0].clone()
}

/// Every reference resolves, and stored totals equal the recorded rows.
fn verify_integrity(library: &Writable) {
    let used: BTreeSet<_> = library
        .fixture_rows(
            "MATCH (m:AGRMedia) WHERE m.thumbnail IS NOT NULL RETURN DISTINCT m.thumbnail",
        )
        .into_iter()
        .map(|row| row[0].as_str().unwrap().to_owned())
        .collect();
    assert!(used.iter().all(|digest| library.thumbnail_intact(digest)));
    let stored: BTreeSet<_> = thumbnails(library)
        .iter()
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    assert_eq!(stored, used);
    assert_eq!(
        fs::read_dir(library.root().join("staging"))
            .unwrap()
            .count(),
        0
    );
    for (statement, meaning) in [
        (
            "MATCH (m:AGRMedia) WHERE NOT (m)<-[:AGR_SOURCE_OF]-() RETURN count(m)",
            "media without a source",
        ),
        (
            "MATCH (s:AGRSource) WHERE COUNT { (s)-[:AGR_SOURCE_OF]->() } <> 1 RETURN count(s)",
            "source without one media record",
        ),
        (
            "MATCH (i:AGRImport) WHERE i.issues <> COUNT { MATCH (x:AGRIssue {import_id: i.id}) } RETURN count(i)",
            "issue total that differs from its rows",
        ),
        (
            "MATCH (i:AGRIssue) WHERE i.media_id IS NOT NULL AND NOT EXISTS { MATCH (:AGRMedia {id: i.media_id}) } RETURN count(i)",
            "issue for unknown media",
        ),
        (
            "MATCH (i:AGRImport {state: 'finished'}) WHERE i.cursor <> i.total RETURN count(i)",
            "finished import with work left",
        ),
    ]
    .into_iter()
    .chain(RECORD_CHECKS)
    {
        assert_eq!(library.fixture_rows(statement), [[json!(0)]], "{meaning}");
    }
}

fn folder(root: &Path, name: &str, account: &str, files: &Files) -> Selection {
    let path = root.join(name);
    write_folder(&path, files);
    fs::write(path.join("account.yaml"), format!("account: {account}\n")).unwrap();
    Selection::Folder(path)
}

fn copy(files: &mut Files, album: &str, name: &str, bytes: &[u8], seconds: i64, extra: &str) {
    file(files, format!("{ENGLISH}/{album}/{name}"), bytes.to_vec());
    file(
        files,
        format!("{ENGLISH}/{album}/{name}.supplemental-metadata.json"),
        sidecar(name, seconds, extra),
    );
}

/// Copies whose grouping depends on observations added by earlier copies.
fn identity_files() -> Files {
    let mut files = vec![];
    let photo = jpeg(1);
    copy(&mut files, "1", "same.jpg", &photo, TAKEN, "");
    copy(&mut files, "2", "same.jpg", &photo, TAKEN, "");
    // The sidecar contradicts the embedded instant of the first copies.
    copy(&mut files, "3", "same.jpg", &photo, TAKEN + 60, "");
    // Two records now share these bytes.
    copy(&mut files, "4", "same.jpg", &photo, TAKEN, "");
    let image = LOCAL_HEIC;
    copy(&mut files, "5", "late.heic", image, TAKEN, "");
    copy(
        &mut files,
        "6",
        "late.heic",
        image,
        TAKEN,
        r#","description":"First","geoData":{"latitude":0.0,"longitude":12.5,"altitude":0.0}"#,
    );
    // Compatible with album 5, but not with what album 6 added.
    copy(
        &mut files,
        "7",
        "late.heic",
        image,
        TAKEN,
        r#","description":"Second""#,
    );
    files
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_imports_and_recovers() {
    let fixture = FixtureLibrary::new();
    fixture.initialize();
    let library = fixture.open("app").unwrap();
    let inputs = TempDirectory::new();
    formats_and_accounts(&library, &inputs.0);
    browse_committed_batches(&fixture, &library, &inputs.0);
    identity(&library, &inputs.0);
    suppress_removed_takeout_aliases(&fixture, &library, &inputs.0);
    duplicates(&fixture, &library, &inputs.0);
    issues_and_outcomes(&library, &inputs.0);
    sessions(&library, &inputs.0);
    interruptions(&fixture, &library, &inputs.0);
    thumbnails_repair(&fixture, &library, &inputs.0);
    verify_integrity(&library);
    resources(&library, &inputs.0);
    verify_integrity(&library);
    commits_before_confirmation(&fixture, &library, &inputs.0);
    removal_commits_before_takeout(&fixture, &library, &inputs.0);
    stale_repair_discards_after_removal(&fixture, &library, &inputs.0);
    verify_integrity(&library);
    private_values(&fixture);
    drop(library);
    // Populated data reopens, also through another settings directory.
    let second = fixture.second_settings();
    assert_eq!(fixture.open(second).unwrap().recover(), Ok(0));
    verify_integrity(&fixture.open(second).unwrap());
}

mod suppression;
use suppression::*;
mod races;
use races::*;
mod browse;
use browse::*;
mod formats;
use formats::*;
mod reports;
use reports::*;
mod sessions;
use sessions::*;
mod recovery;
use recovery::*;
mod resources;
use resources::*;
mod private;
use private::*;

fn seed_existing_photo(library: &Writable, root: &Path) {
    let mut files = vec![];
    pair(&mut files, ENGLISH, "existing.heic", LOCAL_HEIC.to_vec());
    let input = folder(root, "existing", "seed@example.invalid", &files);
    run(
        library,
        &mut begin(library, "existing", "seed@example.invalid", &input),
        50,
    );
}

fn seed_repair_source(root: &Path) {
    let mut files = vec![];
    pair(&mut files, ENGLISH, "repair.mov", CLIP_MOV.to_vec());
    // thumbnails_repair imports this folder as folder@example.com.
    folder(root, "formats", "folder@example.com", &files);
}

/// One scenario of `disposable_neo4j_imports_and_recovers` on its own fresh
/// instance, followed by the same integrity checks. Each selector seeds the records it uses.
macro_rules! focused_import {
    ($($name:ident => |$fixture:ident, $library:ident, $root:ident| $scenario:expr),* $(,)?) => {$(
        #[test]
        #[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
        fn $name() {
            let $fixture = FixtureLibrary::new();
            $fixture.initialize();
            let $library = $fixture.open("app").unwrap();
            let inputs = TempDirectory::new();
            let $root = &inputs.0;
            $scenario;
            verify_integrity(&$library);
        }
    )*};
}

focused_import! {
    disposable_neo4j_import_formats_and_accounts => |f, l, r| formats_and_accounts(&l, r),
    disposable_neo4j_import_browses_committed_batches => |f, l, r| browse_committed_batches(&f, &l, r),
    disposable_neo4j_import_duplicate_report => |f, l, r| { seed_existing_photo(&l, r); duplicates(&f, &l, r) },
    disposable_neo4j_import_thumbnail_repair => |f, l, r| { seed_repair_source(r); thumbnails_repair(&f, &l, r) },
    disposable_neo4j_import_identity => |f, l, r| identity(&l, r),
    disposable_neo4j_import_suppresses_removed_aliases => |f, l, r| suppress_removed_takeout_aliases(&f, &l, r),
    disposable_neo4j_import_issues_and_outcomes => |f, l, r| issues_and_outcomes(&l, r),
    disposable_neo4j_import_sessions => |f, l, r| sessions(&l, r),
    disposable_neo4j_import_resources => |f, l, r| resources(&l, r),
    // Receipt replay needs one existing imported photo.
    disposable_neo4j_import_interruptions => |f, l, r| { seed_existing_photo(&l, r); interruptions(&f, &l, r) },
    disposable_neo4j_import_commits_before_confirmation => |f, l, r| commits_before_confirmation(&f, &l, r),
    disposable_neo4j_import_removal_commits_before_takeout => |f, l, r| removal_commits_before_takeout(&f, &l, r),
    disposable_neo4j_import_repairs_after_removal => |f, l, r| stale_repair_discards_after_removal(&f, &l, r),
}
