//! Storage operations for the versioned photo embedding population.

use crate::{Connection, Failure, neo4j::Transaction};
use serde_json::{Value, json};

impl Connection {
    /// Rebuild a missing or failed app-owned index under the verified binding.
    pub fn rebuild_similarity_index(&self) -> Result<(), Failure> {
        let writable = self.open_writable()?;
        let _files = writable.lock_files()?;
        let store = writable.store();
        if store.identify()? != writable.database_id() {
            return Err(Failure::WrongLibrary);
        }
        store.ensure_photo_vector_index(true)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Writable {
    /// Exercise the app-owned failed-index replacement using a disposable index.
    pub fn fixture_rebuild_failed_photo_index(&self) -> Result<(), Failure> {
        let _files = self.lock_files()?;
        self.store()
            .ensure_photo_vector_index_from(VectorIndexState::Failed, true)
    }
}

/// Remove vectors whose retained photo input changed. Call after writing the
/// thumbnail properties and before publishing the new library revision.
pub(super) fn invalidate(tx: &Transaction<'_>, ids: Vec<Value>) -> Result<(), Failure> {
    let current = current_embedding("m", "e");
    tx.run(
        &format!(
            "UNWIND $ids AS id MATCH (m:AGRMedia {{id:id}})
         MATCH (e:AGRPhotoEmbeddingDinov2 {{media_id:id}})
         WHERE NOT coalesce(m.kind = 'photo' AND {current}, false)
         DETACH DELETE e"
        ),
        json!({"ids": ids}),
    )?;
    tx.run(
        "UNWIND $ids AS id MATCH (m:AGRMedia {id:id})
         MATCH (w:AGRIndexWork {media_id:id}) WHERE w.state IN ['pending','leased']
           AND NOT coalesce(m.kind = 'photo' AND m.thumbnail = w.thumbnail
                AND m.thumbnail_recipe = w.recipe AND m.thumbnail_bytes = w.bytes, false)
         MATCH (j:AGRJob {id:w.job_id})
         SET w.state = 'skipped', j.analysis_skipped = j.analysis_skipped + 1
         REMOVE w.lease, w.thumbnail, w.recipe, w.bytes",
        json!({"ids":ids}),
    )?;
    Ok(())
}

/// Move a compatible vector to the kept photo, preserving its own compatible
/// vector where present. The writer has already resolved the kept thumbnail.
pub(super) fn merge(tx: &Transaction<'_>, from: &Value, keep: &Value) -> Result<(), Failure> {
    invalidate(tx, vec![keep.clone()])?;
    let params = json!({"from": from, "keep": keep});
    let current = current_embedding("m", "e");
    tx.run(
        &format!(
            "MATCH (e:AGRPhotoEmbeddingDinov2 {{media_id:$from}}), (m:AGRMedia {{id:$keep}})
         WHERE m.kind = 'photo' AND {current}
            AND NOT EXISTS {{ MATCH (:AGRPhotoEmbeddingDinov2 {{media_id:$keep}}) }}
         OPTIONAL MATCH (e)-[link:AGR_EMBEDDING_OF]->(:AGRMedia)
         DELETE link
         SET e.media_id = $keep
         CREATE (e)-[:AGR_EMBEDDING_OF]->(m)"
        ),
        params.clone(),
    )?;
    tx.run(
        "MATCH (w:AGRIndexWork {media_id:$from}), (m:AGRMedia {id:$keep}), (j:AGRJob {id:w.job_id})
         WHERE w.state IN ['pending','leased'] AND m.kind = 'photo'
           AND w.thumbnail = m.thumbnail AND w.recipe = m.thumbnail_recipe AND w.bytes = m.thumbnail_bytes
           AND (j.index_account IS NULL OR EXISTS {
               MATCH (copy:AGRCopy {account_id:j.index_account})-[:AGR_COPY_OF]->(holder:AGRMedia)
               WHERE holder.id IN [$keep,$from]
           })
           AND NOT EXISTS { MATCH (:AGRIndexWork {job_id:w.job_id, media_id:$keep}) }
         SET w.media_id = $keep, w.state = 'pending' REMOVE w.lease",
        params.clone(),
    )?;
    skip_retired_work(tx, from)?;
    tx.run(
        "MATCH (old:AGRIssue {key:'index:' + $from})
         MERGE (issue:AGRIssue {key:'index:' + $keep})
         ON CREATE SET issue.media_id = $keep, issue.code = 'index_failed',
             issue.job_id = old.job_id, issue.resolved = old.resolved
         SET issue.resolved = coalesce(issue.resolved,false) AND coalesce(old.resolved,false),
             issue.job_id = CASE WHEN NOT coalesce(old.resolved,false) THEN old.job_id ELSE issue.job_id END
         DELETE old",
        params.clone(),
    )?;
    tx.run(
        &format!(
            "MATCH (m:AGRMedia {{id:$keep}})<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
         WHERE {current}
         MATCH (i:AGRIssue {{key:'index:' + $keep}}) SET i.resolved = true"
        ),
        params.clone(),
    )?;
    tx.run(
        "MATCH (e:AGRPhotoEmbeddingDinov2 {media_id:$from}) DETACH DELETE e",
        params,
    )?;
    Ok(())
}

pub(super) fn skip_retired_work(tx: &Transaction<'_>, media: &Value) -> Result<(), Failure> {
    tx.run(
        "MATCH (w:AGRIndexWork {media_id:$media}) WHERE w.state IN ['pending','leased']
         MATCH (j:AGRJob {id:w.job_id})
         SET w.state = 'skipped', j.analysis_skipped = j.analysis_skipped + 1
         REMOVE w.lease, w.thumbnail, w.recipe, w.bytes",
        json!({"media":media}),
    )?;
    Ok(())
}

use crate::{Writable, browse::ThumbnailFailure, jobs, writes};
use agr_domain::{
    browse::{Row, ThumbnailRef},
    jobs::{AnalysisProgress, Claim, Event, Job, Payload, StoreError},
    media::{THUMBNAIL_BYTES, THUMBNAIL_RECIPE},
    similarity::{ARTIFACT_DIGEST, DIMENSIONS, Embedding, Input, PROFILE},
};

pub(super) const COMPATIBLE_THUMBNAIL: &str =
    "m.thumbnail =~ '[0-9a-f]{64}' AND m.thumbnail_recipe = $recipe
     AND m.thumbnail_bytes > 0 AND m.thumbnail_bytes <= $max_bytes";
pub(super) fn current_embedding(media: &str, embedding: &str) -> String {
    format!("{embedding}.current AND {embedding}.thumbnail = {media}.thumbnail
        AND {embedding}.recipe = {media}.thumbnail_recipe AND {embedding}.bytes = {media}.thumbnail_bytes
        AND {embedding}.recipe = {THUMBNAIL_RECIPE} AND {embedding}.profile = '{PROFILE}'
        AND {embedding}.artifact = '{ARTIFACT_DIGEST}' AND {embedding}.dimensions = {DIMENSIONS}
        AND {embedding}.metric = 'cosine'")
}
/// What Index works on. It never includes historical records.
const SCOPE: &str = "(NOT coalesce(m.historical, false) AND ($account IS NULL OR EXISTS {
    MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy {account_id:$account}) WHERE NOT coalesce(c.historical, false)
}))";

