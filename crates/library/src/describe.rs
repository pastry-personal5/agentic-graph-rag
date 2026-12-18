//! Plan and atomically publish original-photo title and description tasks.
use super::{
    Failure, analysis,
    jobs::{self, Jobs},
    neo4j::Transaction,
    tasks::running,
    writes,
};
use agr_domain::jobs::{
    Claim, Job, StoreError,
    tasks::{Attempt, Lease},
};
use serde_json::{Value, json};

/// Libraries from before the combined request can hold separate title tasks.
/// Remove them, and send again an unfinished photo whose description waits
/// staged for its title. A kept description-only result could not publish, so
/// it is dropped too. Replays find nothing left to change.
// shortcut: scans every task and attempt on each app start; drop once no such library remains.
pub(super) fn retire_title_tasks(transaction: &Transaction<'_>) -> Result<(), StoreError> {
    transaction.run(
        "MATCH (t:AGRTask {category: 'photo_description', state: 'done'}) WHERE t.photo_stage IS NOT NULL
         OPTIONAL MATCH (a:AGRAttempt {id: t.photo_stage})
         SET t.state = 'ready' REMOVE t.photo_stage, a.result",
        json!({}),
    )?;
    transaction.run(
        "MATCH (a:AGRAttempt) WHERE a.task ENDS WITH '|photo_description'
             AND a.result IS NOT NULL AND NOT a.result CONTAINS '\"title\"'
         REMOVE a.result",
        json!({}),
    )?;
    transaction.run(
        "MATCH (t:AGRTask) WHERE t.category IN ['photo_title', 'video_title']
         OPTIONAL MATCH (a:AGRAttempt {task: t.key})
         REMOVE a.result
         WITH DISTINCT t DETACH DELETE t",
        json!({}),
    )?;
    Ok(())
}

/// Bind the combined photo text task to the verified original at the source commit.
pub(super) fn plan_photos(
    transaction: &Transaction<'_>,
    claim: &Claim,
    photos: &[Value],
) -> Result<(), Failure> {
    if photos.is_empty() {
        return Ok(());
    }
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (src:AGRSource {key: photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'photo'})
         WITH m, photo ORDER BY photo.position
         WITH m, head(collect(photo)) AS photo
         FOREACH (_ IN CASE WHEN m.capture_place_revision IS NOT NULL AND m.capture_place_revision <> photo.digest THEN [1] ELSE [] END |
             REMOVE m.capture_place, m.capture_place_level, m.capture_place_attribution, m.capture_place_feature,
                 m.capture_place_revision, m.capture_place_source, m.capture_place_lookup_ms,
                 m.capture_place_policy
         )
         FOREACH (_ IN CASE WHEN m.capture_place_revision IS NULL AND m.capture_place_cache IS NOT NULL THEN [1] ELSE [] END |
             MERGE (:AGRPlaceCacheRemoval {key:m.capture_place_cache})
             REMOVE m.capture_place_cache
         )
         SET m.photo_input = photo.digest
         WITH m, photo
         WHERE (m.described_input IS NULL OR m.described_input <> photo.digest)
         MERGE (t:AGRTask {key: $job + '|' + m.id + '|photo_description'})
         ON CREATE SET t.job_id = $job, t.item = m.id, t.category = 'photo_description', t.state = 'ready',
             t.attempts = 0, t.photo_revision = photo.digest, t.photo_source = photo.source,
             t.photo_position = photo.position",
        json!({"job": claim.job_id, "photos": photos}),
    )?;
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (:AGRSource {key:photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         MATCH (w:AGRPlaceWork {item:m.id}) WHERE w.revision<>m.photo_input
         DETACH DELETE w",
        json!({"photos":photos}),
    )?;
    Ok(())
}

impl Jobs {
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_plan_photos(&self, claim: &Claim, photos: &[Value]) -> Result<(), StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            plan_photos(transaction, claim, photos)?;
            Ok(())
        })
    }

    pub fn photo_position(&self, lease: &Lease) -> Result<Option<u64>, StoreError> {
        self.write(|transaction| {
            let rows = transaction.run(
                "MATCH (t:AGRTask {key: $key, lease: $generation, state: 'leased'})
                 RETURN t.photo_position",
                json!({"key": lease.task.key(), "generation": lease.generation}),
            )?;
            Ok(rows.first().and_then(|row| row[0].as_u64()))
        })
    }

    pub fn pending_photos(&self, claim: &Claim) -> Result<bool, StoreError> {
        self.write(|transaction| {
            running(transaction, &claim.job_id, claim.generation)?;
            let rows = transaction.run(
                "MATCH (t:AGRTask {job_id: $job}) WHERE t.photo_revision IS NOT NULL
                 AND t.state IN ['ready','waiting','leased'] RETURN t.key LIMIT 1",
                json!({"job": claim.job_id}),
            )?;
            Ok(!rows.is_empty())
        })
    }
}

