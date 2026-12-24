//! The owner-only `global_config.yaml`. Each adapter reads its own section.
use crate::{Error, files::private_bytes};
use serde_json::Value;
use std::path::Path;

/// Parse YAML settings. A parser error can quote the file, so it is dropped.
pub fn parse_yaml(bytes: &[u8]) -> Result<Value, Error> {
    let options = serde_saphyr::options! {
        with_snippet: false,
        reject_unsupported_tags: true,
    };
    serde_saphyr::from_slice_with_options(bytes, options).map_err(|_| Error::Settings)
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

/// The key of a service in `config.backend`, such as `geoapify` or `tavily`.
pub fn backend_key(path: &Path, service: &str) -> Option<String> {
    let file = parse_yaml(&private_bytes(path).ok()??).ok()?;
    let key = file
        .pointer(&format!("/config/backend/{service}/api_key"))?
        .as_str()?
        .trim();
    (!key.is_empty()).then(|| key.to_owned())
}
