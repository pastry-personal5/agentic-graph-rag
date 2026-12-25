//! Opens the disposable Neo4j instance for import tests.

use super::*;
#[cfg(test)]
use agr_domain::library::{Constraint, definitions_in};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::{os::unix::fs::PermissionsExt, path::Path};

pub const ID: &str = "00000000-0000-4000-8000-000000000001";

pub fn fixture_connection(directory: &Path) -> Connection {
    Connection::new(directory.into(), directory.join("global_config.yaml"))
}

/// Refuse a config that does not hold a synthetic password.
pub fn fixture_target(directory: &Path) -> Target {
    let (target, password) =
        settings::configured(&directory.join("global_config.yaml")).expect("fixture config");
    assert!(password.text().starts_with("Synthetic-"));
    target
}

/// What holds for every library since version 5. Each statement returns 0.
pub const RECORD_CHECKS: [(&str, &str); 4] = [
    (
        "MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL WITH m.digest AS d, count(*) AS c WHERE c > 1 RETURN count(d)",
        "identical files with several records",
    ),
    (
        "MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m) WHERE COUNT { (m)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: s.account_id}) } <> 1 RETURN count(s)",
        "source whose account does not hold the item",
    ),
    (
        "MATCH (c:AGRCopy) WHERE COUNT { (c)-[:AGR_COPY_OF]->(m:AGRMedia) WHERE m.id = c.media_id AND c.key = m.id + ':' + c.account_id AND coalesce(c.capture_ms, -1) = coalesce(m.capture_ms, -1) AND coalesce(c.capture_unknown, false) = coalesce(m.capture_unknown, false) } <> 1 RETURN count(c)",
        "copy that differs from its item",
    ),
    (
        "MATCH (m:AGRMedia)<-[:AGR_COPY_OF]-(c:AGRCopy)
         WITH m, c, EXISTS { MATCH (t:AGRTransfer {source_media: m.id, source_account: c.account_id, kind: 'move'}) WHERE t.ended_ms IS NULL } AS moved
         WITH m, collect(moved) AS moved, collect(coalesce(c.historical, false)) AS hidden
         WHERE moved <> hidden OR coalesce(m.historical, false) <> all(gone IN moved WHERE gone) RETURN count(m)",
        "historical state that differs from the active moves",
    ),
];

/// Finds a value `v` whose saved label differs from its name.
pub const WRONG_LABEL: &str = "v.text IS NOT NULL AND
    coalesce(v.label, '') <> normalize(toLower(coalesce(v.owner_name, v.text)))";

pub struct FixtureLibrary {
    pub root: PathBuf,
}

impl FixtureLibrary {
    /// Refuse anything but a private instance below `/private/tmp/agentic-*`.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let directory =
            PathBuf::from(std::env::var_os("AGR_FIXTURE_SETTINGS").expect("fixture settings"));
        let root = directory.parent().expect("fixture root").to_owned();
        assert_eq!(root.parent(), Some(Path::new("/private/tmp")));
        let name = root.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("agentic-"));
        assert_eq!(directory, root.join("app"));
        let target = fixture_target(&directory);
        assert!(!matches!(target.port, 7473 | 7474));
        for path in [&target.conf, &target.data, &target.logs, &target.pid_file] {
            assert!(path.starts_with(&root), "path escapes the temporary root");
        }
        Self { root }
    }

    pub fn connection(&self, settings: &str) -> Connection {
        fixture_connection(&self.root.join(settings)).with_libraries(self.root.join("libraries"))
    }

    pub fn with_store<T>(&self, run: impl FnOnce(&Store<'_>) -> T) -> T {
        let (target, password) =
            settings::configured(&self.root.join("app/global_config.yaml")).unwrap();
        let transport = Transport::connect(&target).unwrap();
        run(&Store::new(&target, &transport, &password))
    }

    pub fn initialize(&self) {
        let mut connection = self.connection("app");
        let checked = connection.perform(Action::Check);
        assert!(
            matches!(
                &checked,
                Status::Confirmation {
                    initialize: true,
                    ..
                }
            ),
            "unexpected state of disposable library: {checked:?}"
        );
        assert!(matches!(
            connection.perform(Action::Confirm),
            Status::Open { library, .. } if !library.upgrade_required
        ));
    }

    /// Bind the library and graph that an earlier schema version left behind.
    pub fn initialize_previous(&self, version: u64) {
        let database_id = self.with_store(|store| {
            store.install_previous_fixture(ID, version).unwrap();
            store.identify().unwrap()
        });
        let local = LocalState::open(&self.root.join("app")).unwrap();
        let target = fixture_target(&self.root.join("app"));
        let binding = Binding {
            endpoint: target.endpoint(),
            database: target.database,
            database_id,
            library_id: ID.into(),
        };
        local.save(&binding, false).unwrap();
    }

    /// Copy the settings to another directory, as a second app copy would have.
    pub fn second_settings(&self) -> &'static str {
        let second = self.root.join("app-second");
        std::fs::create_dir(&second).unwrap();
        std::fs::set_permissions(&second, std::fs::Permissions::from_mode(0o700)).unwrap();
        for name in ["global_config.yaml", "library-state.json"] {
            std::fs::copy(self.root.join("app").join(name), second.join(name)).unwrap();
        }
        "app-second"
    }

    pub fn open(&self, settings: &str) -> Result<Writable, Failure> {
        self.connection(settings).open_writable()
    }

    pub fn browse(&self, session: u64) -> super::browse::Browse {
        let Status::Open { library, .. } = self.status() else {
            panic!("fixture library did not open");
        };
        self.connection("app")
            .open_for_browse(&library.id, session)
            .unwrap()
    }

    pub fn upgrade(&self, settings: &str, backup: &Path) -> Result<(), Failure> {
        self.connection(settings).upgrade(backup)
    }

    /// What the app shows for this library.
    pub fn status(&self) -> Status {
        self.connection("app").perform(Action::Check)
    }

    /// Label the values that a test created itself, as every write does.
    pub fn label_values(&self) {
        self.query(&format!(
            "MATCH (v:AGRClaimValue) WHERE {WRONG_LABEL}
             SET v.label = normalize(toLower(coalesce(v.owner_name, v.text)))"
        ));
    }

    pub fn assert_labels(&self) {
        let wrong = format!("MATCH (v:AGRClaimValue) WHERE {WRONG_LABEL} RETURN v.text, v.label");
        assert_eq!(self.query(&wrong), Vec::<Vec<Value>>::new());
    }

    pub fn query(&self, statement: &str) -> Vec<Vec<Value>> {
        self.with_store(|store| {
            store
                .fixture_query(statement)
                .unwrap_or_else(|error| panic!("{error:?}: {statement}"))
        })
    }
}

