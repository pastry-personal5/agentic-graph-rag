//! Preferences storage and the alt-ai adapter for Settings. alt-ai types stay
//! here, so the core crate never depends on alt-ai.

use crate::{
    app_log::AppLog,
    local_library::{private_directory, private_file},
    takeout_import::media::{OMLX_PHOTO_REQUEST_BYTES, PhotoFormat},
};
use agentic_graph_rag_core::ai::{
    Backend, Effort, HomeError, Kind, ListError, ModelDescriptor, Preferences, Shape, Support,
    Task, Unknown, Unsupported, profile_home,
};
use alt_ai::{
    ClaudeConfig, CliConfig, Client, CodexConfig, CodexOptions, ConnectorConfig, CredentialError,
    CredentialRef, CredentialResolver, FinalStatus, MessageShape, ModelReasoning, OllamaConfig,
    OllamaLocalOptions, OllamaOptions, OmlxConfig, OmlxOptions, OperationShape, PartShape,
    ProviderOptions, ReasoningEffort, Request, RequestShape, Role, Secret,
};
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior, params};
use serde_json::{Map, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::ErrorKind,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::Duration,
};

mod trace;
pub(crate) use trace::CallTrace;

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

#[cfg(not(test))]
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(test)]
const BUSY_TIMEOUT: Duration = Duration::from_millis(100);

pub fn load(directory: &Path) -> (Preferences, FileState) {
    let _ = fs::remove_file(directory.join(OLD_FILE));
    match read(&directory.join(FILE), MIGRATIONS) {
        Ok(preferences) => (preferences, FileState::Ready),
        Err(state) => (Preferences::default(), state),
    }
}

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
    let (call_limit, throttle, look_up_capture_places): (i64, String, bool) = transaction
        .query_row(
            "SELECT call_limit, throttle, look_up_capture_places FROM settings",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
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
        .prepare("SELECT task, backend, model, effort FROM assignments")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                json!({
                    "backend": row.get::<_, Option<String>>(1)?,
                    "model": row.get::<_, Option<String>>(2)?,
                    "effort": row.get::<_, Option<String>>(3)?,
                }),
            ))
        })?
        .collect::<Result<Map<_, _>, _>>()?;
    transaction.commit()?;
    let value = json!({"call_limit": call_limit, "throttle": throttle, "backends": backends,
        "assignments": assignments, "look_up_capture_places": look_up_capture_places});
    Preferences::from_value(&value).ok_or(FileState::Unreadable)
}

fn write(path: &Path, preferences: &Preferences, migrations: &[&str]) -> Result<(), FileState> {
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
    let mut connection = open(path, migrations)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    migrate(&transaction, migrations)?;
    transaction
        .execute_batch("DELETE FROM settings; DELETE FROM backends; DELETE FROM assignments;")?;
    transaction.execute(
        "INSERT INTO settings (id, call_limit, throttle, look_up_capture_places) VALUES (1, ?1, ?2, ?3)",
        params![preferences.call_limit, preferences.throttle.code(), preferences.look_up_capture_places],
    )?;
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
            "INSERT INTO assignments (task, backend, model, effort) VALUES (?1, ?2, ?3, ?4)",
            params![
                task.id(),
                assignment.backend,
                assignment.model,
                assignment.effort.map(Effort::code),
            ],
        )?;
    }
    Ok(transaction.commit()?)
}

/// The owner's environment, captured at startup and passed to each CLI.
#[derive(Clone)]
pub struct Host {
    pub search_path: Vec<PathBuf>,
    pub home: PathBuf,
    pub user: OsString,
    /// An empty app-owned folder used as every CLI's working directory.
    pub workspace: PathBuf,
    /// `global_config.yaml`, which may hold the shared oMLX API key.
    pub config: PathBuf,
    log: Weak<AppLog>,
}

const OMLX_CREDENTIAL: &str = "omlx";

/// The shared oMLX key: a non-blank `OMLX_API_KEY`, else the config file's.
fn omlx_key(environment: Option<String>, config: &Path) -> Option<String> {
    environment
        .filter(|key| !key.trim().is_empty())
        .or_else(|| crate::local_library::omlx_api_key(config))
}

/// Reads the shared oMLX key each time alt-ai sends a request.
struct Keys(PathBuf);

impl CredentialResolver for Keys {
    fn resolve<'a>(
        &'a self,
        credential: &'a CredentialRef,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Secret, CredentialError>> + Send + 'a>,
    > {
        let key = (credential.0 == OMLX_CREDENTIAL)
            .then(|| omlx_key(std::env::var("OMLX_API_KEY").ok(), &self.0))
            .flatten();
        Box::pin(async move { key.map(Secret::new).ok_or(CredentialError) })
    }
}

