//! What a review changed, and taking it back. An undo is an owner decision, so
//! later analyses and reviews respect it like any other correction.

use crate::{
    Failure, Fault, Writable, corrections, interrupt, jobs, neo4j::Transaction, web, writes,
};
use agr_domain::{import::Digest, jobs::State};
use serde_json::{Value, json};

pub const CHANGES_PAGE: usize = 100;
/// Claims that one undo transaction restores, unless one change has more.
const BATCH: usize = 200;

/// A change's claim, with the claim that is effective in its place now. An
/// undone later change leaves an owner claim that stands for this one.
const CURRENT: &str = "COLLECT {
    MATCH (c:AGRClaim {effective: true}) WHERE c.id = claim RETURN c
    UNION MATCH (:AGRClaim {id: claim})<-[:AGR_SUPERSEDES*1..]-(c:AGRClaim {effective: true, restores: claim}) RETURN c
}";

/// How much of an undo could be applied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Undone {
    pub changes: u64,
    pub restored: u64,
    /// Claims that something newer replaced, or whose item was removed.
    pub skipped: u64,
    /// Where the next batch of a whole-review undo starts.
    pub next: Option<u64>,
}

impl Writable {
    /// A review's changes before `before`, newest first, with the number of each
    /// kind and the item that is being checked.
    pub fn review_changes(
        &self,
        job: &str,
        kind: Option<&str>,
        before: Option<u64>,
        limit: usize,
    ) -> Result<Value, Failure> {
        let rows = self.changes(
            "MATCH (x:AGRReviewChange {job_id: $job})
             WHERE x.sequence < $before AND ($kind IS NULL OR x.kind = $kind)
             WITH x ORDER BY x.sequence DESC LIMIT $limit",
            json!({"job": job, "kind": kind, "before": before.unwrap_or(i64::MAX as u64), "limit": limit}),
        )?;
        let known = self.store().select(
            "RETURN COLLECT {
                 MATCH (x:AGRReviewChange {job_id: $job}) WITH x.kind AS kind, count(x) AS count
                 RETURN [kind, count] ORDER BY kind
             }, head(COLLECT {
                 MATCH (t:AGRTask {job_id: $job, category: 'review_triples', state: 'leased'})
                 MATCH (m:AGRMedia {id: t.item})
                 RETURN coalesce(m.owner_title, head(COLLECT {
                     MATCH (g:AGRGeneratedText {id: m.current_title_id}) RETURN g.text }))
                 LIMIT 1
             })",
            json!({"job": job}),
        )?;
        let known = known.first().ok_or(Failure::Protocol)?;
        Ok(json!({"rows": rows, "counts": known[0], "current": known[1]}))
    }

    pub fn review_change(&self, id: &str) -> Result<Option<Value>, Failure> {
        let found = self.changes("MATCH (x:AGRReviewChange {id: $id})", json!({"id": id}))?;
        Ok(found.into_iter().next())
    }

    fn changes(&self, matching: &str, args: Value) -> Result<Vec<Value>, Failure> {
        let rows = self.store().select(
        &format!(
            "{matching}
             OPTIONAL MATCH (m:AGRMedia {{id: x.item}})
             OPTIONAL MATCH (next:AGRClaim {{id: x.claims[0]}})-[:AGR_CLAIM_VALUE]->(value:AGRClaimValue)
             OPTIONAL MATCH (prior:AGRClaim {{id: x.priors[0]}})-[:AGR_CLAIM_VALUE]->(old:AGRClaimValue)
             OPTIONAL MATCH (retired:AGRClaimValue {{key: x.retired}})
             OPTIONAL MATCH (survivor:AGRClaimValue {{key: x.survivor}})
             OPTIONAL MATCH (g:AGRGeneratedText {{id: x.observation}})
             WITH *, COUNT {{ UNWIND x.claims AS claim WITH claim WHERE size({CURRENT}) > 0 RETURN claim }} AS current
             RETURN x {{.id, .kind, .sequence, .reason, .affected, .undone, job: x.job_id, item: x.item,
                 created: x.created_ms, claims: size(x.claims), current: current,
                 title: coalesce(m.owner_title, head(COLLECT {{
                     MATCH (t:AGRGeneratedText {{id: m.current_title_id}}) RETURN t.text }})),
                 media_kind: m.kind, media: m.id,
                 predicate: next.predicate,
                 from: coalesce(retired.owner_name, retired.text, old.owner_name, old.text),
                 to: coalesce(survivor.owner_name, survivor.text, value.owner_name, value.text),
                 observation: g.text,
                 offset: head(COLLECT {{
                     MATCH (g)-[:AGR_OBSERVES]->(f:AGRVideoFrame) RETURN [f.offset_value, f.offset_timescale] }}),
                 quotes: CASE WHEN size(coalesce(x.quotes, [])) > 0 THEN x.quotes
                     ELSE COLLECT {{ MATCH (next)-[e:AGR_CITES|AGR_CITES_WEB]->() RETURN DISTINCT e.quote ORDER BY e.quote LIMIT 6 }} END,
                 replaced: CASE WHEN current > 0 OR x.undone THEN null
                     WHEN next IS NULL THEN 'removed'
                     ELSE coalesce(head(COLLECT {{
                         MATCH (newer:AGRClaim)-[:AGR_SUPERSEDES*1..]->(next)
                         RETURN CASE newer.origin WHEN 'owner' THEN 'owner' ELSE 'review' END
                         ORDER BY newer.created_ms DESC LIMIT 1 }}), 'analysis') END}} AS result
             ORDER BY result.sequence DESC"
        ),
        args,
    )?;
        Ok(rows.into_iter().map(|mut row| row.swap_remove(0)).collect())
    }
}

