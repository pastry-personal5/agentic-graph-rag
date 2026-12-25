//! Setup and history of the job that organizes labels into concepts.

use super::{ffi::JobController, job_row, text};
use crate::job_worker::Command;
use agr_domain::{
    ai,
    jobs::{Job, Kind},
};
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use std::pin::Pin;

#[derive(Default)]
pub(super) struct Concepts {
    pub history: Vec<Job>,
    pub more_history: bool,
    /// Null until it is known.
    estimate: Value,
    estimate_failed: bool,
    request: u64,
    /// A start whose result is unknown. Repeating it finds the same job.
    pending: Option<Start>,
}

struct Start {
    id: String,
    all: bool,
    limit: u32,
}

impl JobController {
    pub(super) fn concepts_history(&self) -> QString {
        let concepts = &self.concepts;
        text(
            &json!({"rows": concepts.history.iter().map(job_row).collect::<Vec<_>>(),
            "more": concepts.more_history}),
        )
    }

    pub(super) fn concepts_setup(&self) -> QString {
        let concepts = &self.concepts;
        let pending = concepts.pending.as_ref();
        text(
            &json!({"estimate": concepts.estimate, "estimateFailed": concepts.estimate_failed,
            "pending": pending.map(|start| json!({"all": start.all, "limit": start.limit}))}),
        )
    }

    pub(super) fn estimate_concepts(mut self: Pin<&mut Self>) {
        let request = {
            let concepts = &mut self.as_mut().rust_mut().concepts;
            concepts.request += 1;
            concepts.estimate = Value::Null;
            concepts.estimate_failed = false;
            concepts.request
        };
        self.send(Command::EstimateConcepts(request));
        self.concepts_setup_changed();
    }

    pub(super) fn start_concepts(mut self: Pin<&mut Self>, all: bool, limit: &QString) {
        if self.concepts.pending.is_none() {
            let Ok(limit) = ai::call_limit(&limit.to_string()) else {
                return self.refused(QString::from("call_limit"));
            };
            let Ok(id) = agr_library::new_id() else {
                return self.refused(QString::from("unavailable"));
            };
            self.as_mut().rust_mut().concepts.pending = Some(Start { id, all, limit });
        }
        if let Some(start) = &self.concepts.pending {
            self.send(Command::StartConcepts {
                id: start.id.clone(),
                all: start.all,
                limit: start.limit,
            });
        }
        self.concepts_setup_changed();
    }

    pub(super) fn more_concepts_history(&self) {
        let concepts = &self.concepts;
        if let Some(last) = concepts.history.last().filter(|_| concepts.more_history) {
            let after = (last.created_ms, last.id.clone());
            self.send(Command::History(Kind::Concepts, Some(after)));
        }
    }

    pub(super) fn concepts_estimated(mut self: Pin<&mut Self>, request: u64, value: Option<Value>) {
        if request != self.concepts.request {
            return;
        }
        let concepts = &mut self.as_mut().rust_mut().concepts;
        concepts.estimate_failed = value.is_none();
        concepts.estimate = value.unwrap_or_default();
        self.concepts_setup_changed();
    }

    pub(super) fn concepts_started(mut self: Pin<&mut Self>, job: &Job) {
        let pending = self.concepts.pending.as_ref();
        if pending.is_some_and(|start| start.id == job.id) {
            self.as_mut().rust_mut().concepts.pending = None;
            self.as_mut().concepts_setup_changed();
            self.started_concepts(QString::from(job.id.as_str()));
        }
    }

    pub(super) fn forget_concepts(mut self: Pin<&mut Self>) {
        let request = self.concepts.request + 1;
        self.as_mut().rust_mut().concepts = Concepts {
            request,
            ..Concepts::default()
        };
        self.as_mut().concepts_history_changed();
        self.concepts_setup_changed();
    }
}