impl Host {
    pub fn capture(directory: &Path, config: PathBuf, log: Weak<AppLog>) -> Option<Self> {
        let workspace = directory.join("ai-workspace");
        private_directory(directory).ok()?;
        private_directory(&workspace).ok()?;
        Some(Self {
            search_path: std::env::var_os("PATH")
                .map(|path| {
                    std::env::split_paths(&path)
                        .filter(|p| p.is_dir())
                        .collect()
                })
                .unwrap_or_default(),
            home: std::env::home_dir()?,
            user: std::env::var_os("USER")?,
            workspace,
            config,
            log,
        })
    }

    pub(crate) fn task_profile(
        &self,
        backend: &Backend,
        model: &str,
        task: Task,
    ) -> alt_ai::Profile {
        let mut profile = self.profile(backend, model);
        if uses_local_ollama(backend, task) {
            profile.config = ConnectorConfig::OllamaLocal {
                endpoint: backend.endpoint.clone(),
            };
        } else if backend.kind == Kind::Omlx && matches!(task, Task::PhotoDescription) {
            profile.limits.request_bytes = OMLX_PHOTO_REQUEST_BYTES;
        }
        profile
    }

    /// The app's one alt-ai client, with the oMLX key resolver.
    pub fn client(&self) -> Client {
        Client::with_credentials(Arc::new(Keys(self.config.clone())))
    }

    /// Checks a typed or picked profile home, including the filesystem.
    pub fn profile_home(&self, text: &str) -> Result<PathBuf, HomeError> {
        let path = profile_home(text, &self.home)?;
        match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => Ok(path),
            Ok(_) => Err(HomeError::NotFolder),
            Err(_) => Err(HomeError::Missing),
        }
    }

    fn cli(&self, executable: &str, environment: BTreeMap<OsString, OsString>) -> CliConfig {
        CliConfig {
            executable: executable.into(),
            search_path: self.search_path.clone(),
            workspace: self.workspace.clone(),
            login_home: self.home.clone(),
            environment,
            credential: None,
            policy: Default::default(),
        }
    }

    fn home_path(&self, backend: &Backend) -> PathBuf {
        profile_home(&backend.profile_home, &self.home)
            .unwrap_or_else(|_| backend.profile_home.clone().into())
    }

    /// The alt-ai profile for a backend row: the one place that says how
    /// alt-ai reaches each type. Every type runs with tools off.
    pub fn profile(&self, backend: &Backend, model: &str) -> alt_ai::Profile {
        let config = match backend.kind {
            Kind::Codex => ConnectorConfig::Codex(CodexConfig {
                cli: self.cli("codex", BTreeMap::new()),
                home: Some(self.home_path(backend)),
                filesystem: None,
            }),
            Kind::ClaudeCode => ConnectorConfig::Claude(ClaudeConfig::from(self.cli(
                "claude",
                BTreeMap::from([("USER".into(), self.user.clone())]),
            ))),
            Kind::Ollama => ConnectorConfig::Ollama(OllamaConfig {
                endpoint: backend.endpoint.clone(),
                credential: None,
            }),
            // alt-ai fails a request whose credential doesn't resolve, so a
            // missing key sends no credential at all.
            Kind::Omlx => ConnectorConfig::Omlx(OmlxConfig {
                endpoint: backend.endpoint.clone(),
                credential: omlx_key(std::env::var("OMLX_API_KEY").ok(), &self.config)
                    .map(|_| CredentialRef(OMLX_CREDENTIAL.into())),
            }),
        };
        alt_ai::Profile {
            id: backend.id.clone(),
            revision: backend.revision,
            model: model.into(),
            config,
            limits: Default::default(),
        }
    }
}

/// Listing does not use the profile model, but alt-ai requires one.
const PLACEHOLDER_MODEL: &str = "model-list";

pub async fn list_models(
    client: &Client,
    host: &Host,
    backend: &Backend,
) -> Result<Vec<ModelDescriptor>, ListError> {
    if backend.kind.has_home() && host.profile_home(&backend.profile_home).is_err() {
        return Err(ListError::InvalidProfile);
    }
    let profile = host.profile(backend, PLACEHOLDER_MODEL);
    let trace = CallTrace::start(host, backend, "list_models", String::new);
    let result = client.list_models(&profile).await;
    trace.finish_result(&result, |models| format!("model_count={}", models.len()));
    let models = result.map_err(|error| match error {
        alt_ai::Error::InvalidProfile => ListError::InvalidProfile,
        _ => ListError::Unavailable,
    })?;
    Ok(models.into_iter().map(descriptor).collect())
}

fn descriptor(model: alt_ai::ModelInfo) -> ModelDescriptor {
    let (efforts, default_effort) = match model.reasoning {
        ModelReasoning::Codex {
            supported, default, ..
        } => (
            supported.into_iter().filter_map(effort_from).collect(),
            default.and_then(effort_from),
        ),
        _ => (vec![], None),
    };
    ModelDescriptor {
        id: model.model,
        display_name: model.display_name,
        efforts,
        default_effort,
    }
}