pub(super) fn freeze(tx: &Transaction<'_>, job: &mut Job) -> Result<(), Failure> {
    let Payload::Index { account_id } = &job.payload else {
        return Ok(());
    };
    if job.analysis.is_some() {
        return Ok(());
    }
    let current = current_embedding("m", "e");
    let rows = tx.run(
        &format!(
            "MATCH (j:AGRJob {{id:$job}})
             CALL (j) {{
                 MATCH (m:AGRMedia {{kind:'photo'}})
                 WHERE {SCOPE} AND {COMPATIBLE_THUMBNAIL} AND NOT EXISTS {{
                     MATCH (m)<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
                     WHERE {current}
                 }}
                 CREATE (:AGRIndexWork {{job_id:j.id, media_id:m.id, thumbnail:m.thumbnail,
                     recipe:m.thumbnail_recipe, bytes:m.thumbnail_bytes, state:'pending'}})
                 RETURN count(*) AS total
             }}
             SET j.analysis_total = total, j.analysis_succeeded = 0, j.analysis_skipped = 0,
                 j.index_failed = 0, j.index_profile = $profile
             RETURN total"
        ),
        json!({"job":job.id, "account":account_id, "recipe":THUMBNAIL_RECIPE,
            "max_bytes":THUMBNAIL_BYTES, "profile":PROFILE}),
    )?;
    let total = rows
        .first()
        .and_then(|row| row[0].as_u64())
        .ok_or(Failure::Protocol)?;
    job.analysis = Some(AnalysisProgress {
        total,
        ..AnalysisProgress::default()
    });
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Coverage {
    pub total: u64,
    pub indexed: u64,
    pub eligible: u64,
    pub unavailable: u64,
}

pub struct IndexWork {
    pub media_id: String,
    pub input: Input,
    pub skip: bool,
}

pub enum IndexResult {
    Indexed(Box<Embedding>),
    Thumbnail(ThumbnailFailure),
    InvalidThumbnail,
    InferenceFailed,
    Skip,
}

fn require_index(tx: &Transaction<'_>, claim: &Claim) -> Result<Option<String>, StoreError> {
    let rows = tx.run(
        "MATCH (j:AGRJob {id:$job, state:'running', kind:'index',
            generation:$generation, index_profile:$profile}) RETURN j.index_account",
        json!({"job":claim.job_id, "generation":claim.generation, "profile":PROFILE}),
    )?;
    let [row] = rows.as_slice() else {
        return Err(StoreError::Rejected);
    };
    Ok(row[0].as_str().map(str::to_owned))
}

