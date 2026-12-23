//! Review setup, history, changes and undo. The job worker does the database I/O.

use super::{ffi::JobController, job_row, text};
use crate::job_worker::{Command, HISTORY_PAGE, Update};
use agr_domain::{
    ai,
    jobs::{Job, Kind, ReviewItem, ReviewScope},
};
use agr_library::{CHANGES_PAGE, Undone};
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QTimeZone};
use serde_json::{Value, json};
use std::pin::Pin;

#[derive(Default)]
pub(super) struct Review {
    pub history: Vec<Job>,
    pub more_history: bool,
    estimate: Value,
    estimate_failed: bool,
    /// The scope that the estimate describes, as the setup sent it.
    scope: Value,
    request: u64,
    /// A start whose result is unknown. Repeating it finds the same job.
    pending: Option<Start>,
    changes: Changes,
    changes_request: u64,
    /// The change that another view asked for.
    shown: (String, Option<Value>),
    undo: Undo,
}

impl Review {
    pub fn undoes(&self, job: &str) -> bool {
        self.undo.state == "running" && self.undo.job == job
    }
}

struct Start {
    id: String,
    scope: Value,
    limit: u32,
}

#[derive(Default)]
struct Changes {
    job: String,
    kind: String,
    rows: Vec<Value>,
    counts: Value,
    current: Value,
    more: bool,
    loading: bool,
    failed: bool,
    /// Rows changed while a page was loading.
    stale: bool,
    /// The job's change count when the rows were last read.
    seen: u64,
}

#[derive(Default)]
struct Undo {
    key: String,
    /// The change, or empty for a whole review.
    change: String,
    job: String,
    before: Option<u64>,
    total: Undone,
    state: &'static str,
}

/// The setup's choice. Items take precedence over the filters.
fn scope(value: &Value) -> ReviewScope {
    let text = |key: &str| {
        value[key]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    if let Some(items) = value["items"].as_array() {
        return ReviewScope::Selected(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|id| ReviewItem {
                    media_id: id.to_owned(),
                    analysis: None,
                })
                .collect(),
        );
    }
    let zone = QTimeZone::system_time_zone_id();
    ReviewScope::Filter {
        account_id: text("account"),
        all: value["all"] == true,
        from: text("from"),
        to: text("to"),
        zone: std::str::from_utf8(zone.as_slice())
            .ok()
            .filter(|zone| !zone.is_empty())
            .unwrap_or("UTC")
            .to_owned(),
    }
}

impl JobController {
    pub(super) fn review_history(&self) -> QString {
        text(
            &json!({"rows": self.review.history.iter().map(job_row).collect::<Vec<_>>(),
            "more": self.review.more_history}),
        )
    }

    pub(super) fn review_setup(&self) -> QString {
        let review = &self.review;
        text(
            &json!({"estimate": review.estimate, "scope": review.scope, "estimateFailed": review.estimate_failed,
            "pending": review.pending.as_ref().map(|start| json!({"scope": start.scope, "limit": start.limit}))}),
        )
    }

    pub(super) fn review_changes(&self) -> QString {
        let (changes, undo) = (&self.review.changes, &self.review.undo);
        text(
            &json!({"job": changes.job, "kind": changes.kind, "rows": changes.rows, "counts": changes.counts,
            "current": changes.current, "more": changes.more, "loading": changes.loading, "failed": changes.failed,
            "shown": self.review.shown.1, "shownId": self.review.shown.0,
            "undo": {"state": undo.state, "change": undo.change, "job": undo.job, "undone": undo.total.changes,
                "restored": undo.total.restored, "skipped": undo.total.skipped}}),
        )
    }

    pub(super) fn estimate_review(mut self: Pin<&mut Self>, input: &QString) {
        let value = match &self.review.pending {
            Some(start) => start.scope.clone(),
            None => serde_json::from_str(&input.to_string()).unwrap_or_default(),
        };
        let scope = scope(&value);
        {
            let review = &mut self.as_mut().rust_mut().review;
            review.request += 1;
            review.estimate_failed = false;
            // Keep the account choices while a new estimate loads.
            review.estimate = json!({"accounts": review.estimate["accounts"]});
            review.scope = value;
        }
        self.send(Command::EstimateReview {
            request: self.review.request,
            scope,
        });
        self.review_setup_changed();
    }

