//! Turns checked replies into claim versions, in one transaction for each item.

use super::{ANALYSIS, Freshness, Item, changed, fail, freshness, item, retire};
use crate::{
    Failure,
    analysis::{self, FailureCause, REVISION},
    corrections,
    jobs::now_ms as now,
    neo4j::Transaction,
    web, writes,
};
use agr_domain::{
    import::Digest,
    jobs::{
        Job,
        tasks::{ATTEMPTS, Attempt, Lease, Settlement, fence},
    },
    review::{self, Checked, Outcome, Verdict},
};
use serde_json::{Value, json};

/// Most claims that one merge may move.
// shortcut: a wider merge is refused with a Problem. Raise it after measuring
// the transaction on a larger library.
const MAX_MERGED: usize = 200;

/// Whether this attempt was already used, so a replay changes nothing.
pub(crate) fn receipt(tx: &Transaction<'_>, lease: &Lease, attempt: &str) -> Result<bool, Failure> {
    Ok(!tx
        .run(
            "MATCH (a:AGRAttempt {id: $attempt, review_used: true, task: $key}) RETURN a.id",
            json!({"attempt": attempt, "key": lease.task.key()}),
        )?
        .is_empty())
}

pub(crate) fn dispatch_failed(
    tx: &Transaction<'_>,
    lease: &Lease,
    cause: FailureCause,
) -> Result<Option<FailureCause>, Failure> {
    let (job, id) = (&lease.task.job_id, &lease.task.item);
    if freshness(tx, job, id)? != Freshness::Current {
        return changed(tx, lease);
    }
    fail(tx, job, id, cause)
}

/// Check one reply. A photo publishes at once, and a video once every frame
/// has a valid reply.
pub(crate) fn publish(
    tx: &Transaction<'_>,
    job: &Job,
    lease: &Lease,
    attempt: &Attempt,
    failure: &mut Option<FailureCause>,
) -> Result<bool, Failure> {
    if attempt.task != lease.task.key()
        || attempt.job_id != job.id
        || attempt.revision != lease.revision
        || attempt.settled != Some(Settlement::Used)
    {
        return Ok(false);
    }
    let used = |tx: &Transaction<'_>| {
        tx.run(
            "MATCH (a:AGRAttempt {id: $id}) SET a.review_used = true",
            json!({"id": attempt.id}),
        )
        .map(|_| true)
    };
    let (job_id, id) = (&lease.task.job_id, &lease.task.item);
    if attempt.result.is_some() && !fence(job, lease, Some(&lease.revision), attempt) {
        return Ok(false);
    }
    // A reply without content was dropped because its input had moved.
    let current = freshness(tx, job_id, id)? == Freshness::Current;
    let item = match &attempt.result {
        Some(_) if current => item(tx, job_id, id)?,
        _ => None,
    };
    let answer = answer(attempt.result.as_deref());
    let Some(item) = item.filter(|item| answer["signature"] == item.signature.as_str()) else {
        *failure = changed(tx, lease)?;
        return used(tx);
    };
    let Some(image) = item.image(lease.task.frame) else {
        *failure = changed(tx, lease)?;
        return used(tx);
    };
    let reply = answer["reply"].as_str().unwrap_or_default();
    if let Err(problems) = review::validate(reply, &item.request(image)) {
        // `reserve` counted this attempt, so the task's count includes it.
        let rows = tx.run(
            "MATCH (t:AGRTask {key: $key}) RETURN t.attempts",
            json!({"key": lease.task.key()}),
        )?;
        let attempts = rows
            .first()
            .and_then(|row| row[0].as_u64())
            .ok_or(Failure::Protocol)?;
        if attempts < u64::from(ATTEMPTS) {
            let feedback =
                json!({"signature": item.signature, "reply": reply, "problems": problems});
            tx.run(
                "MATCH (t:AGRTask {key: $key})
                 SET t.state = 'ready', t.analysis_feedback = $feedback REMOVE t.lease, t.wait
                 WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
                json!({"key": lease.task.key(), "feedback": feedback.to_string()}),
            )?;
            return used(tx);
        }
        if review::settle(reply, &item.request(image)).is_err() {
            *failure = fail(tx, job_id, id, FailureCause::InvalidResponse)?;
            return used(tx);
        }
    }
    tx.run(
        "MATCH (t:AGRTask {key: $key}) SET t.state = 'done', t.photo_stage = $attempt
         REMOVE t.lease, t.analysis_feedback",
        json!({"key": lease.task.key(), "attempt": attempt.id}),
    )?;
    let Some(replies) = replies(tx, lease, &item)? else {
        return used(tx);
    };
    if replies.is_empty() {
        *failure = changed(tx, lease)?;
        return used(tx);
    }
    write(tx, lease, &item, &replies)?;
    used(tx)
}

