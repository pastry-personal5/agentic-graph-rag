//! Source-bound Capture place work, shared by the import and update runners.

use super::{Failure, Writable, neo4j::Transaction, settings, writes};
use agr_domain::{
    import::{Interruption, Place},
    jobs::{Cancel, Claim, Job, Outcome, Reason, StoreError},
};
use serde_json::{Value, json};

/// Settle pending work and save the owner's decision in the transaction that
/// puts the stopped import back in the queue.
pub(super) fn skip_import_places(
    transaction: &Transaction<'_>,
    job: &Job,
) -> Result<(), StoreError> {
    let Some(Reason::Place(_)) = job.reason else {
        return Err(StoreError::Rejected);
    };
    // The stopped job and generation have already been validated under the
    // write lock. Its blocked photo may have been removed in the meantime.
    transaction.run(
        "MATCH (j:AGRJob {id:$job})
         SET j.capture_places_skipped = true",
        json!({"job":job.id}),
    )?;
    transaction.run(
        "MATCH (w:AGRPlaceWork {job_id:$job}) DETACH DELETE w",
        json!({"job":job.id}),
    )?;
    Ok(())
}

pub(super) fn plan(
    transaction: &Transaction<'_>,
    claim: &Claim,
    photos: &[Value],
) -> Result<(), Failure> {
    if photos.is_empty() {
        return Ok(());
    }
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (:AGRSource {key: photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'photo', photo_input: photo.digest})
         WHERE photo.latitude IS NULL OR photo.longitude IS NULL
         SET m.capture_place_revision = photo.digest, m.capture_place_source = photo.source,
             m.capture_place_policy = 1",
        json!({"photos":photos}),
    )?;
    transaction.run(
        "UNWIND $photos AS photo
         MATCH (:AGRSource {key: photo.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {kind: 'photo', photo_input: photo.digest})
         WITH m, photo ORDER BY photo.position
         WITH m, head(collect(photo)) AS photo
         WHERE photo.latitude IS NOT NULL AND photo.longitude IS NOT NULL
           AND (coalesce(m.capture_place_revision, '') <> photo.digest
                OR (m.capture_place IS NULL AND m.capture_place_lookup_ms <= timestamp() - 86400000))
         AND NOT EXISTS { MATCH (:AGRPlaceWork {job_id:$job,item:m.id,revision:photo.digest}) }
         MERGE (w:AGRPlaceWork {key: $job + '|' + m.id + '|' + photo.digest})
         ON CREATE SET w.job_id = $job, w.item = m.id, w.source = photo.source, w.revision = photo.digest,
           w.position = photo.position, w.latitude = photo.latitude, w.longitude = photo.longitude, w.accuracy = photo.accuracy",
        json!({"job": claim.job_id, "photos": photos}),
    )?;
    Ok(())
}