impl Writable {
    pub fn index_setup(&self, account: Option<&str>) -> Result<Value, Failure> {
        let coverage = self.index_coverage(account)?;
        let accounts = self.store().select(
            "MATCH (a:AGRAccount) WHERE EXISTS { MATCH (:AGRCopy {account_id:a.id}) }
             RETURN a {.id, .address} ORDER BY a.address, a.id",
            json!({}),
        )?;
        Ok(
            json!({"accounts":accounts.iter().map(|row| &row[0]).collect::<Vec<_>>(),
            "account":account, "total":coverage.total, "indexed":coverage.indexed,
            "eligible":coverage.eligible, "unavailable":coverage.unavailable}),
        )
    }

    pub fn index_account(
        &self,
        account: Option<&str>,
    ) -> Result<agr_domain::import::Account, Failure> {
        let Some(id) = account else {
            return Ok(agr_domain::import::Account {
                key: String::new(),
                address: String::new(),
            });
        };
        let rows = self.store().select(
            "MATCH (a:AGRAccount {id:$id}) RETURN a.address",
            json!({"id":id}),
        )?;
        let address = rows
            .first()
            .and_then(|row| row[0].as_str())
            .ok_or(Failure::Protocol)?;
        agr_domain::import::Account::new(address).map_err(|_| Failure::Protocol)
    }

