//! Saved web lookups, the findings that claims cite, and claims that depend on
//! a subject.

use crate::{Failure, Writable, neo4j::Transaction};
use agr_domain::{
    evidence::web::fold,
    import::Digest,
    web::{Cited, Page, Search, Source},
};
use serde_json::{Value, json};

/// Raise it when the request to a service changes, so answers are fetched again.
const REQUEST_VERSION: u64 = 1;
const DAY_MS: u64 = 86_400_000;
const FOUND_MS: u64 = 180 * DAY_MS;
const EMPTY_MS: u64 = 30 * DAY_MS;

fn query(source: Source, search: &Search) -> String {
    let query = fold(&search.query(source));
    query.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn key(source: Source, search: &Search) -> String {
    let input = json!([source.id(), REQUEST_VERSION, query(source, search)]);
    Digest::of(input.to_string().as_bytes()).to_string()
}

fn strings(value: &Value) -> Vec<String> {
    let values = value.as_array().into_iter().flatten();
    values.filter_map(Value::as_str).map(Into::into).collect()
}

/// What [`cited`] reads: the passages and notes of claim `c`.
pub(super) const CITED: &str = "MATCH (c)-[link:AGR_CITES_WEB|AGR_WEB_NOTE]->(w:AGRWebFinding)
    RETURN w {.service, .title, .address, .excerpt, quote: link.quote, date: w.retrieved_ms,
        note: type(link) = 'AGR_WEB_NOTE'} AS cited ORDER BY type(link), w.key";

pub(super) fn cited(value: &Value) -> Result<Vec<Cited>, Failure> {
    serde_json::from_value(value.clone()).map_err(|_| Failure::Protocol)
}

/// The pages and notes of claim `c`, as [`copy`] writes them for its next version.
pub(super) const PAGES: &str = "web: COLLECT {
        MATCH (c)-[e:AGR_CITES_WEB]->(w:AGRWebFinding) WITH e, w ORDER BY w.key, e.start
        RETURN {key: w.key, title: w.title, excerpt: w.excerpt, start: e.start, end: e.end, quote: e.quote}
    }, notes: COLLECT {
        MATCH (c)-[e:AGR_WEB_NOTE]->(w:AGRWebFinding) WITH e, w ORDER BY w.key, e.start
        RETURN {key: w.key, start: e.start, end: e.end, quote: e.quote}
    }";

pub(super) fn copy(tx: &Transaction<'_>, versions: &[Value]) -> Result<(), Failure> {
    for (field, link) in [("web", "AGR_CITES_WEB"), ("notes", "AGR_WEB_NOTE")] {
        tx.run(
            &format!(
                "UNWIND $versions AS f MATCH (c:AGRClaim {{id: f.id}})
                 UNWIND f.{field} AS e MATCH (w:AGRWebFinding {{key: e.key}})
                 CREATE (c)-[:{link} {{start: e.start, end: e.end, quote: e.quote}}]->(w)"
            ),
            json!({"versions": versions}),
        )?;
    }
    Ok(())
}

/// The findings of a saved answer, which `item` now uses. Tavily goes first. An
/// empty Wikipedia answer counts only while `tavily` can't be asked.
pub(super) fn reuse(
    tx: &Transaction<'_>,
    item: &str,
    search: &Search,
    tavily: bool,
    now: u64,
) -> Result<Option<Vec<String>>, Failure> {
    let rows = tx.run(
        "UNWIND [[0, $tavily], [1, $wikipedia]] AS choice
         MATCH (l:AGRWebLookup {key: choice[1]})
         WHERE l.expires_ms > $now AND (choice[0] = 0 OR l.found OR NOT $usable)
         WITH l ORDER BY choice[0] LIMIT 1
         MATCH (m:AGRMedia {id: $item})
         MERGE (m)-[:AGR_LOOKED_UP]->(l)
         RETURN COLLECT { MATCH (l)-[r:AGR_WEB_RESULT]->(f:AGRWebFinding) RETURN f.key ORDER BY r.position }",
        json!({"tavily": key(Source::Tavily, search), "wikipedia": key(Source::Wikipedia, search),
            "now": now, "usable": tavily, "item": item}),
    )?;
    Ok(rows.first().map(|row| strings(&row[0])))
}