fn effort_from(effort: ReasoningEffort) -> Option<Effort> {
    Some(match effort {
        ReasoningEffort::Low => Effort::Low,
        ReasoningEffort::Medium => Effort::Medium,
        ReasoningEffort::High => Effort::High,
        ReasoningEffort::ExtraHigh => Effort::ExtraHigh,
        _ => return None,
    })
}

fn effort_to(effort: Effort) -> ReasoningEffort {
    match effort {
        Effort::Low => ReasoningEffort::Low,
        Effort::Medium => ReasoningEffort::Medium,
        Effort::High => ReasoningEffort::High,
        Effort::ExtraHigh => ReasoningEffort::ExtraHigh,
    }
}

/// Provider settings for a request on a backend type.
fn options(backend: &Backend, effort: Option<Effort>, prediction_limit: u32) -> ProviderOptions {
    match backend.kind {
        Kind::Codex => {
            let mut options = CodexOptions::default();
            options.reasoning_effort = effort.map(effort_to);
            ProviderOptions::Codex(options)
        }
        Kind::ClaudeCode => ProviderOptions::Default,
        Kind::Ollama => {
            let mut options = OllamaOptions::default();
            options.think = Some(backend.think);
            options.prediction_limit = Some(prediction_limit);
            ProviderOptions::Ollama(options)
        }
        Kind::Omlx => {
            let mut options = OmlxOptions::default();
            options.enable_thinking = Some(backend.think);
            ProviderOptions::Omlx(options)
        }
    }
}

fn uses_local_ollama(backend: &Backend, task: Task) -> bool {
    backend.kind == Kind::Ollama && matches!(task, Task::PhotoDescription | Task::BuildTriples)
}

pub(crate) fn task_options(
    backend: &Backend,
    effort: Option<Effort>,
    task: Task,
) -> ProviderOptions {
    if uses_local_ollama(backend, task) {
        // Ollama counts thinking tokens against the prediction limit.
        let prediction_limit = match (task, backend.think) {
            (Task::BuildTriples, true) => 4096,
            (Task::BuildTriples, false) => 2048,
            (_, true) => 3072,
            (_, false) => 1024,
        };
        ProviderOptions::OllamaLocal(OllamaLocalOptions::new(
            if task == Task::BuildTriples {
                16384
            } else {
                4096
            },
            300,
            backend.think,
            prediction_limit,
            0.0,
        ))
    } else {
        options(backend, effort, 1024)
    }
}

fn request_shape(
    backend: &Backend,
    shape: Shape,
    effort: Option<Effort>,
    task: Task,
) -> RequestShape {
    let (parts, schema) = match shape {
        Shape::Text { schema } => (vec![PartShape::Text], schema),
        Shape::Image { media_type, schema } => (
            vec![
                PartShape::Text,
                PartShape::Image {
                    media_type: media_type.into(),
                },
            ],
            schema,
        ),
    };
    let mut request = RequestShape::new(
        OperationShape::OneShot,
        vec![MessageShape::new(Role::User, parts)],
    );
    request.json_schema = schema;
    request.options = task_options(backend, effort, task);
    request
}

/// Asks alt-ai once for a backend and model, then answers each task's shape.
/// Video tasks have no shape and are left out.
pub async fn support(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
    tasks: &[(Task, Option<Effort>)],
) -> Vec<(Task, Support)> {
    support_evidence(client, host, backend, model, tasks)
        .await
        .into_iter()
        .map(|(task, evidence)| (task, evidence.support))
        .collect()
}

pub(crate) struct TaskSupport {
    pub(crate) support: Support,
    pub(crate) version: Option<String>,
    pub(crate) formats: Vec<PhotoFormat>,
}

impl TaskSupport {
    pub(crate) fn unknown(reason: Unknown) -> Self {
        Self {
            support: Support::Unknown(reason),
            version: None,
            formats: Vec::new(),
        }
    }
}

