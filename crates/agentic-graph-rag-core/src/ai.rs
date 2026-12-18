//! AI backends, task assignments, and the rules that decide whether a task can
//! run. Settings and job workers share these rules. Nothing here contacts a
//! provider: the desktop adapter turns alt-ai answers into [`Support`].

use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

pub const DEFAULT_CALL_LIMIT: u32 = 10_000;
pub const MAX_CALL_LIMIT: u32 = 10_000_000;
pub const MAX_THROTTLE_SECONDS: u32 = 3600;
pub const OLLAMA_ENDPOINT: &str = "http://127.0.0.1:8186";
pub const OMLX_ENDPOINT: &str = "http://127.0.0.1:8196";
const ALIAS_LIMIT: usize = 32;

/// Tasks whose workflow milestone has enabled dispatch.
pub const ENABLED_TASKS: &[Task] = &[Task::PhotoDescription, Task::BuildTriples];

/// A backend type. To add one, add a variant, its entry in [`Kind::ALL`] and
/// [`Kind::spec`], and its connector arms in the desktop adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Codex,
    ClaudeCode,
    /// Native Ollama chat at a loopback endpoint the owner can change.
    Ollama,
    /// oMLX Chat Completions at a loopback IP address the owner can change.
    Omlx,
}

/// How a backend type treats **Read files** and **Run commands**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantPolicy {
    /// The type can't read files or run commands, so rows have no controls.
    None,
    /// Both start off. A task runs only with the access it needs.
    Optional,
}

impl GrantPolicy {
    pub fn code(self) -> &'static str {
        match self {
            GrantPolicy::None => "none",
            GrantPolicy::Optional => "optional",
        }
    }
}

/// What the app knows about a backend type, apart from how alt-ai reaches it.
#[derive(Debug, PartialEq, Eq)]
pub struct KindSpec {
    /// Stored in preferences. Never change a shipped code.
    pub code: &'static str,
    pub label: &'static str,
    /// Placeholder for the **Profile Home** field, or `None` when rows have none.
    pub home_hint: Option<&'static str>,
    /// The fixed endpoint new rows use, or `None` when the type has none.
    pub endpoint: Option<&'static str>,
    /// The model alt-ai qualified, or `None` when the backend lists its models.
    pub pinned_model: Option<&'static str>,
    pub grants: GrantPolicy,
    /// Whether requests ask for a JSON schema result.
    pub schema: bool,
    /// Whether each call consumes a unit of the job's call limit.
    pub metered: bool,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Codex, Kind::ClaudeCode, Kind::Ollama, Kind::Omlx];

    pub fn spec(self) -> &'static KindSpec {
        match self {
            Kind::Codex => &KindSpec {
                code: "codex",
                label: "Codex App Server - Remote",
                home_hint: Some("~/.codex"),
                endpoint: None,
                pinned_model: None,
                grants: GrantPolicy::Optional,
                schema: true,
                metered: true,
            },
            Kind::ClaudeCode => &KindSpec {
                code: "claude_code",
                label: "Claude Code print mode - Remote",
                home_hint: None,
                endpoint: None,
                pinned_model: Some("claude-sonnet-4-6"),
                grants: GrantPolicy::Optional,
                schema: true,
                metered: true,
            },
            Kind::Ollama => &KindSpec {
                code: "ollama",
                label: "Ollama native chat - Local",
                home_hint: None,
                endpoint: Some(OLLAMA_ENDPOINT),
                pinned_model: None,
                grants: GrantPolicy::None,
                schema: false,
                metered: false,
            },
            Kind::Omlx => &KindSpec {
                code: "omlx",
                label: "oMLX Chat Completions - Local",
                home_hint: None,
                endpoint: Some(OMLX_ENDPOINT),
                pinned_model: None,
                grants: GrantPolicy::None,
                // alt-ai v5.4.0 qualifies oMLX schema output for text only.
                schema: true,
                metered: false,
            },
        }
    }

    pub fn code(self) -> &'static str {
        self.spec().code
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    pub fn pinned_model(self) -> Option<&'static str> {
        self.spec().pinned_model
    }

    pub fn has_grants(self) -> bool {
        self.spec().grants != GrantPolicy::None
    }

    pub fn has_home(self) -> bool {
        self.spec().home_hint.is_some()
    }

    /// Whether rows have a host, a port, and **Allow thinking**.
    pub fn has_endpoint(self) -> bool {
        self.spec().endpoint.is_some()
    }
}

/// File and command access. Running commands implies reading files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    pub read_files: bool,
    pub run_commands: bool,
}

impl Grants {
    pub fn with_read_files(self, on: bool) -> Self {
        Self {
            read_files: on,
            run_commands: self.run_commands && on,
        }
    }

    pub fn with_run_commands(self, on: bool) -> Self {
        Self {
            read_files: self.read_files || on,
            run_commands: on,
        }
    }