#[test]
#[ignore = "requires a disposable Neo4j instance; run before and after the offline backup"]
fn disposable_neo4j_upgrades_a_previous_library() {
    let fixture = FixtureLibrary::new();
    let source = std::env::var("AGR_FIXTURE_FROM").unwrap_or("1".into());
    let (from, populated) = match source.as_str() {
        "1" => (1, false),
        "2" => (2, false),
        "2-populated" | "2-pending-v3" => (2, true),
        "3-populated" => (3, true),
        "4-duplicates" => (4, true),
        "5-populated" => (5, true),
        "6-populated" => (6, true),
        "7-populated" => (7, true),
        "8-populated" => (8, true),
        "9-populated" => (9, true),
        "10-populated" => (10, true),
        "11-populated" => (11, true),
        "12-populated" => (12, true),
        "13-populated" => (13, true),
        "14-populated" => (14, true),
        "15-populated" => (15, true),
        "16-populated" => (16, true),
        "17-populated" => (17, true),
        "18-populated" => (18, true),
        _ => panic!("unknown source"),
    };
    let Some(backup) = std::env::var_os("AGR_FIXTURE_BACKUP").map(PathBuf::from) else {
        fixture.initialize_previous(from);
        if populated {
            fixture.query(
                "CREATE (:AGRAccount {id: 'a', key: 'k', address: 'prior@example.invalid'}),
                    (:AGRImport {id: 'i', request_id: 'r'}),
                    (:AGRMedia {id: 'm', account_id: 'a', filename: 'prior.jpg', kind: 'photo', digest: 'd'})
                        <-[:AGR_SOURCE_OF]-(:AGRSource {key: 's'}),
                    (:AGRIssue {key: 'x', import_id: 'i', position: 0})",
            );
        }
        if from >= 3 {
            fixture.query(
                "UNWIND range(0, 519) AS i
                 CREATE (:AGRMedia {id: 'older-' + toString(i), account_id: 'a',
                   filename: 'fixture.jpg', kind: 'photo', digest: 'd' + toString(i),
                   capture_ms: CASE WHEN i % 2 = 0 THEN i * 1000 END})",
            );
        }
        if from == 4 {
            create_duplicates(&fixture);
        }
        if from >= 4 {
            // Version 4 marks every item without a capture time.
            fixture.query(
                "MATCH (m:AGRMedia) WHERE m.capture_ms IS NULL SET m.capture_unknown = true",
            );
        }
        if from >= 5 {
            fixture.query(
                "MATCH (m:AGRMedia) CREATE (:AGRCopy {key: m.id + ':a', account_id: 'a',
                  media_id: m.id, capture_ms: m.capture_ms, capture_unknown: m.capture_unknown})
                  -[:AGR_COPY_OF]->(m) REMOVE m.account_id",
            );
        }
        if from >= 6 {
            fixture.query("MATCH (c:AGRCopy) SET c.viewer_count = 0");
            fixture.query(
                "MATCH (c:AGRCopy {key: 'm:a'})-[:AGR_COPY_OF]->(m)
                 SET c.viewer_count = 1
                 WITH m MATCH (a:AGRAccount {id: 'a'})
                 SET a.key = a.address, a.imported = true
                 CREATE (:AGRSource {key: 'viewer', kind: 'viewer', account_id: 'a',
                  viewer_item: 'item', viewer_unverified: true})-[:AGR_SOURCE_OF]->(m),
                 (:AGRJob {id: 'prior-update', kind: 'update', state: 'stopped',
                  reason: 'owner', address: a.address, account_key: a.key, sequence: 0,
                  generation: 2, created_ms: 1, started_ms: 2, settled_ms: 3,
                  update_account: 'a', update_start: 'first', update_step: 1,
                  update_anchor: 'item', update_occurrence: 'viewer', update_added: 1,
                  update_matched: 0, update_failed: 0}),
                 (:AGRReceipt {key: 'update:prior-update:viewer', job_id: 'prior-update',
                  step: 1, occurrence: 'viewer', added: 1, matched: 0, failed: 0}),
                 (:AGRJob {id: 'prior-import', kind: 'import', state: 'stopped',
                  reason: 'owner', address: a.address, account_key: a.key, sequence: 1,
                  generation: 2, created_ms: 1, started_ms: 2, settled_ms: 3,
                  folder: true, paths: ['/synthetic/takeout']})",
            );
        }
        if from >= 7 {
            fixture.query(
                "MATCH (a:AGRAccount {id: 'a'})
                 CREATE (:AGRJob {id: 'prior-queued', kind: 'import', state: 'queued',
                  address: a.address, account_key: a.key, sequence: 2, generation: 1,
                  created_ms: 4, folder: false, paths: ['/synthetic/a.zip', '/synthetic/b.zip']}),
                 (:AGRJob {id: 'prior-done', kind: 'import', state: 'done',
                  address: a.address, account_key: a.key, sequence: 3, generation: 1,
                  created_ms: 5, started_ms: 6, settled_ms: 7, folder: true, paths: ['/synthetic/done']})",
            );
        }
        if from >= 8 {
            fixture.query(
                "MATCH (j:AGRJob {id: 'prior-import'})
                 SET j.calls_limit = 9, j.calls_used = 1, j.calls_reserved = 0
                 CREATE (:AGRTask {key: 'prior-import|m|photo_description', job_id: j.id,
                    item: 'm', category: 'photo_description', state: 'done', attempts: 1}),
                    (:AGRAttempt {id: 'prior-import|m|photo_description#1',
                     task: 'prior-import|m|photo_description', job_id: j.id,
                     metered: true, revision: 'd', settled: 'used'})",
            );
        }
        if from >= 9 {
            fixture.query(
                "MATCH (m:AGRMedia {id: 'm'})
                 SET m.current_description_id = 'prior-description', m.described_input = m.digest
                 CREATE (:AGRGeneratedText {id: 'prior-description', text: 'A red kayak', kind: 'photo_description'})
                        -[:AGR_TEXT_OF]->(m)",
            );
        }
        if from >= 11 {
            // A photo place bound to its photo input, and an effective finding.
            fixture.query(
                "MATCH (m:AGRMedia {id: 'm'})
                 SET m.photo_input = m.digest, m.capture_place = 'Prior place',
                     m.capture_place_revision = m.digest, m.capture_place_policy = 1
                 CREATE (:AGRClaim {id: 'prior-claim', media_id: 'm', effective: true, origin: 'ai',
                         description: 'prior-description'})-[:AGR_CLAIM_OF]->(m)",
            );
        }
        if from >= 12 {
            fixture.query("MATCH (m:AGRMedia {id:'m'}) SET m.place_input = m.photo_input");
        }
        if from >= 13 {
            fixture.query(
                "CREATE (:AGRPhotoEmbeddingDinov2 {media_id:'m', current:true,
                values:[i IN range(0,383) | CASE WHEN i = 0 THEN 1.0 ELSE 0.0 END]})",
            );
        }
        if from >= 14 {
            fixture.query(
                "MATCH (m:AGRMedia {id:'m'})
                 SET m.owner_title = 'Owner title'
                 CREATE (:AGROwnerEdit {id:'prior-owner-title', media_id:m.id,
                     kind:'title', value:m.owner_title, created_ms:1})-[:AGR_EDIT_OF]->(m)",
            );
        }
        if from >= 15 {
            fixture.query("CREATE (:AGRAnswerCache {key:'prior-answer'})");
        }
        if from >= 16 {
            fixture.query("CREATE (:AGRTransfer {key:'prior-transfer'})");
        }
        if from >= 17 {
            fixture
                .query("CREATE (:AGRReviewChange {id:'prior-change', item:'m', kind:'removed'})");
        }
        if from >= 18 {
            // Enough values for two batches of the label backfill.
            fixture.query(
                "CREATE (:AGRWebLookup {key:'prior-lookup', expires_ms: 1})
                 WITH 1 AS seed
                 UNWIND range(0, 599) AS i
                 CREATE (:AGRClaimValue {key:'value-' + toString(i), kind:'thing',
                     text:'Oak ' + toString(i), owner_name: CASE i WHEN 7 THEN 'E\\u0301cole' END})",
            );
        }
        return;
    };
    let planned = definitions_in(from).unwrap();
    let contents = || {
        fixture.query(
            "MATCH (n) WHERE NOT n:AGRLibrary AND NOT n:AGRCopy
             RETURN labels(n)[0], n {.*, capture_unknown: null, account_id: null, place_input: null, label: null,
                    caption: left(n.caption, 20), summary: size(n.summary)},
                COUNT { (n)-[:AGR_SOURCE_OF|AGR_OBSERVED_IN]-() }
             ORDER BY labels(n)[0], coalesce(n.id, n.key)",
        )
    };
    let before = contents();
    assert_eq!(
        before.len(),
        match from {
            // Each of the 907 duplicates has a source and an observation, and
            // four issues refer to them.
            4 => 525 + 907 * 3 + 4 + 1,
            3 | 5 => 525,
            6 => 529,
            7 => 531,
            8 => 533,
            9 | 10 => 534,
            11 | 12 => 535,
            13 => 536,
            14 => 537,
            15 => 538,
            16 => 539,
            17 => 540,
            18 => 540 + 601,
            _ if populated => 5,
            _ => 0,
        }
    );
    let (index, first, foreign_label) = match from {
        1 => (
            "agr_media_digest",
            "DROP CONSTRAINT agr_account_id",
            "AGRJob",
        ),
        2 => ("agr_job_queue", "DROP CONSTRAINT agr_job_id", "AGRJob"),
        4 => (
            "agr_copy_capture",
            "DROP CONSTRAINT agr_copy_key",
            "AGRCopy",
        ),
        5 => (
            "agr_source_viewer_item",
            "DROP INDEX agr_source_viewer_item",
            "ForeignJob",
        ),
        6 => (
            "agr_removal_id",
            "DROP CONSTRAINT agr_removal_id",
            "AGRRemoval",
        ),
        7 => ("agr_task_key", "DROP CONSTRAINT agr_task_key", "AGRTask"),
        8 => (
            "agr_generated_text_id",
            "DROP CONSTRAINT agr_generated_text_id",
            "AGRGeneratedText",
        ),
        9 => (
            "agr_analysis_work_key",
            "DROP CONSTRAINT agr_analysis_work_key",
            "AGRAnalysisWork",
        ),
        10 => (
            "agr_place_work_key",
            "DROP CONSTRAINT agr_place_work_key",
            "AGRPlaceWork",
        ),
        11 => (
            "agr_video_frame_key",
            "DROP CONSTRAINT agr_video_frame_key",
            "AGRVideoFrame",
        ),
        12 => (
            "agr_photo_embedding_dinov2_media",
            "DROP CONSTRAINT agr_photo_embedding_dinov2_media",
            "AGRPhotoEmbeddingDinov2",
        ),
        13 => (
            "agr_owner_edit_id",
            "DROP CONSTRAINT agr_owner_edit_id",
            "AGROwnerEdit",
        ),
        14 => (
            "agr_question_attempt_id",
            "DROP CONSTRAINT agr_question_attempt_id",
            "AGRQuestionAttempt",
        ),
        15 => (
            "agr_transfer_key",
            "DROP CONSTRAINT agr_transfer_key",
            "AGRTransfer",
        ),
        16 => (
            "agr_video_frame_preview",
            "DROP INDEX agr_video_frame_preview",
            "AGRReviewWork",
        ),
        17 => (
            "agr_web_lookup_key",
            "DROP CONSTRAINT agr_web_lookup_key",
            "AGRWebLookup",
        ),
        18 => (
            "agr_claim_value_label",
            "DROP INDEX agr_claim_value_label",
            "AGRConceptLabel",
        ),
        _ => (
            "agr_media_unknown",
            "DROP INDEX agr_media_unknown",
            "ForeignJob",
        ),
    };
    let settings = std::fs::read(fixture.root.join("app/library-state.json")).unwrap();
    let definitions = || {
        fixture.with_store(|store| {
            store
                .inspect()
                .unwrap()
                .definitions
                .iter()
                .filter(|state| **state != Constraint::Missing)
                .count()
        })
    };
    let open_error = |settings| fixture.open(settings).err();
    let status = fixture.status();
    assert!(
        matches!(&status, Status::Open { library, .. } if library.upgrade_required && library.id == ID),
        "{status:?}"
    );
    assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));

    if source == "2-pending-v3" {
        fixture.with_store(|store| store.install_partial_upgrade_fixture(2).unwrap());
        let binding: Value = serde_json::from_slice(&settings).unwrap();
        let root = fixture.root.join("libraries").join(ID);
        let dump = std::fs::read(&backup).unwrap();
        let intent = json!({
            "database_id": binding["database_id"], "library_id": ID, "from": 2, "to": 3,
            "backup_bytes": dump.len(),
            "backup_sha256": agr_domain::import::Digest::of(&dump).to_string(),
        });
        settings::write_private(&root, "upgrade.json", intent.to_string().as_bytes()).unwrap();
        fixture
            .upgrade("app", &fixture.root.join("moved.dump"))
            .unwrap();
        assert_eq!(contents(), before);
        assert!(fixture.open("app").is_ok());
        assert!(!root.join("upgrade.json").exists());
        return;
    }

    // No schema change happens without a usable private backup.
    let rejected = fixture.root.join("rejected.dump");
    assert_eq!(
        fixture.upgrade("app", &rejected),
        Err(Failure::BackupRequired)
    );
    for bytes in [&b""[..], b"not a dump"] {
        std::fs::write(&rejected, bytes).unwrap();
        assert_eq!(
            fixture.upgrade("app", &rejected),
            Err(Failure::BackupRequired)
        );
    }
    std::fs::remove_file(&rejected).unwrap();
    // Other users can read this copy because its directory is open too.
    let open = fixture.root.with_extension("open");
    std::fs::create_dir(&open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
    let readable = open.join("neo4j.dump");
    std::fs::copy(&backup, &readable).unwrap();
    std::fs::set_permissions(&readable, std::fs::Permissions::from_mode(0o644)).unwrap();
    let result = fixture.upgrade("app", &readable);
    std::fs::remove_dir_all(&open).unwrap();
    assert_eq!(result, Err(Failure::BackupRequired));
    assert_eq!(definitions(), planned);

    // Unexpected data or definitions block the upgrade and stay in place.
    for (create, remove) in [
        ("CREATE (:Foreign {value: 1})", "MATCH (f:Foreign) DELETE f"),
        (
            "CREATE INDEX foreign_index FOR (f:Foreign) ON (f.value)",
            "DROP INDEX foreign_index",
        ),
        (
            &format!("CREATE INDEX {index} FOR (f:Foreign) ON (f.value)"),
            &format!("DROP INDEX {index}"),
        ),
        // A label that the source version does not have.
        (
            &format!("CREATE (:{foreign_label} {{value: 1}})"),
            &format!("MATCH (j:{foreign_label}) DELETE j"),
        ),
    ] {
        fixture.query(create);
        assert!(matches!(
            fixture.upgrade("app", &backup),
            Err(Failure::Occupied | Failure::RequiredIndex)
        ));
        fixture.query(remove);
    }
    // A definition from an unrecorded attempt is not assumed to be ours.
    fixture.with_store(|store| store.install_partial_upgrade_fixture(from).unwrap());
    assert_eq!(fixture.upgrade("app", &backup), Err(Failure::Occupied));
    fixture.query(first);
    assert_eq!(definitions(), planned);

    FAULT.set(Some(Fault::PartialSchema));
    assert_eq!(fixture.upgrade("app", &backup), Err(Failure::Unavailable));
    assert_eq!(definitions(), planned + 1);
    assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    assert!(matches!(
        fixture.status(),
        Status::Open { library, .. } if library.upgrade_required
    ));

    // Another settings directory finds the same intent. The version is then
    // published, but its acknowledgment is lost.
    let second = fixture.second_settings();
    if from < 4 {
        FAULT.set(Some(Fault::CaptureBackfill));
        assert_eq!(fixture.upgrade(second, &backup), Err(Failure::Unavailable));
        assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    }
    if from == 3 {
        let updated = fixture.query("MATCH (m:AGRMedia) WHERE m.capture_unknown RETURN count(m)");
        let count = updated[0][0].as_u64().unwrap();
        assert!(count > 0 && count < 261);
    }
    // Copies exist before the version that defines them is published.
    if from < 5 {
        FAULT.set(Some(Fault::CopiesCreated));
        assert_eq!(fixture.upgrade(second, &backup), Err(Failure::Unavailable));
        assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    }
    if from == 4 {
        let redundant = || {
            fixture.query("MATCH (m:AGRMedia) WITH m.digest AS d, count(*) AS c RETURN sum(c - 1)")
                [0][0]
                .as_u64()
                .unwrap()
        };
        assert_eq!(redundant(), 603);
        FAULT.set(Some(Fault::DuplicatesMerged));
        assert_eq!(fixture.upgrade(second, &backup), Err(Failure::Unavailable));
        assert!((1..603).contains(&redundant()));
        assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    }
    if from < 6 {
        FAULT.set(Some(Fault::ViewerCountBackfill));
        assert_eq!(fixture.upgrade(second, &backup), Err(Failure::Unavailable));
        assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    }
    if from == 5 {
        assert_eq!(
            fixture.query("MATCH (c:AGRCopy {viewer_count: 0}) RETURN count(c)"),
            [[json!(512)]]
        );
    }
    let labels = |filter: &str| {
        fixture.query(&format!(
            "MATCH (v:AGRClaimValue) WHERE {filter} RETURN count(v)"
        ))[0][0]
            .as_u64()
            .unwrap()
    };
    if from == 18 {
        FAULT.set(Some(Fault::LabelBackfill));
        assert_eq!(fixture.upgrade(second, &backup), Err(Failure::Unavailable));
        assert_eq!(labels("v.label IS NOT NULL"), 512);
        assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    }
    FAULT.set(Some(Fault::SchemaPublished));
    assert_eq!(fixture.upgrade(second, &backup), Err(Failure::Unavailable));
    assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));
    fixture.upgrade("app", &backup).unwrap();
    for settings in ["app", second] {
        assert_eq!(fixture.open(settings).unwrap().library_id, ID);
    }
    assert!(matches!(
        fixture.status(),
        Status::Open { library, .. } if !library.upgrade_required && library.id == ID
    ));
    assert_eq!(
        std::fs::read(fixture.root.join("app/library-state.json")).unwrap(),
        settings
    );
    assert_eq!(
        fixture.query("MATCH (l:AGRLibrary) RETURN l.id, l.schema, l.revision"),
        [vec![
            json!(ID),
            json!(agr_domain::library::SCHEMA_VERSION),
            json!(0)
        ]]
    );
    for (statement, meaning) in RECORD_CHECKS {
        // The oldest fixture source names no account.
        let statement = statement.replace(
            "MATCH (s:AGRSource)-",
            "MATCH (s:AGRSource WHERE s.account_id IS NOT NULL)-",
        );
        assert_eq!(fixture.query(&statement), [[json!(0)]], "{meaning}");
    }
    assert_eq!(
        fixture.query("MATCH (m:AGRMedia) WHERE m.account_id IS NOT NULL RETURN count(m)"),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (c:AGRCopy)-[:AGR_COPY_OF]->(m) WHERE c.viewer_count IS NULL OR c.viewer_count <>
                  COUNT { (m)<-[:AGR_SOURCE_OF]-(:AGRSource {kind: 'viewer', account_id: c.account_id}) }
             RETURN count(c)"
        ),
        [[json!(0)]]
    );
    assert_eq!(labels(WRONG_LABEL), 0);
    if from == 18 {
        assert_eq!(labels("v.label = 'école'"), 1);
    }
    if from == 4 {
        verify_merged(&fixture);
    } else {
        assert_eq!(contents(), before);
    }
    if from >= 7 {
        // Existing jobs preserve their state and any recorded accounting.
        use agr_domain::jobs::{Calls, JobStore, State};
        let jobs = super::Jobs(std::sync::Arc::new(fixture.open("app").unwrap()));
        for (id, state, generation, update) in [
            ("prior-queued", State::Queued, 1, false),
            ("prior-import", State::Stopped, 2, false),
            ("prior-update", State::Stopped, 2, true),
            ("prior-done", State::Done, 1, false),
        ] {
            let job = jobs.job(id).unwrap().unwrap();
            assert_eq!((job.state, job.generation), (state, generation), "{id}");
            assert_eq!(job.checkpoint.is_some(), update, "{id}");
            let expected = if from >= 8 && id == "prior-import" {
                Calls {
                    limit: Some(9),
                    used: 1,
                    ..Calls::default()
                }
            } else {
                Calls::default()
            };
            assert_eq!(job.calls, expected, "{id}");
        }
        assert_eq!(
            fixture.query("MATCH (n:AGRTask|AGRAttempt) RETURN count(n)"),
            [[json!(if from >= 8 { 2 } else { 0 })]]
        );
    }
    if populated {
        let expected = match from {
            4 => 521 + 304,
            3 | 5..=18 => 521,
            _ => 1,
        };
        assert_eq!(
            fixture.query(
                "MATCH (m:AGRMedia)
                 WHERE (m.capture_ms IS NULL AND m.capture_unknown = true)
                    OR (m.capture_ms IS NOT NULL AND m.capture_unknown IS NULL)
                 RETURN count(m)"
            ),
            [vec![json!(expected)]]
        );
        let browse = fixture.browse(1);
        assert_eq!(
            browse.accounts().unwrap()[0].address,
            "prior@example.invalid"
        );
        let mut page = browse.page(Some("a"), None).unwrap();
        let mut ids = std::collections::HashSet::new();
        let mut previous = None;
        loop {
            for row in page.rows {
                assert!(previous.as_ref().is_none_or(|key| key > &row.position));
                assert!(ids.insert(row.position.id.clone()));
                previous = Some(row.position);
            }
            let Some(cursor) = page.earlier else { break };
            page = browse.page(Some("a"), Some(&cursor)).unwrap();
        }
        assert_eq!(ids.len(), expected);
    }
    if from >= 11 {
        // The photo place and text survive, bound to the backfilled place input.
        let agr_domain::browse::Located::Found(details) =
            fixture.browse(1).details(None, "m").unwrap()
        else {
            panic!("upgraded photo is missing")
        };
        assert_eq!(details.capture_place.as_deref(), Some("Prior place"));
        assert_eq!(details.description.as_deref(), Some("A red kayak"));
        assert_eq!(
            fixture.query("MATCH (m:AGRMedia) WHERE m.place_input IS NOT NULL RETURN m.id, m.place_input = m.photo_input"),
            [[json!("m"), json!(true)]]
        );
    }
    fixture.upgrade("app", &backup).unwrap();

    if from == 6 {
        verify_update_migration(&fixture);
    }

    if from == 12 {
        // The upgraded store can persist the float-list representation and
        // index it without a store-format conversion or native VECTOR property.
        fixture.query("MATCH (m:AGRMedia {id:'m'}) CREATE (e:AGRPhotoEmbeddingDinov2 {media_id:m.id, current:true, values:[i IN range(1,384) | CASE WHEN i = 1 THEN 1.0 ELSE 0.0 END]})-[:AGR_EMBEDDING_OF]->(m)");
        assert_eq!(fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2) RETURN size(e.values), vector.similarity.cosine(e.values,e.values)"), [[json!(384),json!(1.0)]]);
        fixture.query("MATCH (e:AGRPhotoEmbeddingDinov2) DETACH DELETE e");
    }

    // A missing definition blocks imports after the upgrade too.
    fixture.query("DROP INDEX agr_media_capture");
    assert_eq!(open_error("app"), Some(Failure::RequiredIndex));
}

