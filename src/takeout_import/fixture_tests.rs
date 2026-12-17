//! Runs complete imports against a disposable Neo4j instance.

use super::{fixtures::*, *};
use crate::local_library::browse::thumbnail_bytes;
use crate::local_library::{
    FAULT, Failure, Fault,
    import_fixture::{FixtureLibrary, RECORD_CHECKS},
};
use agentic_graph_rag_core::browse::Located;
use agentic_graph_rag_core::import::Counts;
use agentic_graph_rag_core::removal::{AllowReimport, Problem, RemovalStore, Remove};
use agentic_graph_rag_core::update;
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

fn folder(root: &Path, name: &str, files: &Files) -> Selection {
    let path = root.join(name);
    write_folder(&path, files);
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

fn suppress_removed_takeout_aliases(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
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
    let selection = folder(root, "suppression", &files);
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
    let renamed = folder(root, "suppression-renamed", &renamed);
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
    let broken = folder(root, "suppression-broken", &broken);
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
    let mut fresh_import = begin(library, "fresh-account", fresh, &selection);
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
    let doomed = folder(root, "suppression-doomed", &doomed_files);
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
    let gate = folder(root, "suppression-gate", &gate_files);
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
    let both = folder(root, "suppression-both", &both_files);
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

    // Another account importing the same export is not suppressed by the
    // account-scoped markers.
    let before = media_by_path(library, &account);
    let mut outsider = begin(library, "isolation", "outsider@example.invalid", &selection);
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
    let crossing = folder(root, "suppression-cross", &crossing);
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

/// Stage 6 "Takeout commits first": the second account attaches its copies
/// after a confirmation was prepared, the prepared confirmation goes stale,
/// and a fresh confirmation removes every committed copy and key, including
/// the new account's provenance.
fn commits_before_confirmation(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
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
    let selection = folder(root, "confirmation-first", &files);

    // The owner's import commits the two records the race revolves around.
    let mut first = begin(library, "confirm-first", owner, &selection);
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
    let mut second = begin(library, "confirm-late", late, &selection);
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
    for (job, who) in [("confirm-again", owner), ("confirm-again-late", late)] {
        let mut again = begin(library, job, who, &selection);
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
fn removal_commits_before_takeout(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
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
    let selection = folder(root, "gate-race", &files);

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
    let all = folder(root, "gate-race-full", &all_files);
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
fn stale_repair_discards_after_removal(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let owner = "repair-race@example.invalid";
    let mut files = vec![];
    pair(&mut files, ENGLISH, "race.jpg", jpeg(9301));
    let selection = folder(root, "repair-race", &files);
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
    let media = media::read(&written).unwrap();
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

fn browse_committed_batches(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    // An empty box makes these files differ from the ones in other cases.
    let unique = |bytes: &[u8]| [bytes, b"\0\0\0\x08free"].concat();
    let (late, clip) = (unique(LOCAL_HEIC), unique(CLIP_MOV));
    let mut files = vec![];
    file(&mut files, format!("{ENGLISH}/1/late.heic"), late.clone());
    copy(&mut files, "2", "late.heic", &late, TAKEN, "");
    copy(&mut files, "3", "clip.mov", &clip, TAKEN, "");
    let selection = folder(root, "browse-batches", &files);
    let owner = "browse-batches@example.com";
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
        Some(agentic_graph_rag_core::import::Origin::Embedded)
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
        Some(agentic_graph_rag_core::import::Origin::Sidecar)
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

fn formats_and_accounts(library: &Writable, root: &Path) {
    let mut files = vec![];
    let album = format!("{KOREAN}/여행");
    pair(&mut files, &album, "a.jpg", OFFSET_JPEG.to_vec());
    pair(&mut files, &album, "b.heic", LOCAL_HEIC.to_vec());
    pair(&mut files, &album, "c.mp4", CLIP_MP4.to_vec());
    pair(&mut files, &album, "d.mov", CLIP_MOV.to_vec());
    file(&mut files, format!("{album}/e.jpg"), jpeg(90));
    let directory = folder(root, "formats", &files);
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

fn identity(library: &Writable, root: &Path) {
    let selection = folder(root, "identity", &identity_files());
    let mut groups = vec![];
    for (owner, entries) in [
        ("one@example.com", 1),
        ("three@example.com", 3),
        (OWNER, 50),
    ] {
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
    let selection = folder(root, "overlap", &overlap);
    let before = revision(library);
    let mut attempt = begin(library, "overlap", "late@example.com", &selection);
    run(library, &mut attempt, 50);
    assert_ne!(revision(library), before);
    let first = media_by_path(library, &attempt.session.account_id);
    let mut wider = overlap.clone();
    copy(&mut wider, "9", "late.heic", LOCAL_HEIC, TAKEN, "");
    let selection = folder(root, "wider", &wider);
    let mut attempt = begin(library, "wider", " LATE@example.com ", &selection);
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals, counts(0, 3, 0, 1));
    let all = media_by_path(library, &attempt.session.account_id);
    assert_eq!(
        all.values().collect::<BTreeSet<_>>(),
        first.values().collect::<BTreeSet<_>>()
    );
}

/// The report lists only files that a different account also holds.
fn duplicates(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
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
    let first = folder(root, "copies-a", &files);
    let mut newer = vec![];
    copy(&mut newer, "2026", "a.jpg", &jpeg(700), TAKEN, "");
    copy(&mut newer, "c", "c.jpg", &jpeg(702), TAKEN + 5, "");
    let newer = folder(root, "copies-newer", &newer);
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
    let second = folder(root, "copies-b", &shared("Two"));
    let mut other = begin(library, "copies-b", "db@example.com", &second);
    other.run_batch(library, 0, "one", 1).unwrap();
    assert_eq!(total("copies-a"), 1);
    assert_eq!(total("copies-newer"), 0);
    assert_eq!(found("copies-b"), None);
    assert_eq!(found("absent"), None);
    run(library, &mut other, 50);
    let mut third = vec![];
    copy(&mut third, "c", "c.jpg", &jpeg(702), TAKEN + 5, "");
    let third = folder(root, "copies-c", &third);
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
    let long = folder(root, "copies-long", &long);
    run(
        library,
        &mut begin(library, "long-a", "la@example.com", &long),
        50,
    );
    run(
        library,
        &mut begin(library, "long-b", "lb@example.com", &long),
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
}

fn issues_and_outcomes(library: &Writable, root: &Path) {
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
    let selection = folder(root, "issues", &files);
    let owner = "issues@example.com";
    let mut attempt = begin(library, "issues", owner, &selection);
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
    let selection = folder(root, "reuse", &{
        let mut files = vec![];
        pair(&mut files, ENGLISH, "r.jpg", jpeg(5));
        files
    });
    let owner = "reuse@example.com";
    let mut unfinished = begin(library, "reuse-1", owner, &selection);
    unfinished.run_batch(library, 0, "b", 50).unwrap();
    assert_eq!(imported(&unfinished.session.account_id), false);
    let mut attempt = begin(library, "reuse-2", owner, &selection);
    let done = run(library, &mut attempt, 50);
    assert_eq!(done.totals, counts(0, 1, 0, 1));
    assert_eq!(imported(&attempt.session.account_id), true);
}

fn sessions(library: &Writable, root: &Path) {
    let mut files = vec![];
    for number in 10..16 {
        pair(&mut files, ENGLISH, &format!("{number}.jpg"), jpeg(number));
    }
    let selection = folder(root, "sessions", &files);
    let owner = "sessions@example.com";
    let attempt = begin(library, "session", owner, &selection);
    let id = attempt.session.id.clone();
    assert_eq!(begin(library, "session", owner, &selection).session.id, id);
    let other = folder(root, "sessions-other", &files[2..].to_vec());
    for (owner, selection) in [("else@example.com", &selection), (owner, &other)] {
        assert_eq!(
            interrupted(open(library, "session", owner, selection)),
            Interruption::RequestConflict
        );
    }

    // This ASCII fixture has the same work under version 2. Seed a legacy
    // session and reopen it again after it has committed its first batch.
    library.fixture_rows(
        "MATCH (i:AGRImport {request_id: 'session'}) SET i.inventory_version = 2 RETURN i.id",
    );
    let mut attempt = ready(reopen(library, "session", owner, &selection));
    let first = attempt.run_batch(library, 0, "first", 2).unwrap();
    assert_eq!((first.cursor, first.totals.created), (2, 2));
    let before = revision(library);
    assert_eq!(attempt.run_batch(library, 0, "first", 2), Ok(first));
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
    current.run_batch(library, 2, "second", 2).unwrap();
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
    assert_ne!(again.session.id, id);
    assert_eq!(run(library, &mut again, 50).totals, counts(0, 6, 0, 1));
    assert_eq!(media_by_path(library, &again.session.account_id), media);
    assert_eq!(revision(library), before);
}

fn interruptions(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let mut files = vec![];
    for number in 20..24 {
        // Different shapes give each item its own thumbnail file.
        pair(&mut files, ENGLISH, &format!("{number}.jpg"), jpeg(number));
    }
    pair(&mut files, ENGLISH, "90.heic", LOCAL_HEIC.to_vec());
    let selection = folder(root, "interruptions", &files);
    let owner = "interruptions@example.com";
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

fn thumbnails_repair(fixture: &FixtureLibrary, library: &Writable, root: &Path) {
    let mut files = vec![];
    pair(&mut files, ENGLISH, "r.mov", CLIP_MOV.to_vec());
    let selection = folder(root, "repair", &files);
    let owner = "repair@example.com";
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

/// Measure a multipart TGZ import that stops halfway and resumes.
fn resources(library: &Writable, root: &Path) {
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

/// Private values belong in the database and nowhere else.
fn private_values(fixture: &FixtureLibrary) {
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
fn disposable_neo4j_imports_a_private_export() {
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

/// One scenario of `disposable_neo4j_imports_and_recovers` on its own fresh
/// instance, followed by the same integrity checks. Duplicates and thumbnail
/// repair build on earlier imports and run only in the full test.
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
    disposable_neo4j_import_identity => |f, l, r| identity(&l, r),
    disposable_neo4j_import_suppresses_removed_aliases => |f, l, r| suppress_removed_takeout_aliases(&f, &l, r),
    disposable_neo4j_import_issues_and_outcomes => |f, l, r| issues_and_outcomes(&l, r),
    disposable_neo4j_import_sessions => |f, l, r| sessions(&l, r),
    disposable_neo4j_import_resources => |f, l, r| resources(&l, r),
    // Receipt replay after interruptions reuses a photo the formats scenario imports.
    disposable_neo4j_import_interruptions => |f, l, r| { formats_and_accounts(&l, r); interruptions(&f, &l, r) },
    disposable_neo4j_import_commits_before_confirmation => |f, l, r| commits_before_confirmation(&f, &l, r),
    disposable_neo4j_import_removal_commits_before_takeout => |f, l, r| removal_commits_before_takeout(&f, &l, r),
    disposable_neo4j_import_repairs_after_removal => |f, l, r| stale_repair_discards_after_removal(&f, &l, r),
}