impl Writable {
    pub fn place_resume_ready(&self, job: &Job) -> bool {
        let Some(Reason::Place(reason)) = job.reason else {
            return true;
        };
        let Some(service) = &self.places else {
            return true;
        };
        if service.resume_ready(reason) {
            return true;
        }
        let rows = self.store().select(
            "MATCH (w:AGRPlaceWork {job_id:$job})
             MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {photo_input:w.revision})
             WHERE coalesce(m.capture_place_revision,'') <> w.revision
                OR (m.capture_place IS NULL AND m.capture_place_lookup_ms <= timestamp() - 86400000)
             RETURN w.latitude,w.longitude,w.accuracy ORDER BY w.position,w.key LIMIT 1",
            json!({"job":job.id}),
        );
        let Ok(rows) = rows else { return false };
        let Some(row) = rows.first() else { return true };
        // An obsolete or already-published lookup can be retired even while
        // credentials or credits prevent dispatch. Check eligible cache hits
        // locally as well, but only after pending invalidations are clear.
        let Ok(_lock) = settings::lock_file(&self.browse_assets().join("capture-place.lock"))
        else {
            return false;
        };
        if !self
            .store()
            .select(
                "MATCH (d:AGRPlaceCacheRemoval) RETURN d.key LIMIT 1",
                json!({}),
            )
            .is_ok_and(|rows| rows.is_empty())
        {
            return false;
        }
        row[0]
            .as_f64()
            .zip(row[1].as_f64())
            .and_then(|(lat, lon)| Place::new(lat, lon, None))
            .is_some_and(|point| service.cached(self.browse_assets(), point, row[2].as_f64()))
    }

    pub fn retry_blocked_place(&self, claim: &Claim, cancel: &Cancel) -> Option<Outcome> {
        self.places.as_ref()?;
        match self.store().select(
            "MATCH (w:AGRPlaceWork {job_id:$job}) WHERE w.block IS NOT NULL RETURN w.key LIMIT 1",
            json!({"job":claim.job_id}),
        ) {
            Ok(rows) if !rows.is_empty() => self.settle_places(claim, cancel),
            Ok(_) => None,
            Err(_) => Some(Outcome::LibraryLost),
        }
    }

    pub fn settle_places(&self, claim: &Claim, cancel: &Cancel) -> Option<Outcome> {
        self.places.as_ref()?;
        match self.resolve_places(claim, cancel) {
            Ok(outcome) => outcome,
            Err(_) if cancel.is_set() => Some(Outcome::Interrupted(Interruption::NotRunning)),
            Err(_) => Some(Outcome::LibraryLost),
        }
    }

    fn resolve_places(&self, claim: &Claim, cancel: &Cancel) -> Result<Option<Outcome>, Failure> {
        let Some(service) = &self.places else {
            return Ok(None);
        };
        let _place_gate = loop {
            if cancel.is_set() {
                return Ok(Some(Outcome::Interrupted(Interruption::NotRunning)));
            }
            match settings::lock_file(&self.browse_assets().join("capture-place.lock")) {
                Ok(lock) => break lock,
                Err(agr_platform::Error::Busy) => {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                Err(error) => return Err(error.into()),
            }
        };
        let context = json!({"job": claim.job_id, "generation":claim.generation});
        loop {
            if cancel.is_set() {
                return Ok(Some(Outcome::Interrupted(Interruption::NotRunning)));
            }
            let rows = self.store().select(
                "MATCH (j:AGRJob|AGRUpdateSession {id: $job, generation: $generation, state:'running'})
                 MATCH (w:AGRPlaceWork {job_id: j.id})
                 MATCH (:AGRSource {key: w.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {photo_input: w.revision})
                 WHERE (coalesce(m.capture_place_revision, '') <> w.revision
                     OR (m.capture_place IS NULL AND m.capture_place_lookup_ms <= timestamp() - 86400000))
                 RETURN w.key, w.latitude, w.longitude, w.accuracy ORDER BY w.position, w.key LIMIT 1",
                context.clone(),
            )?;
            let Some(row) = rows.first() else {
                // A source change, removal, or canonical merge can settle or
                // retire work while a different job is holding the lookup.
                let store = self.store();
                let transaction = store.lock(&self.library_id)?;
                transaction.run(
                    "MATCH (j:AGRJob|AGRUpdateSession {id:$job,generation:$generation,state:'running'})
                     MATCH (w:AGRPlaceWork {job_id:j.id})
                     WHERE NOT EXISTS {
                         MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {photo_input:w.revision})
                         WHERE coalesce(m.capture_place_revision,'') <> w.revision
                             OR (m.capture_place IS NULL AND m.capture_place_lookup_ms <= timestamp() - 86400000)
                     }
                     DETACH DELETE w",
                    context.clone(),
                )?;
                transaction.commit()?;
                if !cancel.is_set() && self.clean_place_cache()? {
                    service.enrich_boundary(self.browse_assets(), cancel);
                }
                return Ok(None);
            };
            let key = row[0].as_str().ok_or(Failure::Protocol)?;
            let point = row[1]
                .as_f64()
                .zip(row[2].as_f64())
                .and_then(|(lat, lon)| Place::new(lat, lon, None))
                .ok_or(Failure::Protocol)?;
            let cache_ready = self.clean_place_cache()?;
            let cached = if cache_ready {
                // Removal and source changes commit under this same lock. Check
                // the invalidation journal while the cache read is protected,
                // including a removal that committed since the previous lookup.
                let _files = self.lock_files()?;
                if self
                    .store()
                    .select(
                        "MATCH (d:AGRPlaceCacheRemoval) RETURN d.key LIMIT 1",
                        json!({}),
                    )?
                    .is_empty()
                {
                    service.reuse(self.browse_assets(), point, row[3].as_f64())
                } else {
                    None
                }
            } else {
                None
            };
            let result = cached.map(Ok).unwrap_or_else(|| service.lookup_provider(point, cache_ready, cancel, || {
                self.store().select(
                    "MATCH (j:AGRJob|AGRUpdateSession {id:$job,generation:$generation,state:'running'})
                     MATCH (w:AGRPlaceWork {key:$key,job_id:j.id})
                     MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(:AGRMedia {photo_input:w.revision})
                     RETURN w.key",
                    json!({"job":claim.job_id,"generation":claim.generation,"key":key}),
                ).is_ok_and(|rows| !rows.is_empty())
            }));
            if cancel.is_set() {
                return Ok(Some(Outcome::Interrupted(Interruption::NotRunning)));
            }
            let result = match result {
                Ok(result) => result,
                Err(reason) => {
                    let store = self.store();
                    let transaction = store.lock(&self.library_id)?;
                    let blocked = transaction.run(
                        "MATCH (j:AGRJob|AGRUpdateSession {id: $job, generation: $generation, state:'running'})
                         MATCH (w:AGRPlaceWork {key:$key,job_id:j.id})
                         MATCH (:AGRSource {key:w.source})-[:AGR_SOURCE_OF]->(:AGRMedia {photo_input:w.revision})
                         SET w.block=$reason RETURN w.key",
                        json!({"job":claim.job_id,"generation":claim.generation,"key":key,"reason":reason.code()}),
                    )?;
                    transaction.commit()?;
                    if !blocked.is_empty() {
                        return Ok(Some(Outcome::Place(reason)));
                    }
                    continue;
                }
            };
            let _files = self.lock_files()?;
            let store = self.store();
            let transaction = store.lock(&self.library_id)?;
            let label = result.label.as_ref();
            let parameters = json!({
                "job": claim.job_id, "generation": claim.generation, "key": key,
                "label": label.map(|label| &label.text), "level": label.map(|label| &label.level),
                "feature": label.and_then(|label| label.feature.as_ref()),
                "attribution": label.and_then(|label| label.attribution.as_ref()),
                "cache": result.exact_key, "time": super::jobs::now_ms(),
            });
            let rows = transaction.run(
                "MATCH (j:AGRJob|AGRUpdateSession {id: $job, generation: $generation, state:'running'})
                 MATCH (w:AGRPlaceWork {key: $key, job_id: j.id})
                 MATCH (:AGRSource {key: w.source})-[:AGR_SOURCE_OF]->(m:AGRMedia {photo_input: w.revision})
                 WHERE (coalesce(m.capture_place_revision, '') <> w.revision
                     OR (m.capture_place IS NULL AND m.capture_place_lookup_ms <= timestamp() - 86400000))
                 SET m.capture_place = $label, m.capture_place_level = $level, m.capture_place_feature = $feature,
                     m.capture_place_attribution = $attribution, m.capture_place_cache = $cache,
                     m.capture_place_revision = w.revision, m.capture_place_source = w.source,
                     m.capture_place_lookup_ms = $time, m.capture_place_policy = 1
                 DETACH DELETE w
                 RETURN m.id",
                parameters,
            )?;
            if !rows.is_empty() && label.is_some() {
                writes::advance_visible(&transaction)?;
            }
            transaction.commit()?;
            if !rows.is_empty() {
                service.remember(self.browse_assets(), &result);
            }
        }
    }

    pub(super) fn clean_place_cache(&self) -> Result<bool, Failure> {
        // Removal commits the tombstone with the media deletion. Clearing it
        // after the cache write is safe to repeat across a crash.
        let store = self.store();
        let pending = store.select(
            "MATCH (d:AGRPlaceCacheRemoval) RETURN d.key LIMIT 1",
            json!({}),
        )?;
        if pending.is_empty() {
            return Ok(true);
        }
        let _files = self.lock_files()?;
        loop {
            let transaction = store.lock(&self.library_id)?;
            let rows = transaction.run(
                "MATCH (d:AGRPlaceCacheRemoval)
                 RETURN d.key, EXISTS { MATCH (m:AGRMedia {capture_place_cache:d.key}) }
                 LIMIT 256",
                json!({}),
            )?;
            let mut complete = true;
            for row in &rows {
                let key = row[0].as_str().ok_or(Failure::Protocol)?;
                if row[1] == true || agr_places::forget(self.browse_assets(), key) {
                    transaction.run(
                        "MATCH (d:AGRPlaceCacheRemoval {key:$key}) DELETE d",
                        json!({"key":key}),
                    )?;
                } else {
                    complete = false;
                }
            }
            transaction.commit()?;
            if !complete || rows.len() < 256 {
                return Ok(complete);
            }
        }
    }
}
