use super::{
    Failure,
    native::{self, Password},
};
use serde_json::{Value, json};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Write},
    net::Ipv4Addr,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
};

/// The format of `library-state.json`, which is independent of the graph schema.
const STATE_VERSION: u64 = 1;

#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    pub host: Ipv4Addr,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub home: PathBuf,
    pub conf: PathBuf,
    pub data: PathBuf,
    pub logs: PathBuf,
    pub pid_file: PathBuf,
    pub tls: Option<Tls>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Tls {
    pub certificate: PathBuf,
    pub private_key: PathBuf,
}

impl Target {
    pub fn endpoint(&self) -> String {
        let scheme = if self.tls.is_some() { "https" } else { "http" };
        format!("{scheme}://{}:{}", self.host, self.port)
    }

    pub fn description(&self) -> String {
        format!("{} · {}", self.endpoint(), self.database)
    }

    fn from_settings(value: &Value) -> Result<Self, Failure> {
        if !value.as_object().is_some_and(|entries| {
            entries.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "host"
                        | "port"
                        | "database"
                        | "username"
                        | "home"
                        | "conf"
                        | "data"
                        | "logs"
                        | "pid_file"
                        | "tls"
                )
            })
        }) {
            return Err(Failure::Settings);
        }
        let host: Ipv4Addr = text(value, "host", "127.0.0.1")?
            .parse()
            .map_err(|_| Failure::Endpoint)?;
        if !host.is_loopback() {
            return Err(Failure::Endpoint);
        }
        let tls = if let Some(tls) = value.get("tls") {
            if !tls.as_object().is_some_and(|entries| entries.len() == 2) {
                return Err(Failure::Settings);
            }
            Some(Tls {
                certificate: location(tls, "certificate", None)?,
                private_key: location(tls, "private_key", None)?,
            })
        } else {
            None
        };
        let port =
            value
                .get("port")
                .map_or(Ok(if tls.is_some() { 7473 } else { 7474 }), |port| {
                    port.as_u64()
                        .and_then(|n| u16::try_from(n).ok())
                        .filter(|n| *n > 0)
                        .ok_or(Failure::Settings)
                })?;
        let database = text(value, "database", "neo4j")?;
        let username = text(value, "username", "neo4j")?;
        if database.is_empty()
            || matches!(database.as_str(), "system" | "." | "..")
            || database.len() > 63
            || !database
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
            || username.is_empty()
            || username.len() > 128
            || username.chars().any(|ch| ch.is_control() || ch == ':')
        {
            return Err(Failure::Settings);
        }
        let home = location(
            value,
            "home",
            Some(Path::new("/opt/homebrew/opt/neo4j/libexec")),
        )?;
        let conf = location(value, "conf", Some(&home.join("conf")))?;
        let data = location(
            value,
            "data",
            Some(Path::new("/opt/homebrew/var/neo4j/data")),
        )?;
        let logs = location(
            value,
            "logs",
            Some(Path::new("/opt/homebrew/var/log/neo4j")),
        )?;
        let pid_file = location(value, "pid_file", Some(&home.join("run/neo4j.pid")))?;
        Ok(Self {
            host,
            port,
            database,
            username,
            home,
            conf,
            data,
            logs,
            pid_file,
            tls,
        })
    }

    /// Serialize initialization, upgrades and asset writes for this data
    /// directory across settings directories.
    pub fn lock_library(&self) -> Result<File, Failure> {
        lock_file(&self.data.join(".agentic-graph-rag-init.lock"))
    }

    pub fn checked_service(&self) -> Result<CheckedService, Failure> {
        verify_tree(&self.data)?;
        verify_tree(&self.logs)?;
        let certificate = self
            .tls
            .as_ref()
            .map(|tls| {
                verify_path(&tls.private_key, true)?;
                verify_path(&tls.certificate, false)?;
                let config = self.conf.join("neo4j.conf");
                verify_path(&config, false)?;
                let contents = read(&config).map_err(|_| Failure::Permissions)?;
                let contents = std::str::from_utf8(&contents).map_err(|_| Failure::Permissions)?;
                let mut tls_settings = std::collections::BTreeMap::new();
                for line in contents.lines() {
                    if let Some((name, value)) = line.split_once('=') {
                        let name = name.trim();
                        if (name.starts_with("dbms.ssl.policy.https.")
                            || name == "server.http.enabled")
                            && tls_settings.insert(name, value.trim()).is_some()
                        {
                            return Err(Failure::Permissions);
                        }
                    }
                }
                let base = tls_settings
                    .get("dbms.ssl.policy.https.base_directory")
                    .ok_or(Failure::Permissions)?;
                let key = tls_settings
                    .get("dbms.ssl.policy.https.private_key")
                    .copied()
                    .unwrap_or("private.key");
                let configured_key = self.home.join(base).join(key);
                if tls_settings.get("server.http.enabled") != Some(&"false")
                    || tls_settings.get("dbms.ssl.policy.https.enabled") != Some(&"true")
                    || configured_key.canonicalize().ok().as_ref() != Some(&tls.private_key)
                {
                    return Err(Failure::Permissions);
                }
                read(&tls.certificate).map_err(|_| Failure::Certificate)
            })
            .transpose()?;
        verify_path(&self.pid_file, false).map_err(|failure| {
            if !self.pid_file.exists() {
                Failure::Unavailable
            } else {
                failure
            }
        })?;
        let raw_pid = read(&self.pid_file).map_err(|_| Failure::Unavailable)?;
        let pid = std::str::from_utf8(&raw_pid)
            .ok()
            .and_then(|pid| pid.trim().parse::<i32>().ok())
            .filter(|pid| *pid > 1)
            .ok_or(Failure::Peer)?;
        Ok(CheckedService { pid, certificate })
    }
}

