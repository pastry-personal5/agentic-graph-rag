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
            Kind::Import | Kind::Analyze | Kind::Remove => self.import.run(job, cancel, report),
            Kind::Update => {
                report(Phase::Updating, None);
                let describe = |request: &update::Request<'_>,
                                item: &update::VerifiedItem,
                                original: Option<&[u8]>| {
                    crate::photo_text::describe_slide(
                        &self.import.0,
                        &self.viewer,
                        request,
                        item,
                        original,
                    )
                };
                update::run_describing(
                    self.import.0.as_ref(),
                    &self.viewer,
                    job,
                    cancel,
                    self.import
                        .0
                        .photos
                        .is_some()
                        .then_some(&describe as &update::Describe<'_>),
                    |_| report(Phase::Updating, None),
                )
            }
        }
    }

    fn resume_ready(&self, job: &Job) -> bool {
        self.import.0.place_resume_ready(job)
    }

    fn source_ready(&self, job: &Job) -> bool {
        match job.payload.kind() {
            Kind::Import | Kind::Analyze | Kind::Remove => self.import.source_ready(job),
            Kind::Update => self.viewer.attached(),
        }
    }
}