/// Record that Tavily may have been asked and charged for a search, so this job
/// never sends it again, for any item.
pub(super) fn doubt(tx: &Transaction<'_>, job: &str, search: &Search) -> Result<(), Failure> {
    tx.run(
        "MATCH (j:AGRJob {id: $job})
         SET j.web_doubtful = [k IN coalesce(j.web_doubtful, []) WHERE k <> $key] + $key",
        json!({"job": job, "key": key(Source::Tavily, search)}),
    )
    .map(drop)
}

pub(super) fn doubtful(tx: &Transaction<'_>, job: &str, search: &Search) -> Result<bool, Failure> {
    let rows = tx.run(
        "MATCH (j:AGRJob {id: $job}) RETURN $key IN coalesce(j.web_doubtful, [])",
        json!({"job": job, "key": key(Source::Tavily, search)}),
    )?;
    Ok(rows.first().is_some_and(|row| row[0] == true))
}

/// Save an answer for `item`, in place of an expired one. Returns its findings.
pub(super) fn save(
    tx: &Transaction<'_>,
    item: &str,
    source: Source,
    search: &Search,
    pages: &[Page],
    now: u64,
) -> Result<Vec<String>, Failure> {
    let key = key(source, search);
    let old = tx.run(
        "MATCH (:AGRWebLookup {key: $key})-[r:AGR_WEB_RESULT]->(f:AGRWebFinding)
         DELETE r RETURN collect(f.key)",
        json!({"key": key}),
    )?;
    drop_unused(
        tx,
        &old.first().map(|row| strings(&row[0])).unwrap_or_default(),
    )?;
    let findings: Vec<_> = (0..pages.len())
        .map(|i| Digest::of(json!([key, now, i]).to_string().as_bytes()).to_string())
        .collect();
    let results: Vec<_> = pages
        .iter()
        .zip(&findings)
        .map(|(page, key)| {
            json!({"key": key, "title": page.title, "address": page.address, "excerpt": page.excerpt,
                "bytes": page.title.len() + page.address.len() + page.excerpt.len()})
        })
        .collect();
    tx.run(
        "MATCH (m:AGRMedia {id: $item})
         MERGE (l:AGRWebLookup {key: $key})
         SET l.service = $service, l.version = $version, l.found = size($results) > 0,
             l.retrieved_ms = $now, l.expires_ms = $now + $life
         MERGE (m)-[:AGR_LOOKED_UP]->(l)
         WITH l UNWIND range(0, size($results) - 1) AS i
         WITH l, i, $results[i] AS page
         CREATE (l)-[:AGR_WEB_RESULT {position: i}]->(:AGRWebFinding {key: page.key, title: page.title,
             address: page.address, excerpt: page.excerpt, bytes: page.bytes, service: $service, retrieved_ms: $now})",
        json!({"item": item, "key": key, "service": source.id(), "version": REQUEST_VERSION,
            "results": results, "now": now,
            "life": if pages.is_empty() { EMPTY_MS } else { FOUND_MS }}),
    )?;
    Ok(findings)
}

/// Saved findings in the order of `keys`, without any that are gone.
pub(super) fn pages(tx: &Transaction<'_>, keys: &[String]) -> Result<Vec<(String, Page)>, Failure> {
    let rows = tx.run(
        "UNWIND range(0, size($keys) - 1) AS i MATCH (f:AGRWebFinding {key: $keys[i]})
         RETURN f.key, f.title, f.address, f.excerpt ORDER BY i",
        json!({"keys": keys}),
    )?;
    rows.iter()
        .map(|row| {
            let text = |i: usize| row[i].as_str().map(str::to_owned).ok_or(Failure::Protocol);
            let page = Page {
                title: text(1)?,
                address: text(2)?,
                excerpt: text(3)?,
            };
            Ok((text(0)?, page))
        })
        .collect()
}

