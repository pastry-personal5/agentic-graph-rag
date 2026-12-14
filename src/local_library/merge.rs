//! The version 5 upgrade, which keeps one record for each file and one copy
//! for each account that holds it. Every part is safe to repeat.

use super::{Failure, Fault, interrupt, neo4j::Store};
use agentic_graph_rag_core::import::Summary;
use serde_json::{Map, Value, json};

const BATCH: usize = 512;
/// Digests merged in one transaction.
const DIGESTS: usize = 200;

pub(super) fn merge_duplicates(store: &Store<'_>, id: &str, from: u64) -> Result<(), Failure> {
    each_media(
        store,
        id,
        from,
        "FOREACH (account IN CASE WHEN m.account_id IS NULL THEN [] ELSE [m.account_id] END |
             MERGE (c:AGRCopy {key: m.id + ':' + account})
             SET c.media_id = m.id, c.account_id = account,
                 c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown
             MERGE (c)-[:AGR_COPY_OF]->(m))",
    )?;
    interrupt(Fault::CopiesCreated)?;
    loop {
        let digests = store.select(
            "MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL
             WITH m.digest AS digest, count(*) AS records WHERE records > 1
             RETURN digest LIMIT $limit",
            json!({ "limit": DIGESTS }),
        )?;
        if digests.is_empty() {
            break;
        }
        merge(store, id, from, &digests.concat())?;
        interrupt(Fault::DuplicatesMerged)?;
    }
    let broken = store.select(
        "RETURN COUNT { MATCH (m:AGRMedia) WHERE (m)<-[:AGR_SOURCE_OF]-() AND NOT (m)<-[:AGR_COPY_OF]-() }
             + COUNT { MATCH (s:AGRSource) WHERE NOT (s)-[:AGR_SOURCE_OF]->(:AGRMedia) }",
        json!({}),
    )?;
    if broken != [[json!(0)]] {
        return Err(Failure::Protocol);
    }
    each_media(store, id, from, "REMOVE m.account_id")
}

/// Run `update` for every item `m`, one bounded transaction at a time.
fn each_media(store: &Store<'_>, id: &str, from: u64, update: &str) -> Result<(), Failure> {
    let mut after = String::new();
    loop {
        let rows = store.select(
            &format!(
                "MATCH (:AGRLibrary {{key: 'library', id: $id, schema: $from}})
                 CALL () {{
                     MATCH (m:AGRMedia) USING RANGE INDEX SEEK m:AGRMedia(id)
                     WHERE m.id > $after
                     WITH m ORDER BY m.id LIMIT $limit
                     {update}
                     RETURN max(m.id) AS last, count(*) AS visited
                 }}
                 RETURN last, visited"
            ),
            json!({"id": id, "from": from, "after": after, "limit": BATCH}),
        )?;
        let [row] = rows.as_slice() else {
            return Err(Failure::WrongLibrary);
        };
        if row[1].as_u64().ok_or(Failure::Protocol)? < BATCH as u64 {
            return Ok(());
        }
        after = row[0].as_str().ok_or(Failure::Protocol)?.to_owned();
    }
}