impl Writable {
    /// Undo one change. Nothing is written when none of it is current.
    pub fn undo_review_change(&self, key: &str, id: &str) -> Result<Undone, Failure> {
        self.undo(key, json!({"change": id}), |tx, now| {
            let rows = tx.run(
                "MATCH (x:AGRReviewChange {id: $id, undone: false}) RETURN x.id, x.sequence",
                json!({"id": id}),
            )?;
            let mut undone = Undone::default();
            if let Some(row) = rows.first() {
                restore(
                    tx,
                    key,
                    row[0].as_str().ok_or(Failure::Protocol)?,
                    now,
                    &mut undone,
                )?;
            }
            Ok(undone)
        })
    }

    /// Undo the next batch of a stopped or finished review, newest first. Call
    /// again with `next` until it is `None`. An interrupted undo can start over:
    /// changes already undone are left alone.
    pub fn undo_review(
        &self,
        key: &str,
        job: &str,
        before: Option<u64>,
    ) -> Result<Undone, Failure> {
        let binding = json!({"job": job, "before": before});
        let key = format!("{key}:{}", before.unwrap_or(i64::MAX as u64));
        self.undo(&key, binding, |tx, now| {
            let settled = tx.run(
                "MATCH (j:AGRJob {id: $job}) WHERE NOT j.state IN $active RETURN j.id",
                json!({"job": job, "active": [State::Queued.code(), State::Running.code()]}),
            )?;
            if settled.is_empty() {
                return Err(Failure::Occupied);
            }
            let rows = tx.run(
                "MATCH (x:AGRReviewChange {job_id: $job}) WHERE x.sequence < $before AND NOT x.undone
                 RETURN x.id, x.sequence, size(x.claims) ORDER BY x.sequence DESC LIMIT $limit",
                json!({"job": job, "before": before.unwrap_or(i64::MAX as u64), "limit": BATCH}),
            )?;
            let mut undone = Undone::default();
            let mut claims = 0;
            for row in &rows {
                let size = row[2].as_u64().ok_or(Failure::Protocol)?;
                if claims > 0 && claims + size > BATCH as u64 {
                    return Ok(undone);
                }
                claims += size;
                restore(tx, &key, row[0].as_str().ok_or(Failure::Protocol)?, now, &mut undone)?;
                undone.next = row[1].as_u64();
            }
            if rows.len() < BATCH {
                undone.next = None;
            }
            Ok(undone)
        })
    }