pub(super) fn stage_photo(
    transaction: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
) -> Result<(), Failure> {
    transaction.run(
        "MATCH (t:AGRTask {key: $key})
         SET t.state = 'done', t.lease = null, t.photo_stage = $attempt",
        json!({"key": lease.task.key(), "attempt": attempt.id}),
    )?;
    let rows = transaction.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, state: 'done', photo_revision: $digest})
         MATCH (a:AGRAttempt {id: t.photo_stage, task: t.key, revision: $digest, settled: 'used'})
         WHERE a.result IS NOT NULL RETURN t.key, a.result, a.id, t.photo_source",
        json!({"job": job.id, "item": lease.task.item, "digest": lease.revision}),
    )?;
    let [row] = rows.as_slice() else {
        return Ok(());
    };
    let key = row[0].as_str().ok_or(Failure::Protocol)?;
    let value: Value = serde_json::from_str(row[1].as_str().ok_or(Failure::Protocol)?)
        .map_err(|_| Failure::Protocol)?;
    let mut value = value.as_object().cloned().ok_or(Failure::Protocol)?;
    let title = value.remove("title").ok_or(Failure::Protocol)?;
    let description = value.remove("description").ok_or(Failure::Protocol)?;
    value.insert("attempt_id".into(), row[2].clone());
    value.insert("source_key".into(), row[3].clone());
    value.insert("job_id".into(), json!(job.id));
    value.insert("source_digest".into(), json!(lease.revision));
    value.insert("created_ms".into(), json!(jobs::now_ms()));
    // The description keeps the task key as its ID, and the title the key the
    // separate title task had.
    let title_id = format!("{}|{}|photo_title", job.id, lease.task.item);
    let texts = [
        (title_id.as_str(), "photo_title", title),
        (key, "photo_description", description),
    ]
    .map(|(id, kind, text)| {
        let mut value = value.clone();
        value.extend([
            ("id".into(), json!(id)),
            ("kind".into(), json!(kind)),
            ("text".into(), text),
        ]);
        value
    });
    analysis::invalidate(transaction, &lease.task.item)?;
    transaction.run(
        "MATCH (m:AGRMedia {id: $item})
         UNWIND $texts AS text
         MERGE (g:AGRGeneratedText {id: text.id})
         ON CREATE SET g += text
         MERGE (g)-[:AGR_TEXT_OF]->(m)
         WITH m, collect(g) AS texts
         SET m.current_title_id = head([g IN texts WHERE g.kind = 'photo_title' | g.id]),
             m.current_description_id = head([g IN texts WHERE g.kind = 'photo_description' | g.id]),
             m.described_input = $digest
         WITH m
         MATCH (t:AGRTask {job_id: $job, item: m.id}) MATCH (a:AGRAttempt {id: t.photo_stage})
         REMOVE a.result, t.photo_stage",
        json!({"item": lease.task.item, "digest": lease.revision, "job": job.id, "texts": texts}),
    )?;
    transaction.run(
        "MATCH (j:AGRJob|AGRUpdateSession {id: $job})
         SET j.calls_described = coalesce(j.calls_described, 0) + 1",
        json!({"job": job.id}),
    )?;
    writes::advance_visible(transaction)?;
    Ok(())
}

pub(super) fn photo_superseded(
    transaction: &Transaction<'_>,
    lease: &Lease,
) -> Result<bool, Failure> {
    let rows = transaction.run(
        "MATCH (t:AGRTask {key: $key}) WHERE t.photo_revision IS NOT NULL
         OPTIONAL MATCH (m:AGRMedia {id: t.item})
         WITH t, m
         WHERE m.photo_input IS NULL OR m.photo_input <> t.photo_revision
            OR m.described_input = t.photo_revision
         RETURN t.key",
        json!({"key": lease.task.key()}),
    )?;
    Ok(!rows.is_empty())
}

pub(super) fn retire_photo(
    transaction: &Transaction<'_>,
    lease: &Lease,
    state: &str,
) -> Result<(), Failure> {
    transaction.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, photo_revision: $revision})
         SET t.state = $state, t.lease = null, t.wait = null
         REMOVE t.photo_stage
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
        json!({"job": lease.task.job_id, "item": lease.task.item, "revision": lease.revision, "state": state}),
    )?;
    Ok(())
}
