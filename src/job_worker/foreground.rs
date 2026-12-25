//! Foreground Update library execution and session settlement.
use super::{Command, Service, Update, lock};
use agr_domain::{
    import::Interruption,
    jobs::{Claim, JobStore, Kind, Notice, Outcome, Reason, Request},
    update::{self, Playback},
};
use agr_library::{Failure, Jobs, UpdateWriter, Writable};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub(super) struct ForegroundRun {
    pub(super) id: String,
    pub(super) library_id: String,
    pub(super) generation: u64,
    pub(super) epoch: u64,
    pub(super) playback: Playback,
    pub(super) seconds: u32,
    pub(super) closing: Arc<AtomicBool>,
    pub(super) library_lost: Arc<AtomicBool>,
    pub(super) thread: JoinHandle<Option<(Claim, Reason)>>,
}

impl Service {
    pub(super) fn publish_update(&mut self, epoch: u64, id: &str) {
        let Some(open) = self.current().filter(|open| open.epoch == epoch) else {
            return;
        };
        if self.settle_update_stop(&open.library).is_err() {
            return;
        }
        let mut next = Some(id.to_owned());
        while let Some(id) = next.take() {
            if let Ok(Some(job)) = open.queue.store().job(&id) {
                next = job.follow_up();
                self.send(Update::Notice {
                    epoch,
                    notice: Notice::Changed(Box::new(job)),
                    hidden_from_history: false,
                });
            }
        }
    }

    pub(super) fn publish_playback(&mut self) {
        let run = self
            .foreground
            .as_ref()
            .filter(|run| !run.thread.is_finished());
        let status = run.map_or(("", 0), |run| (run.playback.status(), run.seconds));
        if self.playback_status != status {
            self.playback_status = status;
            self.send(Update::Playback {
                run: run.map(|run| (run.epoch, run.id.clone(), run.generation)),
                state: status.0,
                seconds: status.1,
            });
        }
    }

    pub(super) fn join_foreground(&mut self, run: ForegroundRun) {
        if let Ok(Some(stop)) = run.thread.join() {
            self.pending_update_stops.insert(run.library_id, stop);
        }
    }

    pub(super) fn settle_update_stop(&mut self, library: &Arc<Writable>) -> Result<(), Failure> {
        if let Some(stop) = self.pending_update_stops.get(&library.library_id) {
            Jobs(library.clone()).recover_updates(Some(stop))?;
            self.pending_update_stops.remove(&library.library_id);
        }
        Ok(())
    }

    pub(super) fn stop_update_for_library_loss(&self) {
        if let Some(run) = &self.foreground {
            run.library_lost.store(true, Ordering::Relaxed);
            run.playback.stop();
        }
    }

