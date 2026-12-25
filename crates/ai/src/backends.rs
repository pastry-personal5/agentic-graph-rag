//! The alt-ai adapter for Settings and execution. alt-ai types stay
//! here, so the core crate never depends on alt-ai.

use agr_domain::ai::{
    Backend, Effort, HomeError, Kind, ListError, ModelDescriptor, Shape, Support, Task, Unknown,
    Unsupported, profile_home,
};
use agr_domain::media::{OMLX_PHOTO_REQUEST_BYTES, PhotoFormat};
use agr_platform::app_log::AppLog;
use agr_platform::files::private_directory;
use alt_ai::{
    ClaudeConfig, ClaudeOptions, ClaudeReasoningEffort, CliConfig, Client, CodexConfig,
    CodexOptions, ConnectorConfig, CredentialError, CredentialRef, CredentialResolver, FinalStatus,
    MessageShape, ModelReasoning, OllamaConfig, OllamaLocalOptions, OllamaOptions,
    OllamaReasoningEffort, OmlxConfig, OmlxOptions, OmlxReasoningEffort, OperationShape, PartShape,
    ProviderOptions, ReasoningEffort, Request, RequestShape, Role, Secret,
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

mod trace;
pub use trace::CallTrace;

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
        .or_else(|| agr_platform::config::omlx_api_key(config))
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

    pub fn task_profile(&self, backend: &Backend, model: &str, task: Task) -> alt_ai::Profile {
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
        Client::with_credentials(Arc::new(Keys(self.config.clone()))).allow_unqualified_one_shot()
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
    if let Some(model) = backend.kind.pinned_model() {
        return pinned_model(client, host, backend, model).await;
    }
    let profile = host.profile(backend, PLACEHOLDER_MODEL);
    let trace = CallTrace::start(host, backend, "list_models", String::new);
    let result = client.list_models(&profile).await;
    trace.finish_result(&result, |models| format!("model_count={}", models.len()));
    let models = result.map_err(|error| match error {
        alt_ai::Error::InvalidProfile => ListError::InvalidProfile,
        _ => ListError::Unavailable,
    })?;
    let mut models: Vec<_> = models
        .into_iter()
        .map(|model| {
            descriptor(
                backend.kind,
                model.model,
                model.display_name,
                model.reasoning,
            )
        })
        .collect();
    if backend.kind == Kind::Ollama {
        // Each probe blocks for up to three seconds, so run them together.
        let probes: Vec<_> = models
            .iter()
            .map(|model| {
                let (backend, id) = (backend.clone(), model.id.clone());
                tokio::task::spawn_blocking(move || {
                    [false, true].map(|local| ollama_efforts(&backend, &id, local))
                })
            })
            .collect();
        for (model, probe) in models.iter_mut().zip(probes) {
            let [efforts, local] = probe.await.unwrap_or_default();
            model.efforts = efforts;
            model.local_efforts = Some(local);
        }
    }
    Ok(models)
}

/// The Claude listing names picker aliases such as `sonnet`. The capability
/// report resolves the pinned full ID to its effort levels.
async fn pinned_model(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
) -> Result<Vec<ModelDescriptor>, ListError> {
    let trace = CallTrace::start(host, backend, "list_models", String::new);
    let result = client
        .capabilities(&host.profile(backend, model), None)
        .await;
    trace.finish_result(&result, |_| "model_count=1".into());
    let report = result.map_err(|error| match error {
        alt_ai::Error::InvalidProfile => ListError::InvalidProfile,
        _ => ListError::Unavailable,
    })?;
    if report.check.transport != alt_ai::StageStatus::Passed {
        return Err(ListError::Unavailable);
    }
    Ok(vec![descriptor(
        backend.kind,
        model.into(),
        None,
        report.reasoning,
    )])
}

fn descriptor(
    kind: Kind,
    id: String,
    display_name: Option<String>,
    reasoning: ModelReasoning,
) -> ModelDescriptor {
    let (mut efforts, default_effort) = match reasoning {
        ModelReasoning::Codex {
            supported, default, ..
        } => (
            supported.into_iter().filter_map(effort_from).collect(),
            default.and_then(effort_from),
        ),
        ModelReasoning::Claude { supported } => (
            supported
                .into_iter()
                .filter_map(claude_effort_from)
                .collect(),
            None,
        ),
        _ if kind == Kind::Omlx => {
            let default = Effort::omlx_qwen4(&id, None);
            let efforts = default
                .as_ref()
                .map_or_else(Vec::new, |_| Effort::OMLX_QWEN4.to_vec());
            (efforts, default)
        }
        _ => (vec![], None),
    };
    if kind == Kind::ClaudeCode && claude_off_supported(&id, &efforts) {
        efforts.push(Effort::Off);
    }
    efforts.sort();
    efforts.dedup();
    ModelDescriptor {
        id,
        display_name,
        efforts,
        local_efforts: None,
        default_effort,
    }
}

fn effort_from(effort: ReasoningEffort) -> Option<Effort> {
    Some(match effort {
        ReasoningEffort::Off => Effort::Off,
        ReasoningEffort::Minimal => Effort::Minimal,
        ReasoningEffort::Max => Effort::Max,
        ReasoningEffort::Low => Effort::Low,
        ReasoningEffort::Medium => Effort::Medium,
        ReasoningEffort::High => Effort::High,
        ReasoningEffort::ExtraHigh => Effort::ExtraHigh,
        _ => return None,
    })
}

fn effort_to(effort: Effort) -> Option<ReasoningEffort> {
    Some(match effort {
        Effort::Off => ReasoningEffort::Off,
        Effort::Minimal => ReasoningEffort::Minimal,
        Effort::Low => ReasoningEffort::Low,
        Effort::Medium => ReasoningEffort::Medium,
        Effort::High => ReasoningEffort::High,
        Effort::ExtraHigh => ReasoningEffort::ExtraHigh,
        Effort::Max => ReasoningEffort::Max,
        _ => return None,
    })
}

/// The app launches the pinned Sonnet through the isolated Claude Code route.
/// Claude documents disabling extended thinking for this model with
/// MAX_THINKING_TOKENS=0. An observed effort catalog confirms the model is available.
fn claude_off_supported(model: &str, efforts: &[Effort]) -> bool {
    Kind::ClaudeCode.pinned_model() == Some(model) && !efforts.is_empty()
}

fn claude_effort_from(effort: ClaudeReasoningEffort) -> Option<Effort> {
    Some(match effort {
        ClaudeReasoningEffort::Low => Effort::Low,
        ClaudeReasoningEffort::Medium => Effort::Medium,
        ClaudeReasoningEffort::High => Effort::High,
        ClaudeReasoningEffort::ExtraHigh => Effort::ExtraHigh,
        ClaudeReasoningEffort::Max => Effort::Max,
        _ => return None,
    })
}

fn claude_effort_to(effort: Effort) -> Option<ClaudeReasoningEffort> {
    Some(match effort {
        Effort::Off => ClaudeReasoningEffort::Off,
        Effort::Low => ClaudeReasoningEffort::Low,
        Effort::Medium => ClaudeReasoningEffort::Medium,
        Effort::High => ClaudeReasoningEffort::High,
        Effort::ExtraHigh => ClaudeReasoningEffort::ExtraHigh,
        Effort::Max => ClaudeReasoningEffort::Max,
        _ => return None,
    })
}

fn ollama_effort(effort: Effort) -> Option<OllamaReasoningEffort> {
    Some(match effort {
        Effort::Off => OllamaReasoningEffort::Off,
        Effort::On => OllamaReasoningEffort::On,
        Effort::Named(level) => OllamaReasoningEffort::Level(level),
        _ => return None,
    })
}

/// The 6.1.0 public model catalog omits Ollama's explicit thinking values.
/// Read the same local metadata the connector checks at submission.
fn ollama_efforts(backend: &Backend, model: &str, local: bool) -> Vec<Effort> {
    let local_model;
    let model = if local {
        let base = model
            .trim()
            .rsplit_once(':')
            .filter(|(_, suffix)| suffix.trim().eq_ignore_ascii_case("local"))
            .map_or(model.trim(), |(base, _)| base);
        if base.is_empty()
            || base.rsplit_once(':').is_some_and(|(_, suffix)| {
                let suffix = suffix.trim().to_ascii_lowercase();
                matches!(suffix.as_str(), "local" | "cloud")
                    || (!suffix.contains('/') && suffix.ends_with("-cloud"))
            })
        {
            return vec![];
        }
        local_model = format!("{base}:local");
        &local_model
    } else {
        model
    };
    let (host, port) = agr_domain::ai::endpoint_parts(&backend.endpoint);
    let host = if host.eq_ignore_ascii_case("localhost") {
        "127.0.0.1"
    } else {
        &host
    };
    let Ok(endpoint) = agr_domain::ai::ollama_endpoint(host, &port) else {
        return vec![];
    };
    let output = std::process::Command::new("/usr/bin/curl")
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--noproxy",
            "*",
            "--max-time",
            "3",
            "--max-filesize",
            "1048576",
            "--header",
            "Content-Type: application/json",
            "--data",
            &serde_json::json!({"model": model}).to_string(),
            &format!("{endpoint}/api/show"),
        ])
        .output();
    let Ok(output) = output else {
        return vec![];
    };
    if !output.status.success() {
        return vec![];
    }
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return vec![];
    };
    let mut efforts: Vec<_> = body["thinking"]["values"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| match value {
            serde_json::Value::Bool(false) => Some(Effort::Off),
            serde_json::Value::Bool(true) => Some(Effort::On),
            serde_json::Value::String(level) if !level.is_empty() => {
                Some(Effort::Named(level.clone()))
            }
            _ => None,
        })
        .collect();
    efforts.sort();
    efforts.dedup();
    efforts
}