    pub fn covers(self, needed: Grants) -> bool {
        (self.read_files || !needed.read_files) && (self.run_commands || !needed.run_commands)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backend {
    pub id: String,
    pub alias: String,
    pub kind: Kind,
    /// Increases when the type or profile home changes, so providers and
    /// resolved profiles from before the change are not reused.
    pub revision: u64,
    /// Codex only. The text the owner entered, validated by [`profile_home`].
    pub profile_home: String,
    /// Ollama and oMLX only. Built by [`ollama_endpoint`] or [`omlx_endpoint`]
    /// when the owner edits it.
    pub endpoint: String,
    /// Ollama and oMLX only. Whether the model may think before it answers.
    pub think: bool,
    pub grants: Grants,
}

impl Backend {
    pub fn new(id: String, kind: Kind) -> Self {
        Self {
            id,
            alias: String::new(),
            kind,
            revision: 1,
            profile_home: String::new(),
            endpoint: kind.spec().endpoint.unwrap_or_default().into(),
            think: false,
            grants: Grants::default(),
        }
    }

    /// The same row as another type. Type-specific fields start over.
    pub fn with_kind(&self, kind: Kind) -> Self {
        Self {
            alias: self.alias.clone(),
            ..Self::new(self.id.clone(), kind)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AliasError {
    Empty,
    TooLong,
    Characters,
    Duplicate,
}

impl AliasError {
    pub fn code(self) -> &'static str {
        match self {
            AliasError::Empty => "alias_empty",
            AliasError::TooLong => "alias_too_long",
            AliasError::Characters => "alias_characters",
            AliasError::Duplicate => "alias_duplicate",
        }
    }
}

/// Checks an alias against the aliases of every other row.
pub fn alias_error<'a>(
    alias: &str,
    others: impl IntoIterator<Item = &'a str>,
) -> Option<AliasError> {
    if alias.is_empty() {
        Some(AliasError::Empty)
    } else if !alias
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        Some(AliasError::Characters)
    } else if alias.len() > ALIAS_LIMIT {
        Some(AliasError::TooLong)
    } else if others
        .into_iter()
        .any(|other| other.eq_ignore_ascii_case(alias))
    {
        Some(AliasError::Duplicate)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndpointError {
    HostEmpty,
    /// The connection is plain HTTP, so only this Mac is allowed.
    HostNotLocal,
    /// oMLX needs a literal loopback IP address, not a name such as `localhost`.
    HostNotIp,
    PortInvalid,
}

impl EndpointError {
    pub fn code(self) -> &'static str {
        match self {
            EndpointError::HostEmpty => "host_empty",
            EndpointError::HostNotLocal => "host_not_local",
            EndpointError::HostNotIp => "host_not_ip",
            EndpointError::PortInvalid => "port_invalid",
        }
    }
}

/// Builds an Ollama endpoint from a host on this Mac and a port.
pub fn ollama_endpoint(host: &str, port: &str) -> Result<String, EndpointError> {
    let host = host.trim();
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    if host.is_empty() {
        return Err(EndpointError::HostEmpty);
    }
    let ip = host.parse::<std::net::IpAddr>().ok();
    if !(host.eq_ignore_ascii_case("localhost") || ip.is_some_and(|ip| ip.is_loopback())) {
        return Err(EndpointError::HostNotLocal);
    }
    let port = port
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or(EndpointError::PortInvalid)?;
    Ok(match ip {
        Some(std::net::IpAddr::V6(ip)) => format!("http://[{ip}]:{port}"),
        _ => format!("http://{}:{port}", host.to_ascii_lowercase()),
    })
}

/// Builds an oMLX endpoint. alt-ai accepts only a literal loopback IP address.
pub fn omlx_endpoint(host: &str, port: &str) -> Result<String, EndpointError> {
    let endpoint = ollama_endpoint(host, port)?;
    if endpoint_parts(&endpoint).0 == "localhost" {
        return Err(EndpointError::HostNotIp);
    }
    Ok(endpoint)
}

/// The host and port of an endpoint [`ollama_endpoint`] or [`omlx_endpoint`] built.
pub fn endpoint_parts(endpoint: &str) -> (String, String) {
    let address = endpoint.strip_prefix("http://").unwrap_or(endpoint);
    let (host, port) = address.rsplit_once(':').unwrap_or((address, ""));
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    (host.into(), port.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeError {
    Empty,
    Relative,
    Missing,
    NotFolder,
}

impl HomeError {
    pub fn code(self) -> &'static str {
        match self {
            HomeError::Empty => "home_empty",
            HomeError::Relative => "home_relative",
            HomeError::Missing => "home_missing",
            HomeError::NotFolder => "home_not_folder",
        }
    }
}

/// Expands a leading `~/` and requires an absolute path. The caller checks
/// that the path is an existing folder.
pub fn profile_home(text: &str, home: &Path) -> Result<PathBuf, HomeError> {
    if text.is_empty() {
        return Err(HomeError::Empty);
    }
    let path = match text.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(text),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(HomeError::Relative)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallLimitError {
    Number,
    Range,
}

/// Parses a whole number from 1 to [`MAX_CALL_LIMIT`].
pub fn call_limit(text: &str) -> Result<u32, CallLimitError> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CallLimitError::Number);
    }
    match text.parse::<u32>() {
        Ok(value @ 1..=MAX_CALL_LIMIT) => Ok(value),
        _ => Err(CallLimitError::Range),
    }
}

/// The pause after each AI call of a job.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Throttle {
    /// Half the time the call took.
    Auto,
    Seconds(u32),
    #[default]
    Off,
}

impl Throttle {
    /// Parses `auto`, or whole seconds from 0 to [`MAX_THROTTLE_SECONDS`].
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text == "auto" {
            return Some(Self::Auto);
        }
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        match text.parse::<u32>().ok()? {
            0 => Some(Self::Off),
            seconds @ 1..=MAX_THROTTLE_SECONDS => Some(Self::Seconds(seconds)),
            _ => None,
        }
    }

    pub fn code(self) -> String {
        match self {
            Self::Auto => "auto".into(),
            Self::Seconds(seconds) => seconds.to_string(),
            Self::Off => "0".into(),
        }
    }

    /// The pause after a call that took `took`.
    pub fn pause(self, took: Duration) -> Duration {
        match self {
            Self::Auto => took / 2,
            Self::Seconds(seconds) => Duration::from_secs(seconds.into()),
            Self::Off => Duration::ZERO,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effort {
    Low,
    Medium,
    High,
    ExtraHigh,
}

impl Effort {
    pub const ALL: [Effort; 4] = [Effort::Low, Effort::Medium, Effort::High, Effort::ExtraHigh];

    pub fn code(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::ExtraHigh => "xhigh",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effort| effort.code() == code)
    }
}

/// A model that a Codex installation lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelDescriptor {
    pub id: String,
    pub display_name: Option<String>,
    pub efforts: Vec<Effort>,
    pub default_effort: Option<Effort>,
}

/// AI task categories in workflow order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Task {
    /// The title and description of a photo, generated by one request.
    PhotoDescription,
    /// The title and description of a video, generated by one request.
    VideoDescription,
    BuildTriples,
    ReviewTriples,
    Answer,
}

