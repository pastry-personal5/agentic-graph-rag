//! Resolve incompatible owner decisions before retiring a canonical merge source.

use crate::{Failure, Writable, browse::Browse, neo4j::Transaction, writes};
use agr_domain::import::Digest;
use serde_json::{Value, json};

use super::Problem;

const DISAGREEMENTS: &str = "
    MATCH (old:AGRMedia {id:$from}), (keep:AGRMedia {id:$keep})
    RETURN old.owner_revision, keep.owner_revision,
      [key IN ['title','description','capture','place']
        WHERE keep['owner_' + key] IS NOT NULL AND old['owner_' + key] IS NOT NULL
          AND keep['owner_' + key] <> old['owner_' + key]
        | {id:key, field:key, from:old['owner_' + key], keep:keep['owner_' + key]}]
      + COLLECT {
        MATCH (old)<-[:AGR_CLAIM_OF]-(a:AGRClaim {effective:true, origin:'owner'})-[:AGR_CLAIM_VALUE]->(av:AGRClaimValue)
        MATCH (keep)<-[:AGR_CLAIM_OF]-(b:AGRClaim {effective:true, origin:'owner', slot:a.slot})
          -[:AGR_CLAIM_VALUE]->(bv:AGRClaimValue)
        WITH a, b, av, bv, coalesce(a.rejected,false) AS ar, coalesce(b.rejected,false) AS br,
          coalesce(av.owner_name,av.text) AS at, coalesce(bv.owner_name,bv.text) AS bt
        WHERE ar <> br OR NOT ar AND (av.kind <> bv.kind OR toLower(at) <> toLower(bt)
          OR ((coalesce(av.shared,false) AND coalesce(bv.shared,false)
              OR coalesce(a.separated,false) OR coalesce(b.separated,false)) AND av.key <> bv.key))
        RETURN {id:a.slot, field:'claim', predicate:a.predicate, from:at, keep:bt,
          from_rejected:ar, keep_rejected:br, from_version:a.id, keep_version:b.id}
        ORDER BY a.slot
      }";

fn conflicts(rows: &[Vec<Value>]) -> Result<(String, Value), Failure> {
    let row = rows.first().ok_or(Failure::Protocol)?;
    let stamp = Digest::of(json!(row).to_string().as_bytes()).to_string();
    Ok((stamp, row[2].clone()))
}

pub(crate) struct Pending {
    pub from: String,
    pub target: String,
    pub stamp: String,
    pub conflicts: Value,
    pub basis: Vec<Vec<Value>>,
}

pub(crate) fn basis(tx: &Transaction<'_>, media: Vec<&str>) -> Result<Vec<Vec<Value>>, Failure> {
    tx.run(
        "MATCH (m:AGRMedia) WHERE m.id IN $media
         RETURN m.id, coalesce(m.owner_revision,0) ORDER BY m.id",
        json!({"media":media}),
    )
}

/// Retain the proposed values from the rolled-back batch, including corrections
/// a preceding merge in that batch would have transferred to the survivor.
pub(crate) fn record(
    library: &Writable,
    job: &str,
    generation: Option<u64>,
    pending: &Pending,
) -> Result<(), Failure> {
    let store = library.store();
    let tx = store.lock(&library.library_id)?;
    tx.run(
        "MATCH (:AGRMedia {id:$from})
         WHERE $generation IS NULL OR EXISTS {
             MATCH (:AGRJob {id:$job, generation:$generation, state:$running})
         }
         OPTIONAL MATCH (superseded:AGRCorrectionMerge {job:$job, pending:true})
         WHERE superseded.key <> $key
         DELETE superseded
         WITH DISTINCT 1 AS matched
         MERGE (r:AGRCorrectionMerge {key:$key})
         SET r.job = $job, r.source = $from, r.target = $target, r.pending = true,
             r.stamp = $stamp, r.conflicts = $conflicts, r.basis = $basis, r.media = $media
         REMOVE r.choices",
        json!({
            "key":format!("{job}:{}:{}", pending.from, pending.target),
            "job":job, "from":pending.from, "target":pending.target,
            "generation":generation, "running":agr_domain::jobs::State::Running.code(),
            "stamp":pending.stamp, "conflicts":pending.conflicts.to_string(),
            "basis":json!(pending.basis).to_string(),
            "media":pending.basis.iter().map(|row| &row[0]).collect::<Vec<_>>(),
        }),
    )?;
    tx.commit()
}

