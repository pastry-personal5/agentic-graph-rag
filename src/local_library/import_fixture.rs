//! Opens the disposable Neo4j instance for import tests.

use super::*;
use agentic_graph_rag_core::library::{Constraint, definitions_in};
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, path::Path};

const ID: &str = "00000000-0000-4000-8000-000000000001";

struct Synthetic(String);

impl Credentials for Synthetic {
    fn read(&self, _: &Target) -> Result<Option<Password>, Failure> {
        Ok(Some(Password::from_input(self.0.clone())))
    }

    fn save(&self, _: &Target, _: &Password) -> Result<(), Failure> {
        Ok(())
    }
}

pub struct FixtureLibrary {
    pub root: PathBuf,
    password: String,
}

impl FixtureLibrary {
    /// Refuse anything but a private instance below `/private/tmp/agentic-*`.
    pub fn new() -> Self {
        let directory =
            PathBuf::from(std::env::var_os("AGR_FIXTURE_SETTINGS").expect("fixture settings"));
        let root = directory.parent().expect("fixture root").to_owned();
        assert_eq!(root.parent(), Some(Path::new("/private/tmp")));
        let name = root.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("agentic-"));
        assert_eq!(directory, root.join("app"));
        let target = LocalState::open(&directory).unwrap().target().unwrap();
        assert!(!matches!(target.port, 7473 | 7474));
        for path in [&target.conf, &target.data, &target.logs, &target.pid_file] {
            assert!(path.starts_with(&root), "path escapes the temporary root");
        }
        let password = std::env::var("AGR_FIXTURE_PASSWORD").expect("synthetic password");
        assert!(password.starts_with("Synthetic-"));
        Self { root, password }
    }

    fn connection(&self, settings: &str) -> Connection {
        Connection {
            libraries: Some(self.root.join("libraries")),
            ..Connection::new(self.root.join(settings))
        }
    }

    fn credentials(&self) -> Synthetic {
        Synthetic(self.password.clone())
    }

    fn with_store<T>(&self, run: impl FnOnce(&Store<'_>) -> T) -> T {
        let target = LocalState::open(&self.root.join("app"))
            .unwrap()
            .target()
            .unwrap();
        let transport = Transport::connect(&target).unwrap();
        let password = Password::from_input(self.password.clone());
        run(&Store::new(&target, &transport, &password))
    }

    pub fn initialize(&self) {
        let mut connection = self.connection("app");
        let checked = connection.perform_with(Action::Check, &self.credentials());
        assert!(matches!(
            checked,
            Status::Confirmation {
                initialize: true,
                ..
            }
        ));
        assert!(matches!(
            connection.perform_with(Action::Confirm, &self.credentials()),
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
        let target = local.target().unwrap();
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
        for name in ["connection.json", "library-state.json"] {
            std::fs::copy(self.root.join("app").join(name), second.join(name)).unwrap();
        }
        "app-second"
    }

    pub fn open(&self, settings: &str) -> Result<Writable, Failure> {
        self.connection(settings)
            .open_for_import_with(&self.credentials())
    }

    pub fn upgrade(&self, settings: &str, backup: &Path) -> Result<(), Failure> {
        self.connection(settings)
            .upgrade_with(backup, &self.credentials())
    }

    /// What the app shows for this library.
    pub fn status(&self) -> Status {
        self.connection("app")
            .perform_with(Action::Check, &self.credentials())
    }

    pub fn query(&self, statement: &str) -> Vec<Vec<Value>> {
        self.with_store(|store| store.fixture_query(statement).unwrap())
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
        "2-populated" => (2, true),
        _ => panic!("unknown source"),
    };
    let Some(backup) = std::env::var_os("AGR_FIXTURE_BACKUP").map(PathBuf::from) else {
        fixture.initialize_previous(from);
        if populated {
            fixture.query(
                "CREATE (:AGRAccount {id: 'a', key: 'k'}), (:AGRImport {id: 'i', request_id: 'r'}),
                    (:AGRMedia {id: 'm', account_id: 'a', digest: 'd'})<-[:AGR_SOURCE_OF]-(:AGRSource {key: 's'}),
                    (:AGRIssue {key: 'x', import_id: 'i', position: 0})",
            );
        }
        return;
    };
    let planned = definitions_in(from).unwrap();
    let contents = || {
        fixture.query(
            "MATCH (n) WHERE NOT n:AGRLibrary RETURN labels(n)[0], properties(n), COUNT { (n)--() } ORDER BY labels(n)[0]",
        )
    };
    let before = contents();
    assert_eq!(before.len(), if populated { 5 } else { 0 });
    let (index, constraint) = match from {
        1 => ("agr_media_digest", "agr_account_id"),
        _ => ("agr_job_queue", "agr_job_id"),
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
    assert!(matches!(
        fixture.status(),
        Status::Open { library, .. } if library.upgrade_required && library.id == ID
    ));
    assert_eq!(open_error("app"), Some(Failure::UpgradeRequired));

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
        ("CREATE (:AGRJob {value: 1})", "MATCH (j:AGRJob) DELETE j"),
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
    fixture.query(&format!("DROP CONSTRAINT {constraint}"));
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
        [vec![json!(ID), json!(3), json!(0)]]
    );
    assert_eq!(contents(), before);
    fixture.upgrade("app", &backup).unwrap();

    // A missing definition blocks imports after the upgrade too.
    fixture.query("DROP INDEX agr_media_capture");
    assert_eq!(open_error("app"), Some(Failure::RequiredIndex));
}
