//! Foreground update sessions in Neo4j: starting or resuming a session,
//! stopping it, and migrating legacy queued updates. The job queue never
//! dispatches these records; the desktop worker drives them directly.

use super::{
    Failure, Jobs,
    jobs::{load, now_ms, properties},
};
use agr_domain::jobs::{Claim, Event, Job, Payload, Reason, Request, State};
use serde_json::json;

impl Jobs {
    /// Migrate legacy update records in place so their references keep the same ID.
    pub fn recover_updates(&self, pending: Option<&(Claim, Reason)>) -> Result<(), Failure> {
        let _owner = self.0.lock_playback()?;
        let _files = self.0.lock_files()?;
        let store = self.0.store();
        store.prepare_update_sessions()?;
        let transaction = store.lock(&self.0.library_id)?;
        transaction.run(
            "MATCH (j:AGRJob {kind: 'update'})
             SET j:AGRUpdateSession, j.interval_seconds = coalesce(j.interval_seconds, $seconds)
             REMOVE j:AGRJob",
            json!({"seconds": agr_domain::update::DEFAULT_INTERVAL_SECONDS}),
        )?;
        transaction.run(
            "MATCH (j:AGRUpdateSession) WHERE j.state IN ['running', 'queued']
             CALL (j) {
                 MATCH (w:AGRPlaceWork {job_id:j.id}) WHERE w.block IS NOT NULL
                 MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(:AGRMedia {place_input:w.revision})
                 WITH w ORDER BY w.position,w.key LIMIT 1
                 RETURN head(collect(w.block)) AS place_block
             }
             SET j.state = 'stopped',
                 j.reason = CASE WHEN j.id = $job AND j.generation = $generation
                                 THEN $reason ELSE coalesce(place_block,'app_closed') END,
                 j.settled_ms = $now,
                 j.generation = j.generation + 1",
            json!({
                "now": now_ms(),
                "job": pending.map(|(claim, _)| &claim.job_id),
                "generation": pending.map(|(claim, _)| claim.generation),
                "reason": pending.map(|(_, reason)| reason.code()),
            }),
        )?;
        transaction.commit()
    }

    pub fn begin_update(
        &self,
        request: Request,
        resume: Option<&str>,
        seconds: u32,
    ) -> Result<(Job, u32), Failure> {
        let Payload::Update {
            account_id,
            start_item,
            ..
        } = &request.payload
        else {
            return Err(Failure::Protocol);
        };
        let profiles = if resume.is_none() {
            self.0
                .ai
                .as_ref()
                .map(|service| service.describe_snapshot())
        } else {
            None
        };
        let _files = self.0.lock_files()?;
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        if transaction
            .run(
                "MATCH (a:AGRAccount {id: $id, key: $key, imported: true}) RETURN a.id",
                json!({"id": account_id, "key": request.account.key}),
            )?
            .is_empty()
        {
            return Err(Failure::ImportIncomplete);
        }
        let (mut job, seconds) = match resume {
            Some(id) => {
                let mut saved = load(&transaction, id)?.ok_or(Failure::Protocol)?;
                let Payload::Update {
                    account_id: saved_account,
                    start_item: saved_start,
                    ..
                } = &saved.payload
                else {
                    return Err(Failure::Protocol);
                };
                let anchor = saved
                    .checkpoint
                    .as_ref()
                    .map_or(saved_start, |step| &step.anchor);
                if saved.state != State::Stopped
                    || saved_account != account_id
                    || anchor != start_item
                {
                    return Err(Failure::Protocol);
                }
                if !self.0.place_resume_ready(&saved) {
                    return Err(Failure::Busy);
                }
                let rows = transaction.run(
                    "MATCH (j:AGRUpdateSession {id: $id}) RETURN j.interval_seconds",
                    json!({"id": id}),
                )?;
                let [row] = rows.as_slice() else {
                    return Err(Failure::Protocol);
                };
                let seconds = row[0]
                    .as_u64()
                    .and_then(|seconds| u32::try_from(seconds).ok())
                    .filter(|seconds| *seconds > 0)
                    .unwrap_or(agr_domain::update::DEFAULT_INTERVAL_SECONDS);
                saved
                    .apply(saved.generation, &Event::Resume, None, now_ms())
                    .map_err(|_| Failure::Protocol)?;
                (saved, seconds)
            }
            None => {
                if seconds == 0 || load(&transaction, &request.id)?.is_some() {
                    return Err(Failure::Protocol);
                }
                (Job::new(request, None, now_ms()), seconds)
            }
        };
        job.apply(job.generation, &Event::Claim, None, now_ms())
            .map_err(|_| Failure::Protocol)?;
        transaction.run(
            "MERGE (j:AGRUpdateSession {id: $id})
             SET j += $properties, j.interval_seconds = $seconds",
            json!({"id": job.id, "properties": properties(&job), "seconds": seconds}),
        )?;
        super::jobs::seed_photo_profiles(&transaction, &job.id, profiles)?;
        let expected_generation = job.generation;
        let job = self.commit(transaction, None, job)?;
        if job.state != State::Running || job.generation != expected_generation {
            return Err(Failure::Protocol);
        }
        Ok((job, seconds))
    }

    pub fn interrupt_update(&self, job: &Job, reason: Reason) -> Result<(), Failure> {
        let _files = self.0.lock_files()?;
        let store = self.0.store();
        let transaction = store.lock(&self.0.library_id)?;
        transaction.run(
            "MATCH (j:AGRUpdateSession {id: $id, state: 'running', generation: $generation})
             SET j.state = 'stopped', j.reason = $reason, j.generation = j.generation + 1,
                 j.settled_ms = $now",
            json!({"id": job.id, "generation": job.generation, "reason": reason.code(), "now": now_ms()}),
        )?;
        transaction.commit()
    }
}
