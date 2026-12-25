//! Private SQLite storage for application preferences.
use agr_domain::{
    ai::{Effort, Preferences},
    shortcuts::Overrides,
};
use agr_platform::files::{private_directory, private_file};
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior, params};
use serde_json::{Map, json};
use std::{
    fs::{self, OpenOptions},
    io::ErrorKind,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

const FILE: &str = "preferences.sqlite3";
/// The P1-M12 store. Nothing reads it; `load` deletes it.
const OLD_FILE: &str = "preferences.json";

/// One script per schema version: version n is `MIGRATIONS[n - 1]`. Never edit
/// a released script; add one.
const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    call_limit INTEGER NOT NULL
) STRICT;
CREATE TABLE backends (
    position INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    alias TEXT NOT NULL,
    type TEXT NOT NULL,
    revision INTEGER NOT NULL,
    profile_home TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    think INTEGER NOT NULL CHECK (think IN (0, 1)),
    read_files INTEGER NOT NULL CHECK (read_files IN (0, 1)),
    run_commands INTEGER NOT NULL CHECK (run_commands IN (0, 1))
) STRICT;
CREATE TABLE assignments (
    task TEXT PRIMARY KEY,
    backend TEXT,
    model TEXT,
    effort TEXT
) STRICT;
",
    "
UPDATE assignments SET backend = NULL, model = NULL
    WHERE backend IN (SELECT id FROM backends WHERE type = 'qwen_acp');
DELETE FROM backends WHERE type = 'qwen_acp';
",
    "ALTER TABLE settings ADD COLUMN throttle TEXT NOT NULL DEFAULT '0';",
    // One request now writes both title and description. Its row keeps the
    // description id and takes the title row only when it had none.
    "
UPDATE OR IGNORE assignments SET task = 'photo_description' WHERE task = 'photo_title';
UPDATE OR IGNORE assignments SET task = 'video_description' WHERE task = 'video_title';
DELETE FROM assignments WHERE task IN ('photo_title', 'video_title');
",
    "ALTER TABLE settings ADD COLUMN look_up_capture_places INTEGER NOT NULL DEFAULT 1
        CHECK (look_up_capture_places IN (0, 1));",
    "CREATE TABLE recent_folders (
        path TEXT PRIMARY KEY,
        position INTEGER NOT NULL
    ) STRICT;",
    "ALTER TABLE assignments ADD COLUMN effort_explicit INTEGER NOT NULL DEFAULT 0 CHECK (effort_explicit IN (0, 1));",
    "ALTER TABLE settings ADD COLUMN parallel_requests INTEGER NOT NULL DEFAULT 1
        CHECK (parallel_requests BETWEEN 1 AND 4);",
    "ALTER TABLE settings ADD COLUMN show_original_photos INTEGER NOT NULL DEFAULT 1
        CHECK (show_original_photos IN (0, 1));",
    "ALTER TABLE settings ADD COLUMN web_search INTEGER NOT NULL DEFAULT 0
        CHECK (web_search IN (0, 1));",
    // A row replaces an action's factory shortcuts. `bindings` is a JSON list,
    // and an empty list means none.
    "CREATE TABLE shortcuts (
        action TEXT PRIMARY KEY,
        bindings TEXT NOT NULL
    ) STRICT;",
];

/// What the app found in `preferences.sqlite3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    Ready,
    /// Unreadable or invalid. The next valid edit replaces it.
    Unreadable,
    /// Written by a newer app. It is never overwritten.
    Newer,
    /// Locked by another copy of the app, or failing for now (I/O, disk full).
    /// It is never overwritten.
    Busy,
}

/// Only an error about the file's contents makes it unreadable. Any other failure may pass,
/// so it keeps the database.
impl From<rusqlite::Error> for FileState {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            None
            | Some(
                ErrorCode::DatabaseCorrupt
                | ErrorCode::NotADatabase
                | ErrorCode::Unknown
                | ErrorCode::ConstraintViolation
                | ErrorCode::TypeMismatch
                | ErrorCode::TooBig,
            ) => Self::Unreadable,
            Some(_) => Self::Busy,
        }
    }
}

#[cfg(not(any(test, feature = "test-support")))]
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(any(test, feature = "test-support"))]
const BUSY_TIMEOUT: Duration = Duration::from_millis(100);

