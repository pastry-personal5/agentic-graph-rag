use super::*;
use agentic_graph_rag_core::library::{Constraint, Graph};
use serde_json::json;
use std::{
    cell::Cell,
    io::Read,
    net::{Ipv4Addr, TcpListener},
    os::unix::fs::PermissionsExt,
    path::Path,
    time::Duration,
};

#[derive(Default)]
struct FixtureCredentials {
    password: Option<String>,
    saves: Cell<usize>,
}

impl Credentials for FixtureCredentials {
    fn read(&self, _: &Target) -> Result<Option<Password>, Failure> {
        Ok(self.password.clone().map(Password::from_input))
    }

    fn save(&self, _: &Target, _: &Password) -> Result<(), Failure> {
        self.saves.set(self.saves.get() + 1);
        Ok(())
    }
}

#[test]
#[ignore = "requires a fresh disposable Neo4j instance with synthetic data"]
fn disposable_neo4j_recovers_planned_initialization() {
    let directory =
        PathBuf::from(std::env::var_os("AGR_FIXTURE_SETTINGS").expect("fixture settings"));
    let root = directory.parent().expect("fixture root");
    assert_eq!(root.parent(), Some(Path::new("/private/tmp")));
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("agentic-")
    );
    let local = LocalState::open(&directory).expect("private fixture settings");
    let target = local.target().expect("fixture target");
    assert!(!matches!(target.port, 7473 | 7474));
    for path in [&target.conf, &target.data, &target.logs, &target.pid_file] {
        assert!(
            path.starts_with(root),
            "fixture path escapes the temporary root"
        );
    }
    assert!(matches!(local.saved(), Ok(Saved::New)));
    drop(local);

    let text = std::env::var("AGR_FIXTURE_PASSWORD").expect("synthetic password");
    assert!(text.starts_with("Synthetic-"));
    let credentials = FixtureCredentials {
        password: Some(text.clone()),
        ..FixtureCredentials::default()
    };
    let mut password = Password::from_input(text);
    password.validate().expect("valid fixture password");
    let transport = Transport::connect(&target).expect("verified transport");
    let store = Store::new(&target, &transport, &password);
    let db = store.identify().expect("fixture database id");
    let initial = store.inspect().expect("empty inspection");
    assert_eq!(initial.graph, Graph::Empty);
    assert_eq!(initial.constraints, [Constraint::Missing; 2]);
    assert!(!initial.foreign_schema);

    let mut connection = Connection::new(directory.clone());
    assert!(matches!(
        connection.perform_with(Action::Check, &FixtureCredentials::default()),
        Status::PasswordRequired { target: description } if description == target.description()
    ));
    assert!(matches!(
        connection.perform_with(Action::credentials("synthetic-wrong".into()), &credentials),
        Status::Failed(Failure::Credentials)
    ));
    assert!(matches!(
        connection.perform_with(Action::Confirm, &credentials),
        Status::Confirmation {
            initialize: true,
            ..
        }
    ));
    assert!(matches!(
        connection.perform_with(Action::Cancel, &credentials),
        Status::Canceled
    ));
    assert_eq!(store.inspect().unwrap().graph, Graph::Empty);

    let wrong = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let wrong_target = Target {
        port: wrong.local_addr().unwrap().port(),
        ..target.clone()
    };
    let wrong_transport = Transport::connect(&wrong_target).unwrap();
    let received = std::thread::spawn(move || {
        let (mut socket, _) = wrong.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        socket.read(&mut [0; 32])
    });
    assert_eq!(
        wrong_transport.post(
            &target.database,
            r#"{"statement":"RETURN 1"}"#,
            Some(&password)
        ),
        Err(Failure::Peer)
    );
    assert_eq!(received.join().unwrap().unwrap(), 0);

    if target.tls.is_none() {
        let guarded = root.metadata().unwrap().permissions();
        assert!(guarded.mode() & 0o077 == 0);
        let data_access = target.data.metadata().unwrap().permissions();
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(&target.data, std::fs::Permissions::from_mode(0o755)).unwrap();
        let denied = connection.perform_with(Action::Check, &credentials);
        std::fs::set_permissions(root, guarded).unwrap();
        std::fs::set_permissions(&target.data, data_access).unwrap();
        assert!(matches!(denied, Status::Failed(Failure::Permissions)));
    }

    store
        .fixture_query("CREATE (:P1M4TestForeign {value: 1})")
        .unwrap();
    assert!(matches!(
        connection.perform_with(
            Action::credentials(credentials.password.clone().unwrap()),
            &credentials
        ),
        Status::Failed(Failure::Occupied)
    ));
    assert_eq!(credentials.saves.get(), 0);
    assert_eq!(
        store
            .fixture_query("MATCH (f:P1M4TestForeign) RETURN f.value")
            .unwrap(),
        [vec![json!(1)]]
    );
    store
        .fixture_query("MATCH (f:P1M4TestForeign) DELETE f")
        .unwrap();

    store
        .fixture_query(
            "CREATE CONSTRAINT agr_library_key FOR (f:P1M4TestForeign) REQUIRE f.value IS UNIQUE",
        )
        .unwrap();
    assert!(matches!(
        connection.perform_with(Action::Check, &credentials),
        Status::Failed(Failure::RequiredIndex)
    ));
    store
        .fixture_query("DROP CONSTRAINT agr_library_key")
        .unwrap();
    assert!(matches!(
        connection.perform_with(
            Action::credentials(credentials.password.clone().unwrap()),
            &credentials
        ),
        Status::Confirmation {
            initialize: true,
            ..
        }
    ));
    assert_eq!(credentials.saves.get(), 1);

    let interruption = std::env::var("AGR_FIXTURE_INTERRUPT").unwrap_or_else(|_| "normal".into());
    let expected_id = if interruption == "normal" {
        assert!(matches!(
            connection.perform_with(Action::Check, &credentials),
            Status::Confirmation {
                initialize: true,
                ..
            }
        ));
        match connection.perform_with(Action::Confirm, &credentials) {
            Status::Open { library, .. } => library.id,
            Status::Failed(reason) => panic!("initialization blocked: {reason:?}"),
            _ => panic!("confirmed empty fixture did not open"),
        }
    } else {
        const ID: &str = "00000000-0000-4000-8000-000000000001";
        let local = LocalState::open(&directory).unwrap();
        local
            .save(
                &Binding {
                    endpoint: target.endpoint(),
                    database: target.database.clone(),
                    database_id: db,
                    library_id: ID.into(),
                },
                true,
            )
            .unwrap();
        drop(local);
        match interruption.as_str() {
            "before_schema" => {}
            "partial_schema" => store.install_first_fixture_constraint().unwrap(),
            "lost_commit" => store.initialize(ID).unwrap(),
            other => panic!("unknown fixture interruption {other}"),
        }
        ID.into()
    };

    let reopened = Connection::new(directory.clone()).perform_with(Action::Check, &credentials);
    match reopened {
        Status::Open { library, .. } => {
            assert_eq!(library.id, expected_id);
            assert_eq!(library.revision, 0);
            assert!(!library.vector_ready);
        }
        Status::Failed(reason) => panic!("reopen blocked: {reason:?}"),
        _ => panic!("fixture failed to reopen"),
    }
    assert!(matches!(
        connection.perform_with(Action::Confirm, &credentials),
        Status::Open { library, .. } if library.id == expected_id
    ));
    assert_eq!(
        store
            .fixture_query("MATCH (l:AGRLibrary) RETURN count(l), collect(l.id)")
            .unwrap(),
        [vec![json!(1), json!([expected_id])]]
    );

    // Keep the synthetic foreign data in place and confirm a replaced
    // identity is blocked even with both required constraints online.
    store
        .fixture_query("CREATE (:FixtureSentinel {value: 1})")
        .unwrap();
    store
        .fixture_query("MATCH (l:AGRLibrary) SET l.id = '00000000-0000-4000-8000-000000000002'")
        .unwrap();
    assert!(matches!(
        connection.perform_with(Action::Check, &credentials),
        Status::Failed(Failure::WrongLibrary)
    ));
    assert_eq!(
        store
            .fixture_query("MATCH (s:FixtureSentinel) RETURN s.value")
            .unwrap(),
        [vec![json!(1)]]
    );
}
