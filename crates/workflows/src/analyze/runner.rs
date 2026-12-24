use crate::services::Services;
use agr_domain::{
    import::Interruption,
    jobs::{Cancel, Job, Outcome, Phase, Report},
};
use agr_library::Jobs;

pub fn run(services: &Services, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
    use agr_domain::{
        ai::{Unknown, WaitReason},
        jobs::StoreError,
    };
    let store = Jobs(services.library.clone());
    let claim = job.claim();
    let finished = || match store.finish_analysis(&claim) {
        Ok(()) => Outcome::Finished,
        Err(StoreError::Rejected) => Outcome::Interrupted(Interruption::NotRunning),
        Err(StoreError::Unavailable) => Outcome::LibraryLost,
    };
    report(Phase::Analyzing, None);
    if job.analysis.is_some_and(|p| p.settled() == p.total) {
        return finished();
    }
    let Some(service) = &services.ai else {
        return Outcome::Waiting(WaitReason::Unknown(Unknown::InvalidProfile));
    };
    // The queue reporting callback is shared by the import and Analyze runners.
    let web = services.web.as_deref();
    super::workflow::analyze(service, web, &store, &claim, cancel, || {
        report(Phase::Analyzing, None)
    })
    .unwrap_or_else(|| {
        report(Phase::Analyzing, None);
        finished()
    })
}
