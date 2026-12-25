//! Frozen Review jobs: which analyzed items a job checks, and the saved
//! evidence and images each check reads.

mod changes;
mod publish;

pub use changes::{CHANGES_PAGE, Undone};
pub(super) use publish::{dispatch_failed, publish, receipt};

use super::{
    Failure, Jobs,
    analysis::{self, DESCRIBED, FailureCause, SCOPE},
    browse,
    neo4j::Transaction,
    web::PAGES,
};
use agr_domain::{
    browse::ThumbnailRef,
    evidence::Evidence,
    import::{Account, Digest},
    jobs::{
        AnalysisProgress, Claim, Job, JobStore, Payload, Request, ReviewScope, StoreError,
        tasks::{Attempt, Lease},
    },
    media::Offset,
    review,
};
use serde_json::{Value, json};

/// Identifies an item's current analysis. Libraries from before Analyze saved
/// its task have only the description.
pub(super) const ANALYSIS: &str = "coalesce(m.analysis_task, m.analyzed_description_id)";
pub(super) const ANALYZED: &str = "m.analyzed_description_id = m.current_description_id";
pub(super) const REVIEWED: &str = "coalesce(m.reviewed_analysis_task = coalesce(m.analysis_task, m.analyzed_description_id), false)";
/// The saved images of an item: a photo's thumbnail, or a preview of each
/// frame that the current description observed. A missing one has no digest.
pub(super) const IMAGES: &str = "CASE m.kind WHEN 'photo'
    THEN [{digest: m.thumbnail, recipe: m.thumbnail_recipe, bytes: m.thumbnail_bytes}]
    ELSE COLLECT {
        MATCH (:AGRGeneratedText {id: m.current_description_id})-[:AGR_OBSERVES]->
              (f:AGRVideoFrame {media_id: m.id, rendition: m.photo_input})
        WITH DISTINCT f ORDER BY f.ordinal
        RETURN {digest: f.preview, recipe: 1, bytes: f.preview_bytes, frame: f.key,
            ordinal: f.ordinal, value: f.offset_value, timescale: f.offset_timescale}
    } END";
const PAGE: usize = 16;
/// How often an item is planned again because its findings or evidence moved
/// while its analysis did not, as when another item's merge reaches it.
const REFRESHES: u64 = 3;
// shortcut: a request lists at most this many findings, and the rest stay
// unchecked. Analyze saves at most 24 for each item; raise it if owners add more.
const MAX_CLAIMS: usize = 64;

/// The items that a scope covers, before asking whether they are analyzed.
fn scope() -> String {
    let day = browse::date("m");
    format!(
        "{SCOPE} AND ($items IS NULL OR m.id IN $items)
         AND ($from IS NULL OR {day} >= $from) AND ($to IS NULL OR {day} <= $to)"
    )
}

fn scope_params(scope: &ReviewScope) -> Value {
    match scope {
        ReviewScope::Filter {
            account_id,
            all,
            from,
            to,
            zone,
        } => json!({"account": account_id, "all": all, "from": from, "to": to, "zone": zone,
            "items": null}),
        ReviewScope::Selected(items) => {
            json!({"account": null, "all": true, "from": null, "to": null, "zone": "UTC",
                "items": items.iter().map(|item| &item.media_id).collect::<Vec<_>>()})
        }
    }
}

/// The submitted scope, so a repeated start cannot change it.
pub(super) fn binding(scope: &ReviewScope) -> Value {
    match scope {
        ReviewScope::Filter {
            account_id,
            all,
            from,
            to,
            zone,
        } => json!(["filter", account_id, all, from, to, zone]),
        ReviewScope::Selected(items) => {
            let mut items: Vec<_> = items
                .iter()
                .map(|item| json!([item.media_id, item.analysis]).to_string())
                .collect();
            items.sort_unstable();
            items.dedup();
            json!(["selected", items])
        }
    }
}

