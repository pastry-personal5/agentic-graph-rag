//! Owner corrections, committed with their evidence and replay receipts.

pub(crate) mod merge;
pub(crate) mod slots;

use crate::{
    Failure, Fault, Writable,
    browse::{Browse, DESCRIPTION, TITLE},
    interrupt, jobs,
    neo4j::Transaction,
    writes,
};
use agr_domain::{
    corrections::{self, Change, Command, Snapshot},
    import::Digest,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Invalid(&'static str),
    Stale,
    Missing,
    Library(Failure),
}

impl From<Failure> for Problem {
    fn from(error: Failure) -> Self {
        Self::Library(error)
    }
}

pub(super) const PLACE: &str = "coalesce(m.owner_place,
    CASE WHEN m.capture_place_revision = m.place_input THEN m.capture_place END)";

impl Browse {
    pub fn correction(&self, media: &str) -> Result<Option<Snapshot>, Failure> {
        self.consistent(|db| {
            let rows = db.query(&format!(
                "MATCH (m:AGRMedia {{id:$media}}) WHERE NOT coalesce(m.historical, false)
                 RETURN m {{media: m.id, revision:coalesce(m.owner_revision, 0),
                     {TITLE}, {DESCRIPTION},
                     capture:coalesce(m.owner_capture, m.local_time,
                         CASE WHEN m.capture_ms IS NOT NULL THEN toString(datetime({{epochMillis:m.capture_ms}})) END),
                     place:{PLACE},
                     claims:COLLECT {{
                         MATCH (m)<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective:true}})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
                         OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
                         RETURN {{id:c.id, predicate:c.predicate, kind:v.kind, value:coalesce(v.owner_name, v.text),
                           subject:coalesce(subject.owner_name, subject.text),
                           owner:c.origin = 'owner', rejected:coalesce(c.rejected, false),
                           restored:c.restores IS NOT NULL,
                           entity:CASE WHEN v.kind <> 'date' THEN v.key END,
                           entity_revision:coalesce(v.owner_revision, 0), shared:coalesce(v.shared, false),
                           links:COUNT {{
                               MATCH (v)<-[:AGR_CLAIM_VALUE|AGR_CLAIM_SUBJECT]-(link:AGRClaim {{effective:true}})
                                 -[:AGR_CLAIM_OF]->(held)
                               WHERE NOT coalesce(link.rejected, false)
                               RETURN DISTINCT held.id
                           }}}} AS claim ORDER BY c.predicate, c.id
                     }}}} AS result",
            ), json!({"media": media}))?;
            rows.first().map(|row| serde_json::from_value(row[0].clone())
                .map_err(|_| Failure::Protocol)).transpose()
        }).map(|result| result.value)
    }
}