pub(crate) async fn support_evidence(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
    tasks: &[(Task, Option<Effort>)],
) -> Vec<(Task, TaskSupport)> {
    let mut standard = None;
    let mut local_photo = None;
    let mut results = Vec::with_capacity(tasks.len());
    for &(task, effort) in tasks {
        let Some(shape) = task.shape(backend.kind) else {
            continue;
        };
        let slot = if uses_local_ollama(backend, task) {
            if agentic_graph_rag_core::ai::endpoint_parts(&backend.endpoint).0 == "localhost" {
                results.push((task, TaskSupport::unknown(Unknown::LocalPhotoEndpoint)));
                continue;
            }
            &mut local_photo
        } else {
            &mut standard
        };
        if slot.is_none() {
            let profile = host.task_profile(backend, model, task);
            let trace = CallTrace::start(host, backend, "capabilities", || {
                format!("local_ollama={}", uses_local_ollama(backend, task))
            });
            let result = client.capabilities(&profile, None).await;
            trace.finish_result(&result, |report| {
                let check = &report.check;
                format!(
                    "configuration={:?} transport={:?} authentication={:?} model_readiness={:?}",
                    check.configuration, check.transport, check.authentication, check.model
                )
            });
            *slot = Some(result);
        }
        let report = match slot.as_ref().expect("capability report was requested") {
            Ok(report) => report,
            Err(error) => {
                results.push((
                    task,
                    TaskSupport {
                        support: convert(Err(*error)),
                        version: None,
                        formats: Vec::new(),
                    },
                ));
                continue;
            }
        };
        let version = report.check.provider_version.clone();
        let check = |shape| convert(report.support(&request_shape(backend, shape, effort, task)));
        let mut support = check(shape);
        let mut formats = Vec::new();
        if task == Task::BuildTriples
            && [
                report.check.configuration,
                report.check.transport,
                report.check.authentication,
                report.check.model,
            ]
            .contains(&alt_ai::StageStatus::Failed)
        {
            support = Support::Unknown(Unknown::ObservationFailed);
        } else if let Shape::Image { media_type, schema } = shape
            && matches!(task, Task::PhotoDescription)
        {
            formats.extend(PhotoFormat::ALL.into_iter().filter(|format| {
                let mime = format.mime();
                let answer = if mime == media_type {
                    support
                } else {
                    check(Shape::Image {
                        media_type: mime,
                        schema,
                    })
                };
                answer == Support::Supported
            }));
            if !formats.is_empty() {
                support = Support::Supported;
            }
        }
        results.push((
            task,
            TaskSupport {
                support,
                version,
                formats,
            },
        ));
    }
    results
}

/// The owner chose to treat a baseline or verified answer as supported
/// whatever the readiness stages say, because a capability check sends no
/// content and leaves inference unknown. **Test Backend** shows readiness.
pub fn convert(answer: Result<alt_ai::Support, alt_ai::Error>) -> Support {
    use alt_ai::{Support as S, UnknownReason as U, UnsupportedReason as N};
    match answer {
        Ok(S::Baseline | S::Verified) => Support::Supported,
        Ok(S::Unsupported(reason)) => Support::Unsupported(match reason {
            N::NoConnectorPath => Unsupported::NoConnectorPath,
            N::ProfilePolicy => Unsupported::ProfilePolicy,
            N::ProviderVersion => Unsupported::ProviderVersion,
            N::ModelUnavailable => Unsupported::ModelUnavailable,
            N::Incompatible(_) => Unsupported::Incompatible,
            _ => return Support::Unknown(Unknown::Unrecognized),
        }),
        Ok(S::Unknown(reason)) => Support::Unknown(match reason {
            U::ObservationFailed => Unknown::ObservationFailed,
            U::Expired => Unknown::Expired,
            U::Unqualified(_) => Unknown::Unqualified,
            U::Ambiguous(_) => Unknown::Ambiguous,
            _ => Unknown::Unrecognized,
        }),
        Err(alt_ai::Error::InvalidProfile) => Support::Unknown(Unknown::InvalidProfile),
        Err(alt_ai::Error::InvalidRequest) => Support::Unknown(Unknown::InvalidRequest),
        Err(alt_ai::Error::ConnectorUnavailable) => Support::Unknown(Unknown::ConnectorUnavailable),
        _ => Support::Unknown(Unknown::Unrecognized),
    }
}

/// Sends one short text prompt. Returns a reason code when it fails.
pub async fn test_backend(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
) -> Result<(), &'static str> {
    let mut request = Request::text(crate::prompts::BACKEND_TEST.template.as_str());
    // Ollama counts thinking against the limit, so a thinking reply needs room.
    request.options = options(backend, None, if backend.think { 1024 } else { 16 });
    let profile = host.profile(backend, model);
    let trace = CallTrace::inference(host, backend, "test_backend", &request);
    let operation = client.run(profile, request).await.map_err(|error| {
        trace.rejected(&error);
        match error {
            alt_ai::Error::InvalidProfile => "invalid_profile",
            alt_ai::Error::InvalidRequest => "invalid_request",
            _ => "unavailable",
        }
    })?;
    let outcome = operation.result().await;
    trace.outcome(&outcome);
    match outcome.status {
        FinalStatus::Completed if !outcome.text.trim().is_empty() => Ok(()),
        FinalStatus::Completed => Err("empty"),
        FinalStatus::Refused => Err("refused"),
        _ => Err(outcome
            .diagnostics
            .first()
            .map(diagnostic_code)
            .unwrap_or("failed")),
    }
}