pub struct CheckedService {
    pub pid: i32,
    pub certificate: Option<Vec<u8>>,
}

pub struct LocalState {
    directory: PathBuf,
    _lock: File,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Binding {
    pub endpoint: String,
    pub database: String,
    pub database_id: String,
    pub library_id: String,
}

pub enum Saved {
    New,
    Initializing(Binding),
    Bound(Binding),
}

/// Read the service and password from the `config.backend.neo4j` section.
pub fn configured(path: &Path) -> Result<(Target, Password), Failure> {
    let Some(bytes) = private_bytes(path)? else {
        return Err(Failure::PasswordMissing);
    };
    parse_config(&bytes)
}

/// The shared oMLX key from `config.ai_backend.omlx.api_key`. A missing,
/// unreadable, shared, or invalid file gives `None`, and nothing is logged.
pub fn omlx_api_key(path: &Path) -> Option<String> {
    let file = parse_yaml(&private_bytes(path).ok()??).ok()?;
    match file.pointer("/config/ai_backend/omlx/api_key")? {
        Value::String(key) if !key.trim().is_empty() => Some(key.clone()),
        _ => None,
    }
}

pub(crate) fn geoapify_key(path: &Path) -> Option<String> {
    let file = parse_yaml(&private_bytes(path).ok()??).ok()?;
    let key = file
        .pointer("/config/backend/geoapify/api_key")?
        .as_str()?
        .trim();
    (!key.is_empty()).then(|| key.to_owned())
}

fn parse_yaml(bytes: &[u8]) -> Result<Value, Failure> {
    let options = serde_saphyr::options! {
        with_snippet: false,
        reject_unsupported_tags: true,
    };
    // A parser error can quote the file, so it is dropped here.
    serde_saphyr::from_slice_with_options(bytes, options).map_err(|_| Failure::Settings)
}

fn parse_config(bytes: &[u8]) -> Result<(Target, Password), Failure> {
    let mut file = parse_yaml(bytes)?;
    let Some(section) = file
        .pointer_mut("/config/backend/neo4j")
        .and_then(Value::as_object_mut)
    else {
        return Err(Failure::PasswordMissing);
    };
    // YAML reads some unquoted passwords as numbers or booleans, which loses their spelling.
    let password = match section.remove("password") {
        None | Some(Value::Null) => return Err(Failure::PasswordMissing),
        Some(Value::String(text)) if text.is_empty() => return Err(Failure::PasswordMissing),
        Some(Value::String(text)) => Password::from_input(text)?,
        Some(_) => return Err(Failure::Settings),
    };
    let target = Target::from_settings(&Value::Object(std::mem::take(section)))?;
    Ok((target, password))
}

impl LocalState {
    pub fn open(directory: &Path) -> Result<Self, Failure> {
        private_directory(directory)?;
        let lock = lock_file(&directory.join("connection.lock"))?;
        Ok(Self {
            directory: directory.into(),
            _lock: lock,
        })
    }