impl Writable {
    pub fn correct(&self, command: &Command) -> Result<u64, Problem> {
        if self.library_id != command.library {
            return Err(Failure::WrongLibrary.into());
        }
        validate(command)?;
        let payload = serde_json::to_vec(command).map_err(|_| Failure::Protocol)?;
        let binding = Digest::of(&payload).to_string();
        let key = format!("correction:{}", command.key);
        let params =
            json!({"media":command.media, "key":key, "binding":binding, "now":jobs::now_ms()});
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        if let Some(revision) = receipt(&tx, &params)? {
            return Ok(revision);
        }
        let rows = tx.run(
            "MATCH (m:AGRMedia {id:$media}) WHERE NOT coalesce(m.historical, false)
             RETURN coalesce(m.owner_revision, 0)",
            params.clone(),
        )?;
        let Some(row) = rows.first() else {
            return Err(Problem::Missing);
        };
        if row[0] != command.revision {
            return Err(Problem::Stale);
        }
        let mut exchange_feedback = Vec::new();
        if self.exchanges.is_some() {
            for (index, change) in command.changes.iter().enumerate() {
                let claim = match change {
                    Change::Replace { claim, .. }
                    | Change::Reject { claim }
                    | Change::Rename { claim, .. }
                    | Change::Separate { claim, .. } => claim,
                    _ => continue,
                };
                let rows=tx.run("MATCH (c:AGRClaim {id:$claim})-[:AGR_CLAIM_OF]->(:AGRMedia {id:$media}) WHERE c.attempt IS NOT NULL RETURN c.attempt",json!({"claim":claim,"media":command.media}))?;
                if let Some(attempt) = rows.first().and_then(|row| row[0].as_str()) {
                    exchange_feedback.push((
                        attempt.to_owned(),
                        format!("{key}:{index}"),
                        json!(change),
                    ));
                }
            }
        }
        // Resolve new findings against the event decisions in this same batch.
        let (additions, edits): (Vec<_>, Vec<_>) = command
            .changes
            .iter()
            .enumerate()
            .partition(|(_, change)| matches!(change, Change::Add { .. }));
        for (index, change) in edits.into_iter().chain(additions) {
            let mut args = params.clone();
            args["edit"] = json!(format!("{key}:{index}"));
            apply(&tx, change, args)?;
        }
        crate::web::retire_links(&tx, &[&command.media], None)?;
        writes::advance_visible(&tx)?;
        let rows = tx.run(
            "MATCH (m:AGRMedia {id:$media}), (l:AGRLibrary {key:'library'})
             SET m.owner_revision = coalesce(m.owner_revision, 0) + 1
             CREATE (:AGRReceipt {key:$key, binding:$binding, operation:'correction',
                 media_id:$media, revision:l.revision})
             RETURN l.revision",
            params.clone(),
        )?;
        let revision = rows
            .first()
            .and_then(|row| row[0].as_u64())
            .ok_or(Failure::Protocol)?;
        interrupt(Fault::BeforeCommit)?;
        let committed = if tx
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost))
            .is_err()
        {
            receipt(&store.lock(&self.library_id)?, &params)?
                .ok_or(Problem::Library(Failure::Unavailable))?
        } else {
            revision
        };
        if let Some(sink) = &self.exchanges {
            for (attempt, key, change) in exchange_feedback {
                sink.correction(&self.library_id, &attempt, &key, &change);
            }
        }
        Ok(committed)
    }
}

fn receipt(tx: &Transaction<'_>, args: &Value) -> Result<Option<u64>, Problem> {
    let rows = tx.run(
        "MATCH (r:AGRReceipt {key:$key}), (:AGRMedia {id:$media}) RETURN r.binding, r.revision",
        args.clone(),
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    if row[0] != args["binding"] {
        return Err(Problem::Stale);
    }
    Ok(Some(row[1].as_u64().ok_or(Failure::Protocol)?))
}

fn validate(command: &Command) -> Result<(), Problem> {
    use Change::*;
    if !corrections::text(&command.key, 128, false) || !(1..=64).contains(&command.changes.len()) {
        return Err(Problem::Invalid("changes"));
    }
    let mut touched = std::collections::HashSet::new();
    for change in &command.changes {
        let (field, key, valid) = match change {
            Title(value) => ("title", Some("title"), corrections::text(value, 160, false)),
            Description(value) => (
                "description",
                Some("description"),
                corrections::text(value, 16_000, true),
            ),
            Capture(value) => (
                "capture",
                Some("capture"),
                corrections::capture(value).is_some(),
            ),
            Place(value) => ("place", Some("place"), corrections::text(value, 240, false)),
            Add {
                predicate,
                kind,
                value,
                subject,
            } => (
                "claim",
                None,
                corrections::claim_value(predicate, kind, value)
                    && corrections::subjects(predicate).is_empty() == subject.is_none(),
            ),
            Replace { claim, value } => (
                "claim",
                Some(claim.as_str()),
                corrections::text(value, 120, false),
            ),
            Reject { claim } | Separate { claim, .. } => ("claim", Some(claim.as_str()), true),
            Rename { entity, name, .. } => (
                "entity",
                Some(entity.as_str()),
                corrections::text(name, 120, false),
            ),
        };
        if !valid || key.is_some_and(|key| !touched.insert((field, key))) {
            return Err(Problem::Invalid(field));
        }
    }
    Ok(())
}

fn apply(tx: &Transaction<'_>, change: &Change, mut args: Value) -> Result<(), Problem> {
    use Change::*;
    match change {
        Title(value) => field(tx, "title", "owner_title", value, args),
        Description(value) => field(tx, "description", "owner_description", value, args),
        Place(value) => field(tx, "place", "owner_place", value, args),
        Capture(value) => {
            let (ms, local) = corrections::capture(value).ok_or(Problem::Invalid("capture"))?;
            args["instant"] = json!(ms);
            args["local"] = json!(local);
            field(tx, "capture", "owner_capture", value, args.clone())?;
            tx.run(
                "MATCH (m:AGRMedia {id:$media})
                 SET m.capture_ms = $instant, m.local_time = $local,
                     m.capture_unknown = CASE WHEN $instant IS NULL THEN true END
                 REMOVE m.analyzed_description_id
                 WITH m MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy)
                 SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
                args,
            )?;
            Ok(())
        }
        Add {
            predicate,
            kind,
            value,
            subject,
        } => {
            args["predicate"] = json!(predicate);
            args["kind"] = json!(kind);
            args["value"] = json!(value);
            args["subject"] = json!(subject);
            args["slot"] = args["edit"].clone();
            args["action"] = json!("add");
            create_claim(tx, args)
        }
        Replace { claim, .. }
        | Reject { claim }
        | Rename { claim, .. }
        | Separate { claim, .. } => {
            args["prior"] = json!(claim);
            edit_claim(tx, change, args)
        }
    }
}

