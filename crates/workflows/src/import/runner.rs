//! Runs a claimed job's import from inventory to finalization.

use super::{Attempt, MAX_BATCH_ENTRIES, Opened, resume, start};
use crate::services::Services;
use agr_domain::{
    import::Interruption,
    jobs::{Cancel, Job, Outcome, Phase, Progress, Report, tasks::Preparation},
};
use agr_library::{Failure, ImportError, Jobs};
use agr_takeout::source::{self, Limits, Selection};
use std::{thread, time::Duration};

pub fn run(services: &Services, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
    let limits = Limits {
        cancel: cancel.clone(),
        ..Limits::default()
    };
    match import(services, job, limits, report) {
        Ok(outcome) => outcome,
        Err(_) if cancel.is_set() => Outcome::Interrupted(Interruption::NotRunning),
        Err(ImportError::Interrupted(reason)) => Outcome::Interrupted(reason),
        Err(ImportError::AccountConflict(details)) => Outcome::AccountConflict(details),
        Err(ImportError::Library(Failure::Storage)) => Outcome::Storage,
        Err(ImportError::Library(Failure::CorrectionConflict)) => Outcome::CorrectionConflict,
        // Reopening the library settles any commit still unknown.
        Err(
            ImportError::Library(_) | ImportError::Unresolved | ImportError::SuppressionChanged,
        ) => Outcome::LibraryLost,
    }
}

pub fn source_ready(job: &Job) -> bool {
    job.payload
        .export()
        .is_some_and(|selection| source::check(&Selection::from(selection)).is_ok())
}

fn import(
    services: &Services,
    job: &Job,
    limits: Limits,
    report: Report<'_>,
) -> Result<Outcome, ImportError> {
    let library = &services.library;
    report(Phase::Checking, job.progress);
    let cancel = limits.cancel.clone();
    let claim = job.claim();
    let selection = Selection::from(job.payload.export().ok_or(Interruption::NotRunning)?);
    let opened = match library.import_session(&job.id)? {
        Some(session) => resume(
            &claim,
            session,
            &job.account,
            selection,
            limits,
            services.media.clone(),
        )?,
        None => start(
            library,
            &claim,
            &job.account,
            selection,
            limits,
            services.media.clone(),
        )?,
    };
    let Opened::Ready(mut attempt) = opened else {
        // Finishing the session also settles the job, so this cannot be Running.
        return Err(Interruption::StaleCursor.into());
    };
    attempt.plan_text(library)?;
    let progress = |attempt: &Attempt| {
        Some(Progress {
            cursor: attempt.session.progress.cursor,
            total: attempt.session.total,
            totals: attempt.session.progress.totals,
            failed: attempt.session.progress.failed,
        })
    };
    let total = attempt.session.total;
    let look_up_places = attempt.session.look_up_capture_places;
    if look_up_places && let Some(outcome) = library.retry_blocked_place(&claim, &cancel) {
        return Ok(outcome);
    }
    let frames = crate::describe::FrameCache::default();
    loop {
        let mut text_outcome = None;
        if let Some(service) = &services.ai {
            let jobs = Jobs(library.clone());
            let describing = jobs.pending_photos(&claim).unwrap_or_default()
                || jobs.video_work(&claim).is_ok_and(|work| !work.is_empty());
            if describing {
                report(Phase::Describing, progress(&attempt));
            }
            let sampled = crate::describe::sample_videos(
                library,
                &*services.media,
                &claim,
                &cancel,
                &frames,
                |video| {
                    attempt
                        .copy_original(library, video.position as usize, &video.revision)
                        .map_err(|error| match error {
                            ImportError::Interrupted(reason) => Outcome::Interrupted(reason),
                            ImportError::Library(Failure::Storage) => Outcome::Storage,
                            _ => Outcome::LibraryLost,
                        })
                },
            );
            if let Some(outcome) = sampled {
                return Ok(outcome);
            }
            let describe_progress = progress(&attempt);
            let source = std::sync::Mutex::new(&mut attempt);
            let next = crate::describe::run(
                service,
                library,
                &claim,
                &cancel,
                |lease, profile, formats| {
                    if lease.task.frame.is_some() {
                        return crate::describe::prepare_frame(&jobs, &frames, lease, profile);
                    }
                    let Some(position) = jobs.photo_position(lease)? else {
                        return Ok(Preparation::Fail);
                    };
                    let original = source.lock().unwrap().copy_original(
                        library,
                        position as usize,
                        &lease.revision,
                    );
                    Ok(match original {
                        Ok(file) => crate::describe::prepare(
                            &*services.media,
                            file.path(),
                            profile,
                            formats,
                        ),
                        Err(ImportError::Interrupted(reason)) => {
                            Preparation::Stop(Outcome::Interrupted(reason))
                        }
                        Err(ImportError::Library(Failure::Storage)) => {
                            Preparation::Stop(Outcome::Storage)
                        }
                        Err(_) => Preparation::Stop(Outcome::LibraryLost),
                    })
                },
                || report(Phase::Describing, describe_progress),
            );
            match next {
                Some(Outcome::Waiting(_) | Outcome::CallLimit) => text_outcome = next,
                Some(outcome) => return Ok(outcome),
                None => {}
            }
            if describing {
                report(Phase::Describing, progress(&attempt));
            }
            attempt.originals.clear();
            frames.lock().unwrap().clear();
        }
        let place_outcome = look_up_places
            .then(|| library.settle_places(&claim, &cancel))
            .flatten();
        if let Some(outcome) = place_outcome.or(text_outcome) {
            return Ok(outcome);
        }
        if attempt.session.progress.cursor == total {
            break;
        }
        report(Phase::Importing, progress(&attempt));
        let cursor = attempt.session.progress.cursor;
        let key = format!("batch-{cursor}");
        settled(&cancel, || {
            attempt.run_batch(library, cursor, &key, MAX_BATCH_ENTRIES)
        })?;
        report(Phase::Importing, progress(&attempt));
    }
    report(Phase::Verifying, progress(&attempt));
    while attempt.repair_thumbnails(library)? > 0 {}
    attempt.restore_previews(library)?;
    settled(&cancel, || attempt.finish(library, total, "finish"))?;
    Ok(Outcome::Finished)
}

/// Repeat a request whose commit has an unknown outcome until it is known or
/// the library is lost. The request's key keeps its work from running twice.
fn settled<T>(
    cancel: &Cancel,
    mut request: impl FnMut() -> Result<T, ImportError>,
) -> Result<T, ImportError> {
    loop {
        match request() {
            Err(ImportError::Unresolved) if !cancel.is_set() => {
                thread::sleep(Duration::from_secs(1));
            }
            result => return result,
        }
    }
}