    pub fn index_coverage(&self, account: Option<&str>) -> Result<Coverage, Failure> {
        let current = current_embedding("m", "e");
        let rows = self.store().select(
            &format!(
                "MATCH (:AGRLibrary {{key:'library', id:$library, schema:$schema}})
                 MATCH (m:AGRMedia {{kind:'photo'}}) WHERE {SCOPE}
                 OPTIONAL MATCH (m)<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
                 WITH m, coalesce({current}, false) AS indexed,
                      coalesce({COMPATIBLE_THUMBNAIL}, false) AS eligible
                 RETURN count(*), count(CASE WHEN indexed THEN 1 END),
                    count(CASE WHEN NOT indexed AND eligible THEN 1 END)"
            ),
            json!({"library":self.library_id, "schema":agr_domain::library::SCHEMA_VERSION,
                "account":account, "recipe":THUMBNAIL_RECIPE, "max_bytes":THUMBNAIL_BYTES}),
        )?;
        let [row] = rows.as_slice() else {
            return Err(Failure::Protocol);
        };
        let count = |i: usize| row.get(i).and_then(Value::as_u64).ok_or(Failure::Protocol);
        let (total, indexed, eligible) = (count(0)?, count(1)?, count(2)?);
        Ok(Coverage {
            total,
            indexed,
            eligible,
            unavailable: total.saturating_sub(indexed + eligible),
        })
    }

    pub fn claim_index_work(&self, claim: &Claim) -> Result<Option<IndexWork>, StoreError> {
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        let account = require_index(&tx, claim)?;
        let current = current_embedding("m", "e");
        let rows = tx.run(
            &format!(
                "MATCH (w:AGRIndexWork {{job_id:$job}})
                 WHERE w.state IN ['pending', 'leased']
                 WITH w ORDER BY w.media_id LIMIT 1
                 SET w.state = 'leased', w.lease = $generation
                 WITH w
                 OPTIONAL MATCH (m:AGRMedia {{id:w.media_id, kind:'photo'}})
                 WHERE {SCOPE} AND m.thumbnail = w.thumbnail
                     AND m.thumbnail_recipe = w.recipe AND m.thumbnail_bytes = w.bytes
                 OPTIONAL MATCH (m)<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
                 WHERE {current}
                 RETURN w.media_id, w.thumbnail, w.recipe, w.bytes, m IS NULL OR e IS NOT NULL"
            ),
            json!({"job":claim.job_id, "generation":claim.generation, "account":account}),
        )?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let parsed = (|| {
            Some(IndexWork {
                media_id: row[0].as_str()?.to_owned(),
                input: Input::new(ThumbnailRef {
                    digest: row[1].as_str()?.to_owned(),
                    recipe: row[2].as_u64()?,
                    bytes: row[3].as_u64()?,
                })?,
                skip: row[4].as_bool()?,
            })
        })()
        .ok_or(Failure::Protocol)?;
        tx.commit()?;
        Ok(Some(parsed))
    }

