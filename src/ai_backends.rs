//! Preferences storage and the alt-ai adapter for Settings. alt-ai types stay
//! here, so the core crate never depends on alt-ai.

use crate::local_library::{document, private_directory, write_private};
use agentic_graph_rag_core::ai::{
    Backend, Effort, HomeError, Kind, ListError, LoadError, ModelDescriptor, Preferences, Shape,
    Support, Task, Unknown, Unsupported, profile_home,
};
use alt_ai::{
    ClaudeConfig, CliConfig, Client, CodexConfig, CodexOptions, ConnectorConfig, FinalStatus,
    MessageShape, ModelReasoning, OllamaConfig, OllamaOptions, OperationShape, PartShape,
    ProviderOptions, ReasoningEffort, Request, RequestShape, Role,
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

const FILE: &str = "preferences.json";
const TEST_PROMPT: &str = "Reply with the single word OK.";

/// What the app found in `preferences.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    Ready,
    /// Unreadable or invalid. The next valid edit replaces it.
    Unreadable,
    /// Written by a newer app. It is never overwritten.
    Newer,
}

pub fn load(directory: &Path) -> (Preferences, FileState) {
    match document(&directory.join(FILE)) {
        Ok(None) => (Preferences::default(), FileState::Ready),
        Ok(Some(value)) => match Preferences::from_json(&value) {
            Ok(preferences) => (preferences, FileState::Ready),
            Err(LoadError::Newer) => (Preferences::default(), FileState::Newer),
            Err(LoadError::Invalid) => (Preferences::default(), FileState::Unreadable),
        },
        Err(_) => (Preferences::default(), FileState::Unreadable),
    }
}

pub fn save(directory: &Path, preferences: &Preferences, state: FileState) -> Result<(), ()> {
    if state == FileState::Newer {
        return Err(());
    }
    private_directory(directory).map_err(drop)?;
    write_private(directory, FILE, preferences.to_json().as_bytes()).map_err(drop)
}

/// The owner's environment, captured at startup and passed to each CLI.
#[derive(Clone)]
pub struct Host {
    pub search_path: Vec<PathBuf>,
    pub home: PathBuf,
    pub user: OsString,
    /// An empty app-owned folder used as every CLI's working directory.
    pub workspace: PathBuf,
}