#[cfg(test)]
fn verify_update_migration(fixture: &FixtureLibrary) {
    use agr_domain::jobs::{Event, JobStore, Kind, Payload, Request, State};
    use std::sync::Arc;

    let library = Arc::new(fixture.open("app").unwrap());
    let jobs = Jobs(library.clone());
    let saved = jobs.job("prior-update").unwrap().unwrap();
    // The legacy record carries no suppressed counter; it reads as zero.
    assert_eq!(saved.checkpoint.as_ref().unwrap().suppressed, 0);
    let import = jobs.job("prior-import").unwrap().unwrap();
    let before =
        fixture.query("MATCH (r:AGRReceipt {job_id: 'prior-update'}) RETURN properties(r)");
    assert_eq!(before.len(), 1);
    for _ in 0..2 {
        jobs.recover_updates(None).unwrap();
        assert_eq!(
            jobs.history(Kind::Update, None, 10).unwrap().as_slice(),
            std::slice::from_ref(&saved)
        );
        assert_eq!(jobs.job("prior-import").unwrap(), Some(import.clone()));
        assert_eq!(
            fixture.query("MATCH (r:AGRReceipt {job_id: 'prior-update'}) RETURN properties(r)"),
            before
        );
    }
    let _owner = library.lock_playback().unwrap();
    let (resumed, interval) = jobs
        .begin_update(
            Request {
                id: "unused".into(),
                account: saved.account.clone(),
                payload: Payload::Update {
                    account_id: "a".into(),
                    start_item: "item".into(),
                    follow_up: None,
                },
                limit: agr_domain::ai::DEFAULT_CALL_LIMIT,
            },
            Some(&saved.id),
            99,
        )
        .unwrap();
    assert_eq!(interval, 15);
    assert_eq!(resumed.state, State::Running);
    assert_eq!(resumed.checkpoint, saved.checkpoint);
    jobs.apply(&import.id, import.generation, &Event::Resume)
        .unwrap();
    assert_eq!(jobs.claim().unwrap().unwrap().id, import.id);
}

