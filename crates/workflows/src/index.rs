use crate::services::Services;
use agr_domain::{
    import::Interruption,
    jobs::{Cancel, Job, Outcome, Phase, Report, StoreError},
    similarity::EncodeError,
};
use agr_library::{
    browse::{ThumbnailFailure, verified_thumbnail},
    similarity::IndexResult,
};

fn stopped(reason: StoreError) -> Outcome {
    match reason {
        StoreError::Rejected => Outcome::Interrupted(Interruption::NotRunning),
        StoreError::Unavailable => Outcome::LibraryLost,
    }
}

pub fn run(services: &Services, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
    report(Phase::Indexing, None);
    let library = &services.library;
    let claim = job.claim();
    let finished = || match library.finish_index(&claim) {
        Ok(()) => Outcome::Finished,
        Err(reason) => stopped(reason),
    };
    if job
        .analysis
        .is_some_and(|progress| progress.settled() == progress.total)
    {
        return finished();
    }
    if cancel.is_set() {
        return Outcome::Interrupted(Interruption::NotRunning);
    }
    let Some(encoder) = &services.photo_encoder else {
        return Outcome::IndexModelUnavailable;
    };
    if encoder.prepare().is_err() {
        return Outcome::IndexModelUnavailable;
    }
    let mut last_report = std::time::Instant::now();
    while !cancel.is_set() {
        let work = match library.claim_index_work(&claim) {
            Ok(Some(work)) => work,
            Ok(None) => return finished(),
            Err(reason) => return stopped(reason),
        };
        if cancel.is_set() {
            break;
        }
        let result = if work.skip {
            IndexResult::Skip
        } else {
            match verified_thumbnail(library.root(), &work.input) {
                Ok(jpeg) => match encoder.encode(&jpeg) {
                    Ok(vector) => IndexResult::Indexed(Box::new(vector)),
                    Err(EncodeError::ModelUnavailable) => return Outcome::IndexModelUnavailable,
                    Err(EncodeError::InvalidThumbnail) => IndexResult::InvalidThumbnail,
                    Err(EncodeError::Inference) => IndexResult::InferenceFailed,
                },
                Err(ThumbnailFailure::Unavailable) => return Outcome::Storage,
                Err(error) => IndexResult::Thumbnail(error),
            }
        };
        if cancel.is_set() {
            break;
        }
        if let Err(reason) = library.settle_index_work(&claim, &work, result) {
            return stopped(reason);
        }
        if last_report.elapsed() >= std::time::Duration::from_millis(250) {
            report(Phase::Indexing, None);
            last_report = std::time::Instant::now();
        }
    }
    Outcome::Interrupted(Interruption::NotRunning)
}