/// How a task's request uses a backend, without its content. Every request is
/// one-shot with a single user message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Text {
        schema: bool,
    },
    /// Text followed by one image.
    Image {
        media_type: &'static str,
        schema: bool,
    },
}

impl Task {
    pub const ALL: [Task; 5] = [
        Task::PhotoDescription,
        Task::VideoDescription,
        Task::BuildTriples,
        Task::ReviewTriples,
        Task::Answer,
    ];

    pub fn id(self) -> &'static str {
        match self {
            // The ids predate the combined title and description request, and
            // saved assignments, frozen job profiles and task keys keep them.
            Task::PhotoDescription => "photo_description",
            Task::VideoDescription => "video_description",
            Task::BuildTriples => "build_triples",
            Task::ReviewTriples => "review_triples",
            Task::Answer => "answer",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|task| task.id() == id)
    }

    /// Access the task needs. No task in the catalog needs any.
    pub fn needs(self) -> Grants {
        Grants::default()
    }

    /// The request shape on a backend type, or `None` for video tasks, whose
    /// frame shape P1-M16 defines.
    pub fn shape(self, kind: Kind) -> Option<Shape> {
        let schema = kind.spec().schema;
        match self {
            Task::VideoDescription => None,
            Task::PhotoDescription | Task::ReviewTriples => Some(Shape::Image {
                media_type: "image/png",
                // alt-ai v5.4.0 has no qualified oMLX image and schema combination.
                schema: schema && kind != Kind::Omlx,
            }),
            Task::BuildTriples | Task::Answer => Some(Shape::Text { schema }),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assignment {
    pub backend: Option<String>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub backends: Vec<Backend>,
    pub assignments: BTreeMap<Task, Assignment>,
    pub call_limit: u32,
    pub throttle: Throttle,
    pub look_up_capture_places: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            backends: vec![],
            assignments: BTreeMap::new(),
            call_limit: DEFAULT_CALL_LIMIT,
            throttle: Throttle::Off,
            look_up_capture_places: true,
        }
    }
}

impl Preferences {
    pub fn backend(&self, id: &str) -> Option<&Backend> {
        self.backends.iter().find(|backend| backend.id == id)
    }

    pub fn assignment(&self, task: Task) -> Assignment {
        self.assignments.get(&task).cloned().unwrap_or_default()
    }

    /// Aliases of every row except `id`.
    pub fn other_aliases<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a str> {
        self.backends
            .iter()
            .filter(move |backend| backend.id != id)
            .map(|backend| backend.alias.as_str())
    }

    /// Adds or replaces a validated row. A new type or profile home clears its
    /// grants and moves it to a new revision.
    pub fn put_backend(&mut self, mut backend: Backend) {
        match self.backends.iter_mut().find(|row| row.id == backend.id) {
            Some(row) => {
                if row.kind != backend.kind || row.profile_home != backend.profile_home {
                    backend.grants = Grants::default();
                    backend.revision = row.revision + 1;
                } else if row.endpoint != backend.endpoint || row.think != backend.think {
                    backend.revision = row.revision + 1;
                }
                if !backend.kind.has_grants() {
                    backend.grants = Grants::default();
                }
                *row = backend;
            }
            None => self.backends.push(backend),
        }
    }

    /// Assignments keep the removed ID, so they report it as unavailable.
    pub fn remove_backend(&mut self, id: &str) {
        self.backends.retain(|backend| backend.id != id);
    }

    pub fn set_grants(&mut self, id: &str, grants: Grants) {
        if let Some(backend) = self.backends.iter_mut().find(|row| row.id == id)
            && backend.kind.has_grants()
        {
            backend.grants = grants;
        }
    }

    /// Choosing another backend clears the model and effort.
    pub fn assign(&mut self, task: Task, backend: &str) {
        let assignment = self.assignments.entry(task).or_default();
        if assignment.backend.as_deref() != Some(backend) {
            *assignment = Assignment {
                backend: Some(backend.into()),
                ..Assignment::default()
            };
        }
    }

    pub fn assign_all(&mut self, backend: &str) {
        for task in Task::ALL {
            self.assign(task, backend);
        }
    }

    /// Keeps the effort if the new model offers it, or else takes the model's
    /// default. Without a listing, the effort is kept.
    pub fn set_model(&mut self, task: Task, model: &str, listed: Option<&[ModelDescriptor]>) {
        let assignment = self.assignments.entry(task).or_default();
        if let Some(descriptor) = listed.and_then(|models| models.iter().find(|m| m.id == model))
            && !assignment
                .effort
                .is_some_and(|effort| descriptor.efforts.contains(&effort))
        {
            assignment.effort = descriptor.default_effort;
        }
        assignment.model = Some(model.into());
    }

    pub fn set_effort(&mut self, task: Task, effort: Effort) {
        self.assignments.entry(task).or_default().effort = Some(effort);
    }