fn answer(result: Option<&str>) -> Value {
    result
        .and_then(|result| serde_json::from_str(result).ok())
        .unwrap_or(Value::Null)
}

/// Each image's attempt, answer and checked reply in image order, or `None`
/// while a frame has none. Empty when a frame was checked against other input.
type Replies = Vec<(String, Value, Checked)>;

fn replies(tx: &Transaction<'_>, lease: &Lease, item: &Item) -> Result<Option<Replies>, Failure> {
    let rows = tx.run(
        "MATCH (t:AGRTask {job_id: $job, item: $item, category: 'review_triples', state: 'done'})
         MATCH (a:AGRAttempt {id: t.photo_stage, task: t.key, settled: 'used'})
         WHERE a.result IS NOT NULL RETURN t.frame, a.id, a.result",
        json!({"job": lease.task.job_id, "item": lease.task.item}),
    )?;
    let rows: Vec<_> = rows
        .iter()
        .map(|row| (&row[0], &row[1], answer(row[2].as_str())))
        .collect();
    // Before reading the replies: a finding added or rejected since then makes
    // an earlier frame's reply invalid.
    if rows
        .iter()
        .any(|(.., answer)| answer["signature"] != item.signature.as_str())
    {
        return Ok(Some(vec![]));
    }
    let mut replies = Vec::with_capacity(item.images.len());
    for image in &item.images {
        let ordinal = json!(image.ordinal);
        let Some((_, attempt, answer)) = rows.iter().find(|(frame, ..)| **frame == ordinal) else {
            return Ok(None);
        };
        // It passed when it was staged, unless the app changed since.
        let checked = review::settle(
            answer["reply"].as_str().unwrap_or_default(),
            &item.request(image),
        )
        .ok();
        let Some(checked) = checked else {
            return Ok(Some(vec![]));
        };
        replies.push((
            attempt.as_str().ok_or(Failure::Protocol)?.to_owned(),
            answer.clone(),
            checked,
        ));
    }
    Ok(Some(replies))
}

/// One fix in the making: the versions it writes and what the owner reads.
struct Change {
    kind: &'static str,
    reason: String,
    image: usize,
    versions: Vec<Value>,
    merged: Value,
    /// The evidence of a merge. Other changes keep theirs on the claims.
    evidence: Vec<Value>,
    affected: usize,
}

impl Change {
    /// The items whose text its quotes and reason may repeat. The findings that
    /// a merge moves keep their own evidence, which the merge does not use.
    fn sources(&self) -> std::collections::BTreeSet<&str> {
        let cites: Vec<_> = if self.merged.is_null() {
            let evidence = self.versions.iter().map(|version| &version["evidence"]);
            evidence.filter_map(Value::as_array).flatten().collect()
        } else {
            self.evidence.iter().collect()
        };
        cites
            .into_iter()
            .filter_map(|cite| cite["media"].as_str())
            .collect()
    }
}

struct Writer<'a> {
    lease: &'a Lease,
    item: &'a Item,
    replies: &'a Replies,
    changes: Vec<Change>,
    serial: usize,
}