/// Delete up to `batch` expired lookups. Returns how many.
pub(super) fn sweep(tx: &Transaction<'_>, now: u64, batch: u64) -> Result<u64, Failure> {
    delete_lookups(
        tx,
        "MATCH (l:AGRWebLookup) WHERE l.expires_ms <= $now WITH l LIMIT $batch",
        json!({"now": now, "batch": batch}),
    )
}

/// The saved states of items that Analyze hasn't finished.
const UNFINISHED: &str = "MATCH (t:AGRTask) WHERE t.analysis_feedback CONTAINS '\"step\":'
    RETURN t.analysis_feedback";

/// The findings that those items still need to read.
fn held(rows: &[Vec<Value>]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| serde_json::from_str::<Value>(row[0].as_str()?).ok())
        .flat_map(|state| strings(&state["findings"]))
        .collect()
}

impl Writable {
    /// Where saved lookups are, how many there are, how many an unfinished job
    /// holds, and the bytes of their text.
    pub fn web_cache(&self) -> Result<Value, Failure> {
        let store = self.store();
        let held = held(&store.select(UNFINISHED, json!({}))?);
        let rows = store.select(
            "MATCH (l:AGRWebLookup) OPTIONAL MATCH (l)-[:AGR_WEB_RESULT]->(f:AGRWebFinding)
             WITH l, collect(f.key) AS keys,
                 sum(coalesce(f.bytes, size(f.title) + size(f.address) + size(f.excerpt))) AS bytes
             RETURN count(l), sum(size(l.key) + bytes),
                 sum(CASE WHEN any(key IN keys WHERE key IN $held) THEN 1 ELSE 0 END)",
            json!({"held": held}),
        )?;
        let row = rows.first().ok_or(Failure::Protocol)?;
        Ok(
            json!({"location": self.database_folder().to_string_lossy(), "searches": row[0],
            "bytes": row[1], "held": row[2]}),
        )
    }

    /// Delete the saved lookups, except those that an unfinished job holds. A
    /// finding that a claim cites stays. `progress` hears how many are gone.
    pub fn clear_web_cache(&self, progress: impl Fn(u64)) -> Result<Value, Failure> {
        const BATCH: u64 = 500;
        let mut cleared = 0;
        loop {
            let store = self.store();
            let tx = store.lock(&self.library_id)?;
            let held = held(&tx.run(UNFINISHED, json!({}))?);
            let deleted = delete_lookups(
                &tx,
                "MATCH (l:AGRWebLookup) WHERE NOT EXISTS {
                     MATCH (l)-[:AGR_WEB_RESULT]->(f:AGRWebFinding) WHERE f.key IN $held
                 } WITH l LIMIT $batch",
                json!({"held": held, "batch": BATCH}),
            )?;
            tx.commit()?;
            cleared += deleted;
            progress(cleared);
            if deleted < BATCH {
                return self.web_cache();
            }
        }
    }
}

/// Drop what only this item looked up. Its claims may still cite a finding.
pub(super) fn forget(tx: &Transaction<'_>, media: &str) -> Result<(), Failure> {
    delete_lookups(
        tx,
        "MATCH (:AGRMedia {id: $media})-[used:AGR_LOOKED_UP]->(l:AGRWebLookup) DELETE used
         WITH DISTINCT l WHERE NOT EXISTS { MATCH (:AGRMedia)-[:AGR_LOOKED_UP]->(l) }",
        json!({"media": media}),
    )
    .map(drop)
}