/// Save the scope beside a new job. Selected items become work rows at once,
/// so the list survives a restart.
pub(super) fn create(tx: &Transaction<'_>, job: &Job) -> Result<(), Failure> {
    let Payload::Review {
        scope,
        estimated_items,
        estimated_calls,
    } = &job.payload
    else {
        return Ok(());
    };
    let mut args = scope_params(scope);
    args["job"] = json!(job.id);
    args["items_estimate"] = json!(estimated_items);
    args["calls_estimate"] = json!(estimated_calls);
    args["selected"] = json!(matches!(scope, ReviewScope::Selected(_)));
    tx.run(
        "MATCH (j:AGRJob {id: $job})
         SET j.analysis_account = $account, j.analysis_all = $all, j.analysis_estimate = $items_estimate,
             j.review_calls = $calls_estimate, j.review_selected = $selected,
             j.review_from = $from, j.review_to = $to, j.review_zone = $zone",
        args,
    )?;
    if let ReviewScope::Selected(items) = scope {
        let rows: Vec<_> = items
            .iter()
            .map(|item| json!({"item": item.media_id, "analysis": item.analysis}))
            .collect();
        tx.run(
            "UNWIND $rows AS row
             MERGE (w:AGRReviewWork {job_id: $job, item: row.item})
             ON CREATE SET w.position = row.item, w.state = 'chosen', w.analysis = row.analysis,
                 w.exact = row.analysis IS NOT NULL",
            json!({"job": job.id, "rows": rows}),
        )?;
    }
    Ok(())
}

/// Fix the ordered work of a job when it first runs.
pub(super) fn freeze(tx: &Transaction<'_>, job: &mut Job) -> Result<(), Failure> {
    let Payload::Review { scope: chosen, .. } = &job.payload else {
        return Ok(());
    };
    if job.analysis.is_some() {
        return Ok(());
    }
    let mut args = scope_params(chosen);
    args["job"] = json!(job.id);
    let rows = if matches!(chosen, ReviewScope::Selected(_)) {
        tx.run(
            &format!(
                "MATCH (w:AGRReviewWork {{job_id: $job, state: 'chosen'}})
                 OPTIONAL MATCH (m:AGRMedia {{id: w.item}})
                 SET w.state = 'frozen', w.analysis = coalesce(w.analysis, {ANALYSIS})
                 RETURN count(w)"
            ),
            args,
        )?
    } else {
        let scope = scope();
        tx.run(
            &format!(
                "MATCH (m:AGRMedia) WHERE {scope} AND {DESCRIBED} AND {ANALYZED} AND ($all OR NOT {REVIEWED})
                 CREATE (:AGRReviewWork {{job_id: $job, item: m.id, position: m.id, state: 'frozen',
                     analysis: {ANALYSIS}}})
                 RETURN count(m)"
            ),
            args,
        )?
    };
    let total = rows
        .first()
        .and_then(|row| row[0].as_u64())
        .ok_or(Failure::Protocol)?;
    tx.run(
        "MATCH (j:AGRJob {id: $job}) SET j.analysis_total = $total",
        json!({"job": job.id, "total": total}),
    )?;
    job.analysis = Some(AnalysisProgress {
        total,
        ..AnalysisProgress::default()
    });
    Ok(())
}

impl Jobs {
    /// What setup shows for a scope. `calls` counts one request for each saved
    /// image, before any repair.
    pub fn review_estimate(&self, scope: &ReviewScope) -> Result<Value, Failure> {
        let store = self.0.store();
        let (within, day) = (self::scope(), browse::date("m"));
        let rows = store.select(
            &format!(
                "MATCH (m:AGRMedia) WHERE {SCOPE} AND ($items IS NULL OR m.id IN $items)
                 WITH m, coalesce({within}, false) AS chosen, coalesce({DESCRIBED} AND {ANALYZED}, false) AS analyzed,
                     {REVIEWED} AS reviewed, {day} IS NULL AS undated
                 WITH m, chosen, analyzed, reviewed, undated,
                     chosen AND analyzed AND ($all OR NOT reviewed) AS eligible
                 WITH *, CASE WHEN eligible THEN {IMAGES} ELSE [] END AS images
                 WITH *, eligible AND (size(images) = 0 OR any(i IN images WHERE i.digest IS NULL)) AS imageless
                 RETURN {{items: count(CASE WHEN chosen THEN 1 END),
                     eligible: count(CASE WHEN eligible THEN 1 END),
                     waiting: count(CASE WHEN chosen AND NOT analyzed THEN 1 END),
                     reviewed: count(CASE WHEN chosen AND analyzed AND reviewed THEN 1 END),
                     imageless: count(CASE WHEN imageless THEN 1 END),
                     undated: count(CASE WHEN undated AND analyzed AND ($all OR NOT reviewed) THEN 1 END),
                     calls: sum(CASE WHEN eligible AND NOT imageless THEN size(images) ELSE 0 END)}}"
            ),
            scope_params(scope),
        )?;
        let mut estimate = rows.first().ok_or(Failure::Protocol)?[0].clone();
        estimate["accounts"] = analysis::accounts(&store)?;
        estimate["metered"] = json!(
            self.0
                .ai
                .as_ref()
                .and_then(|service| service.review_metered())
        );
        Ok(estimate)
    }