    pub(super) fn start_update(
        &mut self,
        request: Request,
        resume: Option<&str>,
        seconds: u32,
    ) -> Result<(), Failure> {
        if self
            .foreground
            .as_ref()
            .is_some_and(|run| !run.thread.is_finished())
        {
            return Err(Failure::Busy);
        }
        if !self.viewer.attached() {
            return Err(Failure::Unavailable);
        }
        if let Some(run) = self.foreground.take() {
            self.join_foreground(run);
        }
        let open = self
            .current()
            .filter(|open| !open.suspended.load(Ordering::Relaxed))
            .ok_or(Failure::Unavailable)?;
        if !open.assets_ready.load(Ordering::Acquire) {
            return Err(Failure::Busy);
        }
        let library = open.library.clone();
        let services = open.services.clone();
        self.settle_update_stop(&library)?;
        let owner = library.lock_playback()?;
        let jobs = Jobs(library.clone());
        let (job, seconds) = jobs.begin_update(request, resume, seconds)?;
        let playback = Playback::default();
        let runner = playback.clone();
        let viewer = self.viewer.clone();
        let closing = Arc::new(AtomicBool::new(false));
        let retired = closing.clone();
        let library_lost = Arc::new(AtomicBool::new(false));
        let disconnected = library_lost.clone();
        let commands = self.commands.clone();
        let epoch = open.epoch;
        let running = job.clone();
        let sink = self.sink.clone();
        self.playback_status = ("playing", seconds);
        self.send(Update::Started(job.clone()));
        self.send(Update::Playback {
            run: Some((epoch, job.id.clone(), job.generation)),
            state: "playing",
            seconds,
        });
        let thread = thread::spawn(move || {
            let changed = || {
                let _ = commands.send(Command::UpdateChanged {
                    epoch,
                    id: running.id.clone(),
                });
            };
            let describe = |request: &update::Request<'_>,
                            item: &update::VerifiedItem,
                            original: Option<&[u8]>| {
                agr_workflows::describe::describe_slide(&services, &viewer, request, item, original)
            };
            let writer = UpdateWriter {
                library: &services.library,
                media: &*services.media,
            };
            let posted_step =
                std::cell::Cell::new(running.checkpoint.as_ref().map(|saved| saved.step));
            let outcome = update::run_foreground_describing(
                &writer,
                &viewer,
                &running,
                &runner,
                Duration::from_secs(seconds.into()),
                services
                    .ai
                    .is_some()
                    .then_some(&describe as &update::Describe<'_>),
                |checkpoint| {
                    if posted_step.replace(Some(checkpoint.step)) == Some(checkpoint.step) {
                        // Describe can change call usage without moving the checkpoint.
                        changed();
                    } else if let Some(sink) = &*lock(&sink) {
                        // This notification must not wait for history and report reads.
                        sink(Update::Checkpoint {
                            epoch,
                            id: running.id.clone(),
                            generation: running.generation,
                            checkpoint: checkpoint.clone(),
                        });
                    }
                },
            );
            let reason = match outcome {
                Outcome::Finished => None,
                _ if viewer.app_closing() => Some(Reason::AppClosed),
                _ if disconnected.load(Ordering::Relaxed) => Some(Reason::LibraryUnavailable),
                _ if retired.load(Ordering::Relaxed) => Some(Reason::AppClosed),
                Outcome::Interrupted(_) if runner.stopped() => Some(Reason::Owner),
                Outcome::Interrupted(_) => Some(Reason::Internal),
                Outcome::UpdateInterrupted(reason) => Some(Reason::Update(reason)),
                Outcome::Storage => Some(Reason::Storage),
                Outcome::LibraryChanged => Some(Reason::LibraryChanged),
                Outcome::CorrectionConflict => Some(Reason::CorrectionConflict),
                Outcome::LibraryLost => Some(Reason::LibraryUnavailable),
                Outcome::CallLimit => Some(Reason::CallLimit),
                Outcome::Waiting(reason) => Some(Reason::Wait(reason)),
                Outcome::IndexModelUnavailable => Some(Reason::IndexModel),
                Outcome::Place(reason) => Some(Reason::Place(reason)),
                // Updates never check account files; mirror the queue's mapping
                // so a future path that reaches here still reports one reason.
                Outcome::AccountConflict(_) => Some(Reason::Source(Interruption::AccountConflict)),
            };
            let unsettled = reason.and_then(|reason| {
                // Keep playback ownership until Stop settles. On quit, the next open
                // recovers the session if another writer still owns the lock.
                loop {
                    match jobs.interrupt_update(&running, reason) {
                        Ok(()) => return None,
                        Err(Failure::Busy)
                            if !retired.load(Ordering::Relaxed) && !viewer.app_closing() =>
                        {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => return Some((running.claim(), reason)),
                    }
                }
            });
            drop(owner);
            let _ = commands.send(Command::UpdateEnded {
                epoch,
                id: running.id,
                generation: running.generation,
            });
            unsettled
        });
        let id = job.id.clone();
        self.foreground = Some(ForegroundRun {
            id: id.clone(),
            library_id: open.library.library_id.clone(),
            generation: job.generation,
            epoch,
            playback,
            seconds,
            closing,
            library_lost,
            thread,
        });
        self.with_queue(Command::View(id));
        self.with_queue(Command::History(Kind::Update, None));
        Ok(())
    }
}