impl Writer<'_> {
    fn id(&mut self, image: usize) -> String {
        self.serial += 1;
        format!("{}:{}", self.replies[image].0, self.serial)
    }

    fn observation(&self, image: usize) -> String {
        format!("{}|{}", self.replies[image].0, review::OBSERVATION)
    }

    /// Name the saved observation that a citation quotes.
    fn cited(&self, evidence: &Value, image: usize) -> Value {
        let mut evidence = evidence.clone();
        for cite in evidence.as_array_mut().into_iter().flatten() {
            if cite["field"] == review::OBSERVATION && cite["version"] == "" {
                cite["version"] = json!(self.observation(image));
            }
        }
        evidence
    }

    /// The next version of `row` in its slot, with the same value.
    fn next(&mut self, row: &Value, image: usize) -> Value {
        json!({"id": self.id(image), "attempt": self.replies[image].0, "media": self.lease.task.item,
            "prior": row["id"], "slot": row["slot"], "predicate": row["predicate"], "kind": row["kind"],
            "value_key": row["key"], "value": row["value"], "shared": row["shared"],
            "identity_context": row["identity_context"], "subject_key": row["subject_key"],
            "provisional": row["provisional"], "rejected": false, "effective": true,
            "evidence": row["evidence"], "web": row["web"], "notes": row["notes"], "competes": null})
    }

    /// A version that uses the value of a checked finding.
    fn found(&mut self, finding: &Value, image: usize) -> Value {
        let id = self.id(image);
        json!({"id": id, "attempt": self.replies[image].0, "media": self.lease.task.item,
            "prior": null, "slot": id, "predicate": finding["predicate"], "kind": finding["kind"],
            "value_key": analysis::value_key(finding, &id), "value": finding["value"],
            "shared": finding["shared"], "identity_context": finding["identity_context"],
            "subject_key": null, "provisional": finding["provisional"], "rejected": false,
            "effective": true, "evidence": self.cited(&finding["evidence"], image), "competes": null})
    }

    fn change_id(&self, position: usize) -> String {
        format!("{}|change:{position}", self.replies[0].0)
    }

    /// Link each version of a change to its record.
    fn name(&mut self, position: usize) {
        let id = self.change_id(position);
        for version in &mut self.changes[position].versions {
            version["change"] = json!(id);
        }
    }

    fn change(&mut self, kind: &'static str, outcome: &Outcome, versions: Vec<Value>) {
        self.changes.push(Change {
            kind,
            reason: outcome.reason.clone(),
            image: outcome.image,
            versions,
            merged: Value::Null,
            evidence: vec![],
            affected: 1,
        });
    }
}