/// Provider settings for a request on a backend type.
fn options(
    backend: &Backend,
    model: &str,
    effort: Option<Effort>,
    prediction_limit: u32,
) -> ProviderOptions {
    match backend.kind {
        Kind::Codex => {
            let mut options = CodexOptions::default();
            options.reasoning_effort = effort.and_then(effort_to);
            ProviderOptions::Codex(options)
        }
        Kind::ClaudeCode => {
            let mut options = ClaudeOptions::default();
            options.reasoning_effort = effort.and_then(claude_effort_to);
            ProviderOptions::Claude(options)
        }
        Kind::Ollama => {
            let mut options = OllamaOptions::default();
            options.think = Some(backend.think);
            options.reasoning_effort = effort.and_then(ollama_effort);
            options.prediction_limit = Some(prediction_limit);
            ProviderOptions::Ollama(options)
        }
        Kind::Omlx => {
            let mut options = OmlxOptions::default();
            options.enable_thinking = Some(backend.think);
            options.reasoning_effort = match Effort::omlx_qwen4(model, effort) {
                Some(Effort::Off) => Some(OmlxReasoningEffort::Off),
                Some(Effort::Low) => Some(OmlxReasoningEffort::Low),
                Some(Effort::High) => Some(OmlxReasoningEffort::High),
                Some(Effort::ExtraHigh) => Some(OmlxReasoningEffort::ExtraHigh),
                _ => None,
            };
            ProviderOptions::Omlx(options)
        }
    }
}

