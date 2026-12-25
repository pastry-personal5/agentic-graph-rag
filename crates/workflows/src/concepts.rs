//! Recoverable runs that place labels in concepts.

use crate::{analyze, services::Services};
use agr_domain::{
    ai::{Grants, Unknown, WaitReason},
    import::Interruption,
    jobs::{
        Cancel, Job, Outcome, Phase, Report, StoreError,
        tasks::{Call, Preparation},
    },
};
use agr_library::Jobs;

pub fn run(services: &Services, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
    let store = Jobs(services.library.clone());
    let claim = job.claim();
    let finished = || match store.finish_analysis(&claim) {
        Ok(()) => Outcome::Finished,
        Err(StoreError::Rejected) => Outcome::Interrupted(Interruption::NotRunning),
        Err(StoreError::Unavailable) => Outcome::LibraryLost,
    };
    report(Phase::Organizing, None);
    if job.analysis.is_some_and(|p| p.settled() == p.total) {
        return finished();
    }
    let Some(service) = &services.ai else {
        return Outcome::Waiting(WaitReason::Unknown(Unknown::InvalidProfile));
    };
    analyze::workflow::dispatch(
        service,
        &analyze::web::Web::default(),
        &store,
        &claim,
        cancel,
        |lease, mut profile, provider_version| {
            // The request needs no files or commands.
            profile.grants = Grants::default();
            let Some(batch) = store.concepts_input(lease)? else {
                return Ok(Preparation::Moved);
            };
            Ok(Preparation::Send(Box::new(Call::Concepts {
                profile,
                prompt: batch.prompt,
                numbers: batch.numbers,
                media: batch.media,
                repair: batch.repair,
                provider_version,
            })))
        },
        || report(Phase::Organizing, None),
    )
    .unwrap_or_else(|| {
        report(Phase::Organizing, None);
        finished()
    })
}
