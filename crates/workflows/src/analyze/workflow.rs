//! Recoverable Analyze work and profile resolution.
use agr_ai::{Service, decode, encode};
use agr_domain::{
    ai::{self, Grants, Profile, Unknown, WaitReason},
    evidence::{self, Pass},
    jobs::{
        Cancel, Claim, Outcome, StoreError,
        tasks::{Call, Dispatcher, Lease, Preparation, SystemClock},
    },
};
use agr_library::{AnalysisInput as Input, AnalysisStep as Step, Jobs};
use agr_places::web::Client;

use super::web::{Routed, Web};

pub fn analyze(
    service: &Service,
    client: Option<&Client>,
    store: &Jobs,
    claim: &Claim,
    cancel: &Cancel,
    settled: impl Fn(),
) -> Option<Outcome> {
    let web = Web::new(client);
    // Whether the job may search is saved with its first run. The switch stops
    // it at any time.
    let allowed = std::sync::OnceLock::new();
    dispatch(
        service,
        &web,
        store,
        claim,
        cancel,
        |lease, profile, provider_version| {
            let switched = service.preferences().searches_web() && web.client.is_some();
            // A backend that can act on a page's text never gets one.
            let wanted = switched && profile.grants == Grants::default();
            let allowed = allowed.get_or_init(|| store.analysis_web(claim, wanted));
            let on = (*allowed)? && switched;
            let analysis = |input: Input, prompt, pass| {
                Preparation::Send(Box::new(Call::Analysis {
                    profile,
                    prompt,
                    signature: input.signature,
                    evidence: input.fields,
                    pass,
                    provider_version,
                }))
            };
            Ok(match store.analysis_step(lease, on, web.away())? {
                None => Preparation::Fail,
                Some(Step::Moved) => Preparation::Moved,
                Some(Step::Extract(input)) => {
                    let feedback = input.feedback.as_ref();
                    let prompt = evidence::prompt(&input.fields, feedback, on);
                    let pass = match feedback {
                        Some(_) => Pass::Repair { web: on },
                        None => Pass::Extract { web: on },
                    };
                    analysis(input, prompt, pass)
                }
                Some(Step::Read { input, prompt }) => analysis(input, prompt, Pass::Read),
                Some(Step::Search { source, .. }) if !web.answers(source) => {
                    Preparation::Stop(Outcome::Waiting(WaitReason::WebSearch))
                }
                Some(Step::Search {
                    source,
                    search,
                    signature,
                }) => Preparation::Send(Box::new(Call::Search {
                    source,
                    search,
                    signature,
                })),
            })
        },
        settled,
    )
}

/// Run a job's planned items with the one profile its first run froze.
pub(crate) fn dispatch(
    service: &Service,
    web: &Web<'_>,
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
        provider: &Routed {
            ai: service.provider(&store.0.library_id, cancel),
            web,
            cancel,
        },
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
