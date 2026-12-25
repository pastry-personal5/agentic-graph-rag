//! Canonical JSON mapping for jobs and queue trouble rows.
use agr_domain::jobs::{
    Actions, Job, Kind, Payload, Reason, ReviewScope, Selection, Trouble, View,
};
use serde_json::{Value, json};
use std::path::Path;

fn name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

pub(super) fn names(selection: &Selection) -> Vec<&str> {
    match selection {
        Selection::Folder(path) => vec![name(path)],
        Selection::Archives(paths) => paths.iter().map(|path| name(path)).collect(),
    }
}

pub(super) fn job_row(job: &Job) -> Value {
    view_row(&View {
        job: job.clone(),
        position: None,
        phase: None,
        actions: Actions::default(),
    })
}

pub(super) fn view_row(view: &View) -> Value {
    let View {
        job,
        position,
        phase,
        actions,
    } = view;
    let export = job.payload.export();
    let update_target = match &job.payload {
        Payload::Update {
            account_id,
            start_item,
            ..
        } => Some(json!({
            "account": account_id,
            "start": start_item,
            "saved": job.checkpoint.as_ref().map(|checkpoint| checkpoint.anchor.as_str()),
        })),
        Payload::Import { .. }
        | Payload::Analyze { .. }
        | Payload::Index { .. }
        | Payload::Remove { .. }
        | Payload::Review { .. }
        | Payload::Concepts { .. } => None,
    };
    json!({
        "id": job.id, "generation": job.generation, "account": job.account.address,
        "kind": job.payload.kind().code(),
        "state": job.state.code(), "reason": job.reason.map(Reason::code),
        "reasonDetail": job.reason_detail,
        "created": job.created_ms, "started": job.started_ms, "settled": job.settled_ms,
        "folder": matches!(export, Some(Selection::Folder(_))), "names": export.map_or_else(Vec::new, names),
        "sourcePath": export.and_then(|selection| match selection {
            Selection::Folder(path) => Some(path),
            Selection::Archives(_) => None,
        }),
        "position": position, "phase": phase.map(|phase| phase.code()),
        "progress": job.progress.map(|progress| json!({
            "cursor": progress.cursor, "total": progress.total, "failed": progress.failed,
            "added": progress.totals.created, "reused": progress.totals.reused,
            "skipped": progress.totals.skipped, "suppressed": progress.totals.suppressed,
        })),
        "updateProgress": job.checkpoint.as_ref().map(|checkpoint| json!({
            "processed": checkpoint.step, "added": checkpoint.added,
            "matched": checkpoint.matched, "failed": checkpoint.failed, "suppressed": checkpoint.suppressed,
        })),
        "updateTarget": update_target,
        "analysisAll": matches!(job.payload, Payload::Analyze { all: true, .. }),
        "conceptsAll": matches!(job.payload, Payload::Concepts { all: true, .. }),
        "analysisEstimate": match job.payload {
            Payload::Concepts { estimated_labels, .. } => Some(estimated_labels),
            Payload::Analyze { estimated_items, .. } | Payload::Review { estimated_items, .. } => {
                Some(estimated_items)
            }
            _ => None,
        },
        "reviewScope": match &job.payload {
            Payload::Review { scope: ReviewScope::Selected(_), .. } => Some(json!({"selected": true})),
            Payload::Review { scope: ReviewScope::Filter { all, from, to, .. }, .. } => {
                Some(json!({"all": all, "from": from, "to": to}))
            }
            _ => None,
        },
        "removeSummary": match &job.payload {
            Payload::Remove { summary, .. } => Some(summary),
            _ => None,
        },
        "followUp": job.payload.follow_up().map(|limit| json!({
            "id": job.follow_up(), "limit": limit, "items": job.follow_up_items,
            "kind": if job.payload.kind() == Kind::Analyze { "review" } else { "analyze" },
        })),
        "origin": job.origin.as_ref().map(|origin| json!({"id": origin.job_id, "kind": origin.kind.code()})),
        "analysisWebReason": job.web_reason,
        "analysisProgress": job.analysis.map(|p| json!({"total": p.total, "succeeded": p.succeeded,
            "settled": p.settled(), "skipped": p.skipped, "failed": p.failed, "triples": p.triples, "kept": p.kept, "checked": p.checked})),
        "calls": {
            "limit": job.calls.limit, "used": job.calls.used, "reserved": job.calls.reserved,
            "failed": job.calls.failed, "described": job.calls.described,
            "waitingAnalysis": job.calls.waiting_analysis,
        },
        "actions": {
            "stop": actions.stop, "resume": actions.resume, "cancel": actions.cancel,
            "choose": actions.choose,
        },
    })
}

pub(super) fn trouble_row(trouble: &Trouble) -> Value {
    match trouble {
        Trouble::Stopped(job) | Trouble::Failed(job) => {
            json!({ "id": job.id, "kind": job.state.code(), "job": job_row(job) })
        }
        Trouble::FailedEntries(job) => {
            json!({ "id": job.id, "kind": "entries", "job": job_row(job) })
        }
        Trouble::IndexFailures { job, count } => {
            let id = job.as_ref().map_or_else(
                || "index-failures".to_owned(),
                |job| format!("index-failures:{}", job.id),
            );
            json!({ "id": id, "kind": "index_failures", "count": count, "job": job.as_ref().map(job_row) })
        }
        Trouble::MissingThumbnails(count) => {
            json!({ "id": "thumbnails", "kind": "thumbnails", "count": count })
        }
    }
}