fn diagnostic_code(diagnostic: &alt_ai::Diagnostic) -> &'static str {
    use alt_ai::Diagnostic as D;
    match diagnostic {
        D::StartupDeadline | D::WallDeadline | D::NoProgressDeadline | D::QueueDeadline => {
            "timeout"
        }
        D::AuthenticationFailed | D::CredentialUnavailable => "authentication",
        D::ModelUnavailable | D::ModelMismatch => "model",
        D::RateLimited => "rate_limited",
        D::ConnectionFailed | D::TransportFailed | D::InvalidProtocol => "connection",
        D::ToolUnavailable | D::ToolViolation => "tools",
        _ => "failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::takeout_import::fixtures::TempDirectory;
    use agentic_graph_rag_core::ai::Grants;
    use std::{fs, os::unix::fs::PermissionsExt};

    struct Fixture {
        root: PathBuf,
        host: Host,
        _directory: TempDirectory,
    }

    fn fixture() -> Fixture {
        let directory = TempDirectory::new();
        let root = directory.0.clone();
        let bin = root.join("bin");
        let workspace = root.join("workspace");
        for path in [&bin, &workspace, &root.join("codex home")] {
            fs::create_dir_all(path).unwrap();
        }
        Fixture {
            host: Host {
                search_path: vec![bin],
                home: root.clone(),
                log: Weak::new(),
                user: "owner".into(),
                workspace,
                config: root.join("global_config.yaml"),
            },
            root,
            _directory: directory,
        }
    }

    #[test]
    fn ollama_photo_tasks_share_the_qualified_local_png_route() {
        let fixture = fixture();
        let mut row = Backend::new("local".into(), Kind::Ollama);
        let model = "qwen3.6:35b-a3b";
        {
            let task = Task::PhotoDescription;
            assert!(matches!(
                fixture.host.task_profile(&row, model, task).config,
                ConnectorConfig::OllamaLocal { .. }
            ));
            let shape = request_shape(&row, task.shape(Kind::Ollama).unwrap(), None, task);
            assert_eq!(
                shape.messages,
                [MessageShape::new(
                    Role::User,
                    vec![
                        PartShape::Text,
                        PartShape::Image {
                            media_type: "image/png".into(),
                        },
                    ],
                )]
            );
            assert!(!shape.json_schema);
            assert!(matches!(shape.options, ProviderOptions::OllamaLocal(_)));
        }
        assert!(matches!(
            fixture.host.profile(&row, model).config,
            ConnectorConfig::Ollama(_)
        ));
        row.endpoint = "http://localhost:8186".into();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(
            runtime.block_on(support(
                &fixture.host.client(),
                &fixture.host,
                &row,
                model,
                &[(Task::PhotoDescription, None)]
            )),
            [(
                Task::PhotoDescription,
                Support::Unknown(Unknown::LocalPhotoEndpoint)
            )]
        );
    }

    #[test]
    fn photo_png_support_checks_use_the_production_options() {
        let fixture = fixture();
        for kind in [Kind::Codex, Kind::Omlx] {
            let mut row = Backend::new("photo".into(), kind);
            row.think = kind == Kind::Omlx;
            {
                let task = Task::PhotoDescription;
                let effort = (kind == Kind::Codex).then_some(Effort::Low);
                let shape = request_shape(&row, task.shape(kind).unwrap(), effort, task);
                assert_eq!(shape.operation, OperationShape::OneShot);
                assert_eq!(
                    shape.messages,
                    [MessageShape::new(
                        Role::User,
                        vec![
                            PartShape::Text,
                            PartShape::Image {
                                media_type: "image/png".into(),
                            }
                        ]
                    )]
                );
                assert_eq!(shape.json_schema, kind == Kind::Codex);
                assert_eq!(shape.options, task_options(&row, effort, task));
                match shape.options {
                    ProviderOptions::Codex(options) => {
                        assert_eq!(options.reasoning_effort, Some(ReasoningEffort::Low));
                        let ConnectorConfig::Codex(config) =
                            fixture.host.task_profile(&row, "vision", task).config
                        else {
                            panic!("expected Codex config");
                        };
                        assert!(config.cli.policy.allowed_tools.is_empty());
                        assert!(config.filesystem.is_none());
                    }
                    ProviderOptions::Omlx(options) => {
                        assert_eq!(options.enable_thinking, Some(true));
                        assert_eq!(
                            fixture
                                .host
                                .task_profile(&row, "vision", task)
                                .limits
                                .request_bytes,
                            OMLX_PHOTO_REQUEST_BYTES
                        );
                        assert_ne!(
                            fixture
                                .host
                                .task_profile(&row, "vision", Task::BuildTriples)
                                .limits
                                .request_bytes,
                            OMLX_PHOTO_REQUEST_BYTES
                        );
                    }
                    _ => panic!("unexpected photo options"),
                }
            }
        }
    }

    /// A fake App Server that answers `initialize`, `account/read`, and
    /// `model/list` with recorded responses.
    fn fake_codex(fixture: &Fixture, version: &str) {
        let script = format!(
            r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | /usr/bin/sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '%s\n' '{{"method":"remoteControl/status/changed","params":{{"status":"disabled"}}}}'
      printf '{{"id":%s,"result":{{"userAgent":"alt-ai/{version}"}}}}\n' "$id" ;;
    *'"method":"account/read"'*)
      printf '{{"id":%s,"result":{{"requiresOpenaiAuth":false,"account":null}}}}\n' "$id" ;;
    *'"method":"model/list"'*)
      printf '{{"id":%s,"result":{{"data":[{{"model":"gpt-5.6-luna","displayName":"Luna","inputModalities":["text","image"],"supportedReasoningEfforts":[{{"reasoningEffort":"low"}},{{"reasoningEffort":"high"}},{{"reasoningEffort":"max"}}],"defaultReasoningEffort":"high"}},{{"model":"plain"}}],"nextCursor":null}}}}\n' "$id" ;;
    *'"id":'*)
      printf '{{"id":%s,"result":{{}}}}\n' "$id" ;;
  esac
