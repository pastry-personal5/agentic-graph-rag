use super::{Assignment, Effort, Grants, Kind, ModelDescriptor, Preferences, Task};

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
    /// The selected backend has no qualified video frame request shape.
    VideoFrames,
    NeedsGrants,
    Unsupported(Unsupported),
    Unknown(Unknown),
    NotEnabled,
    CaptureUnavailable,
    /// Neither web search service answers.
    WebSearch,
}

impl WaitReason {
    pub const ALL: [WaitReason; 27] = [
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
        WaitReason::CaptureUnavailable,
        WaitReason::WebSearch,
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
            WaitReason::CaptureUnavailable => "capture_unavailable",
            WaitReason::WebSearch => "web_search_unavailable",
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
    /// None identifies the original serialized profile contract.
    pub effort_explicit: Option<bool>,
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
    let explicit = assignment.effort_explicit;
    let think = if backend.kind.has_endpoint() && explicit {
        assignment
            .effort
            .as_ref()
            .is_some_and(|effort| *effort != Effort::Off)
    } else {
        backend.think
    };
    let effort = match backend.kind {
        Kind::Omlx if !explicit => Effort::omlx_qwen4(&model, assignment.effort.clone()),
        // A pinned model has no inherited effort, only one left by an earlier type.
        Kind::Ollama | Kind::ClaudeCode if !explicit => None,
        _ => assignment.effort,
    };
    Ok(Profile {
        task,
        backend: backend.id.clone(),
        revision: backend.revision,
        kind: backend.kind,
        profile_home: backend.profile_home.clone(),
        endpoint: backend.endpoint.clone(),
        think,
        model,
        effort,
        effort_explicit: Some(explicit),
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
    task: Task,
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
    match &assignment.effort {
        None if !descriptor.efforts_for(task).is_empty() => Err(WaitReason::ChooseEffort),
        Some(effort) if !descriptor.efforts_for(task).contains(effort) => {
            Err(WaitReason::EffortNotListed)
        }
        _ => Ok(()),
    }
}
