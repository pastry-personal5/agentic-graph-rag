use super::{Backend, Effort, Grants, Kind, ModelDescriptor, Task, alias_error};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub const DEFAULT_CALL_LIMIT: u32 = 10_000;
pub const MAX_CALL_LIMIT: u32 = 10_000_000;
pub const MAX_THROTTLE_SECONDS: u32 = 3600;
/// The connector sends at most this many requests at once per backend.
pub const MAX_PARALLEL_REQUESTS: u32 = 4;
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assignment {
    pub backend: Option<String>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub effort_explicit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub backends: Vec<Backend>,
    pub assignments: BTreeMap<Task, Assignment>,
    pub call_limit: u32,
    pub throttle: Throttle,
    /// AI requests a job sends at once.
    pub parallel_requests: u32,
    pub look_up_capture_places: bool,
    /// Activity Details shows photos at full size.
    pub show_original_photos: bool,
    /// Analyze looks up names from saved text on the web.
    pub web_search: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            backends: vec![],
            assignments: BTreeMap::new(),
            call_limit: DEFAULT_CALL_LIMIT,
            throttle: Throttle::Off,
            parallel_requests: 1,
            look_up_capture_places: true,
            show_original_photos: true,
            web_search: false,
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
    /// grants and moves it to a new revision. A new type also clears the
    /// efforts of its assignments, which name levels of the old type.
    pub fn put_backend(&mut self, mut backend: Backend) {
        match self.backends.iter_mut().find(|row| row.id == backend.id) {
            Some(row) => {
                if row.kind != backend.kind {
                    for assignment in self.assignments.values_mut() {
                        if assignment.backend.as_deref() == Some(&backend.id) {
                            assignment.effort = None;
                            assignment.effort_explicit = false;
                        }
                    }
                }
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

    /// The Analyze backend, while it may read files or run commands. Text from
    /// the web never reaches such a backend, so it keeps web search off.
    pub fn web_search_blocked(&self) -> Option<&Backend> {
        let id = self.assignment(Task::BuildTriples).backend?;
        self.backend(&id)
            .filter(|backend| backend.grants != Grants::default())
    }

    pub fn searches_web(&self) -> bool {
        self.web_search && self.web_search_blocked().is_none()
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
                .as_ref()
                .is_some_and(|effort| descriptor.efforts_for(task).contains(effort))
        {
            assignment.effort = descriptor.default_effort.clone();
            assignment.effort_explicit = false;
        }
        assignment.model = Some(model.into());
    }

    /// Selects a backend and one of its current models together. A pinned
    /// model is implicit in its backend and needs no listing.
    pub fn assign_model(
        &mut self,
        task: Task,
        backend: &str,
        model: &str,
        listed: Option<&[ModelDescriptor]>,
    ) -> bool {
        let Some(row) = self.backend(backend) else {
            return false;
        };
        if let Some(pinned) = row.kind.pinned_model() {
            if pinned != model {
                return false;
            }
            self.assign(task, backend);
            return true;
        }
        if !listed.is_some_and(|models| models.iter().any(|entry| entry.id == model)) {
            return false;
        }
        let current = self.assignment(task);
        if current.backend.as_deref() != Some(backend) || current.model.as_deref() != Some(model) {
            self.assign(task, backend);
            self.set_model(task, model, listed);
        }
        true
    }

    pub fn set_effort(&mut self, task: Task, effort: Effort) {
        let assignment = self.assignments.entry(task).or_default();
        assignment.effort = Some(effort);
        assignment.effort_explicit = true;
    }

    pub fn inherit_effort(&mut self, task: Task) {
        let assignment = self.assignments.entry(task).or_default();
        assignment.effort = None;
        assignment.effort_explicit = false;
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
            parallel_requests: match value.get("parallel_requests") {
                Some(value) => u32::try_from(value.as_u64()?)
                    .ok()
                    .filter(|count| (1..=MAX_PARALLEL_REQUESTS).contains(count))?,
                None => 1,
            },
            look_up_capture_places: match value.get("look_up_capture_places") {
                Some(value) => value.as_bool()?,
                None => true,
            },
            show_original_photos: match value.get("show_original_photos") {
                Some(value) => value.as_bool()?,
                None => true,
            },
            web_search: match value.get("web_search") {
                Some(value) => value.as_bool()?,
                None => false,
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
                    effort_explicit: match row.get("effort_explicit") {
                        Some(value) => value.as_bool()?,
                        None => false,
                    },
                },
            );
        }
        Some(preferences)
    }
}