impl Browse {
    pub fn correction_merge(&self, job: &str) -> Result<Option<Value>, Failure> {
        let reading = self.consistent(|db| {
            let pending = db.query(
                "MATCH (r:AGRCorrectionMerge {job:$job, pending:true})
                 RETURN [r.key, r.source, r.target, r.stamp, r.conflicts] AS result
                 ORDER BY r.key LIMIT 1",
                json!({"job":job}),
            )?;
            let Some(row) = pending.first() else {
                return Ok(None);
            };
            let row = row[0].as_array().ok_or(Failure::Protocol)?;
            let conflicts: Value = serde_json::from_str(row[4].as_str().ok_or(Failure::Protocol)?)
                .map_err(|_| Failure::Protocol)?;
            Ok(Some(
                json!({"key":row[0], "stamp":row[3], "from":row[1], "keep":row[2],
                "conflicts":conflicts}),
            ))
        })?;
        Ok(reading.value)
    }
}

impl Writable {
    pub fn resolve_correction_merge(
        &self,
        key: &str,
        stamp: &str,
        choices: &Value,
    ) -> Result<(), Problem> {
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        let rows = tx.run(
            "MATCH (r:AGRCorrectionMerge {key:$key}) RETURN r.source, r.target, r.stamp, r.choices, r.pending, r.basis, r.conflicts, r.media",
            json!({"key":key}),
        )?;
        let Some(row) = rows.first() else {
            return Err(Problem::Missing);
        };
        let serialized = choices.to_string();
        if row[4] == false && row[2] == stamp && row[3] == serialized {
            return Ok(());
        }
        if row[4] != true {
            return Err(Problem::Stale);
        }
        let saved_basis: Vec<Vec<Value>> =
            serde_json::from_str(row[5].as_str().ok_or(Failure::Protocol)?)
                .map_err(|_| Failure::Protocol)?;
        let media = row[7]
            .as_array()
            .ok_or(Failure::Protocol)?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if row[2] != stamp || basis(&tx, media)? != saved_basis {
            return Err(Problem::Stale);
        }
        let conflicts: Vec<Value> = serde_json::from_str(row[6].as_str().ok_or(Failure::Protocol)?)
            .map_err(|_| Failure::Protocol)?;
        let choices = choices.as_object().ok_or(Problem::Invalid("merge"))?;
        if choices.len() != conflicts.len()
            || conflicts.iter().any(|conflict| {
                !matches!(
                    conflict["id"]
                        .as_str()
                        .and_then(|id| choices.get(id))
                        .and_then(Value::as_str),
                    Some("from" | "keep")
                )
            })
        {
            return Err(Problem::Invalid("merge"));
        }
        tx.run(
            "MATCH (r:AGRCorrectionMerge {key:$key})
             SET r.stamp = $stamp, r.choices = $choices, r.pending = false",
            json!({"key":key, "stamp":stamp, "choices":serialized}),
        )?;
        writes::advance_visible(&tx)?;
        tx.commit()?;
        Ok(())
    }
}

