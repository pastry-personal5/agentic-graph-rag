//! Dispatch the shared queue's import and update jobs.

use agr_domain::{
    jobs::{Cancel, Job, JobRunner, Kind, Outcome, Phase, Report},
    update::{self, ViewerPort},
};
use agr_library::UpdateWriter;
use agr_workflows::{Runner as QueuedRunner, Services};

pub struct Runner {
    import: QueuedRunner,
    viewer: ViewerPort,
}

impl Runner {
    pub fn new(services: Services, viewer: ViewerPort) -> Self {
        Self {
            import: QueuedRunner(services),
            viewer,
        }
    }
}

impl JobRunner for Runner {
    fn run(&self, job: &Job, cancel: &Cancel, report: Report<'_>) -> Outcome {
        match job.payload.kind() {
            Kind::Import
            | Kind::Analyze
            | Kind::Review
            | Kind::Concepts
            | Kind::Index
            | Kind::Remove => self.import.run(job, cancel, report),
            Kind::Update => {
                report(Phase::Updating, None);
                let describe = |request: &update::Request<'_>,
                                item: &update::VerifiedItem,
                                original: Option<&[u8]>| {
                    agr_workflows::describe::describe_slide(
                        &self.import.0,
                        &self.viewer,
                        request,
                        item,
                        original,
                    )
                };
                let services = &self.import.0;
                let writer = UpdateWriter {
                    library: &services.library,
                    media: &*services.media,
                };
                update::run_describing(
                    &writer,
                    &self.viewer,
                    job,
                    cancel,
                    services
                        .ai
                        .is_some()
                        .then_some(&describe as &update::Describe<'_>),
                    |_| report(Phase::Updating, None),
                )
            }
        }
    }

    fn resume_ready(&self, job: &Job) -> bool {
        self.import.0.library.place_resume_ready(job)
    }

    fn source_ready(&self, job: &Job) -> bool {
        match job.payload.kind() {
            Kind::Import
            | Kind::Analyze
            | Kind::Review
            | Kind::Concepts
            | Kind::Index
            | Kind::Remove => self.import.source_ready(job),
            Kind::Update => self.viewer.attached(),
        }
    }
}