/// Keep the lowest ID of each digest and move everything else onto it.
fn merge(store: &Store<'_>, id: &str, from: u64, digests: &[Value]) -> Result<(), Failure> {
    let transaction = store.lock_version(id, from)?;
    let rows = transaction.run(
        "UNWIND $digests AS digest MATCH (m:AGRMedia {digest: digest})
         WITH m ORDER BY digest, m.id
         RETURN m {.id, .digest, .summary, has_thumbnail: m.thumbnail IS NOT NULL}",
        json!({ "digests": digests }),
    )?;
    let summary = |item: &Value| {
        item["summary"]
            .as_str()
            .and_then(Summary::from_json)
            .ok_or(Failure::Protocol)
    };
    let (mut kept, mut moves) = (vec![], vec![]);
    for group in rows.chunk_by(|a, b| a[0]["digest"] == b[0]["digest"]) {
        let first = &group[0][0];
        let mut evidence = summary(first)?;
        let mut winners = [&first["id"]; 4];
        let mut thumbnail = first["has_thumbnail"]
            .as_bool()
            .ok_or(Failure::Protocol)?
            .then_some(&first["id"]);
        for row in &group[1..] {
            let other = &row[0];
            let won = evidence.merge(&summary(other)?);
            for (winner, _) in winners.iter_mut().zip(won).filter(|(_, won)| *won) {
                *winner = &other["id"];
            }
            if thumbnail.is_none() && other["has_thumbnail"].as_bool().ok_or(Failure::Protocol)? {
                thumbnail = Some(&other["id"]);
            }
            moves.push(json!({ "old": other["id"], "keep": first["id"] }));
        }
        let [capture, local, place, caption] = winners;
        kept.push(json!({"id": first["id"], "summary": evidence.to_json(), "capture": capture,
            "local": local, "place": place, "caption": caption, "thumbnail": thumbnail.unwrap_or(&first["id"])}));
    }
    let targets: Map<String, Value> = moves
        .iter()
        .filter_map(|row| Some((row["old"].as_str()?.to_owned(), row["keep"].clone())))
        .collect();
    let rows = json!({ "kept": kept, "moves": moves, "targets": targets });
    for statement in [
        "UNWIND $kept AS row
         MATCH (m:AGRMedia {id: row.id}), (capture:AGRMedia {id: row.capture}),
               (local:AGRMedia {id: row.local}), (place:AGRMedia {id: row.place}),
               (caption:AGRMedia {id: row.caption}), (thumbnail:AGRMedia {id: row.thumbnail})
         SET m.summary = row.summary, m.capture_ms = capture.capture_ms,
             m.capture_unknown = CASE WHEN capture.capture_ms IS NULL THEN true END,
             m.local_time = local.local_time, m.latitude = place.latitude,
             m.longitude = place.longitude, m.altitude = place.altitude,
             m.caption = caption.caption, m.thumbnail = thumbnail.thumbnail,
             m.thumbnail_bytes = thumbnail.thumbnail_bytes, m.thumbnail_recipe = thumbnail.thumbnail_recipe,
             m.thumbnail_frame_ms = thumbnail.thumbnail_frame_ms",
        "UNWIND $moves AS row
         MATCH (keep:AGRMedia {id: row.keep})
         MATCH (:AGRMedia {id: row.old})<-[link:AGR_SOURCE_OF]-(s:AGRSource)
         CREATE (s)-[:AGR_SOURCE_OF]->(keep)
         DELETE link",
        // A thumbnail repair is keyed by its item, so each item keeps one.
        "UNWIND $moves AS row
         MATCH (stale:AGRIssue {key: 'thumbnail:' + row.old})
         WITH row.keep AS keep, collect(stale) AS stale
         MERGE (i:AGRIssue {key: 'thumbnail:' + keep})
         SET i.media_id = keep, i.code = stale[0].code
         FOREACH (old IN stale | DELETE old)",
        "UNWIND $kept AS row
         MATCH (i:AGRIssue {key: 'thumbnail:' + row.id})
         MATCH (m:AGRMedia {id: row.id})
         SET i.resolved = m.thumbnail IS NOT NULL",
        "MATCH (i:AGRIssue) WHERE i.media_id IN keys($targets)
         SET i.media_id = $targets[i.media_id]",
        "UNWIND $moves AS row
         MATCH (keep:AGRMedia {id: row.keep})
         MATCH (:AGRMedia {id: row.old})<-[:AGR_COPY_OF]-(old:AGRCopy)
         WITH keep, old, old.account_id AS account
         MERGE (c:AGRCopy {key: keep.id + ':' + account})
         SET c.media_id = keep.id, c.account_id = account
         MERGE (c)-[:AGR_COPY_OF]->(keep)
         DETACH DELETE old",
        "UNWIND $kept AS row
         MATCH (m:AGRMedia {id: row.id})<-[:AGR_COPY_OF]-(c:AGRCopy)
         SET c.capture_ms = m.capture_ms, c.capture_unknown = m.capture_unknown",
        // This fails if anything still refers to the record.
        "UNWIND $moves AS row MATCH (m:AGRMedia {id: row.old}) DELETE m",
    ] {
        transaction.run(statement, rows.clone())?;
    }
    transaction.commit()
}