    pub fn review_request(
        &self,
        scope: ReviewScope,
        id: String,
        limit: u32,
    ) -> Result<Request, StoreError> {
        let account = match &scope {
            // A committed start keeps its account even if that changed since.
            _ if self.job(&id)?.is_some() => self.job(&id)?.ok_or(StoreError::Rejected)?.account,
            ReviewScope::Filter {
                account_id: Some(account),
                ..
            } => {
                let rows = self.0.store().select(
                    "MATCH (a:AGRAccount {id: $id}) RETURN a.address",
                    json!({"id": account}),
                )?;
                let address = rows
                    .first()
                    .and_then(|row| row[0].as_str())
                    .ok_or(StoreError::Rejected)?;
                Account::new(address).map_err(|_| StoreError::Rejected)?
            }
            _ => Account {
                key: String::new(),
                address: String::new(),
            },
        };
        let estimate = self.review_estimate(&scope)?;
        let number = |key: &str| estimate[key].as_u64().ok_or(StoreError::Unavailable);
        Ok(Request {
            id,
            account,
            payload: Payload::Review {
                estimated_items: number("eligible")?,
                estimated_calls: number("calls")?,
                scope,
            },
            limit,
        })
    }

    /// The image and findings of a leased check, or `None` once they changed.
    pub fn review_input(&self, lease: &Lease) -> Result<Option<Check>, StoreError> {
        let store = self.0.store();
        let tx = store.lock(&self.0.library_id)?;
        if freshness(&tx, &lease.task.job_id, &lease.task.item)? != Freshness::Current {
            return Ok(None);
        }
        let Some(item) = item(&tx, &lease.task.job_id, &lease.task.item)? else {
            return Ok(None);
        };
        let Some(image) = item.image(lease.task.frame) else {
            return Ok(None);
        };
        let feedback = tx
            .run(
                "MATCH (t:AGRTask {key: $key}) RETURN t.analysis_feedback",
                json!({"key": lease.task.key()}),
            )?
            .first()
            .and_then(|row| serde_json::from_str::<Value>(row[0].as_str()?).ok())
            .filter(|feedback| feedback["signature"] == item.signature.as_str())
            .and_then(|feedback| {
                Some((
                    feedback["reply"].as_str()?.to_owned(),
                    serde_json::from_value(feedback["problems"].clone()).ok()?,
                ))
            });
        Ok(Some(Check {
            image: image.asset.clone(),
            request: item.request(image),
            signature: item.signature.clone(),
            feedback,
        }))
    }
}