    pub fn settle_index_work(
        &self,
        claim: &Claim,
        work: &IndexWork,
        result: IndexResult,
    ) -> Result<(), StoreError> {
        let missing_or_damaged = matches!(
            result,
            IndexResult::Thumbnail(ThumbnailFailure::Missing | ThumbnailFailure::Damaged)
                | IndexResult::InvalidThumbnail
        );
        // The asset can have been repaired after the initial read. Check it
        // under the file guard before opening the graph transaction.
        let _files = self.lock_files()?;
        let repair = missing_or_damaged
            && matches!(
                crate::browse::verified_thumbnail(self.root(), &work.input),
                Err(ThumbnailFailure::Missing | ThumbnailFailure::Damaged)
            );
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        let account = require_index(&tx, claim)?;
        let params = json!({"job":claim.job_id, "generation":claim.generation, "media":work.media_id,
            "account":account, "digest":work.input.thumbnail().digest,
            "recipe":work.input.thumbnail().recipe, "bytes":work.input.thumbnail().bytes});
        let rows = tx.run(
            &format!(
                "MATCH (w:AGRIndexWork {{job_id:$job, media_id:$media}})
                 OPTIONAL MATCH (m:AGRMedia {{id:$media, kind:'photo'}})
                 WHERE {SCOPE} AND m.thumbnail = $digest AND m.thumbnail_recipe = $recipe
                     AND m.thumbnail_bytes = $bytes
                 RETURN w.state, w.lease, m IS NOT NULL"
            ),
            params.clone(),
        )?;
        let Some(row) = rows.first() else {
            // A merge may have rebound the leased work to the kept photo.
            return Ok(());
        };
        if row[0] != "leased" || row[1] != claim.generation {
            return Ok(());
        }
        let live = row[2] == true;
        let mut changed = false;
        let outcome = match result {
            _ if !live => "skipped",
            IndexResult::Skip => "skipped",
            IndexResult::Indexed(vector) => {
                let mut params = params.clone();
                params["values"] = json!(vector.values().as_slice());
                params["dimensions"] = json!(DIMENSIONS);
                params["artifact"] = json!(ARTIFACT_DIGEST);
                params["profile"] = json!(PROFILE);
                tx.run(
                    "MATCH (m:AGRMedia {id:$media})
                     MERGE (e:AGRPhotoEmbeddingDinov2 {media_id:$media})
                     SET e.thumbnail = $digest, e.recipe = $recipe, e.bytes = $bytes,
                         e.current = true, e.values = $values, e.dimensions = $dimensions,
                         e.metric = 'cosine', e.artifact = $artifact, e.profile = $profile
                     MERGE (e)-[:AGR_EMBEDDING_OF]->(m)
                     WITH m OPTIONAL MATCH (i:AGRIssue {key:'index:' + m.id})
                     SET i.resolved = true",
                    params,
                )?;
                changed = true;
                "indexed"
            }
            IndexResult::Thumbnail(_)
            | IndexResult::InvalidThumbnail
            | IndexResult::InferenceFailed => {
                if repair {
                    tx.run(
                        "MATCH (m:AGRMedia {id:$media})
                         REMOVE m.thumbnail, m.thumbnail_bytes, m.thumbnail_recipe, m.thumbnail_frame_ms
                         MERGE (i:AGRIssue {key:'thumbnail:' + m.id})
                         SET i.media_id = m.id, i.code = 'thumbnail_missing', i.resolved = false",
                        params.clone(),
                    )?;
                    changed = true;
                }
                tx.run(
                    "MERGE (i:AGRIssue {key:'index:' + $media})
                     SET i.media_id = $media, i.job_id = $job, i.code = 'index_failed', i.resolved = false",
                    params.clone(),
                )?;
                "failed"
            }
        };
        tx.run(
            "MATCH (j:AGRJob {id:$job}), (w:AGRIndexWork {job_id:$job, media_id:$media})
             SET w.state = $outcome
             REMOVE w.lease, w.thumbnail, w.recipe, w.bytes
             SET j.analysis_succeeded = j.analysis_succeeded + CASE WHEN $outcome = 'indexed' THEN 1 ELSE 0 END,
                 j.analysis_skipped = j.analysis_skipped + CASE WHEN $outcome = 'skipped' THEN 1 ELSE 0 END,
                 j.index_failed = j.index_failed + CASE WHEN $outcome = 'failed' THEN 1 ELSE 0 END",
            json!({"job":claim.job_id, "media":work.media_id, "outcome":outcome}),
        )?;
        if repair && changed {
            invalidate(&tx, vec![json!(work.media_id)])?;
        }
        if changed {
            writes::advance_visible(&tx)?;
        }
        crate::interrupt(crate::Fault::BeforeCommit)?;
        let sent = tx
            .commit()
            .and_then(|()| crate::interrupt(crate::Fault::CommitReplyLost));
        crate::interrupt(crate::Fault::StoppedAfterCommit)?;
        if let Err(reason) = sent {
            let receipt = store.lock(&self.library_id)?.run(
                "MATCH (w:AGRIndexWork {job_id:$job, media_id:$media}) RETURN w.state",
                json!({"job":claim.job_id, "media":work.media_id}),
            )?;
            if !receipt.first().is_some_and(|row| row[0] == outcome) {
                return Err(reason.into());
            }
        }
        Ok(())
    }