    pub fn saved(&self) -> Result<Saved, Failure> {
        let Some(value) = self.document("library-state.json")? else {
            return Ok(Saved::New);
        };
        let required = |name| {
            value
                .get(name)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .filter(|text| !text.is_empty())
                .ok_or(Failure::Settings)
        };
        if value.get("schema").and_then(Value::as_u64) != Some(STATE_VERSION) {
            return Err(Failure::Settings);
        }
        let binding = Binding {
            endpoint: required("endpoint")?,
            database: required("database")?,
            database_id: required("database_id")?,
            library_id: required("library_id")?,
        };
        match required("state")?.as_str() {
            "initializing" => Ok(Saved::Initializing(binding)),
            "bound" => Ok(Saved::Bound(binding)),
            _ => Err(Failure::Settings),
        }
    }

    pub fn save(&self, binding: &Binding, initializing: bool) -> Result<(), Failure> {
        let bytes = json!({
            "state": if initializing { "initializing" } else { "bound" },
            "endpoint": binding.endpoint,
            "database": binding.database,
            "database_id": binding.database_id,
            "library_id": binding.library_id,
            "schema": STATE_VERSION,
        })
        .to_string();
        write_private(&self.directory, "library-state.json", bytes.as_bytes())
            .map_err(|_| Failure::Settings)
    }

    fn document(&self, name: &str) -> Result<Option<Value>, Failure> {
        document(&self.directory.join(name))
    }
}

/// Replace an owner-only file and persist its directory entry.
pub fn write_private(directory: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let id = native::new_id().map_err(|_| std::io::ErrorKind::Other)?;
    let temporary = directory.join(format!(".{id}.tmp"));
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, directory.join(name))?;
        File::open(directory)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

/// Recognize an abandoned file from `write_private`.
pub(super) fn is_private_write_temp(name: &str) -> bool {
    let Some(id) = name
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix(".tmp"))
    else {
        return false;
    };
    id.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && id
            .bytes()
            .all(|byte| matches!(byte, b'-' | b'0'..=b'9' | b'a'..=b'f'))
}

/// Create an owner-only directory, or verify one that exists.
pub fn private_directory(directory: &Path) -> Result<(), Failure> {
    let parent = directory.parent().ok_or(Failure::Settings)?;
    verify_path(parent, false).map_err(|_| Failure::Settings)?;
    match DirBuilder::new().mode(0o700).create(directory) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(Failure::Settings),
    }
    verify_path(directory, true).map_err(|_| Failure::Settings)?;
    let metadata = directory.metadata().map_err(|_| Failure::Settings)?;
    if !metadata.is_dir() || metadata.uid() != native::uid() || metadata.mode() & 0o077 != 0 {
        return Err(Failure::Settings);
    }
    Ok(())
}

pub fn document(path: &Path) -> Result<Option<Value>, Failure> {
    private_bytes(path)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| Failure::Settings))
        .transpose()
}

/// Read an owner-only file, or nothing if it does not exist.
fn private_bytes(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Failure::Settings),
    }
    if !private_file(path) {
        return Err(Failure::Settings);
    }
    read(path).map(Some).map_err(|_| Failure::Settings)
}

/// Whether the path is a single regular file that only the owner can open.
pub fn private_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.is_file()
            && metadata.uid() == native::uid()
            && metadata.mode() & 0o077 == 0
            && metadata.nlink() == 1
    }) && native::no_allow_acl(path)
}