    pub(super) fn start_review(mut self: Pin<&mut Self>, input: &QString, limit: &QString) {
        if self.review.pending.is_none() {
            let Ok(limit) = ai::call_limit(&limit.to_string()) else {
                return self.refused(QString::from("call_limit"));
            };
            let Ok(id) = agr_library::new_id() else {
                return self.refused(QString::from("unavailable"));
            };
            self.as_mut().rust_mut().review.pending = Some(Start {
                id,
                scope: serde_json::from_str(&input.to_string()).unwrap_or_default(),
                limit,
            });
        }
        if let Some(start) = &self.review.pending {
            self.send(Command::StartReview {
                id: start.id.clone(),
                scope: scope(&start.scope),
                limit: start.limit,
            });
        }
        self.review_setup_changed();
    }

    pub(super) fn more_review_history(&self) {
        if let Some(last) = self
            .review
            .history
            .last()
            .filter(|_| self.review.more_history)
        {
            self.send(Command::History(
                Kind::Review,
                Some((last.created_ms, last.id.clone())),
            ));
        }
    }

    pub(super) fn open_review_changes(mut self: Pin<&mut Self>, job: &QString, kind: &QString) {
        {
            let review = &mut self.as_mut().rust_mut().review;
            let (job, kind) = (job.to_string(), kind.to_string());
            if review.changes.job == job && review.changes.kind == kind && !review.changes.failed {
                return;
            }
            let counts = if review.changes.job == job {
                review.changes.counts.take()
            } else {
                Value::Null
            };
            if review.undo.job != job && review.undo.state != "running" {
                review.undo = Undo::default();
            }
            review.changes = Changes {
                job,
                kind,
                counts,
                ..Changes::default()
            };
        }
        self.read_changes(None);
    }

    pub(super) fn more_review_changes(self: Pin<&mut Self>) {
        let changes = &self.review.changes;
        if changes.failed && changes.rows.is_empty() {
            return self.read_changes(None);
        }
        if let Some(before) = changes.rows.last().and_then(|row| row["sequence"].as_u64())
            && !changes.loading
        {
            self.read_changes(Some(before));
        }
    }

    pub(super) fn show_review_change(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.as_mut().rust_mut().review.shown = (id.clone(), None);
        if !id.is_empty() {
            self.send(Command::ReviewChange(id));
        }
        self.review_changes_changed();
    }

    /// An empty `change` undoes the whole review. A failed undo keeps its key.
    pub(super) fn undo_review(mut self: Pin<&mut Self>, job: &QString, change: &QString) {
        let (job, change) = (job.to_string(), change.to_string());
        if self.review.undo.state == "running" {
            return;
        }
        let retry = self.review.undo.state == "failed"
            && self.review.undo.job == job
            && self.review.undo.change == change;
        if !retry {
            let Ok(key) = agr_library::new_id() else {
                return self.refused(QString::from("unavailable"));
            };
            self.as_mut().rust_mut().review.undo = Undo {
                key,
                change,
                job,
                ..Undo::default()
            };
        }
        self.as_mut().rust_mut().review.undo.state = "running";
        self.as_mut().send_undo();
        self.review_changes_changed();
    }

    fn send_undo(self: Pin<&mut Self>) {
        let undo = &self.review.undo;
        self.send(if undo.change.is_empty() {
            Command::UndoReview {
                key: undo.key.clone(),
                job: undo.job.clone(),
                before: undo.before,
            }
        } else {
            Command::UndoReviewChange {
                key: undo.key.clone(),
                id: undo.change.clone(),
            }
        });
    }

    /// Read the loaded rows again, or the page before `before`.
    fn read_changes(mut self: Pin<&mut Self>, before: Option<u64>) {
        let total = self
            .review
            .history
            .iter()
            .chain(self.snapshot.jobs.iter().map(|view| &view.job))
            .filter(|job| job.id == self.review.changes.job)
            .filter_map(|job| job.analysis)
            .map(|progress| progress.triples)
            .max()
            .unwrap_or_default();
        let review = &mut self.as_mut().rust_mut().review;
        let changes = &mut review.changes;
        if changes.job.is_empty() {
            return self.review_changes_changed();
        }
        if changes.loading {
            changes.stale = true;
            return;
        }
        changes.loading = true;
        changes.failed = false;
        let limit = if before.is_some() {
            CHANGES_PAGE
        } else {
            // New rows arrive above the loaded ones, which stay loaded.
            let new = total.saturating_sub(changes.seen) as usize;
            changes.seen = total;
            page_size(changes.rows.len(), new)
        };
        review.changes_request += 1;
        let command = Command::ReviewChanges {
            request: review.changes_request,
            job: changes.job.clone(),
            kind: (!changes.kind.is_empty()).then(|| changes.kind.clone()),
            before,
            limit,
        };
        self.send(command);
        self.review_changes_changed();
    }