fn uses_local_ollama(backend: &Backend, task: Task) -> bool {
    backend.kind == Kind::Ollama && task.ollama_local()
}

pub fn task_options(
    backend: &Backend,
    model: &str,
    effort: Option<Effort>,
    task: Task,
) -> ProviderOptions {
    if uses_local_ollama(backend, task) {
        // Ollama counts thinking tokens against the prediction limit.
        let prediction_limit = match (task, backend.think) {
            (Task::BuildTriples | Task::PlaceConcepts, true) => 4096,
            (Task::BuildTriples | Task::PlaceConcepts, false) => 2048,
            // A review answers every finding with a reason.
            (Task::ReviewTriples, true) => 8192,
            (Task::ReviewTriples, false) => 4096,
            (_, true) => 3072,
            (_, false) => 1024,
        };
        let mut options = OllamaLocalOptions::new(
            if matches!(
                task,
                Task::BuildTriples | Task::ReviewTriples | Task::PlaceConcepts
            ) {
                16384
            } else {
                4096
            },
            300,
            backend.think,
            prediction_limit,
            0.0,
        );
        options.reasoning_effort = effort.and_then(ollama_effort);
        ProviderOptions::OllamaLocal(options)
    } else {
        options(
            backend,
            model,
            effort,
            if backend.kind == Kind::Ollama && backend.think {
                3072
            } else {
                1024
            },
        )
    }
}