    pub fn finish_index(&self, claim: &Claim) -> Result<(), StoreError> {
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        require_index(&tx, claim)?;
        let mut job = jobs::load(&tx, &claim.job_id)?.ok_or(StoreError::Rejected)?;
        if job
            .analysis
            .is_none_or(|progress| progress.settled() != progress.total)
        {
            return Err(StoreError::Rejected);
        }
        job.apply(claim.generation, &Event::Finish, None, jobs::now_ms())?;
        jobs::save(&tx, &job)?;
        tx.commit()?;
        Ok(())
    }
}

use crate::{
    browse::{Browse, read_row, row_fields, visible},
    neo4j::VectorIndexState,
};
pub use agr_domain::similarity::Continuation;
use agr_domain::similarity::{Cutoff, Match, RankedSnapshot, Ranking, Unavailable};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_RESULTS: usize = 240;
const EXACT_SCOPE_LIMIT: u64 = 10_000;
const FALLBACK_SCOPE_LIMIT: u64 = 20_000;
const SEARCH_DEADLINE: Duration = Duration::from_secs(1);

pub struct SimilarPhoto {
    pub row: Row,
    pub score: f64,
}

pub struct SimilarPage {
    pub rows: Vec<SimilarPhoto>,
    pub next: Option<Continuation>,
    pub ranking: Ranking,
    pub has_more_matches: bool,
    pub revision: u64,
}

pub enum SimilarResult {
    Page(SimilarPage),
    Unavailable(Unavailable),
    Restart,
}

impl Browse {
    // Neo4j can reuse an index ID. Track both the server's statistics epoch
    // and any observed readiness transition for this reader session.
    fn observe_vector_index(&self) -> Result<(VectorIndexState, u64), Failure> {
        let mut observation = self
            .vector_observation
            .lock()
            .map_err(|_| Failure::Unavailable)?;
        let state = self.binding.store().photo_vector_state();
        let current = state.as_ref().ok().copied();
        if observation.0 != current {
            observation.0 = current;
            observation.1 += 1;
        }
        Ok((state?, observation.1))
    }

    pub(crate) fn similarity_anchor_status(
        &self,
        anchor: &str,
    ) -> Result<Option<Unavailable>, Failure> {
        let result = match self.observe_vector_index()?.0 {
            VectorIndexState::Online { .. } => None,
            VectorIndexState::Populating => Some(Unavailable::IndexPopulating),
            _ => Some(Unavailable::IndexUnavailable),
        };
        if result.is_some() {
            return Ok(result);
        }
        let (current, shown) = (current_embedding("m", "e"), visible("m"));
        let rows = self.query(
            &format!(
                "MATCH (m:AGRMedia {{id:$anchor, kind:'photo'}})
                    WHERE {shown}
                OPTIONAL MATCH (m)<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
                WHERE {current} RETURN e.values AS result"
            ),
            json!({"anchor":anchor}),
        )?;
        match rows.first() {
            None => Ok(Some(Unavailable::AnchorMissing)),
            Some(row) if row.first().and_then(stored_vector).is_some() => Ok(None),
            Some(_) => Ok(Some(Unavailable::AnchorUnindexed)),
        }
    }

    pub fn similarity_coverage(&self, account: Option<&str>) -> Result<Coverage, Failure> {
        self.binding.index_coverage(account)
    }