/// One image to send with an item's findings.
pub struct Check {
    pub image: ThumbnailRef,
    pub request: review::Request,
    pub signature: String,
    pub feedback: Option<(String, Vec<String>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Freshness {
    Current,
    /// Removed, historical, waiting for analysis, or no longer in scope.
    Gone,
    /// The item has another analysis than the frozen one.
    Changed,
}

pub(super) fn freshness(tx: &Transaction<'_>, job: &str, item: &str) -> Result<Freshness, Failure> {
    let rows = tx.run(
        &format!(
            "MATCH (j:AGRJob {{id: $job}}), (w:AGRReviewWork {{job_id: $job, item: $item, state: 'pending'}}),
                   (m:AGRMedia {{id: $item}})
             WITH m, w, j, j.analysis_account AS account
             WHERE NOT coalesce(m.historical, false) AND m.kind IN ['photo', 'video']
               AND (account IS NULL OR EXISTS {{
                   MATCH (c:AGRCopy {{key: m.id + ':' + account}})-[:AGR_COPY_OF]->(m)
                   WHERE NOT coalesce(c.historical, false) }})
               AND {DESCRIBED} AND {ANALYZED} AND (j.analysis_all OR NOT {REVIEWED})
             RETURN {ANALYSIS} = w.analysis, coalesce(w.exact, false)"
        ),
        json!({"job": job, "item": item}),
    )?;
    Ok(match rows.first() {
        Some(row) if row[0] == true => Freshness::Current,
        Some(row) if row[1] != true => Freshness::Changed,
        _ => Freshness::Gone,
    })
}

struct Image {
    ordinal: Option<u32>,
    offset: Option<Offset>,
    frame: Value,
    asset: ThumbnailRef,
}

/// Everything saved that a check of one item reads.
struct Item {
    /// Effective findings in request order.
    claims: Vec<Value>,
    /// Effective decisions that a finding is wrong.
    /// Values decided against here, each with the claim that says so.
    rejected: Vec<Value>,
    inputs: Vec<Evidence>,
    images: Vec<Image>,
    profile: String,
    signature: String,
}

impl Item {
    fn image(&self, frame: Option<u32>) -> Option<&Image> {
        self.images.iter().find(|image| image.ordinal == frame)
    }

    fn request(&self, image: &Image) -> review::Request {
        review::Request {
            dimensions: [0, 0],
            offset: image.offset,
            position: self
                .images
                .iter()
                .position(|other| other.ordinal == image.ordinal)
                .unwrap_or_default(),
            claims: self.claims.iter().map(|row| self.claim(row)).collect(),
            inputs: self.inputs.clone(),
        }
    }

    fn claim(&self, row: &Value) -> review::Claim {
        let text = |key: &str| row[key].as_str().map(str::to_owned);
        let cites = row["evidence"].as_array().map_or(&[][..], Vec::as_slice);
        let web: Vec<_> = row["web"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|page| {
                let text = |key: &str| page[key].as_str().unwrap_or_default().to_owned();
                review::Passage {
                    key: text("key"),
                    title: text("title"),
                    excerpt: text("excerpt"),
                }
            })
            .collect();
        review::Claim {
            predicate: text("predicate").unwrap_or_default(),
            kind: text("kind").unwrap_or_default(),
            value: text("value").unwrap_or_default(),
            subject: text("subject"),
            provisional: row["provisional"] == true,
            evidence: cites
                .iter()
                .filter_map(|cite| cite["quote"].as_str().map(str::to_owned))
                .collect(),
            saved_only: !web.is_empty()
                || !cites.is_empty() && cites.iter().all(|cite| cite["field"] == "capture_date"),
            identity_context: text("identity_context"),
            frames: row["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|ordinal| {
                    self.images
                        .iter()
                        .position(|image| image.ordinal.map(u64::from) == ordinal.as_u64())
                })
                .collect(),
            web,
        }
    }
}

fn images(value: &Value) -> Result<Vec<Option<Image>>, Failure> {
    value
        .as_array()
        .ok_or(Failure::Protocol)?
        .iter()
        .map(|row| {
            let Some(digest) = row["digest"].as_str() else {
                return Ok(None);
            };
            let number = |key: &str| row[key].as_u64().ok_or(Failure::Protocol);
            let ordinal = row["ordinal"].as_u64();
            Ok(Some(Image {
                ordinal: ordinal.and_then(|value| u32::try_from(value).ok()),
                offset: match ordinal {
                    Some(_) => Some(
                        row["value"]
                            .as_i64()
                            .zip(row["timescale"].as_i64())
                            .and_then(|(value, scale)| {
                                Offset::new(value, i32::try_from(scale).ok()?)
                            })
                            .ok_or(Failure::Protocol)?,
                    ),
                    None => None,
                },
                frame: row["frame"].clone(),
                asset: ThumbnailRef {
                    digest: digest.to_owned(),
                    recipe: number("recipe")?,
                    bytes: number("bytes")?,
                },
            }))
        })
        .collect()
}

/// `None` when a text, image or citation of the item is missing.
fn item(tx: &Transaction<'_>, job: &str, id: &str) -> Result<Option<Item>, Failure> {
    let Some(saved) = analysis::saved_fields(tx, job, id)? else {
        return Ok(None);
    };
    let rows = tx.run(
        &format!(
            "MATCH (j:AGRJob {{id: $job}}), (m:AGRMedia {{id: $item}})
             RETURN j.review_profile, {IMAGES}, COLLECT {{
                 MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective: true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                 OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(s:AGRClaimValue)
                 WITH m, c, v, s ORDER BY c.id
                 RETURN {{id: c.id, slot: c.slot, predicate: c.predicate, kind: v.kind,
                     value: coalesce(v.owner_name, v.text), key: v.key, shared: coalesce(v.shared, false),
                     identity_context: v.identity_context, origin: c.origin,
                     rejected: coalesce(c.rejected, false), provisional: coalesce(c.provisional, false),
                     subject: coalesce(s.owner_name, s.text), subject_key: s.key,
                     evidence: COLLECT {{
                         MATCH (c)-[e:AGR_CITES]->(source:AGRMedia)
                         WITH source, e ORDER BY source.id, e.version, e.start, e.end
                         RETURN {{media: source.id, version: e.version, field: e.field, start: e.start,
                             end: e.end, quote: e.quote}}
                     }},
                     frames: COLLECT {{
                         MATCH (c)-[:AGR_SUPPORTED_BY]->(f:AGRVideoFrame {{media_id: m.id, rendition: m.photo_input}})
                         RETURN f.ordinal ORDER BY f.ordinal
                     }}, {PAGES}}}
             }}, COLLECT {{
                 // Values that the owner replaced or took back.
                 MATCH (m)<-[:AGR_CLAIM_OF]-(o:AGRClaim {{effective: true, origin: 'owner'}})-[:AGR_CLAIM_VALUE]->(now)
                 MATCH (o)-[:AGR_SUPERSEDES*1..]->(:AGRClaim)-[:AGR_CLAIM_VALUE]->(v)
                 WHERE toLower(v.text) <> toLower(now.text)
                 WITH DISTINCT o, v ORDER BY o.id, v.key
                 RETURN {{id: o.id, slot: o.slot, predicate: o.predicate, value: v.text, origin: o.origin}}
             }}"
        ),
        json!({"job": job, "item": id}),
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let Some(images) = images(&row[1])?.into_iter().collect::<Option<Vec<_>>>() else {
        return Ok(None);
    };
    if images.is_empty() {
        return Ok(None);
    }
    let inputs: Vec<_> = saved
        .into_iter()
        .filter(|field| field.field != "candidate")
        .collect();
    let (mut rejected, mut claims): (Vec<_>, Vec<_>) = row[2]
        .as_array()
        .ok_or(Failure::Protocol)?
        .iter()
        .cloned()
        .partition(|claim| claim["rejected"] == true);
    claims.truncate(MAX_CLAIMS);
    rejected.extend(row[3].as_array().ok_or(Failure::Protocol)?.iter().cloned());
    let profile = row[0].as_str().unwrap_or_default().to_owned();
    let texts: Vec<_> = inputs
        .iter()
        .map(|e| json!([e.media, e.version, e.field, e.text, e.offset]))
        .collect();
    let assets: Vec<_> = images.iter().map(|image| &image.asset.digest).collect();
    let signature = Digest::of(
        json!([
            review::PROMPT.version,
            review::SCHEMA_VERSION,
            profile,
            row[2],
            texts,
            assets
        ])
        .to_string()
        .as_bytes(),
    )
    .to_string();
    Ok(Some(Item {
        claims,
        rejected,
        inputs,
        images,
        profile,
        signature,
    }))
}

/// Plan the next items once the last ones have been leased. Returns whether
/// any work moved, so the caller asks again when all of it was settled here.
pub(super) fn plan_page(
    tx: &Transaction<'_>,
    claim: &Claim,
    failures: &mut Vec<FailureCause>,
) -> Result<bool, Failure> {
    let rows = tx.run(
        "MATCH (j:AGRJob {id: $job})
         WHERE NOT EXISTS {
             MATCH (t:AGRTask {job_id: $job})
             WHERE t.state = 'ready' OR (t.state = 'leased' AND t.lease <> $generation)
         }
         MATCH (w:AGRReviewWork {job_id: $job, state: 'frozen'})
         WITH w ORDER BY w.position LIMIT $page SET w.state = 'pending' RETURN w.item",
        json!({"job": claim.job_id, "generation": claim.generation, "page": PAGE}),
    )?;
    for row in &rows {
        let item = row[0].as_str().ok_or(Failure::Protocol)?;
        match freshness(tx, &claim.job_id, item)? {
            Freshness::Gone => {
                skip(tx, &claim.job_id, item)?;
                continue;
            }
            Freshness::Changed => {
                if !rebind(tx, &claim.job_id, item, "pending")? {
                    failures.extend(fail(tx, &claim.job_id, item, FailureCause::InputChanged)?);
                    continue;
                }
            }
            Freshness::Current => {}
        }
        if !plan_item(tx, &claim.job_id, item)? {
            failures.extend(fail(
                tx,
                &claim.job_id,
                item,
                FailureCause::ImageUnavailable,
            )?);
        }
    }
    Ok(!rows.is_empty())
}

/// One task for a photo, or one for each frame of a video under its parent.
/// A repeated plan keeps the attempt numbers, which name saved attempts.
fn plan_item(tx: &Transaction<'_>, job: &str, item: &str) -> Result<bool, Failure> {
    let rows = tx.run(
        &format!("MATCH (m:AGRMedia {{id: $item}}) RETURN {IMAGES}"),
        json!({"item": item}),
    )?;
    let row = rows.first().ok_or(Failure::Protocol)?;
    let images = images(&row[0])?;
    if images.is_empty() || images.iter().any(Option::is_none) {
        return Ok(false);
    }
    let frames: Vec<_> = images
        .iter()
        .flatten()
        .filter_map(|image| image.ordinal)
        .collect();
    tx.run(
        "MATCH (w:AGRReviewWork {job_id: $job, item: $item})
         MERGE (t:AGRTask {key: $job + '|' + $item + '|review_triples'})
         ON CREATE SET t.job_id = $job, t.item = $item, t.category = 'review_triples'
         SET t.state = CASE WHEN size($frames) = 0 THEN 'ready' ELSE 'framed' END,
             t.attempt_serial = coalesce(t.attempt_serial, t.attempts, 0), t.attempts = 0,
             t.analysis_revision = w.analysis
         REMOVE t.photo_stage, t.analysis_feedback, t.analysis_obsolete
         WITH w, t UNWIND $frames AS frame
         MERGE (f:AGRTask {key: t.key + '/' + toString(frame)})
         ON CREATE SET f.job_id = $job, f.item = $item, f.category = 'review_triples',
             f.parent = t.key, f.frame = frame
         SET f.state = 'ready', f.attempt_serial = coalesce(f.attempt_serial, f.attempts, 0), f.attempts = 0,
             f.analysis_revision = w.analysis
         REMOVE f.photo_stage, f.analysis_feedback, f.analysis_obsolete",
        json!({"job": job, "item": item, "frames": frames}),
    )?;
    Ok(true)
}

/// Bind the work to the item's newer analysis, once. Returns false when it
/// already moved.
fn rebind(tx: &Transaction<'_>, job: &str, item: &str, state: &str) -> Result<bool, Failure> {
    let rows = tx.run(
        &format!(
            "MATCH (w:AGRReviewWork {{job_id: $job, item: $item, state: 'pending'}}), (m:AGRMedia {{id: $item}})
             WHERE NOT coalesce(w.replanned, false)
             SET w.replanned = true, w.analysis = {ANALYSIS}, w.state = $state RETURN w.item"
        ),
        json!({"job": job, "item": item, "state": state}),
    )?;
    Ok(!rows.is_empty())
}

/// Plan the item again under the same analysis, a few times at most.
fn refresh(tx: &Transaction<'_>, job: &str, item: &str) -> Result<bool, Failure> {
    let rows = tx.run(
        "MATCH (w:AGRReviewWork {job_id: $job, item: $item, state: 'pending'})
         WHERE coalesce(w.refreshed, 0) < $limit
         SET w.refreshed = coalesce(w.refreshed, 0) + 1, w.state = 'frozen' RETURN w.item",
        json!({"job": job, "item": item, "limit": REFRESHES}),
    )?;
    Ok(!rows.is_empty())
}

/// Settle or replan an item whose saved input moved under a check. Returns the
/// cause when it changed too often.
pub(super) fn changed(
    tx: &Transaction<'_>,
    lease: &Lease,
) -> Result<Option<FailureCause>, Failure> {
    let (job, item) = (&lease.task.job_id, &lease.task.item);
    let freshness = freshness(tx, job, item)?;
    if freshness == Freshness::Gone {
        skip(tx, job, item)?;
        return Ok(None);
    }
    retire(tx, job, item, "done")?;
    let again = if freshness == Freshness::Current {
        refresh(tx, job, item)?
    } else {
        rebind(tx, job, item, "frozen")?
    };
    if again {
        return Ok(None);
    }
    fail(tx, job, item, FailureCause::InputChanged)
}

fn skip(tx: &Transaction<'_>, job: &str, item: &str) -> Result<(), Failure> {
    tx.run(
        "MATCH (j:AGRJob {id: $job}), (w:AGRReviewWork {job_id: $job, item: $item, state: 'pending'})
         SET w.state = 'skipped', j.analysis_skipped = coalesce(j.analysis_skipped, 0) + 1",
        json!({"job": job, "item": item}),
    )?;
    retire(tx, job, item, "done")
}

/// Leave the item unchanged and not reviewed, with one Problem.
fn fail(
    tx: &Transaction<'_>,
    job: &str,
    item: &str,
    cause: FailureCause,
) -> Result<Option<FailureCause>, Failure> {
    let rows = tx.run(
        "MATCH (j:AGRJob {id: $job}), (w:AGRReviewWork {job_id: $job, item: $item, state: 'pending'})
         OPTIONAL MATCH (m:AGRMedia {id: $item})
         OPTIONAL MATCH (title:AGRGeneratedText {id: m.current_title_id})
         SET w.state = 'failed', j.calls_failed = coalesce(j.calls_failed, 0) + 1
         MERGE (i:AGRIssue {key: $job + '|' + $item + '|review_triples'})
         SET i.code = 'review_failed', i.import_id = $job, i.media_id = $item,
             i.position = j.calls_failed, i.analysis_cause = $cause,
             i.analysis_title = coalesce(m.owner_title, title.text)
         RETURN i.key",
        json!({"job": job, "item": item, "cause": cause.codes().1}),
    )?;
    retire(tx, job, item, "failed")?;
    Ok((!rows.is_empty()).then_some(cause))
}

/// Settle every task of an item and drop the replies it kept.
fn retire(tx: &Transaction<'_>, job: &str, item: &str, state: &str) -> Result<(), Failure> {
    tx.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, category: 'review_triples'})
         SET t.state = $state REMOVE t.lease, t.wait, t.analysis_feedback, t.photo_stage
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result, a.analysis_inputs",
        json!({"job": job, "item": item, "state": state}),
    )?;
    Ok(())
}