impl Host {
    pub fn capture(directory: &Path) -> Option<Self> {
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
        })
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
    /// alt-ai reaches each type. Qwen Code decides its own tool use; the other
    /// types run with tools off.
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
            Kind::QwenAcp => ConnectorConfig::Qwen(self.cli(
                "qwen",
                BTreeMap::from([("QWEN_HOME".into(), self.home_path(backend).into())]),
            )),
            Kind::Ollama => ConnectorConfig::Ollama(OllamaConfig {
                endpoint: backend.endpoint.clone(),
                credential: None,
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
    let models = client
        .list_models(&host.profile(backend, PLACEHOLDER_MODEL))
        .await
        .map_err(|error| match error {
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
        Kind::ClaudeCode | Kind::QwenAcp => ProviderOptions::Default,
        Kind::Ollama => {
            let mut options = OllamaOptions::default();
            options.think = Some(backend.think);
            options.prediction_limit = Some(prediction_limit);
            ProviderOptions::Ollama(options)
        }
    }
}

fn request_shape(backend: &Backend, shape: Shape, effort: Option<Effort>) -> RequestShape {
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
    request.options = options(backend, effort, 1024);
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
    let report = client
        // The profile already selects the model.
        .capabilities(&host.profile(backend, model), None)
        .await;
    tasks
        .iter()
        .filter_map(|&(task, effort)| {
            let shape = request_shape(backend, task.shape(backend.kind)?, effort);
            let answer = match &report {
                Ok(report) => report.support(&shape),
                Err(error) => Err(*error),
            };
            Some((task, convert(answer)))
        })
        .collect()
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
    let mut request = Request::text(TEST_PROMPT);
    // Ollama counts thinking against the limit, so a thinking reply needs room.
    request.options = options(backend, None, if backend.think { 1024 } else { 16 });
    let operation = client
        .run(host.profile(backend, model), request)
        .await
        .map_err(|error| match error {
            alt_ai::Error::InvalidProfile => "invalid_profile",
            alt_ai::Error::InvalidRequest => "invalid_request",
            _ => "unavailable",
        })?;
    let outcome = operation.result().await;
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
                user: "owner".into(),
                workspace,
            },
            root,
            _directory: directory,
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
    fn ollama_requests_carry_the_rows_thinking() {
        for think in [false, true] {
            let row = Backend {
                think,
                ..Backend::new("o".into(), Kind::Ollama)
            };
            let ProviderOptions::Ollama(sent) = options(&row, None, 16) else {
                panic!("not Ollama options");
            };
            assert_eq!(sent.think, Some(think));
        }
    }

    fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn stores_preferences_privately_and_keeps_newer_files() {
        let fixture = fixture();
        let directory = fixture.root.join("app");
        assert_eq!(load(&directory), (Preferences::default(), FileState::Ready));

        let mut preferences = Preferences::default();
        preferences.put_backend(codex_row(&fixture));
        preferences.call_limit = 7;
        save(&directory, &preferences, FileState::Ready).unwrap();
        let mode = fs::metadata(directory.join(FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(load(&directory), (preferences.clone(), FileState::Ready));

        // An interrupted write leaves only a temporary file beside the old one.
        fs::write(
            directory.join(".00000000-0000-0000-0000-000000000000.tmp"),
            "{",
        )
        .unwrap();
        assert_eq!(load(&directory), (preferences.clone(), FileState::Ready));

        fs::write(directory.join(FILE), "{not json").unwrap();
        fs::set_permissions(directory.join(FILE), fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            load(&directory),
            (Preferences::default(), FileState::Unreadable)
        );
        save(&directory, &preferences, FileState::Unreadable).unwrap();
        assert_eq!(load(&directory).1, FileState::Ready);

        let newer = r#"{"schema":2,"future":true}"#;
        fs::write(directory.join(FILE), newer).unwrap();
        let (_, state) = load(&directory);
        assert_eq!(state, FileState::Newer);
        assert!(save(&directory, &preferences, state).is_err());
        assert_eq!(fs::read_to_string(directory.join(FILE)).unwrap(), newer);

        fs::set_permissions(directory.join(FILE), fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(load(&directory).1, FileState::Unreadable);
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
        let fixture = fixture();
        let client = Client::new();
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
    }

    #[test]
    fn reports_a_codex_that_never_lists_models() {
        let fixture = fixture();
        let path = fixture.host.search_path[0].join("codex");
        fs::write(&path, "#!/bin/sh\nwhile IFS= read -r line; do :; done\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let started = std::time::Instant::now();
        let listed = block_on(list_models(
            &Client::new(),
            &fixture.host,
            &codex_row(&fixture),
        ));
        assert_eq!(listed, Err(ListError::Unavailable));
        // alt-ai bounds the listing by the profile's 15-second startup limit.
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn answers_task_support_for_qualified_and_other_codex_versions() {
        let fixture = fixture();
        let client = Client::new();
        let row = codex_row(&fixture);
        let tasks = [
            (Task::PhotoTitle, Some(Effort::Low)),
            (Task::PhotoDescription, Some(Effort::High)),
            (Task::VideoTitle, Some(Effort::Low)),
            (Task::Answer, Some(Effort::Low)),
        ];
        fake_codex(&fixture, "0.178.0");
        let answers = block_on(support(
            &client,
            &fixture.host,
            &row,
            "gpt-5.6-luna",
            &tasks,
        ));
        assert_eq!(
            answers,
            [
                (Task::PhotoTitle, Support::Supported),
                (
                    Task::PhotoDescription,
                    Support::Unknown(Unknown::Unqualified)
                ),
                (Task::Answer, Support::Supported),
            ]
        );
        let other = block_on(support(&client, &fixture.host, &row, "plain", &tasks));
        assert_eq!(other[0].1, Support::Unknown(Unknown::Unqualified));

        fake_codex(&fixture, "0.179.0");
        let unqualified = Backend { revision: 2, ..row };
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
    fn builds_tools_off_profiles_except_for_qwen() {
        use alt_ai::Access::{Off, ProviderDecides};
        let fixture = fixture();
        fake_codex(&fixture, "0.178.0");
        for name in ["claude", "qwen"] {
            let path = fixture.host.search_path[0].join(name);
            fs::write(&path, "#!/bin/sh\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut granted = codex_row(&fixture);
        granted.grants = Grants::default().with_run_commands(true);
        let mut qwen = granted.with_kind(Kind::QwenAcp);
        qwen.profile_home = granted.profile_home.clone();
        let rows = [
            (granted.clone(), Off),
            (granted.with_kind(Kind::ClaudeCode), Off),
            (granted.with_kind(Kind::Ollama), Off),
            // The reason Qwen rows need both grants before they run.
            (qwen, ProviderDecides),
        ];
        for (row, expected) in rows {
            let access = fixture.host.profile(&row, "model").access().unwrap();
            assert_eq!(
                (access.files.access, access.commands.access),
                (expected, expected),
                "{:?}",
                row.kind
            );
        }
    }
}