/// Hand the saved lookups of a merged item to the one that stays.
pub(super) fn transfer(tx: &Transaction<'_>, from: &str, keep: &str) -> Result<(), Failure> {
    tx.run(
        "MATCH (:AGRMedia {id: $from})-[:AGR_LOOKED_UP]->(l:AGRWebLookup), (keep:AGRMedia {id: $keep})
         MERGE (keep)-[:AGR_LOOKED_UP]->(l)",
        json!({"from": from, "keep": keep}),
    )
    .map(drop)
}

fn delete_lookups(tx: &Transaction<'_>, matched: &str, args: Value) -> Result<u64, Failure> {
    let rows = tx.run(
        &format!(
            "{matched}
             OPTIONAL MATCH (l)-[:AGR_WEB_RESULT]->(f:AGRWebFinding)
             WITH l, collect(f.key) AS findings
             DETACH DELETE l RETURN findings"
        ),
        args,
    )?;
    let findings: Vec<_> = rows.iter().flat_map(|row| strings(&row[0])).collect();
    drop_unused(tx, &findings)?;
    Ok(rows.len() as u64)
}

fn drop_unused(tx: &Transaction<'_>, findings: &[String]) -> Result<(), Failure> {
    if findings.is_empty() {
        return Ok(());
    }
    tx.run(
        "UNWIND $keys AS key MATCH (f:AGRWebFinding {key: key})
         WHERE NOT EXISTS { MATCH ()-[:AGR_WEB_RESULT|AGR_CITES_WEB|AGR_WEB_NOTE]->(f) } DELETE f",
        json!({"keys": findings}),
    )
    .map(drop)
}

/// Retire the place and maker links of subjects that these items no longer show.
/// The owner's own links stay. A review is named, so that undoing it can bring
/// its links back.
pub(super) fn retire_links(
    tx: &Transaction<'_>,
    media: &[&str],
    review: Option<&str>,
) -> Result<(), Failure> {
    tx.run(
        "UNWIND $media AS id
         MATCH (m:AGRMedia {id: id})<-[:AGR_CLAIM_OF]-(link:AGRClaim {effective: true})
               -[:AGR_CLAIM_SUBJECT]->(subject:AGRClaimValue)
         WHERE link.predicate IN ['located_in', 'made_by'] AND link.origin <> 'owner'
           AND NOT coalesce(link.rejected, false) AND NOT EXISTS {
             MATCH (m)<-[:AGR_CLAIM_OF]-(shown:AGRClaim {effective: true})-[:AGR_CLAIM_VALUE]->(subject)
             WHERE shown.predicate IN ['depicts', 'taken_at'] AND NOT coalesce(shown.rejected, false)
         }
         SET link.effective = false, link.retired_by = $review",
        json!({"media": media, "review": review}),
    )
    .map(drop)
}

/// Bring back the links that a review retired, for subjects that an undo of
/// `change` shows again and evidence that still holds.
pub(super) fn restore_links(tx: &Transaction<'_>, change: &str) -> Result<(), Failure> {
    tx.run(
        "MATCH (x:AGRReviewChange {id: $change})
         MATCH (:AGRMedia {id: x.item})<-[:AGR_CLAIM_OF]-(link:AGRClaim {effective: false, retired_by: x.job_id})
               -[:AGR_CLAIM_SUBJECT]->(:AGRClaimValue)<-[:AGR_CLAIM_VALUE]-(shown:AGRClaim {effective: true, media_id: x.item})
         WHERE shown.predicate IN ['depicts', 'taken_at'] AND NOT coalesce(shown.rejected, false)
           AND NOT EXISTS {
             MATCH (link)-[cite:AGR_CITES]->(source:AGRMedia)
             WHERE cite.field = 'nearby_description'
               AND cite.version <> coalesce(source.current_description_id, '')
         }
         SET link.effective = true REMOVE link.retired_by",
        json!({"change": change}),
    )
    .map(drop)
}

#[cfg(test)]
#[path = "web_tests.rs"]
mod tests;