/// Keep a settled reply only while its input is current, and name the items it
/// quotes so that removing one of them drops it.
pub(super) fn retain(
    tx: &Transaction<'_>,
    attempt: &Attempt,
    result: &str,
) -> Result<bool, Failure> {
    let rows = tx.run(
        "MATCH (t:AGRTask {key: $key}) RETURN t.item",
        json!({"key": attempt.task}),
    )?;
    let Some(id) = rows.first().and_then(|row| row[0].as_str()) else {
        return Ok(false);
    };
    let answer: Value = serde_json::from_str(result).unwrap_or(Value::Null);
    let Some(item) = item(tx, &attempt.job_id, id)?
        .filter(|item| answer["signature"] == item.signature.as_str())
    else {
        return Ok(false);
    };
    let media: Vec<_> = item.inputs.iter().map(|input| &input.media).collect();
    tx.run(
        "MATCH (a:AGRAttempt {id: $id}) SET a.analysis_inputs = $media",
        json!({"id": attempt.id, "media": media}),
    )?;
    Ok(true)
}

/// Move unfinished work to the canonical item. It is planned again there, so
/// the old leases and frames end with the retired item.
pub(super) fn transfer(tx: &Transaction<'_>, from: &str, keep: &str) -> Result<(), Failure> {
    tx.run(
        &format!(
            "MATCH (w:AGRReviewWork {{item: $from}}), (m:AGRMedia {{id: $keep}})
             WHERE w.state IN ['chosen', 'frozen', 'pending']
               AND NOT EXISTS {{ MATCH (:AGRReviewWork {{job_id: w.job_id, item: $keep}}) }}
             SET w.item = $keep, w.state = CASE w.state WHEN 'chosen' THEN 'chosen' ELSE 'frozen' END,
                 w.analysis = CASE WHEN coalesce(w.exact, false) OR w.state = 'chosen' THEN w.analysis
                     ELSE {ANALYSIS} END"
        ),
        json!({"from": from, "keep": keep}),
    )?;
    tx.run(
        "MATCH (x:AGRReviewChange {item: $from, kind: 'merged', undone: true}) SET x.item = $keep",
        json!({"from": from, "keep": keep}),
    )?;
    tx.run(
        "MATCH (x:AGRReviewChange) WHERE $from IN x.sources
         SET x.sources = [id IN x.sources | CASE id WHEN $from THEN $keep ELSE id END]",
        json!({"from": from, "keep": keep}),
    )?;
    Ok(())
}