done
"#
        );
        // alt-ai reads the selected model's entry before it starts App Server.
        fs::write(
            fixture.root.join("codex home/models_cache.json"),
            r#"{"models":[{"slug":"gpt-5.6-luna"},{"slug":"plain"}]}"#,
        )
        .unwrap();
        let path = fixture.host.search_path[0].join("codex");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn codex_row(fixture: &Fixture) -> Backend {
        Backend {
            alias: "main".into(),
            profile_home: fixture.root.join("codex home").to_string_lossy().into(),
            ..Backend::new("a".into(), Kind::Codex)
        }
    }

    #[test]
    fn local_requests_carry_the_rows_thinking() {
        for think in [false, true] {
            let row = Backend {
                think,
                ..Backend::new("o".into(), Kind::Ollama)
            };
            let ProviderOptions::Ollama(sent) = options(&row, None, 16) else {
                panic!("not Ollama options");
            };
            assert_eq!(sent.think, Some(think));
            let row = row.with_kind(Kind::Omlx);
            let row = Backend { think, ..row };
            let ProviderOptions::Omlx(sent) = options(&row, None, 16) else {
                panic!("not oMLX options");
            };
            assert_eq!(sent.enable_thinking, Some(think));
        }
    }

    #[test]
    fn omlx_rows_use_their_endpoint_and_the_shared_key() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = fixture();
        let config = &fixture.host.config;
        let row = Backend {
            endpoint: "http://127.0.0.2:9000".into(),
            ..Backend::new("m".into(), Kind::Omlx)
        };
        let ConnectorConfig::Omlx(sent) = fixture.host.profile(&row, "model").config else {
            panic!("not an oMLX profile");
        };
        assert_eq!(sent.endpoint, "http://127.0.0.2:9000");

        assert_eq!(omlx_key(None, config), None);
        assert_eq!(omlx_key(Some("env".into()), config).as_deref(), Some("env"));
        fs::write(config, "config: {ai_backend: {omlx: {api_key: 'file'}}}").unwrap();
        fs::set_permissions(config, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(omlx_key(Some("env".into()), config).as_deref(), Some("env"));
        assert_eq!(omlx_key(Some(" ".into()), config).as_deref(), Some("file"));
        assert_eq!(omlx_key(None, config).as_deref(), Some("file"));
    }

    fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    /// Every field away from its default.
    fn full_preferences(fixture: &Fixture) -> Preferences {
        let mut preferences = Preferences {
            call_limit: 7,
            throttle: agentic_graph_rag_core::ai::Throttle::Auto,
            look_up_capture_places: false,
            ..Preferences::default()
        };
        preferences.put_backend(codex_row(fixture));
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
    fn stores_preferences_privately_and_deletes_the_json_file() {
        let fixture = fixture();
        let directory = fixture.root.join("app");
        assert_eq!(load(&directory), (Preferences::default(), FileState::Ready));

        let preferences = full_preferences(&fixture);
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
        let fixture = fixture();
        let directory = fixture.root.join("app");
        let path = directory.join(FILE);
        let preferences = full_preferences(&fixture);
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
        let fixture = fixture();
        let directory = fixture.root.join("app");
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
        let changed = full_preferences(&fixture);
        assert!(save(&directory, &changed, state).is_err());
        assert!(save(&directory, &changed, FileState::Unreadable).is_err());
        assert!(save(&directory, &changed, FileState::Ready).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn keeps_a_locked_database() {
        let fixture = fixture();
        let directory = fixture.root.join("app");
        let path = directory.join(FILE);
        let preferences = full_preferences(&fixture);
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
    fn migrates_in_order_and_keeps_rows() {
        let fixture = fixture();
        let path = fixture.root.join(FILE);
        let preferences = full_preferences(&fixture);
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
        let fixture = fixture();
        let path = fixture.root.join(FILE);
        let mut preferences = full_preferences(&fixture);
        preferences.assign(Task::BuildTriples, "o");
        preferences.set_model(Task::BuildTriples, "llama", None);
        write(&path, &preferences, MIGRATIONS).unwrap();
        // Back to version 1, which had no throttle.
        sql(
            &path,
            "ALTER TABLE settings DROP COLUMN look_up_capture_places;
             ALTER TABLE settings DROP COLUMN throttle;
             INSERT INTO backends VALUES (5, 'q', 'qwen', 'qwen_acp', 1, '/q', '', 0, 1, 1);
             INSERT INTO assignments VALUES ('review_triples', 'q', 'qwen3.6:35b-a3b', 'high');
             PRAGMA user_version = 1;",
        );
        let mut expected = preferences.clone();
        expected.throttle = agentic_graph_rag_core::ai::Throttle::Off;
        expected.look_up_capture_places = true;
        expected.assignments.insert(
            Task::ReviewTriples,
            agentic_graph_rag_core::ai::Assignment {
                backend: None,
                model: None,
                effort: Some(Effort::High),
            },
        );
        assert_eq!(read(&path, MIGRATIONS), Ok(expected));
        let connection = Connection::open(&path).unwrap();
        assert_eq!(version(&connection), Ok(MIGRATIONS.len()));
    }

    #[test]
    fn merges_title_rows_into_the_description_rows() {
        let fixture = fixture();
        let path = fixture.root.join(FILE);
        let preferences = full_preferences(&fixture);
        write(&path, &preferences, MIGRATIONS).unwrap();
        // Version 3 kept separate title rows. The description row wins.
        sql(
            &path,
            "ALTER TABLE settings DROP COLUMN look_up_capture_places;
             UPDATE assignments SET task = 'photo_title' WHERE task = 'photo_description';
             INSERT INTO assignments VALUES ('video_title', 'a', 'x', NULL);
             INSERT INTO assignments VALUES ('video_description', 'o', 'y', NULL);
             PRAGMA user_version = 3;",
        );
        let mut expected = preferences.clone();
        expected.look_up_capture_places = true;
        expected.assignments.insert(
            Task::VideoDescription,
            agentic_graph_rag_core::ai::Assignment {
                backend: Some("o".into()),
                model: Some("y".into()),
                effort: None,
            },
        );
        assert_eq!(read(&path, MIGRATIONS), Ok(expected));
    }

    #[test]
    fn checks_profile_homes_on_disk() {
        let fixture = fixture();
        let host = &fixture.host;
        assert!(host.profile_home("~/codex home").is_ok());
        assert_eq!(host.profile_home("~/missing"), Err(HomeError::Missing));
        fs::write(fixture.root.join("file"), "").unwrap();
        assert_eq!(host.profile_home("~/file"), Err(HomeError::NotFolder));
        assert_eq!(host.profile_home("codex home"), Err(HomeError::Relative));
    }

    #[test]
    fn converts_every_support_answer() {
        use alt_ai::{Error as E, Support as S, UnknownReason as U, UnsupportedReason as N};
        let cases = [
            (Ok(S::Baseline), Support::Supported),
            (Ok(S::Verified), Support::Supported),
            (
                Ok(S::Unsupported(N::NoConnectorPath)),
                Support::Unsupported(Unsupported::NoConnectorPath),
            ),
            (
                Ok(S::Unsupported(N::ProfilePolicy)),
                Support::Unsupported(Unsupported::ProfilePolicy),
            ),
            (
                Ok(S::Unsupported(N::ProviderVersion)),
                Support::Unsupported(Unsupported::ProviderVersion),
            ),
            (
                Ok(S::Unsupported(N::ModelUnavailable)),
                Support::Unsupported(Unsupported::ModelUnavailable),
            ),
            (
                Ok(S::Unknown(U::ObservationFailed)),
                Support::Unknown(Unknown::ObservationFailed),
            ),
            (
                Ok(S::Unknown(U::Expired)),
                Support::Unknown(Unknown::Expired),
            ),
            (
                Err(E::InvalidProfile),
                Support::Unknown(Unknown::InvalidProfile),
            ),
            (
                Err(E::InvalidRequest),
                Support::Unknown(Unknown::InvalidRequest),
            ),
            (
                Err(E::ConnectorUnavailable),
                Support::Unknown(Unknown::ConnectorUnavailable),
            ),
            (Err(E::QueueFull), Support::Unknown(Unknown::Unrecognized)),
        ];
        for (answer, expected) in cases {
            assert_eq!(convert(answer), expected, "{answer:?}");
        }
    }

    #[test]
    fn lists_codex_models_from_the_profile_home() {
        let mut fixture = fixture();
        let logs = fixture.root.join("logs");
        let logger =
            Arc::new(AppLog::start_with_level(logs.clone(), crate::app_log::Level::Trace).unwrap());
        fixture.host.log = Arc::downgrade(&logger);
        let client = fixture.host.client();
        let row = codex_row(&fixture);
        assert_eq!(
            block_on(list_models(&client, &fixture.host, &row)),
            Err(ListError::InvalidProfile),
            "missing codex command"
        );
        fake_codex(&fixture, "0.178.0");
        let models = block_on(list_models(&client, &fixture.host, &row)).unwrap();
        assert_eq!(
            models,
            [
                ModelDescriptor {
                    id: "gpt-5.6-luna".into(),
                    display_name: Some("Luna".into()),
                    efforts: vec![Effort::Low, Effort::High],
                    default_effort: Some(Effort::High),
                },
                ModelDescriptor {
                    id: "plain".into(),
                    display_name: None,
                    efforts: vec![],
                    default_effort: None,
                }
            ]
        );
        let unreadable = Backend {
            profile_home: fixture.root.join("missing").to_string_lossy().into(),
            ..row
        };
        assert_eq!(
            block_on(list_models(&client, &fixture.host, &unreadable)),
            Err(ListError::InvalidProfile)
        );

        let path = fixture.host.search_path[0].join("codex");
        fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
        assert_eq!(
            block_on(list_models(&client, &fixture.host, &codex_row(&fixture))),
            Err(ListError::Unavailable),
            "failed listing"
        );
        drop(logger);
        let log: String = fs::read_dir(logs)
            .unwrap()
            .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        let lines: Vec<_> = log.lines().collect();
        assert_eq!(lines.len(), 6);
        for ([request, response], status) in lines.as_chunks::<2>().0.iter().zip([
            "status=error",
            "status=ok model_count=2",
            "status=error",
        ]) {
            assert!(request.contains("level=Trace component=ai_backend event=request"));
            assert!(request.contains("operation=list_models backend=codex"));
            let call_id = request
                .split_whitespace()
                .find(|field| field.starts_with("call_id="))
                .unwrap();
            assert!(response.contains(&format!("event=response {call_id} elapsed_ms=")));
            assert!(response.contains(status));
        }
        assert!(!log.contains("gpt-5.6-luna"));
        assert!(!log.contains("codex home"));
    }

    #[test]
    fn reports_a_codex_that_never_lists_models() {
        let fixture = fixture();
        let path = fixture.host.search_path[0].join("codex");
        fs::write(&path, "#!/bin/sh\nwhile IFS= read -r line; do :; done\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let started = std::time::Instant::now();
        let listed = block_on(list_models(
            &fixture.host.client(),
            &fixture.host,
            &codex_row(&fixture),
        ));
        assert_eq!(listed, Err(ListError::Unavailable));
        // alt-ai bounds the listing by the profile's 15-second startup limit.
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn answers_task_support_across_qualified_codex_versions() {
        let fixture = fixture();
        let client = fixture.host.client();
        let row = codex_row(&fixture);
        let tasks = [
            (Task::PhotoDescription, Some(Effort::Low)),
            (Task::PhotoDescription, Some(Effort::High)),
            (Task::VideoDescription, Some(Effort::Low)),
            (Task::Answer, Some(Effort::Low)),
        ];
        for (revision, version) in [(1, "0.178.0"), (2, "0.179.0")] {
            fake_codex(&fixture, version);
            let profile_row = Backend {
                revision,
                ..row.clone()
            };
            let answers = block_on(support(
                &client,
                &fixture.host,
                &profile_row,
                "gpt-5.6-luna",
                &tasks,
            ));
            assert_eq!(
                answers,
                [
                    (Task::PhotoDescription, Support::Supported),
                    (
                        Task::PhotoDescription,
                        Support::Unknown(Unknown::Unqualified)
                    ),
                    (Task::Answer, Support::Supported),
                ],
                "{version}"
            );
        }
        let other = block_on(support(&client, &fixture.host, &row, "plain", &tasks));
        assert_eq!(other[0].1, Support::Unknown(Unknown::Unqualified));

        fake_codex(&fixture, "1.0.0");
        let unqualified = Backend { revision: 3, ..row };
        let answers = block_on(support(
            &client,
            &fixture.host,
            &unqualified,
            "gpt-5.6-luna",
            &tasks,
        ));
        for (task, answer) in answers {
            assert_ne!(answer, Support::Supported, "{task:?}");
        }
    }

    #[test]
    fn builds_tools_off_profiles() {
        use alt_ai::Access::Off;
        let fixture = fixture();
        fake_codex(&fixture, "0.178.0");
        let path = fixture.host.search_path[0].join("claude");
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let mut granted = codex_row(&fixture);
        granted.grants = Grants::default().with_run_commands(true);
        for row in [
            granted.clone(),
            granted.with_kind(Kind::ClaudeCode),
            granted.with_kind(Kind::Ollama),
            granted.with_kind(Kind::Omlx),
        ] {
            let access = fixture.host.profile(&row, "model").access().unwrap();
            assert_eq!(
                (access.files.access, access.commands.access),
                (Off, Off),
                "{:?}",
                row.kind
            );
        }
    }
}