fn field(
    tx: &Transaction<'_>,
    kind: &str,
    property: &str,
    value: &str,
    mut args: Value,
) -> Result<(), Problem> {
    args["kind"] = json!(kind);
    args["value"] = json!(value);
    tx.run(&format!(
        "MATCH (m:AGRMedia {{id:$media}})
         CREATE (e:AGROwnerEdit {{id:$edit, media_id:$media, kind:$kind, value:$value, created_ms:$now}})
         CREATE (e)-[:AGR_EDIT_OF]->(m)
         SET m.{property} = $value"
    ), args)?;
    Ok(())
}

fn edit_claim(tx: &Transaction<'_>, change: &Change, mut args: Value) -> Result<(), Problem> {
    let rows = tx.run(
        "MATCH (:AGRMedia {id:$media})<-[:AGR_CLAIM_OF]-(c:AGRClaim {id:$prior, effective:true})
         MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(s:AGRClaimValue)
         RETURN c.predicate, c.slot, v.kind, coalesce(v.owner_name, v.text), v.key, s.key,
             coalesce(v.owner_revision, 0), coalesce(c.rejected, false)",
        args.clone(),
    )?;
    let Some(row) = rows.first() else {
        return Err(Problem::Stale);
    };
    args["predicate"] = row[0].clone();
    args["slot"] = row[1].clone();
    args["kind"] = row[2].clone();
    args["value"] = row[3].clone();
    args["subject"] = row[5].clone();
    let kind = row[2].as_str().ok_or(Failure::Protocol)?;
    match change {
        Change::Replace { value, .. } => {
            if !corrections::claim_value(row[0].as_str().ok_or(Failure::Protocol)?, kind, value) {
                return Err(Problem::Invalid("claim"));
            }
            args["value"] = json!(value);
            args["action"] = json!("replace");
        }
        Change::Reject { .. } => {
            args["entity"] = row[4].clone();
            args["action"] = json!("reject");
        }
        Change::Separate { entity, .. } => {
            if kind == "date" || row[7] == true || row[4] != *entity {
                return Err(Problem::Stale);
            }
            args["action"] = json!("separate");
            create_claim(tx, args.clone())?;
            // The same thing under its own value keeps its place and maker.
            args["entity"] = json!(entity);
            tx.run(
                "MATCH (m:AGRMedia {id:$media})<-[:AGR_CLAIM_OF]-(link:AGRClaim {effective:true})
                       -[old:AGR_CLAIM_SUBJECT]->(from:AGRClaimValue {key:$entity})
                 WHERE link.predicate IN ['located_in', 'made_by'] AND NOT EXISTS {
                     MATCH (m)<-[:AGR_CLAIM_OF]-(shown:AGRClaim {effective:true})-[:AGR_CLAIM_VALUE]->(from)
                     WHERE shown.predicate IN ['depicts', 'taken_at'] AND NOT coalesce(shown.rejected, false)
                 }
                 MATCH (own:AGRClaimValue {key:$edit})
                 DELETE old CREATE (link)-[:AGR_CLAIM_SUBJECT]->(own)",
                args,
            )?;
            return Ok(());
        }
        Change::Rename {
            entity,
            revision,
            name,
            ..
        } => {
            if kind == "date" || row[7] == true || row[4] != *entity || row[6] != *revision {
                return Err(Problem::Stale);
            }
            args["entity"] = json!(entity);
            args["value"] = json!(name);
            tx.run(
                "MATCH (m:AGRMedia {id:$media}), (v:AGRClaimValue {key:$entity})
                 CREATE (e:AGROwnerEdit {id:$edit, media_id:$media, kind:'rename', value:$value,
                     created_ms:$now, entity_revision:coalesce(v.owner_revision,0) + 1})
                 CREATE (e)-[:AGR_EDIT_OF]->(m), (e)-[:AGR_RENAMES]->(v)
                 SET v.owner_name = $value, v.label = normalize(toLower($value)),
                     v.owner_revision = coalesce(v.owner_revision, 0) + 1",
                args,
            )?;
            return Ok(());
        }
        _ => return Err(Problem::Invalid("claim")),
    }
    create_claim(tx, args)
}