pub fn lock_file(path: &Path) -> Result<File, Failure> {
    // macOS O_NOFOLLOW ensures an existing link cannot redirect the lock.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(0x0100)
        .mode(0o600)
        .open(path)
        .map_err(|_| Failure::Settings)?;
    let metadata = lock.metadata().map_err(|_| Failure::Settings)?;
    if !metadata.is_file()
        || metadata.uid() != native::uid()
        || metadata.mode() & 0o077 != 0
        || metadata.nlink() != 1
        || !native::no_allow_acl(path)
    {
        return Err(Failure::Settings);
    }
    native::lock(lock.as_raw_fd())
        .then_some(lock)
        .ok_or(Failure::Busy)
}

fn text(value: &Value, key: &str, default: &'static str) -> Result<String, Failure> {
    value.get(key).map_or_else(
        || Ok(default.to_owned()),
        |v| v.as_str().map(str::to_owned).ok_or(Failure::Settings),
    )
}

fn location(value: &Value, key: &str, default: Option<&Path>) -> Result<PathBuf, Failure> {
    let path = match value.get(key) {
        Some(path) => Path::new(path.as_str().ok_or(Failure::Settings)?),
        None => default.ok_or(Failure::Settings)?,
    };
    if !path.is_absolute() {
        return Err(Failure::Settings);
    }
    // Only the Homebrew installation alias is followed. Sensitive paths are
    // checked component by component and links in those paths are rejected.
    if key == "home" || key == "conf" {
        return path.canonicalize().map_err(|_| Failure::Unavailable);
    }
    Ok(path.into())
}

fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(64 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 64 * 1024 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

pub fn verify_path(path: &Path, private: bool) -> Result<(), Failure> {
    if !path.is_absolute() {
        return Err(Failure::Permissions);
    }
    let uid = native::uid();
    let mut current = PathBuf::new();
    let mut guarded = false;
    for component in path.components() {
        if !matches!(
            component,
            std::path::Component::RootDir | std::path::Component::Normal(_)
        ) {
            return Err(Failure::Permissions);
        }
        current.push(component);
        let metadata = current
            .symlink_metadata()
            .map_err(|_| Failure::Permissions)?;
        let mode = metadata.mode();
        let owner = metadata.uid();
        let sticky_root = metadata.is_dir() && owner == 0 && mode & 0o1000 != 0;
        if (!metadata.is_dir() && !metadata.is_file())
            || (!metadata.is_dir() && metadata.nlink() != 1)
            || (owner != uid && owner != 0)
            || (!guarded && mode & 0o022 != 0 && !sticky_root)
            || !native::no_allow_acl(&current)
        {
            return Err(Failure::Permissions);
        }
        guarded |= owner == uid
            && if metadata.is_dir() {
                mode & 0o011 == 0
            } else {
                mode & 0o044 == 0
            };
    }
    if private && !guarded {
        return Err(Failure::Permissions);
    }
    Ok(())
}

fn verify_tree(path: &Path) -> Result<(), Failure> {
    verify_path(path, true)?;
    let mut directories = vec![path.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in directory.read_dir().map_err(|_| Failure::Permissions)? {
            let entry = entry.map_err(|_| Failure::Permissions)?;
            let metadata = entry
                .path()
                .symlink_metadata()
                .map_err(|_| Failure::Permissions)?;
            if metadata.uid() != native::uid() || !native::no_allow_acl(&entry.path()) {
                return Err(Failure::Permissions);
            }
            if metadata.is_dir() {
                directories.push(entry.path());
            } else if !metadata.is_file() || metadata.nlink() != 1 {
                return Err(Failure::Permissions);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_loopback_and_unsupported_endpoint_syntax() {
        for host in ["192.0.2.10", "0.0.0.0", "::", "localhost", "127.0.0.1:7474"] {
            assert!(matches!(
                Target::from_settings(&json!({"host":host})),
                Err(Failure::Endpoint)
            ));
        }
        for database in [".", "..", "system", "neo4j/other"] {
            assert!(matches!(
                Target::from_settings(&json!({"database":database})),
                Err(Failure::Settings)
            ));
        }
    }

    fn config(neo4j: &str) -> Result<(Target, String), Failure> {
        let text = format!("config:\n  other: 1\n  backend:\n    neo4j: {neo4j}\n");
        let (target, password) = parse_config(text.as_bytes())?;
        Ok((target, password.text().to_owned()))
    }

    #[test]
    fn reads_the_neo4j_section() {
        let (target, password) = config("{password: 'a #b: \"c\"'}").ok().unwrap();
        assert_eq!(password, "a #b: \"c\"");
        assert_eq!(target.endpoint(), "http://127.0.0.1:7474");
        assert_eq!(target.username, "neo4j");
        let (target, _) = config("{password: p, port: 17474, database: photos}")
            .ok()
            .unwrap();
        assert_eq!(target.description(), "http://127.0.0.1:17474 · photos");
    }

    #[test]
    fn rejects_a_missing_or_ambiguous_password() {
        for missing in ["", "{}", "{password: }", "{password: ~}", "{password: ''}"] {
            assert_eq!(config(missing).err(), Some(Failure::PasswordMissing));
        }
        assert_eq!(
            parse_config(b"config:").err(),
            Some(Failure::PasswordMissing)
        );
        for changed in ["1234567890", "1e5", "true", "[p]", "!p", "{p: 1}"] {
            let section = format!("{{password: {changed}}}");
            assert_eq!(config(&section).err(), Some(Failure::Settings), "{changed}");
        }
    }

    #[test]
    fn rejects_unknown_duplicate_and_malformed_settings() {
        for section in [
            "{password: p, hots: 127.0.0.1}",
            "{password: p, password: q}",
            "{password: p",
            "{password: p, port: '7474'}",
        ] {
            assert_eq!(config(section).err(), Some(Failure::Settings), "{section}");
        }
        assert_eq!(
            config("{password: p, host: 192.0.2.10}").err(),
            Some(Failure::Endpoint)
        );
    }

    #[test]
    fn requires_an_owner_only_config_file() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("agentic-{}.yaml", native::new_id().unwrap()));
        let missing = configured(&path).err();
        std::fs::write(&path, "config: {backend: {neo4j: {password: p}}}").unwrap();
        let check = |mode| {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            configured(&path).err()
        };
        let results = [check(0o644), check(0o600)];
        std::fs::remove_file(&path).unwrap();
        assert_eq!(missing, Some(Failure::PasswordMissing));
        assert_eq!(results, [Some(Failure::Settings), None]);
    }

    #[test]
    fn reads_the_omlx_key_from_an_owner_only_config_file() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("agentic-{}.yaml", native::new_id().unwrap()));
        let missing = omlx_api_key(&path);
        let read = |text: &str, mode| {
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            (omlx_api_key(&path), configured(&path).is_ok())
        };
        let neo4j = "config: {backend: {neo4j: {password: p}}";
        let results = [
            read(
                &format!("{neo4j}, ai_backend: {{omlx: {{api_key: 'k 1'}}}}}}"),
                0o600,
            ),
            read(
                &format!("{neo4j}, ai_backend: {{omlx: {{api_key: 'k 1'}}}}}}"),
                0o644,
            ),
            read(&format!("{neo4j}}}"), 0o600),
            read(
                &format!("{neo4j}, ai_backend: {{omlx: {{api_key: ' '}}}}}}"),
                0o600,
            ),
            read(
                &format!("{neo4j}, ai_backend: {{omlx: {{api_key: 1234}}}}}}"),
                0o600,
            ),
            read("config: {ai_backend: {omlx: {api_key: [", 0o600),
        ];
        std::fs::remove_file(&path).unwrap();
        assert_eq!(missing, None);
        assert_eq!(
            results,
            [
                (Some("k 1".into()), true),
                (None, false),
                (None, true),
                (None, true),
                (None, true),
                (None, false),
            ]
        );
    }

    #[test]
    fn checks_effective_access_and_detects_linked_files() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("agentic-permissions-{}", native::new_id().unwrap()));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        let file = root.join("data");
        File::create(&file).unwrap();
        let before_link = verify_tree(&root);
        std::fs::hard_link(&file, root.join("link")).unwrap();
        let after_link = verify_tree(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(before_link, Ok(()));
        assert_eq!(after_link, Err(Failure::Permissions));
    }
}
