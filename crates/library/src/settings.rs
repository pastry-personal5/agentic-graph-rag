#[cfg(test)]
use super::native;
use super::{Failure, native::Password};
pub(super) use agr_platform::files::is_private_write_temp;
pub use agr_platform::files::{
    document, lock_file, private_directory, private_file, verify_path, write_private,
};
use agr_platform::{
    config::parse_yaml,
    files::{private_bytes, read, verify_tree},
};
use serde_json::{Value, json};
#[cfg(test)]
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt};
use std::{
    fs::File,
    net::Ipv4Addr,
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
        Ok(lock_file(&self.data.join(".agentic-graph-rag-init.lock"))?)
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
                failure.into()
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
        Ok(document(&self.directory.join(name))?)
    }
}

/// Replace an owner-only file and persist its directory entry.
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
        use agr_platform::config::omlx_api_key;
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
        assert_eq!(after_link, Err(agr_platform::Error::Permissions));
    }
}