fn write(
    tx: &Transaction<'_>,
    lease: &Lease,
    item: &Item,
    replies: &Replies,
) -> Result<(), Failure> {
    let claims: Vec<_> = item.claims.iter().map(|row| item.claim(row)).collect();
    let checked: Vec<_> = replies
        .iter()
        .map(|(.., checked)| checked.clone())
        .collect();
    let combined = review::combine(&claims, &checked);
    let mut writer = Writer {
        lease,
        item,
        replies,
        changes: Vec::new(),
        serial: 0,
    };
    let mut kept = 0;
    let mut competing = Vec::new();
    let owned = |row: &Value| row["origin"] == "owner";
    // Locations that belong to an event of this item, by claim position.
    let locations = |event: &Value| -> Vec<usize> {
        (0..item.claims.len())
            .filter(|&i| {
                item.claims[i]["predicate"] == "took_place_at"
                    && item.claims[i]["subject_key"] == event["key"]
            })
            .collect()
    };
    // An earlier decision on this item against the value of a new finding.
    let refused = |finding: &Value| {
        item.rejected.iter().find(|row| {
            row["predicate"] == finding["predicate"]
                && row["value"].as_str().map(str::to_lowercase)
                    == finding["value"].as_str().map(str::to_lowercase)
        })
    };
    let mut moved = std::collections::HashSet::new();
    // Events first, so a location follows its event in the same change.
    let order = |event: bool| {
        combined
            .outcomes
            .iter()
            .enumerate()
            .filter(move |(i, _)| (item.claims[*i]["predicate"] == "taken_during") == event)
    };
    for (i, outcome) in order(true).chain(order(false)) {
        let row = &item.claims[i];
        let image = outcome.image;
        let places = if row["predicate"] == "taken_during" {
            locations(row)
        } else {
            vec![]
        };
        let changes_value = matches!(outcome.verdict, Verdict::Correct(_) | Verdict::Remove(_));
        // An event that carries the owner's location is the owner's too.
        if changes_value && (owned(row) || places.iter().any(|&p| owned(&item.claims[p]))) {
            kept += 1;
            if let Verdict::Correct(finding) = &outcome.verdict
                && owned(row)
            {
                let mut version = writer.found(finding, image);
                version["slot"] = row["slot"].clone();
                version["subject_key"] = row["subject_key"].clone();
                version["effective"] = json!(false);
                version["competes"] = row["id"].clone();
                competing.push(version);
            }
            continue;
        }
        if owned(row) || moved.contains(&i) {
            continue;
        }
        // A refused value cannot return as a correction, but the doubt stands.
        let verdict = match &outcome.verdict {
            Verdict::Correct(finding) if let Some(decision) = refused(finding) => {
                kept += usize::from(owned(decision));
                &Verdict::Uncertain
            }
            verdict => verdict,
        };
        match verdict {
            Verdict::Keep | Verdict::NotShown => {}
            Verdict::Correct(finding) => {
                let mut version = writer.found(finding, image);
                version["slot"] = row["slot"].clone();
                version["prior"] = row["id"].clone();
                version["subject_key"] = row["subject_key"].clone();
                let event = version["value_key"].clone();
                let mut versions = vec![version];
                for place in places {
                    moved.insert(place);
                    let mut version = writer.next(&item.claims[place], image);
                    version["subject_key"] = event.clone();
                    versions.push(version);
                }
                writer.change("corrected", outcome, versions);
            }
            Verdict::Remove(evidence) => {
                let mut versions = Vec::with_capacity(1 + places.len());
                for (position, claim) in [i].into_iter().chain(places).enumerate() {
                    moved.insert(claim);
                    let mut version = writer.next(&item.claims[claim], image);
                    version["rejected"] = json!(true);
                    if position == 0 && evidence.iter().all(|cite| cite["field"] == "web") {
                        version["web"] = json!(evidence);
                    } else if position == 0 {
                        version["evidence"] = writer.cited(&json!(evidence), image);
                    }
                    versions.push(version);
                }
                writer.change("removed", outcome, versions);
            }
            Verdict::Uncertain if row["provisional"] == true => {}
            Verdict::Uncertain => {
                let mut version = writer.next(row, image);
                version["provisional"] = json!(true);
                writer.change("uncertain", outcome, vec![version]);
            }
            Verdict::ConfirmIdentity(evidence) => {
                let mut version = writer.next(row, image);
                version["provisional"] = json!(false);
                // Keep the corroborating photos beside the new observation.
                if let (Some(saved), Value::Array(seen)) = (
                    version["evidence"].as_array_mut(),
                    writer.cited(&json!(evidence), image),
                ) {
                    saved.extend(seen);
                }
                writer.change("confirmed", outcome, vec![version]);
            }
        }
    }
    for (finding, reason, image) in &combined.additions {
        let mut version = writer.found(finding, *image);
        match refused(finding) {
            None => writer.changes.push(Change {
                kind: "added",
                reason: reason.clone(),
                image: *image,
                versions: vec![version],
                merged: Value::Null,
                evidence: vec![],
                affected: 1,
            }),
            Some(row) if owned(row) => {
                kept += 1;
                version["slot"] = row["slot"].clone();
                version["effective"] = json!(false);
                version["competes"] = row["id"].clone();
                competing.push(version);
            }
            // An earlier review removed it. The owner can undo that.
            Some(_) => {}
        }
    }
    save_observations(tx, &writer)?;
    let mut versions = Vec::new();
    for i in 0..writer.changes.len() {
        writer.name(i);
        versions.extend(writer.changes[i].versions.iter().cloned());
    }
    versions.extend(competing);
    save_versions(tx, &writer, &versions)?;
    for ((from, into, reason, evidence), image) in combined.merges {
        let (a, b) = (&item.claims[from]["key"], &item.claims[into]["key"]);
        if let Some(mut change) = merge(tx, &mut writer, a, b, reason, image)? {
            change.evidence = evidence;
            writer.changes.push(change);
            let last = writer.changes.len() - 1;
            writer.name(last);
            save_versions(tx, &writer, &writer.changes[last].versions)?;
        }
    }
    web::retire_links(tx, &[&lease.task.item], Some(&lease.task.job_id))?;
    finish(tx, &writer, kept, item.claims.len())
}