    /// One transaction with a receipt, so a repeated command returns its first
    /// result.
    fn undo(
        &self,
        key: &str,
        binding: Value,
        apply: impl FnOnce(&Transaction<'_>, u64) -> Result<Undone, Failure>,
    ) -> Result<Undone, Failure> {
        let key = format!("undo_review:{key}");
        let binding = Digest::of(binding.to_string().as_bytes()).to_string();
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        if let Some(undone) = receipt(&tx, &key, &binding)? {
            return Ok(undone);
        }
        let undone = apply(&tx, jobs::now_ms())?;
        tx.run(
            "CREATE (:AGRReceipt {key: $key, binding: $binding, operation: 'undo_review',
                 result: $result})",
            json!({"key": key, "binding": binding, "result":
                [json!(undone.changes), json!(undone.restored), json!(undone.skipped),
                 json!(undone.next.map_or(-1, |next| next as i64))]}),
        )?;
        if undone.restored > 0 {
            writes::advance_visible(&tx)?;
        }
        interrupt(Fault::BeforeCommit)?;
        if tx
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost))
            .is_err()
        {
            return receipt(&store.lock(&self.library_id)?, &key, &binding)?
                .ok_or(Failure::Unavailable);
        }
        Ok(undone)
    }
}

fn receipt(tx: &Transaction<'_>, key: &str, binding: &str) -> Result<Option<Undone>, Failure> {
    let rows = tx.run(
        "MATCH (r:AGRReceipt {key: $key}) RETURN r.binding, r.result",
        json!({"key": key}),
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    if row[0] != binding {
        return Err(Failure::Protocol);
    }
    let number = |i: usize| row[1][i].as_u64().ok_or(Failure::Protocol);
    Ok(Some(Undone {
        changes: number(0)?,
        restored: number(1)?,
        skipped: number(2)?,
        next: row[1][3].as_u64(),
    }))
}

/// Write an owner version for each claim of a change that is still current.
fn restore(
    tx: &Transaction<'_>,
    key: &str,
    change: &str,
    now: u64,
    undone: &mut Undone,
) -> Result<(), Failure> {
    let rows = tx.run(
        &format!(
            "MATCH (x:AGRReviewChange {{id: $change}})
             UNWIND range(0, size(x.claims) - 1) AS i
             WITH x, i, x.claims[i] AS claim
             WITH x, i, claim, head({CURRENT}) AS current
             OPTIONAL MATCH (current)-[:AGR_CLAIM_OF]->(m:AGRMedia)
             OPTIONAL MATCH (prior:AGRClaim {{id: x.priors[i]}})
             WITH x, i, current, m, coalesce(prior, current) AS source, prior
             OPTIONAL MATCH (source)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             OPTIONAL MATCH (source)-[:AGR_CLAIM_SUBJECT]->(s:AGRClaimValue)
             // A later analysis may have moved the location to the event's new value.
             OPTIONAL MATCH (current)-[:AGR_CLAIM_SUBJECT]->(moved:AGRClaimValue)
             WHERE x.kind <> 'merged' AND toLower(moved.text) = toLower(s.text)
             RETURN i, {{media: m.id, prior: current.id, predicate: current.predicate, slot: current.slot,
                 entity: v.key, kind: v.kind, value: coalesce(v.owner_name, v.text), subject: coalesce(moved.key, s.key),
                 provisional: coalesce(source.provisional, false),
                 rejected: x.kind = 'added' OR coalesce(prior.rejected, false),
                 restores: CASE WHEN x.kind <> 'added' THEN prior.id END,
                 complete: x.kind = 'added' OR prior IS NOT NULL}}
             ORDER BY i"
        ),
        json!({"change": change}),
    )?;
    let mut restored = 0;
    let mut media = std::collections::BTreeSet::new();
    for row in &rows {
        let mut args = row[1].clone();
        if !args["prior"].is_string() || args["complete"] != true {
            undone.skipped += 1;
            continue;
        }
        args["edit"] = json!(format!("{key}|{change}|{}", row[0]));
        args["action"] = json!("undo_review");
        args["now"] = json!(now);
        media.insert(args["media"].as_str().ok_or(Failure::Protocol)?.to_owned());
        corrections::create_claim(tx, args).map_err(|problem| match problem {
            corrections::Problem::Library(failure) => failure,
            _ => Failure::Protocol,
        })?;
        restored += 1;
    }
    if restored == 0 {
        return Ok(());
    }
    web::restore_links(tx, change)?;
    undone.changes += 1;
    undone.restored += restored;
    tx.run(
        "MATCH (x:AGRReviewChange {id: $change}) SET x.undone = true
         WITH x UNWIND $media AS id MATCH (m:AGRMedia {id: id})
         SET m.owner_revision = coalesce(m.owner_revision, 0) + 1",
        json!({"change": change, "media": media}),
    )?;
    Ok(())
}
