//! Runs a claimed job's import from inventory to finalization.

use super::{
    Attempt, MAX_BATCH_ENTRIES, Opened, resume,
    source::{self, Limits, Selection},
    start,
};
use crate::local_library::{Failure, ImportError, Jobs, Writable};
use agentic_graph_rag_core::{
    import::Interruption,
    jobs::{Cancel, Job, JobRunner, Kind, Outcome, Phase, Progress, Report, tasks::Preparation},
};
use std::{sync::Arc, thread, time::Duration};

pub struct ImportRunner(pub Arc<Writable>);

impl JobRunner for ImportRunner {
    fn run(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
        if job.payload.kind() == Kind::Analyze {
            return run_analysis(&self.0, job, cancel, report);
        }
        if job.payload.kind() == Kind::Remove {
            return self.0.run_removal(job, cancel, report);
        }
        let limits = Limits {
            cancel: cancel.clone(),
            ..Limits::default()
        };
        match import(&self.0, job, limits, report) {
            Ok(outcome) => outcome,
            Err(_) if cancel.is_set() => Outcome::Interrupted(Interruption::NotRunning),
            Err(ImportError::Interrupted(reason)) => Outcome::Interrupted(reason),
            Err(ImportError::Library(Failure::Storage)) => Outcome::Storage,
            // Reopening the library settles any commit still unknown.
            Err(
                ImportError::Library(_) | ImportError::Unresolved | ImportError::SuppressionChanged,
            ) => Outcome::LibraryLost,
        }
    }

    fn resume_ready(&self, job: &Job) -> bool {
        self.0.place_resume_ready(job)
    }

    fn source_ready(&self, job: &Job) -> bool {
        job.payload.kind() == Kind::Remove
            || job
                .payload
                .export()
                .is_some_and(|selection| source::check(&Selection::from(selection)).is_ok())
    }
}

fn import(
    library: &Arc<Writable>,
    job: &Job,
    limits: Limits,
    report: Report<'_>,
) -> Result<Outcome, ImportError> {
    report(Phase::Checking, job.progress);
    let cancel = limits.cancel.clone();
    let claim = job.claim();
    let selection = Selection::from(job.payload.export().ok_or(Interruption::NotRunning)?);
    let opened = match library.import_session(&job.id)? {
        Some(session) => resume(&claim, session, &job.account, selection, limits)?,
        None => start(library, &claim, &job.account, selection, limits)?,
    };
    let Opened::Ready(mut attempt) = opened else {
        // Finishing the session also settles the job, so this cannot be Running.
        return Err(Interruption::StaleCursor.into());
    };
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
    loop {
        let mut text_outcome = None;
        if let Some(service) = &library.photos {
            let jobs = Jobs(library.clone());
            let describing = jobs.pending_photos(&claim).unwrap_or_default();
            if describing {
                report(Phase::Describing, progress(&attempt));
            }
            let source = std::sync::Mutex::new(&mut attempt);
            let next = service.run(library, &claim, &cancel, |lease, profile, formats| {
                let Some(position) = jobs.photo_position(lease)? else {
                    return Ok(Preparation::Fail);
                };
                let original = source.lock().unwrap().copy_original(
                    library,
                    position as usize,
                    &lease.revision,
                );
                Ok(match original {
                    Ok(file) => crate::photo_text::prepare(file.path(), profile, formats),
                    Err(ImportError::Interrupted(reason)) => {
                        Preparation::Stop(Outcome::Interrupted(reason))
                    }
                    Err(ImportError::Library(Failure::Storage)) => {
                        Preparation::Stop(Outcome::Storage)
                    }
                    Err(_) => Preparation::Stop(Outcome::LibraryLost),
                })
            });
            match next {
                Some(Outcome::Waiting(_) | Outcome::CallLimit) => text_outcome = next,
                Some(outcome) => return Ok(outcome),
                None => {}
            }
            if describing {
                report(Phase::Describing, progress(&attempt));
            }
            attempt.originals.clear();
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
    }
    report(Phase::Verifying, progress(&attempt));
    while attempt.repair_thumbnails(library)? > 0 {}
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

fn run_analysis(
    library: &Arc<Writable>,
    job: &Job,
    cancel: &Cancel,
    report: Report<'_>,
) -> Outcome {
    use agentic_graph_rag_core::{
        ai::{Unknown, WaitReason},
        jobs::StoreError,
    };
    let store = Jobs(library.clone());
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
    let Some(service) = &library.photos else {
        return Outcome::Waiting(WaitReason::Unknown(Unknown::InvalidProfile));
    };
    // The queue reporting callback is shared by the import and Analyze runners.
    service
        .analyze(&store, &claim, cancel, || report(Phase::Analyzing, None))
        .unwrap_or_else(|| {
            report(Phase::Analyzing, None);
            finished()
        })
}
