//! Dispatch the shared queue's import and update jobs.

use crate::{local_library::Writable, takeout_import::ImportRunner};
use agentic_graph_rag_core::{
    jobs::{Cancel, Job, JobRunner, Kind, Outcome, Phase, Report},
    update::{self, ViewerPort},
};
use std::sync::Arc;

pub struct Runner {
    import: ImportRunner,
    viewer: ViewerPort,
}

impl Runner {
    pub fn new(library: Arc<Writable>, viewer: ViewerPort) -> Self {
        Self {
            import: ImportRunner(library),
            viewer,
        }
    }
}

impl JobRunner for Runner {
    fn run(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
        match job.payload.kind() {
            Kind::Import => self.import.run(job, cancel, report),
            Kind::Update => {
                report(Phase::Updating, None);
                update::run(self.import.0.as_ref(), &self.viewer, job, cancel, |_| {
                    report(Phase::Updating, None)
                })
            }
        }
    }

    fn source_ready(&self, job: &Job) -> bool {
        match job.payload.kind() {
            Kind::Import => self.import.source_ready(job),
            Kind::Update => self.viewer.attached(),
        }
    }
}