fn save_observations(tx: &Transaction<'_>, writer: &Writer<'_>) -> Result<(), Failure> {
    let rows: Vec<_> = writer
        .replies
        .iter()
        .zip(&writer.item.images)
        .enumerate()
        .map(|(i, ((attempt, answer, checked), image))| {
            json!({"text": {"id": writer.observation(i), "kind": review::OBSERVATION,
                    "text": checked.observation, "language": "en", "job_id": writer.lease.task.job_id,
                    "attempt_id": attempt, "created_ms": now(), "backend": answer["backend"],
                    "model": answer["model"], "backend_revision": answer["backend_revision"],
                    "connector_version": answer["connector_version"],
                    "provider_version": answer["provider_version"],
                    "prompt_version": answer["prompt_version"], "schema_version": answer["schema_version"],
                    "image_digest": image.asset.digest},
                "frame": image.frame, "end": checked.observation.len(), "digest": image.asset.digest})
        })
        .collect();
    tx.run(
        "MATCH (m:AGRMedia {id: $item})
         UNWIND $rows AS row
         CREATE (g:AGRGeneratedText {id: row.text.id})-[:AGR_TEXT_OF]->(m)
         SET g += row.text
         WITH g, row MATCH (f:AGRVideoFrame {key: row.frame})
         CREATE (g)-[:AGR_OBSERVES {field: 'review_observation', start: 0, end: row.end,
             attempt_id: row.text.attempt_id, image_digest: row.digest}]->(f)",
        json!({"item": writer.lease.task.item, "rows": rows}),
    )?;
    Ok(())
}