    /// Show a page of history, and return whether it was the first.
    pub(super) fn review_history_page(mut self: Pin<&mut Self>, rows: Vec<Job>, first: bool) {
        {
            let review = &mut self.as_mut().rust_mut().review;
            review.more_history = rows.len() == HISTORY_PAGE;
            if first {
                review.history = rows;
            } else {
                for row in rows {
                    if review.history.iter().all(|shown| shown.id != row.id) {
                        review.history.push(row);
                    }
                }
            }
        }
        self.review_history_changed();
    }

    pub(super) fn review_job_changed(self: Pin<&mut Self>, job: &Job) {
        if job.id == self.review.changes.job {
            self.read_changes(None);
        }
    }

    pub(super) fn review_started(mut self: Pin<&mut Self>, job: &Job) {
        if self
            .review
            .pending
            .as_ref()
            .is_some_and(|start| start.id == job.id)
        {
            self.as_mut().rust_mut().review.pending = None;
            self.as_mut().review_setup_changed();
            self.started_review(QString::from(job.id.as_str()));
        }
    }

    pub(super) fn forget_review(mut self: Pin<&mut Self>) {
        {
            let mut state = self.as_mut().rust_mut();
            let (request, changes_request) =
                (state.review.request + 1, state.review.changes_request + 1);
            state.review = Review {
                request,
                changes_request,
                ..Review::default()
            };
        }
        self.as_mut().review_history_changed();
        self.as_mut().review_setup_changed();
        self.review_changes_changed();
    }

    /// Apply a review result from the current library session.
    pub(super) fn review_update(mut self: Pin<&mut Self>, update: Update) {
        match update {
            Update::ReviewEstimate { request, value, .. } if request == self.review.request => {
                let review = &mut self.as_mut().rust_mut().review;
                review.estimate_failed = value.is_none();
                if let Some(value) = value {
                    review.estimate = value;
                }
                self.review_setup_changed();
            }
            Update::ReviewChanges {
                request,
                before,
                page,
                ..
            } => {
                let current = request == self.review.changes_request;
                if !current {
                    return;
                }
                let changes = &mut self.as_mut().rust_mut().review.changes;
                changes.loading = false;
                changes.failed = page.is_none();
                if let Some(mut page) = page {
                    let rows: Vec<Value> =
                        serde_json::from_value(page["rows"].take()).unwrap_or_default();
                    changes.counts = page["counts"].take();
                    changes.current = page["current"].take();
                    if before.is_some() {
                        changes.more = rows.len() == CHANGES_PAGE;
                        changes.rows.extend(rows);
                    } else {
                        changes.more = rows.len() >= CHANGES_PAGE.max(changes.rows.len());
                        changes.rows = rows;
                    }
                }
                if std::mem::take(&mut changes.stale) {
                    self.read_changes(None);
                } else {
                    self.review_changes_changed();
                }
            }
            Update::ReviewChange { id, value, .. } if id == self.review.shown.0 => {
                self.as_mut().rust_mut().review.shown.1 =
                    Some(value.filter(|value| !value.is_null()).unwrap_or(json!({})));
                self.review_changes_changed();
            }
            Update::ReviewUndone { key, result, .. } if key == self.review.undo.key => {
                let undo = &mut self.as_mut().rust_mut().review.undo;
                match result {
                    None => undo.state = "failed",
                    Some(result) => {
                        undo.total.changes += result.changes;
                        undo.total.restored += result.restored;
                        undo.total.skipped += result.skipped;
                        undo.before = result.next;
                        undo.state = if result.next.is_some() {
                            "running"
                        } else {
                            "done"
                        };
                    }
                }
                if self.review.undo.state == "running" {
                    self.as_mut().send_undo();
                    return self.review_changes_changed();
                }
                let shown = self.review.shown.0.clone();
                if !shown.is_empty() {
                    self.send(Command::ReviewChange(shown));
                }
                self.read_changes(None);
            }
            _ => {}
        }
    }
}

/// Rows to read again: the loaded ones and those that arrived above them. The
/// first read takes one page.
fn page_size(loaded: usize, new: usize) -> usize {
    match loaded {
        0 => CHANGES_PAGE,
        _ => CHANGES_PAGE.max(loaded + new),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_long_review_reads_one_page() {
        assert_eq!(page_size(0, 5000), CHANGES_PAGE);
        assert_eq!(page_size(CHANGES_PAGE, 7), CHANGES_PAGE + 7);
        assert_eq!(page_size(3, 2), CHANGES_PAGE);
    }
}