    /// Validates stored preferences, given with their field names. Any broken
    /// rule rejects the whole set.
    pub fn from_value(value: &Value) -> Option<Self> {
        let text = |value: &Value, key: &str| value.get(key)?.as_str().map(str::to_owned);
        let flag = |value: &Value, key: &str| value.get(key)?.as_bool();
        let call_limit = u32::try_from(value.get("call_limit")?.as_u64()?)
            .ok()
            .filter(|limit| (1..=MAX_CALL_LIMIT).contains(limit))?;
        let mut preferences = Preferences {
            call_limit,
            throttle: Throttle::parse(value.get("throttle")?.as_str()?)?,
            look_up_capture_places: match value.get("look_up_capture_places") {
                Some(value) => value.as_bool()?,
                None => true,
            },
            ..Preferences::default()
        };
        for row in value.get("backends")?.as_array()? {
            let kind = Kind::parse(&text(row, "type")?)?;
            let backend = Backend {
                id: text(row, "id").filter(|id| !id.is_empty())?,
                alias: text(row, "alias")?,
                kind,
                revision: row.get("revision")?.as_u64()?,
                profile_home: text(row, "profile_home")?,
                endpoint: text(row, "endpoint")?,
                think: flag(row, "think")?,
                grants: Grants::default()
                    .with_read_files(flag(row, "read_files")?)
                    .with_run_commands(flag(row, "run_commands")?),
            };
            let valid = alias_error(&backend.alias, preferences.other_aliases(&backend.id))
                .is_none()
                && preferences.backend(&backend.id).is_none()
                && (kind.has_grants() || backend.grants == Grants::default())
                && (kind.spec().endpoint.is_none() || !backend.endpoint.is_empty())
                && (kind.has_endpoint() || !backend.think);
            if !valid {
                return None;
            }
            preferences.backends.push(backend);
        }
        for (id, row) in value.get("assignments")?.as_object()? {
            let optional = |key| match row.get(key)? {
                Value::Null => Some(None),
                Value::String(text) if !text.is_empty() => Some(Some(text.clone())),
                _ => None,
            };
            let effort = match optional("effort")? {
                Some(code) => Some(Effort::parse(&code)?),
                None => None,
            };
            preferences.assignments.insert(
                Task::parse(id)?,
                Assignment {
                    backend: optional("backend")?,
                    model: optional("model")?,
                    effort,
                },
            );
        }
        Some(preferences)
    }
}

/// Whether a backend can carry a task's request, as alt-ai answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Supported,
    Unsupported(Unsupported),
    Unknown(Unknown),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    NoConnectorPath,
    ProfilePolicy,
    ProviderVersion,
    ModelUnavailable,
    Incompatible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    ObservationFailed,
    Expired,
    Unqualified,
    Ambiguous,
    InvalidProfile,
    LocalPhotoEndpoint,
    /// A model the profile cannot select, or a shape it cannot represent.
    InvalidRequest,
    ConnectorUnavailable,
    /// An answer this app does not recognize.
    Unrecognized,
}

/// Why a model listing is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    /// The command is missing, failed, or did not answer in time.
    Unavailable,
    InvalidProfile,
}

/// Why a task cannot run yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitReason {
    ChooseBackend,
    BackendRemoved,
    ChooseModel,
    ChooseEffort,
    ModelNotListed,
    EffortNotListed,
    ModelList(ListError),
    /// P1-M16 defines the video frame shape.
    VideoFrames,
    NeedsGrants,
    Unsupported(Unsupported),
    Unknown(Unknown),
    NotEnabled,
}

impl WaitReason {
    pub const ALL: [WaitReason; 25] = [
        WaitReason::ChooseBackend,
        WaitReason::BackendRemoved,
        WaitReason::ChooseModel,
        WaitReason::ChooseEffort,
        WaitReason::ModelNotListed,
        WaitReason::EffortNotListed,
        WaitReason::ModelList(ListError::Unavailable),
        WaitReason::ModelList(ListError::InvalidProfile),
        WaitReason::VideoFrames,
        WaitReason::NeedsGrants,
        WaitReason::Unsupported(Unsupported::NoConnectorPath),
        WaitReason::Unsupported(Unsupported::ProfilePolicy),
        WaitReason::Unsupported(Unsupported::ProviderVersion),
        WaitReason::Unsupported(Unsupported::ModelUnavailable),
        WaitReason::Unsupported(Unsupported::Incompatible),
        WaitReason::Unknown(Unknown::ObservationFailed),
        WaitReason::Unknown(Unknown::Expired),
        WaitReason::Unknown(Unknown::Unqualified),
        WaitReason::Unknown(Unknown::Ambiguous),
        WaitReason::Unknown(Unknown::InvalidProfile),
        WaitReason::Unknown(Unknown::LocalPhotoEndpoint),
        WaitReason::Unknown(Unknown::InvalidRequest),
        WaitReason::Unknown(Unknown::ConnectorUnavailable),
        WaitReason::Unknown(Unknown::Unrecognized),
        WaitReason::NotEnabled,
    ];

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.code() == code)
    }

    pub fn code(self) -> &'static str {
        match self {
            WaitReason::ChooseBackend => "choose_backend",
            WaitReason::BackendRemoved => "backend_removed",
            WaitReason::ChooseModel => "choose_model",
            WaitReason::ChooseEffort => "choose_effort",
            WaitReason::ModelNotListed => "model_not_listed",
            WaitReason::EffortNotListed => "effort_not_listed",
            WaitReason::ModelList(ListError::Unavailable) => "list_unavailable",
            WaitReason::ModelList(ListError::InvalidProfile) => "list_invalid_profile",
            WaitReason::VideoFrames => "video_frames",
            WaitReason::NeedsGrants => "needs_grants",
            WaitReason::Unsupported(reason) => match reason {
                Unsupported::NoConnectorPath => "no_connector_path",
                Unsupported::ProfilePolicy => "profile_policy",
                Unsupported::ProviderVersion => "provider_version",
                Unsupported::ModelUnavailable => "model_unavailable",
                Unsupported::Incompatible => "incompatible",
            },
            WaitReason::Unknown(reason) => match reason {
                Unknown::ObservationFailed => "observation_failed",
                Unknown::Expired => "expired",
                Unknown::Unqualified => "unqualified",
                Unknown::Ambiguous => "ambiguous",
                Unknown::InvalidProfile => "invalid_profile",
                Unknown::LocalPhotoEndpoint => "local_photo_endpoint",
                Unknown::InvalidRequest => "invalid_request",
                Unknown::ConnectorUnavailable => "connector_unavailable",
                Unknown::Unrecognized => "unrecognized",
            },
            WaitReason::NotEnabled => "not_enabled",
        }
    }
}

/// An immutable snapshot of what a task runs on. Later Settings edits do not
/// change it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub task: Task,
    pub backend: String,
    pub revision: u64,
    pub kind: Kind,
    pub profile_home: String,
    pub endpoint: String,
    pub think: bool,
    pub model: String,
    pub effort: Option<Effort>,
    pub grants: Grants,
}