pub fn load(directory: &Path) -> (Preferences, FileState) {
    let _ = fs::remove_file(directory.join(OLD_FILE));
    match read(&directory.join(FILE), MIGRATIONS) {
        Ok(preferences) => (preferences, FileState::Ready),
        Err(state) => (Preferences::default(), state),
    }
}

#[expect(
    clippy::result_unit_err,
    reason = "callers only report whether the save happened"
)]
pub fn save(directory: &Path, preferences: &Preferences, state: FileState) -> Result<(), ()> {
    if matches!(state, FileState::Newer | FileState::Busy) {
        return Err(());
    }
    private_directory(directory).map_err(drop)?;
    let path = directory.join(FILE);
    if state == FileState::Unreadable {
        if let Err(FileState::Newer | FileState::Busy) = open(&path, MIGRATIONS) {
            return Err(());
        }
        // A leftover journal would roll back into the new database.
        for name in [FILE, &format!("{FILE}-journal")] {
            match fs::remove_file(directory.join(name)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(()),
                _ => {}
            }
        }
    }
    write(&path, preferences, MIGRATIONS).map_err(drop)
}

/// Opens an existing database without changing it if a newer app wrote it.
fn open(path: &Path, migrations: &[&str]) -> Result<Connection, FileState> {
    let connection =
        Connection::open_with_flags(path, OpenFlags::default() - OpenFlags::SQLITE_OPEN_CREATE)?;
    connection.busy_timeout(BUSY_TIMEOUT)?;
    if version(&connection)? > migrations.len() {
        return Err(FileState::Newer);
    }
    // fullfsync matches the F_FULLFSYNC that `File::sync_all` gives on macOS.
    connection.execute_batch(
        "PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;",
    )?;
    Ok(connection)
}

fn version(connection: &Connection) -> Result<usize, FileState> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    usize::try_from(version).map_err(|_| FileState::Unreadable)
}

/// Runs the scripts the database lacks, inside the caller's transaction.
fn migrate(transaction: &Transaction, migrations: &[&str]) -> Result<(), FileState> {
    let version = version(transaction)?;
    let pending = migrations.get(version..).ok_or(FileState::Newer)?;
    if pending.is_empty() {
        return Ok(());
    }
    for script in pending {
        transaction.execute_batch(script)?;
    }
    transaction.pragma_update(None, "user_version", migrations.len() as i64)?;
    Ok(())
}

fn read(path: &Path, migrations: &[&str]) -> Result<Preferences, FileState> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Preferences::default()),
        _ if !private_file(path) => return Err(FileState::Unreadable),
        _ => {}
    }
    let mut connection = open(path, migrations)?;
    // A first save that stopped before its commit leaves version 0.
    if version(&connection)? == 0 {
        return Ok(Preferences::default());
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    migrate(&transaction, migrations)?;
    let mut value = transaction.query_row(
        "SELECT call_limit, throttle, look_up_capture_places, parallel_requests, show_original_photos,
             web_search FROM settings",
        [],
        |row| {
            Ok(json!({
                "call_limit": row.get::<_, i64>(0)?,
                "throttle": row.get::<_, String>(1)?,
                "look_up_capture_places": row.get::<_, bool>(2)?,
                "parallel_requests": row.get::<_, i64>(3)?,
                "show_original_photos": row.get::<_, bool>(4)?,
                "web_search": row.get::<_, bool>(5)?,
            }))
        },
    )?;
    let backends = transaction
        .prepare(
            "SELECT id, alias, type, revision, profile_home, endpoint, think, read_files,
                run_commands FROM backends ORDER BY position",
        )?
        .query_map([], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "alias": row.get::<_, String>(1)?,
                "type": row.get::<_, String>(2)?,
                "revision": row.get::<_, i64>(3)?,
                "profile_home": row.get::<_, String>(4)?,
                "endpoint": row.get::<_, String>(5)?,
                "think": row.get::<_, bool>(6)?,
                "read_files": row.get::<_, bool>(7)?,
                "run_commands": row.get::<_, bool>(8)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let assignments = transaction
        .prepare("SELECT task, backend, model, effort, effort_explicit FROM assignments")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                json!({
                    "backend": row.get::<_, Option<String>>(1)?,
                    "model": row.get::<_, Option<String>>(2)?,
                    "effort": row.get::<_, Option<String>>(3)?,
                    "effort_explicit": row.get::<_, bool>(4)?,
                }),
            ))
        })?
        .collect::<Result<Map<_, _>, _>>()?;
    transaction.commit()?;
    value["backends"] = json!(backends);
    value["assignments"] = json!(assignments);
    Preferences::from_value(&value).ok_or(FileState::Unreadable)
}