/// Drop an item's review work, observations and fixes. A merge that also moved
/// other items keeps their part, and an undone one still blocks a repeat.
pub(super) fn purge(tx: &Transaction<'_>, media: &str) -> Result<(), Failure> {
    let args = json!({"media": media});
    for statement in [
        "MATCH (w:AGRReviewWork {item: $media})
         MATCH (j:AGRJob {id: w.job_id})
         SET j.analysis_skipped = coalesce(j.analysis_skipped, 0)
             + CASE WHEN w.state IN ['frozen', 'pending'] THEN 1 ELSE 0 END
         DELETE w",
        "MATCH (:AGRMedia {id: $media})<-[:AGR_TEXT_OF]-(g:AGRGeneratedText {kind: 'review_observation'})
         DETACH DELETE g",
        "MATCH (:AGRMedia {id: $media})<-[:AGR_CLAIM_OF]-(c:AGRClaim {origin: 'review'})
         WHERE c.change IS NOT NULL
         WITH c.change AS id, collect(c.id) AS mine
         MATCH (x:AGRReviewChange {id: id})
         WITH x, [i IN range(0, size(x.claims) - 1) WHERE NOT x.claims[i] IN mine] AS rest
         SET x.priors = [i IN rest | x.priors[i]], x.claims = [i IN rest | x.claims[i]]
         WITH x WHERE size(x.claims) = 0 AND NOT (x.kind = 'merged' AND x.undone) DELETE x",
        "MATCH (x:AGRReviewChange {item: $media})
         WHERE size(x.claims) = 0 AND NOT (x.kind = 'merged' AND x.undone) DELETE x",
        // The evidence quoted the removed item, and the reason may repeat it.
        "MATCH (x:AGRReviewChange) WHERE $media IN x.sources
         SET x.reason = '', x.sources = [id IN x.sources WHERE id <> $media] REMOVE x.quotes",
        // The reason described the removed item.
        "MATCH (x:AGRReviewChange {item: $media})
         OPTIONAL MATCH (c:AGRClaim {id: x.claims[0]})
         SET x.item = coalesce(c.media_id, ''), x.reason = '' REMOVE x.observation, x.names",
    ] {
        tx.run(statement, args.clone())?;
    }
    Ok(())
}
