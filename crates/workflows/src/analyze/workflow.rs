//! Recoverable Analyze work and profile resolution.
use agr_ai::{Service, decode, encode};
use agr_domain::{
    ai::{self, Profile, Unknown, WaitReason},
    jobs::{
        Cancel, Claim, Outcome, StoreError,
        tasks::{Call, Dispatcher, Lease, Preparation, SystemClock},
    },
};
use agr_library::Jobs;

pub fn analyze(
    service: &Service,
    store: &Jobs,
    claim: &Claim,
    cancel: &Cancel,
    settled: impl Fn(),
) -> Option<Outcome> {
    dispatch(
        service,
        store,
        claim,
        cancel,
        |lease, profile, provider_version| {
            let Some(input) = store.analysis_input(lease)? else {
                return Ok(Preparation::Fail);
            };
            Ok(Preparation::Send(Box::new(Call::Analysis {
                profile,
                prompt: agr_domain::evidence::prompt(&input.fields, input.feedback.as_ref(), false),
                signature: input.signature,
                evidence: input.fields,
                repair: input.feedback.is_some(),
                provider_version,
            })))
        },
        settled,
    )
}

/// Run a job's planned items with the one profile its first run froze.
pub(crate) fn dispatch(
    service: &Service,
    store: &Jobs,
    claim: &Claim,
    cancel: &Cancel,
    prepare: impl Fn(&Lease, Profile, Option<String>) -> Result<Preparation, StoreError> + Sync,
    settled: impl Fn(),
) -> Option<Outcome> {
    let preferences = service.preferences();
    let unavailable = WaitReason::Unknown(Unknown::ObservationFailed);
    // Qualify once per run. A stopped job refreshes the frozen assignment on resume.
    let resolved = std::sync::OnceLock::new();
    let resolver = |task| {
        resolved
            .get_or_init(|| {
                let frozen = store
                    .task_profile(claim, task, None)
                    .map_err(|_| unavailable)?;
                let profile = frozen
                    .as_deref()
                    .map(|frozen| decode(frozen).ok_or(unavailable))
                    .transpose()?;
                let version = std::cell::RefCell::new(None);
                let profile = ai::dispatch_profile(
                    profile.as_ref(),
                    &preferences,
                    task,
                    |profile| {
                        let evidence = service.support(profile);
                        *version.borrow_mut() = evidence.version;
                        evidence.support
                    },
                    ai::ENABLED_TASKS,
                )?;
                let saved = store
                    .task_profile(claim, task, Some(&encode(&profile)))
                    .map_err(|_| unavailable)?;
                if saved.as_deref().and_then(decode).as_ref() != Some(&profile) {
                    return Err(unavailable);
                }
                Ok((profile, version.into_inner()))
            })
            .as_ref()
            .map(|(profile, _)| profile.clone())
            .map_err(|reason| *reason)
    };
    Dispatcher {
        store,
        provider: &service.provider(&store.0.library_id, cancel),
        clock: &SystemClock,
        profile: &resolver,
        default_limit: preferences.call_limit,
        throttle: preferences.throttle,
        workers: preferences.parallel_requests as usize,
        cancel,
    }
    .run_reporting(
        claim,
        |lease, profile| {
            let version = resolved
                .get()
                .and_then(|result| result.as_ref().ok())
                .and_then(|(_, version)| version.clone());
            prepare(lease, profile, version)
        },
        settled,
    )
}