fn insert_settings(transaction: &Transaction, preferences: &Preferences) -> rusqlite::Result<()> {
    transaction.execute(
        "INSERT INTO settings (id, call_limit, throttle, look_up_capture_places, parallel_requests,
             show_original_photos, web_search) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            preferences.call_limit,
            preferences.throttle.code(),
            preferences.look_up_capture_places,
            preferences.parallel_requests,
            preferences.show_original_photos,
            preferences.web_search
        ],
    )?;
    Ok(())
}

fn write(path: &Path, preferences: &Preferences, migrations: &[&str]) -> Result<(), FileState> {
    create_private_database(path)?;
    let mut connection = open(path, migrations)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    migrate(&transaction, migrations)?;
    transaction
        .execute_batch("DELETE FROM settings; DELETE FROM backends; DELETE FROM assignments;")?;
    insert_settings(&transaction, preferences)?;
    for (position, backend) in preferences.backends.iter().enumerate() {
        transaction.execute(
            "INSERT INTO backends (position, id, alias, type, revision, profile_home, endpoint,
                think, read_files, run_commands) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                position as i64,
                backend.id,
                backend.alias,
                backend.kind.code(),
                i64::try_from(backend.revision).map_err(|_| FileState::Unreadable)?,
                backend.profile_home,
                backend.endpoint,
                backend.think,
                backend.grants.read_files,
                backend.grants.run_commands,
            ],
        )?;
    }
    for (task, assignment) in &preferences.assignments {
        transaction.execute(
            "INSERT INTO assignments (task, backend, model, effort, effort_explicit) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                task.id(),
                assignment.backend,
                assignment.model,
                assignment.effort.as_ref().map(Effort::code),
                assignment.effort_explicit,
            ],
        )?;
    }
    Ok(transaction.commit()?)
}

fn create_private_database(path: &Path) -> Result<(), FileState> {
    // Create the file first, so SQLite never creates it with the process umask.
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => {
            return Err(FileState::Unreadable);
        }
        _ if !private_file(path) => return Err(FileState::Unreadable),
        _ => {}
    }
    Ok(())
}

/// Runs one change to a table that `save` leaves alone, in its own transaction.
fn change<T>(
    directory: &Path,
    change: impl FnOnce(&Transaction) -> Result<T, FileState>,
) -> Result<T, FileState> {
    let path = directory.join(FILE);
    private_directory(directory).map_err(|_| FileState::Unreadable)?;
    create_private_database(&path)?;
    let mut connection = open(&path, MIGRATIONS)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let fresh = version(&transaction)? == 0;
    migrate(&transaction, MIGRATIONS)?;
    if fresh {
        insert_settings(&transaction, &Preferences::default())?;
    }
    let changed = change(&transaction)?;
    transaction.commit()?;
    Ok(changed)
}

fn missing(directory: &Path) -> bool {
    fs::symlink_metadata(directory.join(FILE))
        .is_err_and(|error| error.kind() == ErrorKind::NotFound)
}

fn read_shortcuts(transaction: &Transaction) -> Result<Overrides, FileState> {
    transaction
        .prepare("SELECT action, bindings FROM shortcuts")?
        .query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?
        .map(|row| {
            let (action, bindings) = row?;
            let bindings = serde_json::from_str(&bindings).map_err(|_| FileState::Unreadable)?;
            Ok((action, bindings))
        })
        .collect()
}

/// The owner's shortcuts, including those of actions this version lacks.
pub fn shortcuts(directory: &Path) -> Result<Overrides, FileState> {
    if missing(directory) {
        return Ok(Overrides::new());
    }
    change(directory, read_shortcuts)
}

/// Saves one action's shortcuts, or removes them to restore the factory list.
/// Returns every saved shortcut.
pub fn set_shortcuts(
    directory: &Path,
    action: &str,
    bindings: Option<&[String]>,
) -> Result<Overrides, FileState> {
    change(directory, |transaction| {
        match bindings {
            Some(bindings) => transaction.execute(
                "INSERT INTO shortcuts (action, bindings) VALUES (?1, ?2)
                 ON CONFLICT(action) DO UPDATE SET bindings = excluded.bindings",
                params![action, json!(bindings).to_string()],
            )?,
            None => transaction.execute("DELETE FROM shortcuts WHERE action = ?1", [action])?,
        };
        read_shortcuts(transaction)
    })
}