pub(crate) fn create_claim(tx: &Transaction<'_>, mut args: Value) -> Result<(), Problem> {
    for parameter in [
        "prior",
        "entity",
        "subject",
        "provisional",
        "rejected",
        "restores",
    ] {
        if args.get(parameter).is_none() {
            args[parameter] = Value::Null;
        }
    }
    args["end"] = json!(args["value"].as_str().ok_or(Failure::Protocol)?.len());
    args["about"] = json!(corrections::subjects(
        args["predicate"].as_str().ok_or(Failure::Protocol)?
    ));
    let rows = tx.run(
        "MATCH (m:AGRMedia {id:$media})
         OPTIONAL MATCH (previous:AGRClaim {id:$prior})-[:AGR_CLAIM_OF]->(m)
         OPTIONAL MATCH (subject:AGRClaimValue {key:$subject})
         WHERE $prior IS NOT NULL OR EXISTS {
             MATCH (m)<-[:AGR_CLAIM_OF]-(shown:AGRClaim {effective:true})-[:AGR_CLAIM_VALUE]->(subject)
             WHERE [shown.predicate, subject.kind] IN $about AND NOT coalesce(shown.rejected,false)
         }
         WITH m, previous, subject WHERE $subject IS NULL OR subject IS NOT NULL
         MERGE (v:AGRClaimValue {key:coalesce($entity, $edit)})
         ON CREATE SET v.kind = $kind, v.text = $value, v.label = normalize(toLower($value)), v.shared = false
         CREATE (e:AGROwnerEdit {id:$edit, media_id:$media, kind:$action, value:$value, created_ms:$now})
         CREATE (c:AGRClaim {id:$edit, media_id:$media, predicate:$predicate, slot:$slot,
             origin:'owner', effective:true, provisional:coalesce($provisional, false),
             rejected:coalesce($rejected, $action = 'reject'), restores:$restores,
             separated:($action = 'separate' OR coalesce(previous.separated,false)),
             created_ms:$now})
         CREATE (e)-[:AGR_EDIT_OF]->(m), (c)-[:AGR_CLAIM_OF]->(m), (c)-[:AGR_CLAIM_VALUE]->(v),
                (c)-[:AGR_CITES {version:$edit, field:'owner', start:0, end:$end, quote:$value}]->(m)
         FOREACH (_ IN CASE WHEN previous IS NULL THEN [] ELSE [1] END |
             SET previous.effective = false
             CREATE (c)-[:AGR_SUPERSEDES]->(previous))
         FOREACH (_ IN CASE WHEN subject IS NULL THEN [] ELSE [1] END |
             CREATE (c)-[:AGR_CLAIM_SUBJECT]->(subject))
         RETURN c.id",
        args.clone(),
    )?;
    if rows.is_empty() {
        return Err(Problem::Invalid("claim"));
    }
    if !args["prior"].is_null() {
        tx.run(
            "MATCH (source:AGRMedia {id:$media})<-[cite:AGR_CITES {version:$prior, field:'candidate'}]-
                   (claim:AGRClaim {origin:'ai', effective:true})-[:AGR_CLAIM_OF]->(other:AGRMedia)
             SET claim.effective = false REMOVE other.analyzed_description_id",
            args.clone(),
        )?;
        carry_alternatives(tx, json!([[args["prior"], args["edit"]]]))?;
    }
    Ok(())
}