/// Write claim versions in their slots. Each belongs to the item of the claim
/// that it replaces and holds while that item's own inputs do.
fn save_versions(
    tx: &Transaction<'_>,
    writer: &Writer<'_>,
    versions: &[Value],
) -> Result<(), Failure> {
    if versions.is_empty() {
        return Ok(());
    }
    let answer = &writer.replies[0].1;
    let args = json!({
        "versions": versions, "job": writer.lease.task.job_id, "now": now(),
        "backend": answer["backend"], "model": answer["model"],
        "provider_version": answer["provider_version"],
        "connector_version": answer["connector_version"],
        "profile_digest": Digest::of(writer.item.profile.as_bytes()).to_string(),
        "prompt_version": review::PROMPT.version, "schema_version": review::SCHEMA_VERSION,
    });
    let rows = tx.run(
        &format!(
            "UNWIND $versions AS f
             MATCH (m:AGRMedia {{id: f.media}})
             MERGE (value:AGRClaimValue {{key: f.value_key}})
             ON CREATE SET value.kind = f.kind, value.text = f.value,
                           value.label = normalize(toLower(f.value)), value.shared = f.shared,
                           value.identity_context = f.identity_context
             CREATE (c:AGRClaim {{id: f.id, media_id: m.id, description: m.current_description_id,
                     predicate: f.predicate, slot: f.slot, provisional: f.provisional, rejected: f.rejected,
                     source_revision: {REVISION}, origin: 'review', effective: f.effective, job_id: $job,
                     created_ms: $now, attempt: f.attempt, change: f.change, backend: $backend, model: $model,
                     provider_version: $provider_version, connector_version: $connector_version,
                     profile_digest: $profile_digest, prompt_version: $prompt_version,
                     schema_version: $schema_version}})
             CREATE (c)-[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_VALUE]->(value)
             WITH c, f
             OPTIONAL MATCH (prior:AGRClaim {{id: f.prior}})
             FOREACH (_ IN CASE WHEN prior IS NULL THEN [] ELSE [1] END |
                 SET prior.effective = false CREATE (c)-[:AGR_SUPERSEDES]->(prior))
             WITH c, f
             OPTIONAL MATCH (fix:AGRClaim {{id: f.competes}})
             FOREACH (_ IN CASE WHEN fix IS NULL THEN [] ELSE [1] END |
                 CREATE (c)-[:AGR_COMPETES_WITH]->(fix))
             RETURN count(DISTINCT c)"
        ),
        args.clone(),
    )?;
    if rows.first().and_then(|row| row[0].as_u64()) != Some(versions.len() as u64) {
        return Err(Failure::Protocol);
    }
    // After every value exists: a location can name an event corrected here.
    tx.run(
        "UNWIND $versions AS f MATCH (c:AGRClaim {id: f.id}), (subject:AGRClaimValue {key: f.subject_key})
         CREATE (c)-[:AGR_CLAIM_SUBJECT]->(subject)",
        args.clone(),
    )?;
    tx.run(
        "UNWIND $versions AS f MATCH (c:AGRClaim {id: f.id})
         UNWIND f.evidence AS e
         MATCH (source:AGRMedia {id: e.media})
         CREATE (c)-[:AGR_CITES {version: e.version, field: e.field, start: e.start, end: e.end, quote: e.quote}]->(source)
         WITH c, e MATCH (text:AGRGeneratedText {id: e.version})
         MERGE (c)-[:AGR_FROM_TEXT]->(text)",
        args.clone(),
    )?;
    web::copy(tx, versions)?;
    tx.run(
        "UNWIND $versions AS f MATCH (c:AGRClaim {id: f.id})-[:AGR_CLAIM_OF]->(m:AGRMedia)
         MATCH (c)-[cite:AGR_CITES]->(m) WHERE cite.field IN ['observation', 'review_observation']
         MATCH (:AGRGeneratedText {id: cite.version})-[o:AGR_OBSERVES]->
               (frame:AGRVideoFrame {media_id: m.id, rendition: m.photo_input})
         WHERE o.start <= cite.start AND cite.end <= o.end
         MERGE (c)-[:AGR_SUPPORTED_BY]->(frame)",
        args.clone(),
    )?;
    // Another item's finding that named a changed value has to be made again.
    tx.run(
        "UNWIND $versions AS f WITH f WHERE f.prior IS NOT NULL
         MATCH (prior:AGRClaim {id: f.prior})-[:AGR_CLAIM_VALUE]->(old:AGRClaimValue)
         WHERE f.rejected OR old.key <> f.value_key
         MATCH (:AGRMedia {id: f.media})<-[:AGR_CITES {version: f.prior, field: 'candidate'}]-
               (claim:AGRClaim {effective: true})-[:AGR_CLAIM_OF]->(other:AGRMedia)
         WHERE claim.origin <> 'owner'
         SET claim.effective = false REMOVE other.analyzed_description_id",
        args,
    )?;
    let pairs: Vec<_> = versions
        .iter()
        .filter(|version| version["prior"].is_string())
        .map(|version| json!([version["prior"], version["id"]]))
        .collect();
    corrections::carry_alternatives(tx, json!(pairs))
}