fn request_shape(
    backend: &Backend,
    model: &str,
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
    request.options = task_options(backend, model, effort, task);
    request
}

/// Qualify the planning schema on the actual tools-off Ask profile.
pub async fn ask_schema_supported(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
    effort: Option<Effort>,
) -> bool {
    let profile = host.task_profile(backend, model, Task::Answer);
    let Ok(report) = client.capabilities(&profile, None).await else {
        return false;
    };
    convert(report.support(&request_shape(
        backend,
        model,
        Shape::Text { schema: true },
        effort,
        Task::Answer,
    ))) == Support::Supported
}

/// Asks alt-ai once for a backend and model, then answers each task's shape.
/// Tasks with no connector path are left out.
pub async fn support(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
    tasks: &[(Task, Option<Effort>)],
) -> Vec<(Task, Support)> {
    let tasks: Vec<_> = tasks
        .iter()
        .map(|(task, effort)| (*task, effort.clone(), false))
        .collect();
    support_evidence(client, host, backend, model, &tasks)
        .await
        .into_iter()
        .map(|(task, evidence)| (task, evidence.support))
        .collect()
}

pub struct TaskSupport {
    pub support: Support,
    pub version: Option<String>,
    pub formats: Vec<PhotoFormat>,
}

impl TaskSupport {
    pub fn unknown(reason: Unknown) -> Self {
        Self {
            support: Support::Unknown(reason),
            version: None,
            formats: Vec::new(),
        }
    }
}