/// Returns the staged conflict if an owner choice is still required. The caller rolls the batch back.
pub(crate) fn transfer(
    tx: &Transaction<'_>,
    job: &str,
    from: &str,
    keep: &str,
    target: &str,
    input_revisions: &[Vec<Value>],
) -> Result<Option<Pending>, Failure> {
    let mut args = json!({"key":format!("{job}:{from}:{target}"), "from":from, "keep":keep});
    let (stamp, conflicts) = conflicts(&tx.run(DISAGREEMENTS, args.clone())?)?;
    let mut choices = json!({});
    if conflicts.as_array().is_some_and(|rows| !rows.is_empty()) {
        let decisions = tx.run(
            "MATCH (r:AGRCorrectionMerge {key:$key, pending:false})
             WHERE r.stamp = $stamp AND r.basis = $basis RETURN r.choices",
            json!({"key":args["key"], "stamp":stamp, "basis":json!(input_revisions).to_string()}),
        )?;
        let Some(saved) = decisions.first().and_then(|row| row[0].as_str()) else {
            return Ok(Some(Pending {
                from: from.into(),
                target: target.into(),
                stamp,
                conflicts,
                basis: input_revisions.to_vec(),
            }));
        };
        choices = serde_json::from_str(saved).map_err(|_| Failure::Protocol)?;
    }
    args["choices"] = choices;
    // Reconcile only corresponding slots. A decision for a distinct occurrence travels intact.
    let resolved = tx.run(
        "MATCH (old:AGRMedia {id:$from})<-[:AGR_CLAIM_OF]-(a:AGRClaim {effective:true, origin:'owner'})
         MATCH (keep:AGRMedia {id:$keep})<-[:AGR_CLAIM_OF]-(b:AGRClaim {effective:true, slot:a.slot})
         WITH a,b, CASE WHEN b.origin <> 'owner' OR $choices[a.slot] = 'from' THEN a ELSE b END AS winner
         WITH winner, CASE WHEN winner = a THEN b ELSE a END AS retired
         SET retired.effective = false
         MERGE (winner)-[:AGR_SUPERSEDES]->(retired)
         RETURN retired.id, winner.id",
        args.clone(),
    )?;
    if !resolved.is_empty() {
        super::carry_alternatives(tx, json!(resolved))?;
    }
    for statement in [
        // Preserve stored source values. The current owner correction controls indexed capture order.
        "MATCH (old:AGRMedia {id:$from}), (keep:AGRMedia {id:$keep})
         SET keep.owner_title = CASE WHEN $choices.title = 'from' THEN old.owner_title
                                       ELSE coalesce(keep.owner_title, old.owner_title) END,
             keep.owner_description = CASE WHEN $choices.description = 'from' THEN old.owner_description
                                          ELSE coalesce(keep.owner_description, old.owner_description) END,
             keep.owner_place = CASE WHEN $choices.place = 'from' THEN old.owner_place
                                       ELSE coalesce(keep.owner_place, old.owner_place) END
         FOREACH (_ IN CASE WHEN old.owner_capture IS NOT NULL
                    AND (keep.owner_capture IS NULL OR $choices.capture = 'from') THEN [1] ELSE [] END |
             SET keep.owner_capture = old.owner_capture, keep.capture_ms = old.capture_ms,
                 keep.capture_unknown = old.capture_unknown, keep.local_time = old.local_time
             REMOVE keep.analyzed_description_id)
         SET keep.owner_revision = coalesce(keep.owner_revision,0) + 1",
        // Owner decisions, their prior versions and the competing evidence follow the surviving media.
        "MATCH (old:AGRMedia {id:$from})<-[:AGR_CLAIM_OF]-(owner:AGRClaim {origin:'owner'}),
               (keep:AGRMedia {id:$keep})
         CALL (owner) {
             RETURN owner AS c
             UNION
             MATCH (owner)-[:AGR_SUPERSEDES*1..]->(prior:AGRClaim) RETURN prior AS c
             UNION
             MATCH (owner)<-[:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-(other:AGRClaim) RETURN other AS c
         }
         WITH DISTINCT c, old, keep
         MATCH (c)-[link:AGR_CLAIM_OF]->(old)
         OPTIONAL MATCH (c)-[cite:AGR_CITES]->(old)
         WITH c, link, keep, collect(cite) AS cites
         CREATE (c)-[:AGR_CLAIM_OF]->(keep)
         SET c.media_id = keep.id
         DELETE link
         FOREACH (cite IN cites | CREATE (c)-[new:AGR_CITES]->(keep) SET new = properties(cite) DELETE cite)",
        "MATCH (old:AGRMedia {id:$from})<-[link:AGR_EDIT_OF]-(edit:AGROwnerEdit), (keep:AGRMedia {id:$keep})
         CREATE (edit)-[:AGR_EDIT_OF]->(keep) SET edit.media_id = keep.id DELETE link",
        "MATCH (r:AGRReceipt {operation:'correction', media_id:$from}) DELETE r",
        "MATCH (r:AGRCorrectionMerge {key:$key}) DELETE r",
    ] {
        tx.run(statement, args.clone())?;
    }
    crate::web::retire_links(tx, &[keep], None)?;
    Ok(None)
}