/// One duplicate as version 4 stored it.
#[cfg(test)]
struct Old {
    id: String,
    digest: String,
    account: &'static str,
    source: String,
    instant: Option<i64>,
    caption: String,
    thumbnail: Option<&'static str>,
}

/// 300 files that two accounts hold, one that an account holds three times, two
/// whose thumbnails need repair, and one with 300 records and long captions.
#[cfg(test)]
fn create_duplicates(fixture: &FixtureLibrary) {
    use agr_domain::import::{Observation, Origin, Summary};

    let old = |id: &str, digest: &str, account, source: &str, instant, caption: &str| Old {
        id: id.into(),
        digest: digest.into(),
        account,
        source: source.into(),
        instant,
        caption: caption.into(),
        thumbnail: None,
    };
    let mut rows = vec![];
    for n in 0..300 {
        let digest = format!("p{n:03}");
        // The second account's lower source key supplies the caption.
        rows.push(old(
            &format!("{digest}-1"),
            &digest,
            "a",
            &format!("k2-{digest}"),
            Some(n * 1000),
            "A",
        ));
        rows.push(old(
            &format!("{digest}-2"),
            &digest,
            "b",
            &format!("k1-{digest}"),
            Some(n * 1000),
            "B",
        ));
    }
    rows.push(old("t-1", "t", "a", "t3", None, "T1"));
    rows.push(old("t-2", "t", "a", "t2", Some(5000), "T2"));
    rows.push(old("t-3", "t", "a", "t1", Some(6000), "T3"));
    rows.push(old("h-1", "h", "a", "h1", Some(1000), "H"));
    rows.push(old("h-2", "h", "b", "h2", Some(1000), "H"));
    rows.last_mut().unwrap().thumbnail = Some("poster");
    rows.push(old("x-1", "x", "a", "x1", Some(1000), "X"));
    rows.push(old("x-2", "x", "b", "x2", Some(1000), "X"));
    for n in 0..300 {
        // The last record has the lowest source key.
        let id = if n == 0 {
            "g-1".into()
        } else {
            format!("g-1{n:03}")
        };
        let caption = format!("G{n:03} {}", "x".repeat(4000));
        rows.push(old(
            &id,
            "g",
            "a",
            &format!("g{}", 999 - n),
            Some(n * 1000),
            &caption,
        ));
    }
    let rows: Vec<_> = rows
        .iter()
        .map(|old| {
            let seen = Observation {
                instant_ms: old.instant,
                caption: Some(old.caption.clone()),
                ..Observation::new(Origin::Sidecar)
            };
            let mut summary = Summary::default();
            summary.absorb(&old.source, &[seen]);
            json!({
                "source": old.source,
                "media": {
                    "id": old.id, "account_id": old.account, "digest": old.digest,
                    "filename": "fixture.jpg", "kind": "photo", "summary": summary.to_json(),
                    "capture_ms": old.instant, "caption": old.caption,
                    "capture_unknown": old.instant.is_none().then_some(true),
                    "thumbnail": old.thumbnail, "thumbnail_bytes": old.thumbnail.map(|_| 6),
                    "thumbnail_recipe": old.thumbnail.map(|_| 1),
                },
            })
        })
        .collect();
    fixture.with_store(|store| {
        store
            .select(
                "CREATE (:AGRAccount {id: 'b', key: 'l', address: 'second@example.invalid'})
                 WITH 1 AS one UNWIND $rows AS row
                 CREATE (m:AGRMedia) SET m = row.media
                 CREATE (s:AGRSource {key: row.source, account_id: m.account_id})-[:AGR_SOURCE_OF]->(m)
                 CREATE (:AGRObservation {key: row.source + ':sidecar', origin: 'sidecar',
                     instant_ms: m.capture_ms, caption: m.caption})-[:AGR_OBSERVED_IN]->(s)",
                json!({ "rows": rows }),
            )
            .unwrap()
    });
    fixture.query(
        "CREATE (:AGRIssue {key: 'i:1:0', import_id: 'i', position: 1, code: 'sidecar_missing', media_id: 'p000-2'}),
                (:AGRIssue {key: 'thumbnail:h-1', code: 'thumbnail_missing', media_id: 'h-1', resolved: false}),
                (:AGRIssue {key: 'thumbnail:x-1', code: 'thumbnail_missing', media_id: 'x-1', resolved: false}),
                (:AGRIssue {key: 'thumbnail:x-2', code: 'thumbnail_missing', media_id: 'x-2', resolved: false})",
    );
}