pub async fn support_evidence(
    client: &Client,
    host: &Host,
    backend: &Backend,
    model: &str,
    tasks: &[(Task, Option<Effort>, bool)],
) -> Vec<(Task, TaskSupport)> {
    let mut standard = None;
    let mut local_photo = None;
    let mut results = Vec::with_capacity(tasks.len());
    for (task, effort, explicit) in tasks.iter().cloned() {
        let Some(shape) = task.shape(backend.kind) else {
            continue;
        };
        let slot = if uses_local_ollama(backend, task) {
            if agr_domain::ai::endpoint_parts(&backend.endpoint).0 == "localhost" {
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
        let failed = [
            report.check.configuration,
            report.check.transport,
            report.check.authentication,
            report.check.model,
        ]
        .contains(&alt_ai::StageStatus::Failed);
        if let Some(effort) = &effort {
            let permitted = match backend.kind {
                Kind::Codex if explicit || *effort == Effort::Off => {
                    matches!(&report.reasoning, ModelReasoning::Codex { supported, .. } if effort_to(effort.clone()).is_some_and(|native| supported.contains(&native)))
                }
                Kind::Codex => effort_to(effort.clone()).is_some(),
                Kind::ClaudeCode => match &report.reasoning {
                    ModelReasoning::Claude { supported } if *effort == Effort::Off => {
                        let levels: Vec<_> = supported
                            .iter()
                            .copied()
                            .filter_map(claude_effort_from)
                            .collect();
                        report.check.authentication == alt_ai::StageStatus::Passed
                            && claude_off_supported(model, &levels)
                    }
                    ModelReasoning::Claude { supported } => claude_effort_to(effort.clone())
                        .is_some_and(|value| supported.contains(&value)),
                    _ => false,
                },
                Kind::Ollama => ollama_efforts(backend, model, uses_local_ollama(backend, task))
                    .contains(effort),
                Kind::Omlx => {
                    Effort::omlx_qwen4(model, None).is_some() && Effort::OMLX_QWEN4.contains(effort)
                }
            };
            if !permitted {
                results.push((
                    task,
                    TaskSupport {
                        // A failed check reports no levels, which says nothing about the effort.
                        support: if failed {
                            Support::Unknown(Unknown::ObservationFailed)
                        } else {
                            Support::Unsupported(Unsupported::Incompatible)
                        },
                        version,
                        formats: vec![],
                    },
                ));
                continue;
            }
        }
        let check = |shape| {
            convert(report.support(&request_shape(backend, model, shape, effort.clone(), task)))
        };
        let mut support = check(shape);
        let mut formats = Vec::new();
        if task == Task::BuildTriples && failed {
            support = Support::Unknown(Unknown::ObservationFailed);
        } else if task == Task::VideoDescription {
            // Frames are always PNG.
            if support == Support::Supported {
                formats.push(PhotoFormat::Png);
            }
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

/// Treat baseline, verified and explicitly admitted unqualified answers as
/// supported. A capability check sends no content and leaves inference unknown.
/// **Test Backend** shows readiness.
pub fn convert(answer: Result<alt_ai::Support, alt_ai::Error>) -> Support {
    use alt_ai::{Support as S, UnknownReason as U, UnsupportedReason as N};
    match answer {
        Ok(S::Baseline | S::Verified | S::AllowedUnqualified) => Support::Supported,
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
        Err(
            alt_ai::Error::CapabilityUnavailable(_)
            | alt_ai::Error::CapabilityCombinationUnavailable(_),
        ) => Support::Unknown(Unknown::Unqualified),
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
    let mut request = Request::text(agr_domain::prompts::BACKEND_TEST.template.as_str());
    // Ollama counts thinking against the limit, so a thinking reply needs room.
    request.options = options(backend, model, None, if backend.think { 1024 } else { 16 });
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
    use agr_domain::ai::Grants;
    use agr_platform::testing::TempDirectory;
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
            let shape = request_shape(&row, model, task.shape(Kind::Ollama).unwrap(), None, task);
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
    fn ollama_reviews_have_room_for_every_finding() {
        let mut row = Backend::new("local".into(), Kind::Ollama);
        for (think, limit) in [(false, 4096), (true, 8192)] {
            row.think = think;
            let task = Task::ReviewTriples;
            let shape = request_shape(&row, "model", task.shape(Kind::Ollama).unwrap(), None, task);
            // The local route takes text output only.
            assert!(!shape.json_schema);
            let ProviderOptions::OllamaLocal(options) = shape.options else {
                panic!("{:?}", shape.options)
            };
            assert_eq!((options.num_ctx, options.prediction_limit), (16384, limit));
        }
    }

    /// Answers `/api/show` with other thinking values for the local-only form.
    fn thinking_server() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (mut request, mut buffer) = (String::new(), [0; 1024]);
                while !request.ends_with('}') {
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                }
                assert!(request.starts_with("POST /api/show "));
                let (_, body) = request.split_once("\r\n\r\n").unwrap();
                let body: serde_json::Value = serde_json::from_str(body).unwrap();
                let (status, reply) = match body["model"].as_str().unwrap() {
                    "vision" => ("200 OK", r#"{"thinking":{"values":[true,false,"deep"]}}"#),
                    "vision:local" => ("200 OK", r#"{"thinking":{"values":[false]}}"#),
                    "plain" => ("200 OK", "{}"),
                    _ => ("404 Not Found", r#"{"error":"missing"}"#),
                };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        format!("http://{address}")
    }

    #[test]
    fn ollama_offers_each_task_the_efforts_its_support_check_accepts() {
        let mut row = Backend::new("local".into(), Kind::Ollama);
        row.endpoint = thinking_server();
        let listed = ollama_efforts(&row, "vision", false);
        let local = ollama_efforts(&row, "vision", true);
        assert_eq!(
            listed,
            [Effort::Off, Effort::On, Effort::Named("deep".into())]
        );
        assert_eq!(local, [Effort::Off]);
        for model in ["plain", "missing"] {
            assert!(ollama_efforts(&row, model, false).is_empty(), "{model}");
        }
        assert!(ollama_efforts(&row, "vision:cloud", true).is_empty());

        let model = ModelDescriptor {
            id: "vision".into(),
            display_name: None,
            efforts: listed,
            local_efforts: Some(local),
            default_effort: None,
        };
        for task in Task::ALL {
            assert_eq!(
                model.efforts_for(task),
                ollama_efforts(&row, "vision", uses_local_ollama(&row, task)),
                "{task:?}"
            );
        }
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
                let shape = request_shape(
                    &row,
                    "vision",
                    task.shape(kind).unwrap(),
                    effort.clone(),
                    task,
                );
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
                assert_eq!(shape.options, task_options(&row, "vision", effort, task));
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
      printf '{{"id":%s,"result":{{"data":[{{"model":"gpt-5.6-luna","displayName":"Luna","inputModalities":["text","image"],"supportedReasoningEfforts":[{{"reasoningEffort":"none"}},{{"reasoningEffort":"low"}},{{"reasoningEffort":"high"}},{{"reasoningEffort":"max"}}],"defaultReasoningEffort":"high"}},{{"model":"plain"}}],"nextCursor":null}}}}\n' "$id" ;;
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
            let ProviderOptions::Ollama(sent) = options(&row, "other", None, 16) else {
                panic!("not Ollama options");
            };
            assert_eq!(sent.think, Some(think));
            let row = row.with_kind(Kind::Omlx);
            let row = Backend { think, ..row };
            let ProviderOptions::Omlx(sent) = options(&row, "other", None, 16) else {
                panic!("not oMLX options");
            };
            assert_eq!(sent.enable_thinking, Some(think));
            assert_eq!(sent.reasoning_effort, None);
        }
    }

    #[test]
    fn qwen4_preset_effort_reaches_every_task_request() {
        let model = "Qwen4-35B-A3B-oQ6e-mtp:image-analysis-optimized";
        let mut backend = Backend::new("local".into(), Kind::Omlx);
        for think in [false, true] {
            backend.think = think;
            for task in Task::ALL {
                for (saved, expected) in [
                    (None, OmlxReasoningEffort::High),
                    (Some(Effort::Low), OmlxReasoningEffort::Low),
                    (Some(Effort::High), OmlxReasoningEffort::High),
                    (Some(Effort::ExtraHigh), OmlxReasoningEffort::ExtraHigh),
                ] {
                    let shape = request_shape(
                        &backend,
                        model,
                        task.shape(Kind::Omlx).unwrap(),
                        saved.clone(),
                        task,
                    );
                    let options = task_options(&backend, model, saved, task);
                    assert_eq!(shape.options, options);
                    let ProviderOptions::Omlx(options) = options else {
                        panic!("expected oMLX options");
                    };
                    assert_eq!(options.enable_thinking, Some(think));
                    assert_eq!(options.reasoning_effort, Some(expected));
                }
            }
        }
    }

    #[test]
    fn explicit_off_reaches_the_provider_options_for_both_media_tasks() {
        for task in [Task::PhotoDescription, Task::VideoDescription] {
            let mut row = Backend::new("local".into(), Kind::Omlx);
            row.think = false;
            let ProviderOptions::Omlx(options) =
                task_options(&row, "Qwen4-35B:preset", Some(Effort::Off), task)
            else {
                panic!("expected oMLX")
            };
            assert_eq!(options.reasoning_effort, Some(OmlxReasoningEffort::Off));
            assert_eq!(options.enable_thinking, Some(false));
            row = row.with_kind(Kind::Ollama);
            let ProviderOptions::OllamaLocal(options) =
                task_options(&row, "vision", Some(Effort::Off), task)
            else {
                panic!("expected local Ollama")
            };
            assert_eq!(options.reasoning_effort, Some(OllamaReasoningEffort::Off));
            assert_eq!(options.prediction_limit, 1024);
            row = row.with_kind(Kind::Codex);
            let ProviderOptions::Codex(options) =
                task_options(&row, "vision", Some(Effort::Off), task)
            else {
                panic!("expected Codex")
            };
            assert_eq!(options.reasoning_effort, Some(ReasoningEffort::Off));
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
            (Ok(S::AllowedUnqualified), Support::Supported),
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
        let logger = Arc::new(
            AppLog::start_with_level(logs.clone(), agr_platform::app_log::Level::Trace).unwrap(),
        );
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
                    efforts: vec![Effort::Off, Effort::Low, Effort::High, Effort::Max],
                    local_efforts: None,
                    default_effort: Some(Effort::High),
                },
                ModelDescriptor {
                    id: "plain".into(),
                    display_name: None,
                    efforts: vec![],
                    local_efforts: None,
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
    fn lists_the_pinned_claude_model_efforts_behind_a_picker_alias() {
        let fixture = fixture();
        let row = Backend::new("claude".into(), Kind::ClaudeCode);
        let path = fixture.host.search_path[0].join("claude");
        let control = r#"{"type":"control_response","response":{"subtype":"success","request_id":"models","response":{"models":[{"value":"sonnet","resolvedModel":"claude-sonnet-4-6","supportedEffortLevels":["low","high"]}]}}}"#;
        fs::write(
            &path,
            format!(
                "#!/bin/sh\ncase \"$1\" in\n--version) echo '2.1.334 (Claude Code)'; exit ;;\nauth) echo '{{\"loggedIn\":true}}'; exit ;;\nesac\nIFS= read -r line || exit 1\nprintf '%s\\n' '{control}'\ncat >/dev/null\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let client = fixture.host.client();
        let models = block_on(list_models(&client, &fixture.host, &row)).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(Some(models[0].id.as_str()), Kind::ClaudeCode.pinned_model());
        assert_eq!(models[0].efforts, [Effort::Off, Effort::Low, Effort::High]);

        fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
        assert_eq!(
            block_on(list_models(&client, &fixture.host, &row)),
            Err(ListError::Unavailable)
        );
        let evidence = block_on(support_evidence(
            &client,
            &fixture.host,
            &row,
            &models[0].id,
            &[(Task::Answer, Some(Effort::Off), true)],
        ));
        assert_eq!(
            evidence[0].1.support,
            Support::Unknown(Unknown::ObservationFailed),
            "a failed check is not an incompatible effort"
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
            &fixture.host.client(),
            &fixture.host,
            &codex_row(&fixture),
        ));
        assert_eq!(listed, Err(ListError::Unavailable));
        // alt-ai bounds the listing by the profile's 15-second startup limit.
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn allows_unqualified_codex_models_efforts_and_versions() {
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
                    (Task::PhotoDescription, Support::Supported),
                    (Task::VideoDescription, Support::Supported),
                    (Task::Answer, Support::Supported),
                ],
                "{version}"
            );
        }
        let other = block_on(support(&client, &fixture.host, &row, "plain", &tasks));
        assert_eq!(other[0].1, Support::Supported);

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
            assert_eq!(answer, Support::Supported, "{task:?}");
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