/// Move every claim that uses one value to the other, by writing a new version
/// of each. `None` when a rule forbids it.
fn merge(
    tx: &Transaction<'_>,
    writer: &mut Writer<'_>,
    a: &Value,
    b: &Value,
    reason: String,
    image: usize,
) -> Result<Option<Change>, Failure> {
    if a == b {
        return Ok(None);
    }
    let rows = tx.run(
        "UNWIND [[$a, $b], [$b, $a]] AS pair
         MATCH (v:AGRClaimValue {key: pair[0]}), (w:AGRClaimValue {key: pair[1]})
         RETURN v.key, v.kind,
             v.owner_name IS NOT NULL OR EXISTS {
                 MATCH (v)<-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]-(c:AGRClaim {effective: true, origin: 'owner'})
                 WHERE NOT coalesce(c.rejected, false)
             },
             COUNT { MATCH (v)<-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]-(c:AGRClaim {effective: true})
                 WHERE NOT coalesce(c.rejected, false) RETURN DISTINCT c },
             EXISTS {
                 MATCH (v)<-[:AGR_CLAIM_VALUE]-(:AGRClaim {origin: 'owner', separated: true})
                       -[:AGR_SUPERSEDES*1..]->(:AGRClaim)-[:AGR_CLAIM_VALUE]->(w)
             } OR EXISTS {
                 MATCH (:AGRReviewChange {kind: 'merged', retired: v.key, survivor: w.key, undone: true})
             } OR EXISTS {
                 // A value of one item gets a new key when the item is analyzed again.
                 MATCH (:AGRReviewChange {kind: 'merged', item: $item, undone: true,
                     names: [toLower(v.text), toLower(w.text)]})
             }, toLower(v.text)",
        json!({"a": a, "b": b, "item": writer.lease.task.item}),
    )?;
    let [first, second] = rows.as_slice() else {
        return Ok(None);
    };
    let mergeable = ["activity", "event", "place", "thing"];
    if first[1] != second[1]
        || !mergeable.iter().any(|kind| first[1] == *kind)
        || first[4] == true
        || second[4] == true
        || (first[2] == true && second[2] == true)
    {
        return Ok(None);
    }
    let rank = |row: &[Value]| {
        (
            row[2] == true,
            row[3].as_u64().unwrap_or_default(),
            std::cmp::Reverse(row[0].as_str().unwrap_or_default().to_owned()),
        )
    };
    let (survivor, retired) = if rank(first) > rank(second) {
        (first, second)
    } else {
        (second, first)
    };
    let merged = json!([retired[0], survivor[0], retired[5], survivor[5]]);
    let rows = tx.run(
        &"MATCH (old:AGRClaimValue {key: $retired}), (keep:AGRClaimValue {key: $survivor})
         MATCH (old)<-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]-(c:AGRClaim {effective: true})
         WHERE NOT coalesce(c.rejected, false)
         WITH DISTINCT c, keep, old ORDER BY c.id LIMIT $limit
         MATCH (c)-[:AGR_CLAIM_OF]->(m:AGRMedia), (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(s:AGRClaimValue)
         RETURN {id: c.id, slot: c.slot, predicate: c.predicate, kind: v.kind, media: m.id,
             key: CASE v.key WHEN old.key THEN keep.key ELSE v.key END, value: v.text,
             subject_key: CASE s.key WHEN old.key THEN keep.key ELSE s.key END,
             shared: v.shared, provisional: coalesce(c.provisional, false),
             evidence: COLLECT {
                 MATCH (c)-[e:AGR_CITES]->(source:AGRMedia)
                 RETURN {media: source.id, version: e.version, field: e.field, start: e.start,
                     end: e.end, quote: e.quote}
             }, {pages}},
             // This item's owner or an earlier review decided against the survivor.
             EXISTS {
                 MATCH (m)<-[:AGR_CLAIM_OF]-(r:AGRClaim {effective: true, rejected: true})-[:AGR_CLAIM_VALUE]->(x)
                 WHERE r.predicate = c.predicate AND (x.key = keep.key OR toLower(x.text) = toLower(keep.text))
             } OR EXISTS {
                 MATCH (m)<-[:AGR_CLAIM_OF]-(o:AGRClaim {effective: true, origin: 'owner'})-[:AGR_CLAIM_VALUE]->(now)
                 MATCH (o)-[:AGR_SUPERSEDES*1..]->(:AGRClaim)-[:AGR_CLAIM_VALUE]->(x)
                 WHERE o.predicate = c.predicate AND toLower(now.text) <> toLower(keep.text)
                   AND (x.key = keep.key OR toLower(x.text) = toLower(keep.text))
             }"
            .replace("{pages}", web::PAGES),
        json!({"retired": merged[0], "survivor": merged[1], "limit": MAX_MERGED + 1}),
    )?;
    if rows.len() > MAX_MERGED {
        tx.run(
            "MERGE (i:AGRIssue {key: $job + '|' + $item + '|review_merge'})
             SET i.code = 'review_merge_limit', i.import_id = $job, i.media_id = $item, i.position = 0",
            json!({"job": writer.lease.task.job_id, "item": writer.lease.task.item}),
        )?;
        return Ok(None);
    }
    if rows.iter().any(|row| row[1] == true) {
        return Ok(None);
    }
    let mut media = std::collections::HashSet::new();
    let mut versions = Vec::with_capacity(rows.len());
    for row in &rows {
        media.insert(row[0]["media"].as_str().unwrap_or_default());
        let mut version = writer.next(&row[0], image);
        version["media"] = row[0]["media"].clone();
        versions.push(version);
    }
    Ok((!versions.is_empty()).then_some(Change {
        kind: "merged",
        reason,
        image,
        versions,
        merged,
        evidence: vec![],
        affected: media.len(),
    }))
}