/// The profile a task would use, before its support is known. Settings uses
/// this to decide what to ask alt-ai.
pub fn candidate(preferences: &Preferences, task: Task) -> Result<Profile, WaitReason> {
    let assignment = preferences.assignment(task);
    let id = assignment.backend.ok_or(WaitReason::ChooseBackend)?;
    let backend = preferences.backend(&id).ok_or(WaitReason::BackendRemoved)?;
    if task.shape(backend.kind).is_none() {
        return Err(WaitReason::VideoFrames);
    }
    let model = match backend.kind.pinned_model() {
        Some(model) => model.to_owned(),
        None => assignment.model.ok_or(WaitReason::ChooseModel)?,
    };
    if !backend.grants.covers(task.needs()) {
        return Err(WaitReason::NeedsGrants);
    }
    Ok(Profile {
        task,
        backend: backend.id.clone(),
        revision: backend.revision,
        kind: backend.kind,
        profile_home: backend.profile_home.clone(),
        endpoint: backend.endpoint.clone(),
        think: backend.think,
        model,
        // Only listed models report efforts.
        effort: if backend.kind.pinned_model().is_none() {
            assignment.effort
        } else {
            None
        },
        grants: backend.grants,
    })
}

/// Resolves the profile a task runs on. Call again at dispatch with a new
/// support answer, because alt-ai evidence expires.
pub fn resolve(
    preferences: &Preferences,
    task: Task,
    support: Support,
    enabled: &[Task],
) -> Result<Profile, WaitReason> {
    let profile = candidate(preferences, task)?;
    match support {
        Support::Supported => {}
        Support::Unsupported(reason) => return Err(WaitReason::Unsupported(reason)),
        Support::Unknown(reason) => return Err(WaitReason::Unknown(reason)),
    }
    if !enabled.contains(&task) {
        return Err(WaitReason::NotEnabled);
    }
    Ok(profile)
}

/// The profile a task runs on at dispatch. A profile frozen at setup is
/// checked with a fresh support answer, so later Settings edits do not change
/// the job. A category that was waiting at setup resolves again from current
/// Settings, and the caller freezes the result.
pub fn dispatch_profile(
    frozen: Option<&Profile>,
    preferences: &Preferences,
    task: Task,
    support: impl Fn(&Profile) -> Support,
    enabled: &[Task],
) -> Result<Profile, WaitReason> {
    let profile = match frozen {
        Some(profile) => profile.clone(),
        None => candidate(preferences, task)?,
    };
    match support(&profile) {
        Support::Supported if enabled.contains(&task) => Ok(profile),
        Support::Supported => Err(WaitReason::NotEnabled),
        Support::Unsupported(reason) => Err(WaitReason::Unsupported(reason)),
        Support::Unknown(reason) => Err(WaitReason::Unknown(reason)),
    }
}

/// Enabled categories that may make metered calls. One without a backend yet
/// may get a metered one, so it counts.
pub fn metered_categories(preferences: &Preferences, enabled: &[Task]) -> u64 {
    enabled
        .iter()
        .filter(|task| {
            candidate(preferences, **task).map_or(true, |profile| profile.kind.spec().metered)
        })
        .count() as u64
}

/// The fewest calls a job needs: one per eligible item for each enabled
/// category whose backend is metered. `None` until the item count is known.
pub fn estimate(eligible: Option<u64>, metered_categories: u64) -> Option<u64> {
    match metered_categories {
        0 => Some(0),
        count => eligible.map(|items| items * count),
    }
}