pub enum RecentFolderChange {
    Read,
    Remember(String),
    Remove(String),
    Clear,
}

/// Change only folder recents, returning the committed list in most-recent order.
pub fn recent_folders(
    directory: &Path,
    change: RecentFolderChange,
) -> Result<Vec<String>, FileState> {
    if matches!(change, RecentFolderChange::Read) && missing(directory) {
        return Ok(Vec::new());
    }
    self::change(directory, |transaction| {
        match change {
            RecentFolderChange::Read => {}
            RecentFolderChange::Remember(folder) => {
                if !Path::new(&folder).is_absolute() {
                    return Err(FileState::Unreadable);
                }
                transaction.execute(
                    "INSERT INTO recent_folders (path, position)
                     VALUES (?1, (SELECT coalesce(max(position), 0) + 1 FROM recent_folders))
                     ON CONFLICT(path) DO UPDATE SET position = excluded.position",
                    params![folder],
                )?;
            }
            RecentFolderChange::Remove(folder) => {
                transaction.execute(
                    "DELETE FROM recent_folders WHERE path = ?1",
                    params![folder],
                )?;
            }
            RecentFolderChange::Clear => {
                transaction.execute("DELETE FROM recent_folders", [])?;
            }
        }
        let folders = transaction
            .prepare("SELECT path FROM recent_folders ORDER BY position DESC")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(folders)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_domain::ai::{Backend, Grants, Kind, Task};
    use agr_platform::testing::TempDirectory;
    use std::os::unix::fs::PermissionsExt;
    /// Every field away from its default.
    fn full_preferences(root: &Path) -> Preferences {
        let mut preferences = Preferences {
            call_limit: 7,
            throttle: agr_domain::ai::Throttle::Auto,
            look_up_capture_places: false,
            parallel_requests: 3,
            show_original_photos: false,
            web_search: true,
            ..Preferences::default()
        };
        preferences.put_backend(Backend {
            alias: "main".into(),
            profile_home: root.join("codex home").to_string_lossy().into(),
            ..Backend::new("a".into(), Kind::Codex)
        });
        preferences.set_grants("a", Grants::default().with_read_files(true));
        preferences.put_backend(Backend {
            alias: "local".into(),
            endpoint: "http://127.0.0.1:9000".into(),
            think: true,
            ..Backend::new("o".into(), Kind::Ollama)
        });
        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", None);
        preferences.set_effort(Task::PhotoDescription, Effort::ExtraHigh);
        preferences.assign(Task::PlaceConcepts, "a");
        preferences.set_model(Task::PlaceConcepts, "gpt-5.6-luna", None);
        preferences.assign(Task::Answer, "gone");
        preferences
    }

    fn sql(path: &Path, script: &str) {
        Connection::open(path)
            .unwrap()
            .execute_batch(script)
            .unwrap();
    }

    #[test]
    fn recent_folders_survive_settings_saves_and_reopen() {
        use RecentFolderChange::{Clear, Read, Remember, Remove};
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let change = |operation| recent_folders(&directory, operation).unwrap();
        assert!(change(Read).is_empty());
        assert_eq!(change(Remember("/one/Takeout".into())), ["/one/Takeout"]);
        assert_eq!(load(&directory), (Preferences::default(), FileState::Ready));
        assert_eq!(
            change(Remember("/two/Takeout".into())),
            ["/two/Takeout", "/one/Takeout"]
        );
        assert_eq!(
            change(Remember("/one/Takeout".into())),
            ["/one/Takeout", "/two/Takeout"]
        );
        let saved = full_preferences(&root.0);
        save(&directory, &saved, FileState::Ready).unwrap();
        assert_eq!(change(Read), ["/one/Takeout", "/two/Takeout"]);
        assert_eq!(change(Remove("/one/Takeout".into())), ["/two/Takeout"]);
        assert_eq!(change(Read), ["/two/Takeout"]);
        assert!(change(Clear).is_empty());
        assert!(change(Read).is_empty());
        assert_eq!(load(&directory), (saved, FileState::Ready));
    }

    #[test]
    fn shortcuts_survive_settings_saves_upgrades_and_unknown_actions() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let path = directory.join(FILE);
        let list = |bindings: &[&str]| -> Vec<String> {
            bindings.iter().map(|&binding| binding.into()).collect()
        };
        assert_eq!(shortcuts(&directory), Ok(Overrides::new()));
        assert!(!path.exists());

        // A populated version 10 store gains the table and keeps its values.
        let saved = full_preferences(&root.0);
        save(&directory, &saved, FileState::Ready).unwrap();
        sql(&path, "DROP TABLE shortcuts; PRAGMA user_version = 10;");
        assert_eq!(shortcuts(&directory), Ok(Overrides::new()));
        assert_eq!(load(&directory), (saved.clone(), FileState::Ready));

        set_shortcuts(&directory, "later_action", Some(&list(&["Ctrl+L"]))).unwrap();
        set_shortcuts(&directory, "find_photos", Some(&[])).unwrap();
        let expected = Overrides::from([
            ("find_photos".into(), vec![]),
            ("later_action".into(), list(&["Ctrl+L"])),
            ("open_browse".into(), list(&["Meta+Shift+B", "Ctrl+B"])),
        ]);
        let two = list(&["Meta+Shift+B", "Ctrl+B"]);
        assert_eq!(
            set_shortcuts(&directory, "open_browse", Some(&two)),
            Ok(expected.clone())
        );
        save(&directory, &Preferences::default(), FileState::Ready).unwrap();
        assert_eq!(shortcuts(&directory), Ok(expected.clone()));

        let reset = set_shortcuts(&directory, "find_photos", None).unwrap();
        assert!(!reset.contains_key("find_photos"));
        assert_eq!(reset.len(), 2);

        // A failed change keeps the list, and a newer or damaged file is refused.
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        assert_eq!(
            set_shortcuts(&directory, "open_browse", None),
            Err(FileState::Busy)
        );
        other.execute_batch("ROLLBACK").unwrap();
        assert_eq!(shortcuts(&directory), Ok(reset));
        sql(&path, "UPDATE shortcuts SET bindings = 'x'");
        assert_eq!(shortcuts(&directory), Err(FileState::Unreadable));
        sql(&path, "PRAGMA user_version = 99");
        assert_eq!(
            set_shortcuts(&directory, "open_browse", None),
            Err(FileState::Newer)
        );
    }

    #[test]
    fn stores_preferences_privately_and_deletes_the_json_file() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        assert_eq!(load(&directory), (Preferences::default(), FileState::Ready));

        let preferences = full_preferences(&root.0);
        save(&directory, &preferences, FileState::Ready).unwrap();
        let mode = fs::metadata(directory.join(FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(load(&directory), (preferences.clone(), FileState::Ready));

        // Loading a current database never writes it.
        let path = directory.join(FILE);
        let bytes = fs::read(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(load(&directory), (preferences.clone(), FileState::Ready));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);

        // The P1-M12 file is deleted, never read.
        fs::write(directory.join(OLD_FILE), r#"{"schema":1,"call_limit":3}"#).unwrap();
        fs::remove_file(directory.join(FILE)).unwrap();
        assert_eq!(load(&directory), (Preferences::default(), FileState::Ready));
        assert!(!directory.join(OLD_FILE).exists());

        // A failed save rolls back and keeps the earlier preferences.
        save(&directory, &preferences, FileState::Ready).unwrap();
        let mut duplicate = preferences.clone();
        duplicate.backends.push(duplicate.backends[0].clone());
        assert!(save(&directory, &duplicate, FileState::Ready).is_err());
        assert_eq!(load(&directory), (preferences, FileState::Ready));
    }

    #[test]
    fn replaces_an_unreadable_database_on_the_next_save() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let path = directory.join(FILE);
        let preferences = full_preferences(&root.0);
        save(&directory, &preferences, FileState::Ready).unwrap();

        // A row that breaks a core rule, and a file others can read.
        sql(&path, "UPDATE settings SET call_limit = 0");
        assert_eq!(
            load(&directory),
            (Preferences::default(), FileState::Unreadable)
        );
        save(&directory, &preferences, FileState::Ready).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(load(&directory).1, FileState::Unreadable);

        fs::write(&path, "not a database").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let journal = directory.join(format!("{FILE}-journal"));
        fs::write(&journal, "stale").unwrap();
        assert_eq!(
            load(&directory),
            (Preferences::default(), FileState::Unreadable)
        );
        save(&directory, &preferences, FileState::Unreadable).unwrap();
        assert!(!journal.exists());
        assert_eq!(load(&directory), (preferences, FileState::Ready));
    }

    #[test]
    fn never_changes_a_newer_database() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let path = directory.join(FILE);
        save(&directory, &Preferences::default(), FileState::Ready).unwrap();
        sql(
            &path,
            &format!("PRAGMA user_version = {}", MIGRATIONS.len() + 1),
        );
        let bytes = fs::read(&path).unwrap();

        let (preferences, state) = load(&directory);
        assert_eq!(
            (preferences, state),
            (Preferences::default(), FileState::Newer)
        );
        let changed = full_preferences(&root.0);
        assert!(save(&directory, &changed, state).is_err());
        assert!(save(&directory, &changed, FileState::Unreadable).is_err());
        assert!(save(&directory, &changed, FileState::Ready).is_err());
        assert_eq!(
            recent_folders(&directory, RecentFolderChange::Clear),
            Err(FileState::Newer)
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn keeps_a_locked_database() {
        let root = TempDirectory::new();
        let directory = root.0.join("app");
        let path = directory.join(FILE);
        let preferences = full_preferences(&root.0);
        save(&directory, &preferences, FileState::Ready).unwrap();
        let bytes = fs::read(&path).unwrap();

        // Another copy of the app holds the lock past the busy timeout.
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let (shown, state) = load(&directory);
        assert_eq!((shown, state), (Preferences::default(), FileState::Busy));
        let changed = Preferences::default();
        assert!(save(&directory, &changed, state).is_err());
        assert!(save(&directory, &changed, FileState::Unreadable).is_err());
        other.execute_batch("ROLLBACK").unwrap();

        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(load(&directory), (preferences, FileState::Ready));
    }

    #[test]
    fn migrates_v6_local_effort_as_inherited_and_persists_explicit_off() {
        use agr_domain::ai::{Backend, Kind, candidate};
        let root = TempDirectory::new();
        let path = root.0.join(FILE);
        let mut preferences = Preferences::default();
        let mut backend = Backend::new("local".into(), Kind::Omlx);
        backend.alias = "local".into();
        preferences.put_backend(backend);
        preferences.assign(Task::PhotoDescription, "local");
        preferences.set_model(Task::PhotoDescription, "Qwen4-35B:preset", None);
        preferences.set_effort(Task::PhotoDescription, Effort::High);
        let mut thinking = Backend::new("thinking".into(), Kind::Omlx);
        thinking.alias = "thinking".into();
        thinking.think = true;
        preferences.put_backend(thinking);
        preferences.assign(Task::VideoDescription, "thinking");
        preferences.set_model(Task::VideoDescription, "Qwen4-35B:preset", None);
        preferences.set_effort(Task::VideoDescription, Effort::Low);
        write(&path, &preferences, MIGRATIONS).unwrap();
        sql(
            &path,
            "DROP TABLE shortcuts;
             ALTER TABLE assignments DROP COLUMN effort_explicit;
             ALTER TABLE settings DROP COLUMN parallel_requests;
             ALTER TABLE settings DROP COLUMN show_original_photos;
             ALTER TABLE settings DROP COLUMN web_search; PRAGMA user_version = 6;",
        );
        let mut migrated = read(&path, MIGRATIONS).unwrap();
        let profile = candidate(&migrated, Task::PhotoDescription).unwrap();
        assert!(!profile.think);
        assert_eq!(profile.effort, Some(Effort::High));
        assert_eq!(profile.effort_explicit, Some(false));
        let video = candidate(&migrated, Task::VideoDescription).unwrap();
        assert!(video.think);
        assert_eq!(video.effort, Some(Effort::Low));
        assert_eq!(video.effort_explicit, Some(false));
        assert_eq!(migrated.assignment(Task::Answer), Default::default());
        migrated.set_effort(Task::PhotoDescription, Effort::Off);
        write(&path, &migrated, MIGRATIONS).unwrap();
        assert_eq!(read(&path, MIGRATIONS), Ok(migrated));
    }

    #[test]
    fn migrates_in_order_and_keeps_rows() {
        let root = TempDirectory::new();
        let path = root.0.join(FILE);
        let preferences = full_preferences(&root.0);
        // The last step counts rows that only exist after the earlier ones.
        let mut steps = MIGRATIONS.to_vec();
        steps.push(
            "CREATE TABLE steps (backends INTEGER NOT NULL) STRICT;
             INSERT INTO steps SELECT count(*) FROM backends;",
        );
        write(&path, &preferences, MIGRATIONS).unwrap();
        for _ in 0..2 {
            assert_eq!(read(&path, &steps), Ok(preferences.clone()));
        }
        let connection = Connection::open(&path).unwrap();
        assert_eq!(version(&connection), Ok(steps.len()));
        let counts: Vec<i64> = connection
            .prepare("SELECT backends FROM steps")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(counts, [2]);
    }

    #[test]
    fn removes_qwen_rows_once_and_keeps_the_rest() {
        let root = TempDirectory::new();
        let path = root.0.join(FILE);
        let mut preferences = full_preferences(&root.0);
        preferences.assign(Task::BuildTriples, "o");
        preferences.set_model(Task::BuildTriples, "llama", None);
        write(&path, &preferences, MIGRATIONS).unwrap();
        // Back to version 1, which had no throttle.
        sql(
            &path,
            "DROP TABLE recent_folders;
             DROP TABLE shortcuts;
             ALTER TABLE assignments DROP COLUMN effort_explicit;
             ALTER TABLE settings DROP COLUMN look_up_capture_places;
             ALTER TABLE settings DROP COLUMN parallel_requests;
             ALTER TABLE settings DROP COLUMN show_original_photos;
             ALTER TABLE settings DROP COLUMN web_search;
             ALTER TABLE settings DROP COLUMN throttle;
             INSERT INTO backends VALUES (5, 'q', 'qwen', 'qwen_acp', 1, '/q', '', 0, 1, 1);
             INSERT INTO assignments VALUES ('review_triples', 'q', 'qwen3.6:35b-a3b', 'high');
             PRAGMA user_version = 1;",
        );
        let mut expected = preferences.clone();
        for assignment in expected.assignments.values_mut() {
            assignment.effort_explicit = false;
        }
        expected.throttle = agr_domain::ai::Throttle::Off;
        expected.look_up_capture_places = true;
        expected.parallel_requests = 1;
        expected.show_original_photos = true;
        expected.web_search = false;
        expected.assignments.insert(
            Task::ReviewTriples,
            agr_domain::ai::Assignment {
                backend: None,
                model: None,
                effort: Some(Effort::High),
                effort_explicit: false,
            },
        );
        assert_eq!(read(&path, MIGRATIONS), Ok(expected));
        let connection = Connection::open(&path).unwrap();
        assert_eq!(version(&connection), Ok(MIGRATIONS.len()));
    }

    #[test]
    fn merges_title_rows_into_the_description_rows() {
        let root = TempDirectory::new();
        let path = root.0.join(FILE);
        let preferences = full_preferences(&root.0);
        write(&path, &preferences, MIGRATIONS).unwrap();
        // Version 3 kept separate title rows. The description row wins.
        sql(
            &path,
            "DROP TABLE recent_folders;
             DROP TABLE shortcuts;
             ALTER TABLE assignments DROP COLUMN effort_explicit;
             ALTER TABLE settings DROP COLUMN look_up_capture_places;
             ALTER TABLE settings DROP COLUMN parallel_requests;
             ALTER TABLE settings DROP COLUMN show_original_photos;
             ALTER TABLE settings DROP COLUMN web_search;
             UPDATE assignments SET task = 'photo_title' WHERE task = 'photo_description';
             INSERT INTO assignments VALUES ('video_title', 'a', 'x', NULL);
             INSERT INTO assignments VALUES ('video_description', 'o', 'y', NULL);
             PRAGMA user_version = 3;",
        );
        let mut expected = preferences.clone();
        for assignment in expected.assignments.values_mut() {
            assignment.effort_explicit = false;
        }
        expected.look_up_capture_places = true;
        expected.parallel_requests = 1;
        expected.show_original_photos = true;
        expected.web_search = false;
        expected.assignments.insert(
            Task::VideoDescription,
            agr_domain::ai::Assignment {
                backend: Some("o".into()),
                model: Some("y".into()),
                effort: None,
                effort_explicit: false,
            },
        );
        assert_eq!(read(&path, MIGRATIONS), Ok(expected));
    }
}