/// Record the changes and the reviewed analysis, and settle the item.
fn finish(
    tx: &Transaction<'_>,
    writer: &Writer<'_>,
    kept: usize,
    checked: usize,
) -> Result<(), Failure> {
    let (job, id) = (&writer.lease.task.job_id, &writer.lease.task.item);
    let changes: Vec<_> = writer
        .changes
        .iter()
        .enumerate()
        .map(|(i, change)| {
            json!({"id": writer.change_id(i), "kind": change.kind,
                "reason": change.reason, "observation": writer.observation(change.image),
                "priors": change.versions.iter()
                    .map(|version| version["prior"].as_str().unwrap_or_default()).collect::<Vec<_>>(),
                "claims": change.versions.iter().map(|version| &version["id"]).collect::<Vec<_>>(),
                "retired": change.merged[0], "survivor": change.merged[1],
                "names": change.merged.as_array().map(|merged| &merged[2..]), "affected": change.affected,
                "quotes": change.evidence.iter().map(|cite| &cite["quote"]).collect::<Vec<_>>(),
                "sources": change.sources(), "offset": i})
        })
        .collect();
    let args = json!({"job": job, "item": id, "changes": changes, "count": changes.len(),
        "kept": kept, "checked": checked, "now": now(), "task": format!("{job}|{id}|review_triples")});
    tx.run(
        "MATCH (j:AGRJob {id: $job})
         UNWIND $changes AS change
         CREATE (:AGRReviewChange {id: change.id, job_id: $job, item: $item, kind: change.kind,
             sequence: coalesce(j.review_sequence, 0) + change.offset, created_ms: $now,
             reason: change.reason, observation: change.observation, priors: change.priors,
             claims: change.claims, retired: change.retired, survivor: change.survivor,
             names: change.names, quotes: change.quotes, sources: change.sources,
             affected: change.affected, undone: false})",
        args.clone(),
    )?;
    let rows = tx.run(
        &format!(
            "MATCH (j:AGRJob {{id: $job}}), (w:AGRReviewWork {{job_id: $job, item: $item, state: 'pending'}}),
                   (m:AGRMedia {{id: $item}})
             SET w.state = 'done', m.reviewed_analysis_task = {ANALYSIS}, m.review_task = $task,
                 j.review_sequence = coalesce(j.review_sequence, 0) + $count,
                 j.analysis_succeeded = coalesce(j.analysis_succeeded, 0) + 1,
                 j.analysis_triples = coalesce(j.analysis_triples, 0) + $count,
                 j.review_checked = coalesce(j.review_checked, 0) + $checked,
                 j.review_kept = coalesce(j.review_kept, 0) + $kept
             RETURN m.id"
        ),
        args,
    )?;
    if rows.is_empty() {
        return Err(Failure::Protocol);
    }
    retire(tx, job, id, "done")?;
    writes::advance_visible(tx)
}