/// Checks a Codex assignment against the listing of its backend.
pub fn listed(
    assignment: &Assignment,
    models: &Result<Vec<ModelDescriptor>, ListError>,
) -> Result<(), WaitReason> {
    let models = models
        .as_ref()
        .map_err(|&error| WaitReason::ModelList(error))?;
    let Some(model) = &assignment.model else {
        return Err(WaitReason::ChooseModel);
    };
    let descriptor = models
        .iter()
        .find(|descriptor| &descriptor.id == model)
        .ok_or(WaitReason::ModelNotListed)?;
    match assignment.effort {
        None if !descriptor.efforts.is_empty() => Err(WaitReason::ChooseEffort),
        Some(effort) if !descriptor.efforts.contains(&effort) => Err(WaitReason::EffortNotListed),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn codex(id: &str, alias: &str) -> Backend {
        Backend {
            alias: alias.into(),
            profile_home: "/Users/owner/.codex".into(),
            ..Backend::new(id.into(), Kind::Codex)
        }
    }

    #[test]
    fn accepts_only_ollama_endpoints_on_this_mac() {
        for (host, port, endpoint) in [
            ("127.0.0.1", "8186", "http://127.0.0.1:8186"),
            (" 127.0.0.2 ", " 11434 ", "http://127.0.0.2:11434"),
            ("::1", "8186", "http://[::1]:8186"),
            ("[::1]", "1", "http://[::1]:1"),
            ("LocalHost", "65535", "http://localhost:65535"),
        ] {
            assert_eq!(ollama_endpoint(host, port).as_deref(), Ok(endpoint));
            let (host, port) = endpoint_parts(endpoint);
            assert_eq!(ollama_endpoint(&host, &port).as_deref(), Ok(endpoint));
        }
        assert_eq!(
            endpoint_parts("http://[::1]:8186"),
            ("::1".into(), "8186".into())
        );
        for (host, port, error) in [
            (" ", "8186", EndpointError::HostEmpty),
            ("192.168.1.5", "8186", EndpointError::HostNotLocal),
            ("example.com", "8186", EndpointError::HostNotLocal),
            ("0.0.0.0", "8186", EndpointError::HostNotLocal),
            ("127.0.0.1", "0", EndpointError::PortInvalid),
            ("127.0.0.1", "65536", EndpointError::PortInvalid),
            ("127.0.0.1", "", EndpointError::PortInvalid),
            ("127.0.0.1", "81a", EndpointError::PortInvalid),
        ] {
            assert_eq!(ollama_endpoint(host, port), Err(error), "{host}:{port}");
        }
    }

    #[test]
    fn new_ollama_settings_start_a_new_revision() {
        let mut preferences = Preferences::default();
        let row = Backend {
            alias: "local".into(),
            ..Backend::new("o".into(), Kind::Ollama)
        };
        preferences.put_backend(row.clone());
        preferences.put_backend(Backend {
            endpoint: "http://127.0.0.1:11434".into(),
            ..row.clone()
        });
        assert_eq!(preferences.backends[0].revision, 2);
        preferences.put_backend(Backend {
            think: true,
            ..preferences.backends[0].clone()
        });
        assert_eq!(preferences.backends[0].revision, 3);
        preferences.assign(Task::Answer, "o");
        preferences.set_model(Task::Answer, "qwen3.6:35b-a3b", None);
        let all = [Task::Answer];
        let profile = resolve(&preferences, Task::Answer, Support::Supported, &all).unwrap();
        assert!(profile.think);
        assert_eq!(profile.endpoint, "http://127.0.0.1:11434");
    }

    fn luna(efforts: &[Effort], default: Option<Effort>) -> ModelDescriptor {
        ModelDescriptor {
            id: "gpt-5.6-luna".into(),
            display_name: Some("Luna".into()),
            efforts: efforts.into(),
            default_effort: default,
        }
    }

    #[test]
    fn describes_every_type_once() {
        let codes: std::collections::BTreeSet<_> =
            Kind::ALL.iter().map(|kind| kind.code()).collect();
        assert_eq!(codes.len(), Kind::ALL.len());
        for kind in Kind::ALL {
            let spec = kind.spec();
            assert_eq!(Kind::parse(spec.code), Some(kind));
            assert!(!spec.label.is_empty());
            assert_eq!(
                Backend::new("x".into(), kind).endpoint.is_empty(),
                spec.endpoint.is_none()
            );
        }
        assert_eq!(
            Kind::ALL.map(|kind| kind.spec().label),
            [
                "Codex App Server - Remote",
                "Claude Code print mode - Remote",
                "Ollama native chat - Local",
                "oMLX Chat Completions - Local",
            ]
        );
        assert_eq!(Kind::parse("qwen_acp"), None);
        let omlx = Backend::new("m".into(), Kind::Omlx);
        assert_eq!(
            (omlx.endpoint.as_str(), omlx.think, omlx.grants),
            ("http://127.0.0.1:8196", false, Grants::default())
        );
        assert!(!Kind::Omlx.has_grants() && Kind::Omlx.pinned_model().is_none());
    }

    #[test]
    fn accepts_only_loopback_ip_addresses_for_omlx() {
        for (host, port, endpoint) in [
            ("127.0.0.1", "8196", "http://127.0.0.1:8196"),
            (" 127.0.0.2 ", "1", "http://127.0.0.2:1"),
            ("[::1]", "65535", "http://[::1]:65535"),
        ] {
            assert_eq!(omlx_endpoint(host, port).as_deref(), Ok(endpoint));
        }
        for (host, port, error) in [
            ("localhost", "8196", EndpointError::HostNotIp),
            ("LocalHost", "8196", EndpointError::HostNotIp),
            ("", "8196", EndpointError::HostEmpty),
            ("192.168.1.5", "8196", EndpointError::HostNotLocal),
            ("example.com", "8196", EndpointError::HostNotLocal),
            ("127.0.0.1", "0", EndpointError::PortInvalid),
            ("127.0.0.1", "65536", EndpointError::PortInvalid),
        ] {
            assert_eq!(omlx_endpoint(host, port), Err(error), "{host}:{port}");
        }
    }

    #[test]
    fn validates_aliases() {
        let others = ["Main", "claude"];
        assert_eq!(alias_error("a_B-9", others), None);
        assert_eq!(alias_error(&"x".repeat(32), others), None);
        assert_eq!(alias_error("", others), Some(AliasError::Empty));
        assert_eq!(
            alias_error("two words", others),
            Some(AliasError::Characters)
        );
        assert_eq!(alias_error("é", others), Some(AliasError::Characters));
        assert_eq!(alias_error("a.b", others), Some(AliasError::Characters));
        assert_eq!(
            alias_error(&"x".repeat(33), others),
            Some(AliasError::TooLong)
        );
        assert_eq!(alias_error("MAIN", others), Some(AliasError::Duplicate));
    }

    #[test]
    fn validates_profile_homes_and_call_limits() {
        let home = Path::new("/Users/owner");
        assert_eq!(
            profile_home("~/My Codex", home),
            Ok(PathBuf::from("/Users/owner/My Codex"))
        );
        assert_eq!(profile_home("/a b", home), Ok(PathBuf::from("/a b")));
        assert_eq!(profile_home("", home), Err(HomeError::Empty));
        assert_eq!(profile_home("codex", home), Err(HomeError::Relative));
        assert_eq!(profile_home("~codex", home), Err(HomeError::Relative));

        assert_eq!(Throttle::parse("auto"), Some(Throttle::Auto));
        assert_eq!(Throttle::parse(" 0 "), Some(Throttle::Off));
        assert_eq!(Throttle::parse("3600"), Some(Throttle::Seconds(3600)));
        for text in ["", "-1", "1.5", "3601", "Auto"] {
            assert_eq!(Throttle::parse(text), None, "{text}");
        }
        assert_eq!(
            Throttle::Auto.pause(Duration::from_secs(9)),
            Duration::from_millis(4500)
        );
        assert_eq!(Throttle::Seconds(5).code(), "5");
        assert_eq!(call_limit("1"), Ok(1));
        assert_eq!(call_limit("10000000"), Ok(MAX_CALL_LIMIT));
        assert_eq!(call_limit("0"), Err(CallLimitError::Range));
        assert_eq!(call_limit("10000001"), Err(CallLimitError::Range));
        assert_eq!(call_limit("99999999999"), Err(CallLimitError::Range));
        for text in ["1.5", "ten", "", "-1", "1e3"] {
            assert_eq!(call_limit(text), Err(CallLimitError::Number), "{text}");
        }
    }

    #[test]
    fn couples_permissions_and_clears_them_on_profile_changes() {
        let off = Grants::default();
        assert_eq!(
            off.with_run_commands(true),
            Grants {
                read_files: true,
                run_commands: true
            }
        );
        assert_eq!(off.with_run_commands(true).with_read_files(false), off);
        assert!(
            off.with_read_files(true)
                .with_run_commands(false)
                .read_files
        );
        let read = off.with_read_files(true);
        assert!(read.covers(Grants {
            read_files: true,
            run_commands: false
        }));
        assert!(!read.covers(off.with_run_commands(true)));

        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.set_grants("a", off.with_run_commands(true));
        let mut renamed = preferences.backends[0].clone();
        renamed.alias = "renamed".into();
        preferences.put_backend(renamed.clone());
        assert_eq!(preferences.backends[0].grants, off.with_run_commands(true));
        assert_eq!(preferences.backends[0].revision, 1);

        let mut moved = renamed;
        moved.profile_home = "/Users/owner/other".into();
        preferences.put_backend(moved);
        assert_eq!(preferences.backends[0].grants, off);
        assert_eq!(preferences.backends[0].revision, 2);

        preferences.set_grants("a", off.with_read_files(true));
        let claude = preferences.backends[0].with_kind(Kind::ClaudeCode);
        preferences.put_backend(claude);
        assert_eq!(preferences.backends[0].grants, off);
        assert_eq!(preferences.backends[0].revision, 3);

        let ollama = preferences.backends[0].with_kind(Kind::Ollama);
        assert_eq!(ollama.endpoint, OLLAMA_ENDPOINT);
        preferences.put_backend(ollama);
        preferences.set_grants("a", off.with_read_files(true));
        assert_eq!(preferences.backends[0].grants, off);
    }

    #[test]
    fn assignments_follow_backend_and_model_choices() {
        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.put_backend(codex("b", "spare"));
        let listed = [
            luna(&[Effort::Low, Effort::High], Some(Effort::High)),
            ModelDescriptor {
                id: "plain".into(),
                display_name: None,
                efforts: vec![],
                default_effort: None,
            },
        ];
        preferences.assign(Task::BuildTriples, "a");
        preferences.set_model(Task::BuildTriples, "gpt-5.6-luna", Some(&listed));
        assert_eq!(
            preferences.assignment(Task::BuildTriples).effort,
            Some(Effort::High)
        );
        preferences.set_effort(Task::BuildTriples, Effort::Low);
        preferences.set_model(Task::BuildTriples, "gpt-5.6-luna", Some(&listed));
        assert_eq!(
            preferences.assignment(Task::BuildTriples).effort,
            Some(Effort::Low)
        );
        preferences.set_model(Task::BuildTriples, "plain", Some(&listed));
        assert_eq!(preferences.assignment(Task::BuildTriples).effort, None);

        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", Some(&listed));
        preferences.assign(Task::Answer, "b");
        preferences.set_model(Task::Answer, "gpt-5.6-luna", Some(&listed));

        preferences.assign_all("a");
        let photo = preferences.assignment(Task::PhotoDescription);
        assert_eq!(
            (photo.model.as_deref(), photo.effort),
            (Some("gpt-5.6-luna"), Some(Effort::High))
        );
        assert_eq!(preferences.assignment(Task::Answer).model, None);
        for task in Task::ALL {
            assert_eq!(preferences.assignment(task).backend.as_deref(), Some("a"));
        }

        // Renaming keeps the ID, so the assignment follows the new alias.
        let mut renamed = preferences.backends[0].clone();
        renamed.alias = "renamed".into();
        preferences.put_backend(renamed);
        assert_eq!(
            candidate(&preferences, Task::PhotoDescription)
                .unwrap()
                .backend,
            "a"
        );
        preferences.remove_backend("a");
        assert_eq!(
            candidate(&preferences, Task::PhotoDescription),
            Err(WaitReason::BackendRemoved)
        );
    }

    #[test]
    fn reports_unlisted_and_incomplete_codex_choices() {
        let assignment = |model: Option<&str>, effort| Assignment {
            backend: Some("a".into()),
            model: model.map(Into::into),
            effort,
        };
        let models = Ok(vec![luna(&[Effort::Low], Some(Effort::Low))]);
        let check = |model, effort| listed(&assignment(model, effort), &models);
        assert_eq!(check(Some("gpt-5.6-luna"), Some(Effort::Low)), Ok(()));
        assert_eq!(check(None, None), Err(WaitReason::ChooseModel));
        assert_eq!(
            check(Some("gpt-5.6-luna"), None),
            Err(WaitReason::ChooseEffort)
        );
        assert_eq!(
            check(Some("retired"), Some(Effort::Low)),
            Err(WaitReason::ModelNotListed)
        );
        assert_eq!(
            check(Some("gpt-5.6-luna"), Some(Effort::High)),
            Err(WaitReason::EffortNotListed)
        );
        assert_eq!(
            listed(&assignment(Some("x"), None), &Err(ListError::Unavailable)),
            Err(WaitReason::ModelList(ListError::Unavailable))
        );
    }

    #[test]
    fn declares_one_shape_per_task_and_type() {
        assert_eq!(Task::ALL.len(), 5);
        for kind in Kind::ALL {
            assert_eq!(Task::VideoDescription.shape(kind), None);
            assert_eq!(Task::Answer.needs(), Grants::default());
        }
        assert_eq!(
            Task::PhotoDescription.shape(Kind::Codex),
            Some(Shape::Image {
                media_type: "image/png",
                schema: true
            })
        );
        assert_eq!(
            Task::ReviewTriples.shape(Kind::Ollama),
            Some(Shape::Image {
                media_type: "image/png",
                schema: false
            })
        );
        assert_eq!(
            Task::Answer.shape(Kind::ClaudeCode),
            Some(Shape::Text { schema: true })
        );
        assert_eq!(
            Task::BuildTriples.shape(Kind::Ollama),
            Some(Shape::Text { schema: false })
        );
        assert_eq!(
            Task::BuildTriples.shape(Kind::Omlx),
            Some(Shape::Text { schema: true })
        );
        assert_eq!(
            Task::PhotoDescription.shape(Kind::Omlx),
            Some(Shape::Image {
                media_type: "image/png",
                schema: false
            })
        );
    }

    #[test]
    fn resolves_each_task_to_its_assigned_profile() {
        let mut preferences = Preferences::default();
        preferences.put_backend(codex("a", "main"));
        preferences.put_backend(Backend {
            alias: "claude".into(),
            ..Backend::new("c".into(), Kind::ClaudeCode)
        });
        preferences.assign(Task::ReviewTriples, "a");
        preferences.set_model(Task::ReviewTriples, "gpt-5.6-luna", None);
        preferences.set_effort(Task::ReviewTriples, Effort::Low);
        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", None);
        preferences.set_effort(Task::PhotoDescription, Effort::High);
        preferences.assign(Task::Answer, "c");

        // The deterministic test backend: supported and enabled for every task.
        let all = Task::ALL;
        let title = resolve(&preferences, Task::ReviewTriples, Support::Supported, &all).unwrap();
        assert_eq!(
            (title.backend.as_str(), title.model.as_str(), title.effort),
            ("a", "gpt-5.6-luna", Some(Effort::Low))
        );
        let description = resolve(
            &preferences,
            Task::PhotoDescription,
            Support::Supported,
            &all,
        )
        .unwrap();
        assert_eq!(description.effort, Some(Effort::High));
        let answer = resolve(&preferences, Task::Answer, Support::Supported, &all).unwrap();
        assert_eq!(
            (answer.kind, answer.model.as_str(), answer.effort),
            (Kind::ClaudeCode, "claude-sonnet-4-6", None)
        );

        // A resolved profile is a snapshot.
        preferences.set_effort(Task::ReviewTriples, Effort::High);
        preferences.remove_backend("a");
        assert_eq!(title.effort, Some(Effort::Low));
        assert_eq!(title.revision, 1);

        assert_eq!(
            resolve(
                &preferences,
                Task::Answer,
                Support::Supported,
                ENABLED_TASKS
            ),
            Err(WaitReason::NotEnabled)
        );
        assert_eq!(
            resolve(
                &preferences,
                Task::Answer,
                Support::Unsupported(Unsupported::ProviderVersion),
                &all
            ),
            Err(WaitReason::Unsupported(Unsupported::ProviderVersion))
        );
        assert_eq!(
            resolve(
                &preferences,
                Task::Answer,
                Support::Unknown(Unknown::Expired),
                &all
            ),
            Err(WaitReason::Unknown(Unknown::Expired))
        );
        assert_eq!(
            resolve(&preferences, Task::BuildTriples, Support::Supported, &all),
            Err(WaitReason::ChooseBackend)
        );
        preferences.assign(Task::VideoDescription, "c");
        preferences.put_backend(codex("a", "main"));
        preferences.assign(Task::VideoDescription, "a");
        assert_eq!(
            candidate(&preferences, Task::VideoDescription),
            Err(WaitReason::VideoFrames)
        );
        assert_eq!(
            resolve(
                &preferences,
                Task::VideoDescription,
                Support::Supported,
                &all
            ),
            Err(WaitReason::VideoFrames)
        );
        preferences.assign(Task::BuildTriples, "a");
        assert_eq!(
            resolve(&preferences, Task::BuildTriples, Support::Supported, &all),
            Err(WaitReason::ChooseModel)
        );
    }

    #[test]
    fn validates_stored_preferences() {
        let mut preferences = Preferences {
            call_limit: 42,
            throttle: Throttle::Auto,
            ..Preferences::default()
        };
        preferences.put_backend(codex("a", "main"));
        preferences.set_grants("a", Grants::default().with_read_files(true));
        preferences.put_backend(Backend {
            alias: "local".into(),
            ..Backend::new("o".into(), Kind::Ollama)
        });
        preferences.assign(Task::PhotoDescription, "a");
        preferences.set_model(Task::PhotoDescription, "gpt-5.6-luna", None);
        preferences.set_effort(Task::PhotoDescription, Effort::ExtraHigh);
        preferences.assign(Task::Answer, "gone");

        let value = json!({
            "call_limit": 42,
            "throttle": "auto",
            "backends": [
                {"id": "a", "alias": "main", "type": Kind::Codex.code(), "revision": 1,
                 "profile_home": "/Users/owner/.codex", "endpoint": "", "think": false,
                 "read_files": true, "run_commands": false},
                {"id": "o", "alias": "local", "type": Kind::Ollama.code(), "revision": 1,
                 "profile_home": "", "endpoint": OLLAMA_ENDPOINT, "think": false,
                 "read_files": false, "run_commands": false},
            ],
            "assignments": {
                "photo_description": {"backend": "a", "model": "gpt-5.6-luna", "effort": Effort::ExtraHigh.code()},
                "answer": {"backend": "gone", "model": null, "effort": null},
            },
        });
        assert_eq!(Preferences::from_value(&value), Some(preferences));

        let changed = |edit: &dyn Fn(&mut Value)| {
            let mut value = value.clone();
            edit(&mut value);
            Preferences::from_value(&value)
        };
        let rejected: [&dyn Fn(&mut Value); 9] = [
            &|v| v["call_limit"] = json!(0),
            &|v| v["throttle"] = json!("3601"),
            &|v| _ = v.as_object_mut().unwrap().remove("throttle"),
            &|v| v["backends"][1]["alias"] = json!("MAIN"),
            &|v| v["backends"][1]["read_files"] = json!(true),
            &|v| v["backends"][0]["think"] = json!(true),
            &|v| _ = v["backends"][1].as_object_mut().unwrap().remove("think"),
            &|v| v["assignments"]["photo_description"]["effort"] = json!("max"),
            &|v| v["assignments"]["unknown"] = json!({}),
        ];
        for edit in rejected {
            assert_eq!(changed(edit), None);
        }
        let omlx = changed(&|v| {
            v["backends"][1]["type"] = json!(Kind::Omlx.code());
            v["backends"][1]["think"] = json!(true);
        });
        assert!(omlx.is_some_and(|loaded| loaded.backends[1].think));
    }
}
