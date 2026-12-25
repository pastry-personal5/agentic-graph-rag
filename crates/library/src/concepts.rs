//! The saved concept of each label.

pub(super) mod job;

use crate::{
    Failure, Fault, Writable,
    browse::Browse,
    corrections::Problem,
    interrupt,
    neo4j::Transaction,
    themes::{DEADLINE, RESPONSE_LIMIT},
    writes,
};
use agr_domain::{
    concepts::{self, Placement},
    search::live::fold,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

impl Browse {
    /// The concept of each placed label.
    pub(super) fn placements(
        &self,
        deadline: Instant,
    ) -> Result<HashMap<String, Placement>, Failure> {
        read_placements(&self.query_until(PLACEMENTS, json!({}), deadline)?)
    }
}

const PLACEMENTS: &str =
    "MATCH (p:AGRConceptLabel) RETURN [p.label, p.concept, p.origin = 'owner'] AS result";

/// Rows of `PLACEMENTS`. A label whose concept left the list is unplaced.
fn read_placements(rows: &[Vec<Value>]) -> Result<HashMap<String, Placement>, Failure> {
    let mut placements = HashMap::with_capacity(rows.len());
    for row in rows.iter().map(|row| &row[0]) {
        let label = row[0].as_str().ok_or(Failure::Protocol)?;
        let concept = match row[1].as_str().map(placeable) {
            Some(None) => continue,
            concept => concept.flatten(),
        };
        let owner = row[2].as_bool().ok_or(Failure::Protocol)?;
        placements.insert(label.to_owned(), Placement { concept, owner });
    }
    Ok(placements)
}

/// The ID of a listed concept that can hold labels.
fn placeable(id: &str) -> Option<&'static str> {
    concepts::get(id)
        .filter(|concept| !concept.group)
        .map(|concept| concept.id)
}

impl Writable {
    /// Save the owner's concept for these labels and the placed labels that are
    /// other forms of them, or that none fits. Labels that no finding has are
    /// skipped.
    pub fn place_label(
        &self,
        labels: &[String],
        concept: Option<&str>,
        revision: u64,
    ) -> Result<(), Problem> {
        if labels.is_empty() {
            return Err(Problem::Invalid("labels"));
        }
        if concept.is_some_and(|id| placeable(id).is_none()) {
            return Err(Problem::Invalid("concept"));
        }
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        // A list of one account or kind shows only some forms. Those without a
        // placement take this one in the next job.
        let keys: HashSet<_> = labels.iter().map(|label| fold(label)).collect();
        let mut labels = labels.to_vec();
        let placed_labels = "MATCH (p:AGRConceptLabel) RETURN p.label";
        for row in store.select_up_to(RESPONSE_LIMIT, placed_labels, json!({}), DEADLINE)? {
            let label = row[0].as_str().ok_or(Failure::Protocol)?;
            if keys.contains(&fold(label)) {
                labels.push(label.to_owned());
            }
        }
        let args = json!({"labels": labels, "concept": concept});
        // A repeated command finds its own result.
        if placed(&tx, &args)? {
            return Ok(());
        }
        let rows = tx.run(
            "MATCH (l:AGRLibrary {key: 'library'}) RETURN l.revision",
            json!({}),
        )?;
        if rows.first().ok_or(Failure::Protocol)?[0] != revision {
            return Err(Problem::Stale);
        }
        tx.run(
            "UNWIND $labels AS label
             WITH DISTINCT label WHERE EXISTS { MATCH (:AGRClaimValue {label: label}) }
             MERGE (p:AGRConceptLabel {label: label})
             SET p.concept = $concept, p.origin = 'owner'
             REMOVE p.attempt, p.prompt_version",
            args.clone(),
        )?;
        writes::advance_visible(&tx)?;
        interrupt(Fault::BeforeCommit)?;
        if tx
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost))
            .is_err()
            && !placed(&store.lock(&self.library_id)?, &args)?
        {
            return Err(Failure::Unavailable.into());
        }
        Ok(())
    }
}

/// Whether the owner's choice is already saved for each label in use.
fn placed(tx: &Transaction<'_>, args: &Value) -> Result<bool, Failure> {
    let rows = tx.run(
        "UNWIND $labels AS label
         WITH label WHERE EXISTS { MATCH (:AGRClaimValue {label: label}) }
         OPTIONAL MATCH (p:AGRConceptLabel {label: label})
         WITH p WHERE p IS NULL OR p.origin <> 'owner' OR coalesce(p.concept, '') <> coalesce($concept, '')
         RETURN count(*)",
        args.clone(),
    )?;
    Ok(rows.first().ok_or(Failure::Protocol)?[0] == 0)
}

/// The labels, current and earlier, of the values that removing an item can
/// delete or rename. Read them before the purge.
pub(super) fn labels(tx: &Transaction<'_>, media: &str) -> Result<Vec<Value>, Failure> {
    let rows = tx.run(
        "MATCH (m:AGRMedia {id: $media})
         CALL (m) {
             MATCH (m)<-[:AGR_CLAIM_OF|AGR_CITES]-(:AGRClaim)-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]->(v:AGRClaimValue)
             WITH DISTINCT v
             OPTIONAL MATCH (v)<-[:AGR_CLAIM_SUBJECT]-(:AGRClaim)-[:AGR_CLAIM_VALUE]->(linked:AGRClaimValue)
             UNWIND [v, linked] AS value
             UNWIND [value.label, normalize(toLower(value.text))] AS label
             RETURN label
             UNION
             MATCH (m)<-[:AGR_EDIT_OF]-(e:AGROwnerEdit)
             RETURN normalize(toLower(e.value)) AS label
         }
         WITH DISTINCT label WHERE label IS NOT NULL RETURN label",
        json!({"media": media}),
    )?;
    Ok(rows.into_iter().flatten().collect())
}

/// Delete the placements and queued work of labels that no finding has now.
pub(super) fn forget(tx: &Transaction<'_>, labels: &[Value]) -> Result<(), Failure> {
    for forget in [
        "MATCH (p:AGRConceptLabel {label: label}) DELETE p",
        "WITH collect(label) AS gone
         MATCH (w:AGRConceptWork)
         WITH w, gone, size([label IN w.labels WHERE label IN gone]) AS skipped WHERE skipped > 0
         SET w.labels = [label IN w.labels | CASE WHEN label IN gone THEN '' ELSE label END]
         WITH w, skipped MATCH (j:AGRJob {id: w.job_id})
         SET j.analysis_skipped = coalesce(j.analysis_skipped, 0) + skipped",
    ] {
        tx.run(
            &format!(
                "UNWIND $labels AS label
                 WITH label WHERE NOT EXISTS {{ MATCH (:AGRClaimValue {{label: label}}) }}
                 {forget}"
            ),
            json!({"labels": labels}),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