    /// Compute a new bounded ranking or project the next page of the same
    /// snapshot. Results are current only under the verified read revision.
    pub fn similar_photos(
        &self,
        anchor: &str,
        account: Option<&str>,
        cutoff: Cutoff,
        page_size: usize,
        continuation: Option<&Continuation>,
    ) -> Result<SimilarResult, Failure> {
        let (current, shown) = (current_embedding("m", "e"), visible("m"));
        let deadline = Instant::now() + SEARCH_DEADLINE;
        let revision = self.revision()?;
        let (index_state, index_epoch) = self.observe_vector_index()?;
        let unavailable = match index_state {
            VectorIndexState::Online { .. } => None,
            VectorIndexState::Populating => Some(Unavailable::IndexPopulating),
            _ => Some(Unavailable::IndexUnavailable),
        };
        if let Some(reason) = unavailable {
            return Ok(if continuation.is_some() {
                SimilarResult::Restart
            } else {
                SimilarResult::Unavailable(reason)
            });
        }
        let page_size = page_size.clamp(1, crate::browse::PAGE_SIZE);
        let (snapshot, offset) = if let Some(token) = continuation {
            let saved = &token.snapshot;
            if saved.epoch != self.epoch()
                || saved.revision != revision
                || saved.index_epoch != index_epoch
                || saved.anchor != anchor
                || saved.account.as_deref() != account
                || saved.cutoff != cutoff
                || saved.page_size != page_size
            {
                return Ok(SimilarResult::Restart);
            }
            (token.snapshot.clone(), token.offset)
        } else {
            let rows = self.query(
                &format!(
                    "MATCH (m:AGRMedia {{id:$anchor, kind:'photo'}})
                    WHERE {shown}
                     OPTIONAL MATCH (m)<-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2)
                     WHERE {current} RETURN e.values AS result"
                ),
                json!({"anchor":anchor}),
            )?;
            let Some(row) = rows.first() else {
                return Ok(SimilarResult::Unavailable(Unavailable::AnchorMissing));
            };
            let Some(vector) = row.first().and_then(stored_vector) else {
                return Ok(SimilarResult::Unavailable(Unavailable::AnchorUnindexed));
            };
            let mut params = json!({"anchor":anchor, "account":account, "values":vector.values().as_slice(),
                "threshold":cutoff.neo4j(), "scan":FALLBACK_SCOPE_LIMIT + 1, "take":MAX_RESULTS + 1});
            let (scoped, copy) = (scope_match(account), visible("copy"));
            let probe = format!(
                "{scoped} AND {current} AND m.kind = 'photo'
                 WITH e LIMIT $scan RETURN count(e) AS result"
            );
            let size = self
                .similarity_query(&probe, params.clone(), deadline)?
                .first()
                .and_then(|row| row[0].as_u64())
                .ok_or(Failure::Protocol)?;
            let exact = || {
                let query = format!(
                    "{scoped} AND {current} AND m.kind = 'photo' AND m.id <> $anchor
                     {SCORE_ORDER}"
                );
                self.similarity_query(&query, params.clone(), deadline)
            };
            let (records, ranking) = if size <= EXACT_SCOPE_LIMIT {
                (exact()?, Ranking::Exact)
            } else {
                let query = format!(
                    "MATCH (e:AGRPhotoEmbeddingDinov2)
                     SEARCH e IN (VECTOR INDEX agr_photo_vector_dinov2 FOR $values
                         WHERE e.current = true LIMIT $candidates)
                     MATCH (e)-[:AGR_EMBEDDING_OF]->(m:AGRMedia {{kind:'photo'}})
                     WHERE {current} AND m.id <> $anchor AND {shown} AND ($account IS NULL OR EXISTS {{
                         MATCH (m)<-[:AGR_COPY_OF]-(copy:AGRCopy {{account_id:$account}}) WHERE {copy}
                     }}) {SCORE_ORDER}"
                );
                params["candidates"] = json!(960);
                let mut records = self.similarity_query(&query, params.clone(), deadline)?;
                if records.len() < MAX_RESULTS
                    && deadline.saturating_duration_since(Instant::now())
                        >= Duration::from_millis(100)
                {
                    params["candidates"] = json!(3840);
                    records = self.similarity_query(&query, params.clone(), deadline)?;
                }
                if records.len() < MAX_RESULTS
                    && size <= FALLBACK_SCOPE_LIMIT
                    && deadline.saturating_duration_since(Instant::now())
                        >= Duration::from_millis(250)
                {
                    let query = format!(
                        "{scoped} AND {current} AND m.kind = 'photo' AND m.id <> $anchor
                         {SCORE_ORDER}"
                    );
                    (
                        self.similarity_query(&query, params, deadline)?,
                        Ranking::Exact,
                    )
                } else {
                    (records, Ranking::Approximate)
                }
            };
            let has_more_matches = records.len() > MAX_RESULTS;
            let rows = records
                .iter()
                .take(MAX_RESULTS)
                .map(|row| similar_match(row))
                .collect::<Result<_, _>>()?;
            (
                Arc::new(RankedSnapshot {
                    anchor: anchor.to_owned(),
                    account: account.map(str::to_owned),
                    cutoff,
                    page_size,
                    epoch: self.epoch(),
                    revision,
                    index_epoch,
                    ranking,
                    has_more_matches,
                    rows,
                }),
                0,
            )
        };
        if offset > snapshot.rows.len() {
            return Ok(SimilarResult::Restart);
        }
        let end = (offset + page_size).min(snapshot.rows.len());
        let ranking = &snapshot.rows[offset..end];
        let ids: Vec<_> = ranking.iter().map(|neighbor| &neighbor.media_id).collect();
        let rows = self.query(
            &format!(
                "UNWIND range(0,size($ids)-1) AS position
                 WITH position, $ids[position] AS media
                 MATCH (m:AGRMedia {{id:media}})
                 RETURN {} AS result ORDER BY position",
                row_fields()
            ),
            json!({"ids":ids}),
        )?;
        if self.revision()? != revision
            || self.observe_vector_index()? != (index_state, index_epoch)
            || rows.len() != ranking.len()
        {
            return Ok(SimilarResult::Restart);
        }
        let rows = rows
            .iter()
            .zip(ranking)
            .map(|(row, expected)| {
                let row = read_row(&row[0])?;
                if row.position.id != expected.media_id {
                    return Err(Failure::Protocol);
                }
                Ok(SimilarPhoto {
                    row,
                    score: expected.score,
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(SimilarResult::Page(SimilarPage {
            rows,
            revision,
            ranking: snapshot.ranking,
            has_more_matches: snapshot.has_more_matches,
            next: (end < snapshot.rows.len()).then_some(Continuation {
                snapshot,
                offset: end,
            }),
        }))
    }

    fn similarity_query(
        &self,
        statement: &str,
        mut params: Value,
        deadline: Instant,
    ) -> Result<Vec<Vec<Value>>, Failure> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Unavailable);
        }
        let guarded = self.guarded(statement, &mut params);
        self.binding
            .store()
            .select_with_timeout(&format!("CYPHER 25 {guarded}"), params, remaining)
    }
}

