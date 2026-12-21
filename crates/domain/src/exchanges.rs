//! Cross-layer identities for local AI diagnostic recording.
pub use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub library: String,
    pub run: String,
    pub attempt: Option<String>,
    pub stage: String,
    pub job: Option<String>,
    pub item: Option<String>,
    pub media: Vec<String>,
    pub binding: Value,
}

impl Context {
    pub fn question(library: &str, turn: &str) -> Self {
        Self {
            library: library.into(),
            run: turn.into(),
            attempt: None,
            stage: "ask".into(),
            job: None,
            item: None,
            media: Vec::new(),
            binding: Value::Null,
        }
    }
}

/// Committed local decisions and removal notifications. An unavailable
/// diagnostic store must never change an authoritative library transaction.
pub trait Sink: Send + Sync {
    fn event(&self, context: &Context, key: &str, kind: &str, payload: &Value);
    fn pending(&self, library: &str) -> Vec<String>;
    fn settled(&self, library: &str, attempt: &str, state: &str, publication: Option<&str>);
    fn correction(&self, library: &str, attempt: &str, key: &str, payload: &Value);
    fn remove(&self, library: &str, item: &str, removed_ms: u64) -> bool;
}
