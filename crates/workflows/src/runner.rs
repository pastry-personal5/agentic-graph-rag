//! Production dispatch for queued jobs. Foreground Update library has its own session lifecycle.

use crate::{analyze, concepts, import, index, review, services::Services};
use agr_domain::{
    import::Interruption,
    jobs::{Cancel, Job, JobRunner, Kind, Outcome, Report},
};

pub struct Runner(pub Services);

impl JobRunner for Runner {
    fn run(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
        match job.payload.kind() {
            Kind::Import => import::runner::run(&self.0, job, cancel, report),
            Kind::Analyze => analyze::runner::run(&self.0, job, cancel, report),
            Kind::Review => review::run(&self.0, job, cancel, report),
            Kind::Concepts => concepts::run(&self.0, job, cancel, report),
            Kind::Index => index::run(&self.0, job, cancel, report),
            Kind::Remove => self.0.library.run_removal(job, cancel, report),
            Kind::Update => Outcome::Interrupted(Interruption::NotRunning),
        }
    }

    fn resume_ready(&self, job: &Job) -> bool {
        self.0.library.place_resume_ready(job)
    }

    fn source_ready(&self, job: &Job) -> bool {
        match job.payload.kind() {
            Kind::Import => import::runner::source_ready(job),
            Kind::Remove => true,
            Kind::Analyze | Kind::Review | Kind::Concepts | Kind::Index | Kind::Update => false,
        }
    }
}