/// Keep saved alternatives reachable when a new decision takes over a slot.
pub(crate) fn carry_alternatives(tx: &Transaction<'_>, versions: Value) -> Result<(), Failure> {
    tx.run(
        "UNWIND $versions AS pair
         MATCH (:AGRClaim {id:pair[0]})<-[link:AGR_COMPETES_WITH|AGR_UNRESOLVED_WITH]-(candidate:AGRClaim)
         MATCH (current:AGRClaim {id:pair[1]})-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
         MATCH (candidate)-[:AGR_CLAIM_VALUE]->(other:AGRClaimValue)
         FOREACH (_ IN CASE WHEN type(link) = 'AGR_UNRESOLVED_WITH' THEN [1] ELSE [] END |
             MERGE (candidate)-[:AGR_UNRESOLVED_WITH]->(current))
         FOREACH (_ IN CASE WHEN type(link) = 'AGR_COMPETES_WITH' AND
             (coalesce(current.rejected,false) OR v.kind <> other.kind OR
              (v.key <> other.key AND (coalesce(current.separated,false) OR
               toLower(coalesce(v.owner_name,v.text)) <> toLower(other.text)))) THEN [1] ELSE [] END |
             MERGE (candidate)-[:AGR_COMPETES_WITH]->(current))",
        json!({"versions":versions}),
    )?;
    Ok(())
}

pub(super) fn purge(tx: &Transaction<'_>, media: &str) -> Result<(), Failure> {
    let args = json!({"media":media});
    tx.run(
        "MATCH (r:AGRCorrectionMerge) WHERE r.source = $media OR r.target = $media OR $media IN r.media DELETE r",
        args.clone(),
    )?;
    tx.run(
        "MATCH (e:AGROwnerEdit {media_id:$media})-[:AGR_RENAMES]->(entity)
         WITH DISTINCT entity
         OPTIONAL MATCH (previous:AGROwnerEdit)-[:AGR_RENAMES]->(entity)
         WHERE previous.media_id <> $media
         WITH entity, previous ORDER BY previous.entity_revision DESC, previous.created_ms DESC, previous.id DESC
         WITH entity, head(collect(previous.value)) AS name
         SET entity.owner_name = name, entity.label = normalize(toLower(coalesce(name, entity.text))),
             entity.owner_revision = coalesce(entity.owner_revision, 0) + 1",
        args.clone(),
    )?;
    tx.run(
        "MATCH (e:AGROwnerEdit {media_id:$media}) DETACH DELETE e",
        args.clone(),
    )?;
    tx.run(
        "MATCH (r:AGRReceipt {operation:'correction', media_id:$media}) DELETE r",
        args,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