const SCORE_ORDER: &str = "WITH m.id AS id, vector.similarity.cosine(e.values,$values) AS score
     WHERE score >= $threshold
     RETURN {id:id, score:score} AS result ORDER BY score DESC, id LIMIT $take";

fn scope_match(account: Option<&str>) -> String {
    if account.is_some() {
        format!(
            "MATCH (copy:AGRCopy {{account_id:$account}})-[:AGR_COPY_OF]->(m:AGRMedia)
              <-[:AGR_EMBEDDING_OF]-(e:AGRPhotoEmbeddingDinov2) WHERE {} AND {}",
            visible("copy"),
            visible("m")
        )
    } else {
        format!(
            "MATCH (e:AGRPhotoEmbeddingDinov2)-[:AGR_EMBEDDING_OF]->(m:AGRMedia) WHERE {}",
            visible("m")
        )
    }
}

fn stored_vector(value: &Value) -> Option<Embedding> {
    let source = value.as_array()?;
    if source.len() != DIMENSIONS {
        return None;
    }
    let mut vector = [0.0; DIMENSIONS];
    for (out, value) in vector.iter_mut().zip(source) {
        *out = value.as_f64()? as f32;
    }
    Embedding::from_stored(vector)
}

fn similar_match(row: &[Value]) -> Result<Match, Failure> {
    let result = row.first().ok_or(Failure::Protocol)?;
    Ok(Match {
        media_id: result["id"].as_str().ok_or(Failure::Protocol)?.to_owned(),
        score: 2.0 * result["score"].as_f64().ok_or(Failure::Protocol)? - 1.0,
    })
}