#[cfg(test)]
fn verify_merged(fixture: &FixtureLibrary) {
    assert_eq!(
        fixture.query(
            "RETURN COUNT { MATCH (m:AGRMedia) WHERE m.summary IS NOT NULL }, COUNT { MATCH (:AGRSource) },
                 COUNT { MATCH (:AGRObservation)-[:AGR_OBSERVED_IN]->(:AGRSource)-[:AGR_SOURCE_OF]->(:AGRMedia) }"
        ),
        // The last source has no observation.
        [[json!(304), json!(908), json!(907)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.summary IS NOT NULL AND (NOT m.id ENDS WITH '-1'
                 OR m.digest STARTS WITH 'p' AND (m.caption <> 'B' OR m.capture_ms <> toInteger(substring(m.digest, 1)) * 1000
                     OR COUNT { (m)<-[:AGR_COPY_OF]-() } <> 2))
             RETURN count(m)"
        ),
        [[json!(0)]]
    );
    assert_eq!(
        fixture.query(
            "MATCH (m:AGRMedia) WHERE m.id IN ['g-1', 'h-1', 't-1', 'x-1']
             RETURN m.id, m.capture_ms, m.capture_unknown, left(m.caption, 4), m.thumbnail, m.thumbnail_recipe, COUNT { (m)<-[:AGR_COPY_OF]-() }
             ORDER BY m.id"
        ),
        [
            [json!("g-1"), json!(299000), Value::Null, json!("G299"), Value::Null, Value::Null, json!(1)],
            [json!("h-1"), json!(1000), Value::Null, json!("H"), json!("poster"), json!(1), json!(2)],
            [json!("t-1"), json!(6000), Value::Null, json!("T3"), Value::Null, Value::Null, json!(1)],
            [json!("x-1"), json!(1000), Value::Null, json!("X"), Value::Null, Value::Null, json!(2)],
        ]
    );
    assert_eq!(
        fixture.query(
            "MATCH (i:AGRIssue) WHERE i.media_id IS NOT NULL RETURN i.key, i.media_id, i.resolved ORDER BY i.key"
        ),
        [
            [json!("i:1:0"), json!("p000-1"), Value::Null],
            [json!("thumbnail:h-1"), json!("h-1"), json!(true)],
            [json!("thumbnail:x-1"), json!("x-1"), json!(false)],
        ]
    );
}
