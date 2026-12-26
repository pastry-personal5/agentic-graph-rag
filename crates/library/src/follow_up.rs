//! The job that a finished run adds for its own results. It is part of the
//! commit that marks the run done, so both hold or neither does.

use super::{
    Failure,
    analysis::{DESCRIBED, SCOPE, WAITING},
    jobs,
    neo4j::Transaction,
    review::{ANALYSIS, ANALYZED, IMAGES, REVIEWED},
    writable::Writable,
};
use agr_domain::jobs::{Job, Kind, Origin, Payload, Request, ReviewScope, follow_up_id};
use serde_json::json;

/// Items whose current description a run saved itself. `$parent` is the run.
const DESCRIBED_BY: &str = "MATCH (t:AGRTask {job_id: $parent, state: 'done'})
    WHERE t.category IN ['photo_description', 'video_description'] AND t.parent IS NULL
    MATCH (:AGRGeneratedText {id: t.key})-[:AGR_TEXT_OF]->(m:AGRMedia)
    WHERE m.current_description_id = t.key
    WITH DISTINCT m";

/// What an Analyze job starts from: the items of the run before it, if one
/// added it, and otherwise the whole library.
pub(super) fn described(origin: Option<&Origin>) -> &'static str {
    origin.map_or("MATCH (m:AGRMedia)", |_| DESCRIBED_BY)
}

impl Writable {
    /// The model settings for the job that this run adds. Reading them can
    /// contact the backend, so a run without the option skips that, and callers
    /// read them before they take the library lock.
    pub(super) fn follow_up_profile(&self, run: &str) -> Result<Option<String>, Failure> {
        let Some(service) = &self.ai else {
            return Ok(None);
        };
        let rows = self.store().select(
            "MATCH (j:AGRJob|AGRUpdateSession {id: $id}) WHERE j.follow_up_limit IS NOT NULL
             RETURN coalesce(j.kind, 'import')",
            json!({"id": run}),
        )?;
        Ok(match rows.first().and_then(|row| row[0].as_str()) {
            None => None,
            Some("analyze") => service.review_snapshot(),
            Some(_) => service.analysis_snapshot(),
        })
    }
}

/// Add the follow-up of a run that was just accepted as done. The caller
/// saves the run and commits.
pub(super) fn enroll(
    tx: &Transaction<'_>,
    job: &mut Job,
    profile: Option<String>,
) -> Result<(), Failure> {
    let Some(limit) = job.payload.follow_up() else {
        return Ok(());
    };
    let id = follow_up_id(&job.id);
    let count = |rows: &[Vec<serde_json::Value>], column: usize| {
        rows.first()
            .and_then(|row| row.get(column)?.as_u64())
            .ok_or(Failure::Protocol)
    };
    let payload = if let Payload::Analyze { account_id, .. } = &job.payload {
        // The library can hold many items, so their list stays in the server.
        let rows = tx.run(
            &format!(
                "MATCH (done:AGRAnalysisWork {{job_id: $parent, state: 'done'}})
                 MATCH (m:AGRMedia {{id: done.item}})
                 WHERE m.analysis_task = $parent + '|' + m.id + '|build_triples'
                   AND {SCOPE} AND {DESCRIBED} AND {ANALYZED} AND NOT {REVIEWED}
                 CREATE (:AGRReviewWork {{job_id: $job, item: m.id, position: m.id, state: 'chosen',
                     analysis: {ANALYSIS}, exact: true}})
                 WITH m, {IMAGES} AS images
                 RETURN count(m), sum(CASE WHEN any(i IN images WHERE i.digest IS NULL) THEN 0 ELSE size(images) END)"
            ),
            json!({"parent": job.id, "job": id, "account": account_id}),
        )?;
        Payload::Review {
            scope: ReviewScope::Selected(vec![]),
            estimated_items: count(&rows, 0)?,
            estimated_calls: count(&rows, 1)?,
        }
    } else {
        let account = match &job.payload {
            Payload::Update { account_id, .. } => account_id.clone(),
            _ => tx
                .run(
                    "MATCH (i:AGRImport {request_id: $job}) RETURN i.account_id",
                    json!({"job": job.id}),
                )?
                .first()
                .and_then(|row| row[0].as_str())
                .ok_or(Failure::Protocol)?
                .to_owned(),
        };
        let rows = tx.run(
            &format!("{DESCRIBED_BY} WHERE {SCOPE} AND {DESCRIBED} AND {WAITING} RETURN count(m)"),
            json!({"parent": job.id, "account": account}),
        )?;
        Payload::Analyze {
            account_id: Some(account),
            all: false,
            estimated_items: count(&rows, 0)?,
            follow_up: None,
        }
    };
    let (Payload::Analyze {
        estimated_items: items,
        ..
    }
    | Payload::Review {
        estimated_items: items,
        ..
    }) = payload
    else {
        return Err(Failure::Protocol);
    };
    job.follow_up_items = Some(items);
    if items == 0 {
        return Ok(());
    }
    let account = match &job.payload {
        Payload::Analyze { account_id, .. } => account_id.clone(),
        _ => None,
    };
    let mut added = Job::new(
        Request {
            id,
            account: job.account.clone(),
            payload,
            limit,
        },
        jobs::queued(tx)?,
        jobs::now_ms(),
    );
    added.origin = Some(Origin {
        job_id: job.id.clone(),
        kind: job.payload.kind(),
    });
    jobs::create(tx, &added)?;
    let profiled = match added.payload.kind() {
        // The list holds only new results, so it leaves out items that are
        // reviewed, or that left the analysis's account, before it runs. A list
        // chosen by hand has no account and reviews items again.
        Kind::Review => {
            "SET j.review_profile = $profile, j.analysis_all = false, j.analysis_account = $account"
        }
        _ => "SET j.analysis_profile = $profile",
    };
    tx.run(
        &format!("MATCH (j:AGRJob {{id: $id}}) {profiled}"),
        json!({"id": added.id, "profile": profile, "account": account}),
    )?;
    Ok(())
}
