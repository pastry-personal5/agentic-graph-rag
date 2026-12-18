use std::path::{Path, PathBuf};

pub const OLLAMA_ENDPOINT: &str = "http://127.0.0.1:8186";
pub const OMLX_ENDPOINT: &str = "http://127.0.0.1:8196";
const ALIAS_LIMIT: usize = 32;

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
