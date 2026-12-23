//! Finds copies that the owner could have moved between accounts. No match is
//! stored: a review reads its items once and matches them a slice at a time.

use super::{
    Failure,
    browse::{Browse, read_row, row_fields},
    similarity::current_embedding,
};
use agr_domain::{
    browse::{Position, Row},
    transfers::{Evidence, Facts, Held, Pair, Pool, View},
    viewer::Kind,
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

mod decisions;

pub use decisions::Between;
pub(super) use decisions::{forget, merge, settle};

/// Page sizes that keep one answer below the transport's 1 MiB limit.
const ITEMS: usize = 12_000;
const COPIES: usize = 1_500;

/// The items that a finished import or update brought to its account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub account: String,
    pub fingerprint: Option<String>,
    /// Imported accounts that could hold the other side.
    pub others: u64,
    /// When the export or the update first reached the library.
    pub since_ms: Option<u64>,
}

/// One item and its undecided matches in other accounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub item: Held,
    /// The account that a move took the item to.
    pub moved_to: Option<String>,
    pub matches: Vec<Found>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub other: Held,
    pub moved_to: Option<String>,
    pub evidence: Evidence,
    pub clear: bool,
    /// What a decision about this pair confirms.
    pub pair: Pair,
}

/// What to look copies up by.
#[derive(Default)]
struct Lookup {
    media: BTreeSet<String>,
    minutes: BTreeSet<i64>,
    utc: BTreeSet<String>,
    local: BTreeSet<String>,
}

impl Lookup {
    fn is_empty(&self) -> bool {
        self.media.is_empty()
            && self.minutes.is_empty()
            && self.utc.is_empty()
            && self.local.is_empty()
    }

    /// Everything that a match of `held` could share with it, except what was
    /// already looked up.
    fn add(&mut self, held: &Held, seen: &mut Self) {
        fn put<T: Ord + Clone>(value: T, new: &mut BTreeSet<T>, seen: &mut BTreeSet<T>) {
            if seen.insert(value.clone()) {
                new.insert(value);
            }
        }
        put(held.media.clone(), &mut self.media, &mut seen.media);
        for minute in held.minutes() {
            put(minute, &mut self.minutes, &mut seen.minutes);
        }
        for keys in held.facts.iter().map(|facts| facts.keys) {
            if let Some(key) = keys.utc {
                put(key.to_string(), &mut self.utc, &mut seen.utc);
            }
            if let Some(key) = keys.local {
                put(key.to_string(), &mut self.local, &mut seen.local);
            }
        }
    }
}

/// One page of the copies that share a record, minute or key with a lookup.
/// Each source gives one set of facts, and equal sets collapse.
// The hints matter right after a large import, when the review usually opens:
// the planner's statistics are still those of the smaller library, and it would
// scan a whole index for each value.
// shortcut: a lookup reads whole minutes, so a slice slows down once one minute
// holds tens of thousands of copies. Cap the minute if a library needs it.
fn statement() -> String {
    let seen = |origin, value| {
        format!(
            "head([(s)<-[:AGR_OBSERVED_IN]-(o:AGRObservation {{origin: '{origin}'}}) WHERE o.{value} IS NOT NULL | o.{value}])"
        )
    };
    format!(
        "CALL () {{
            UNWIND $media AS id MATCH (held:AGRMedia {{id: id}})<-[:AGR_COPY_OF]-(c:AGRCopy)
            USING INDEX SEEK held:AGRMedia(id)
            RETURN c
            UNION
            UNWIND $accounts AS account UNWIND $minutes AS at
            MATCH (c:AGRCopy)
            USING INDEX SEEK c:AGRCopy(account_id, capture_ms, media_id)
            WHERE c.account_id = account AND c.capture_ms >= at AND c.capture_ms < at + 60000
                AND c.media_id IS NOT NULL // The index needs a test of each property.
            RETURN c
            UNION
            UNWIND $utc AS key MATCH (s:AGRSource {{match_utc: key}})-[:AGR_SOURCE_OF]->(:AGRMedia)<-[:AGR_COPY_OF]-(c:AGRCopy)
            USING INDEX SEEK s:AGRSource(match_utc)
            WHERE c.account_id = s.account_id RETURN c
            UNION
            UNWIND $local AS key MATCH (s:AGRSource {{match_local: key}})-[:AGR_SOURCE_OF]->(:AGRMedia)<-[:AGR_COPY_OF]-(c:AGRCopy)
            USING INDEX SEEK s:AGRSource(match_local)
            WHERE c.account_id = s.account_id RETURN c
        }}
        WITH c WHERE $after IS NULL OR c.key > $after
        ORDER BY c.key LIMIT $limit
        MATCH (c)-[:AGR_COPY_OF]->(m:AGRMedia)
        RETURN [c.key, m.id, c.account_id, m.kind, c.capture_ms, m.digest, m.rendition_digest,
            m.duration_ms, coalesce(c.historical, false), coalesce(m.owner_revision, 0) > 0,
            COLLECT {{
                MATCH (m)<-[:AGR_SOURCE_OF]-(s:AGRSource) WHERE s.account_id = c.account_id
                RETURN DISTINCT CASE WHEN s.kind = 'viewer' THEN
                    head([(s)<-[:AGR_OBSERVED_IN]-(o:AGRObservation) WHERE o.key = s.viewer_observation |
                        [true, o.filename, o.width, o.height, coalesce(o.instant_ms,
                            head([(s)<-[:AGR_OBSERVED_IN]-(timed:AGRObservation) WHERE timed.key = s.viewer_instant | timed.instant_ms])),
                         o.local_time]])
                    ELSE [false, s.title, m.width, m.height, coalesce({}, {}), {}] END AS facts LIMIT 8
            }}] AS result ORDER BY result[0]",
        seen("sidecar", "instant_ms"),
        seen("embedded", "instant_ms"),
        seen("embedded", "local_time"),
    )
}

fn items_statement(job: &Job, after: Option<&Position>, limit: usize) -> (String, Value) {
    let source = if job.fingerprint.is_some() {
        "MATCH (s:AGRSource {account_id: $account, fingerprint: $fingerprint})-[:AGR_SOURCE_OF]->(m:AGRMedia)
         USING INDEX SEEK s:AGRSource(account_id, fingerprint)"
    } else {
        "MATCH (r:AGRReceipt {job_id: $job}) WHERE r.step IS NOT NULL AND r.occurrence IS NOT NULL
         MATCH (s:AGRSource {key: r.occurrence, account_id: $account})-[:AGR_SOURCE_OF]->(m:AGRMedia)"
    };
    (
        format!(
            "{source} WITH DISTINCT m WHERE $after IS NULL
                 OR ($instant IS NULL AND m.capture_ms IS NULL AND m.id < $after)
                 OR ($instant IS NOT NULL AND (m.capture_ms IS NULL OR m.capture_ms < $instant
                     OR (m.capture_ms = $instant AND m.id < $after)))
             WITH m ORDER BY m.capture_ms IS NULL, m.capture_ms DESC, m.id DESC LIMIT $limit
             WITH collect(m) AS page
             RETURN [[m IN page | m.id], last(page).capture_ms] AS result"
        ),
        json!({
            "job": job.id, "account": job.account, "fingerprint": job.fingerprint,
            "after": after.map(|key| &key.id), "instant": after.and_then(|key| key.instant_ms),
            "limit": limit,
        }),
    )
}

impl Browse {
    /// Returns nothing until the job has finished.
    pub fn transfer_job(&self, id: &str) -> Result<Option<Job>, Failure> {
        let rows = self.query(
            "CALL () {
                 MATCH (i:AGRImport {request_id: $job, state: 'finished'})
                 RETURN i.account_id AS account, i.fingerprint AS fingerprint, COLLECT {
                     MATCH (same:AGRImport {account_id: i.account_id, fingerprint: i.fingerprint})
                     MATCH (j:AGRJob {id: same.request_id}) RETURN j.created_ms ORDER BY j.created_ms LIMIT 1
                 }[0] AS since
                 UNION
                 MATCH (j:AGRJob|AGRUpdateSession {id: $job, kind: 'update'})
                 WHERE j.update_account IS NOT NULL
                 RETURN j.update_account AS account, null AS fingerprint, j.created_ms AS since
             }
             // Every copy has a time or is marked as unknown, and each has an index.
             RETURN [account, fingerprint,
                 COUNT { MATCH (a:AGRAccount) WHERE a.id <> account AND (
                     EXISTS { MATCH (c:AGRCopy) WHERE c.account_id = a.id
                         AND c.capture_ms IS NOT NULL AND c.media_id IS NOT NULL }
                     OR EXISTS { MATCH (c:AGRCopy) WHERE c.account_id = a.id
                         AND c.capture_unknown = true AND c.media_id IS NOT NULL }) }, since] AS result",
            json!({"job": id}),
        )?;
        rows.first()
            .map(|row| {
                Ok(Job {
                    id: id.into(),
                    account: text(&row[0][0]).ok_or(Failure::Protocol)?,
                    fingerprint: text(&row[0][1]),
                    others: row[0][2].as_u64().ok_or(Failure::Protocol)?,
                    since_ms: row[0][3].as_u64(),
                })
            })
            .transpose()
    }

    /// The next items of a job, newest first with unknown times last, and
    /// where to continue.
    pub fn transfer_items(
        &self,
        job: &Job,
        after: Option<&Position>,
    ) -> Result<(Vec<String>, Option<Position>), Failure> {
        self.job_items(job, after, ITEMS)
    }

    fn job_items(
        &self,
        job: &Job,
        after: Option<&Position>,
        limit: usize,
    ) -> Result<(Vec<String>, Option<Position>), Failure> {
        let (statement, params) = items_statement(job, after, limit);
        let rows = self.query(&statement, params)?;
        let page = &rows.first().ok_or(Failure::Protocol)?[0];
        let ids = page[0]
            .as_array()
            .ok_or(Failure::Protocol)?
            .iter()
            .map(|id| text(id).ok_or(Failure::Protocol))
            .collect::<Result<Vec<_>, _>>()?;
        let next = ids
            .last()
            .filter(|_| ids.len() == limit)
            .map(|id| Position {
                id: id.clone(),
                instant_ms: page[1].as_i64(),
            });
        Ok((ids, next))
    }

    /// The undecided matches of some of an account's items, in the order given.
    /// Items without one are left out.
    pub fn transfer_matches(
        &self,
        account: &str,
        ids: &[String],
        view: &View,
    ) -> Result<Vec<Listed>, Failure> {
        let accounts = self
            .query("MATCH (a:AGRAccount) RETURN a.id AS result", json!({}))?
            .iter()
            .map(|row| text(&row[0]).ok_or(Failure::Protocol))
            .collect::<Result<Vec<_>, _>>()?;
        let order: HashMap<_, _> = ids.iter().map(String::as_str).zip(0..).collect();
        let place = |held: &Held| {
            let place: Option<&usize> = order.get(held.media.as_str());
            place.filter(|_| held.account == account).copied()
        };
        let mut lookup = Lookup {
            media: ids.iter().cloned().collect(),
            ..Lookup::default()
        };
        // Whether an item is the only match of its match depends on what else
        // that one matches. So read the items, then what could match them, and
        // then what could match those.
        let mut seen = Lookup {
            media: lookup.media.clone(),
            ..Lookup::default()
        };
        let read = |statement: &str, params| self.query(statement, params);
        let mut held = copies(read, &accounts, &lookup)?;
        lookup = Lookup::default();
        for item in held.iter().filter(|held| place(held).is_some()) {
            lookup.add(item, &mut seen);
        }
        self.extend(&mut held, &accounts, &lookup)?;
        let pool = Pool::new(held);
        lookup = Lookup::default();
        for (at, _) in items(&pool, place) {
            for other in pool.candidates(at) {
                lookup.add(&pool.held()[other], &mut seen);
            }
        }
        let mut held = pool.into_held();
        self.extend(&mut held, &accounts, &lookup)?;

        let mut pool = Pool::new(held);
        let media: BTreeSet<_> = pool.held().iter().map(|held| held.media.as_str()).collect();
        let active = decisions::active(read, &media.into_iter().collect::<Vec<_>>())?;
        pool.decide(active);
        let moved_to = |at| pool.moved_to(at).map(|side| side.account.clone());
        let mut listed: Vec<_> = items(&pool, place)
            .filter_map(|(at, place)| {
                let (matches, more) = pool.matches(at, view);
                let matches: Vec<_> = matches
                    .into_iter()
                    .map(|found| Found {
                        other: pool.held()[found.at].clone(),
                        moved_to: moved_to(found.at),
                        evidence: found.evidence,
                        clear: found.clear,
                        pair: pair(&pool, view.order(at, found.at)),
                    })
                    .collect();
                let listed = Listed {
                    item: pool.held()[at].clone(),
                    moved_to: moved_to(at),
                    matches,
                    more,
                };
                (!listed.matches.is_empty()).then_some((place, listed))
            })
            .collect();
        listed.sort_by_key(|(place, _)| *place);
        Ok(listed.into_iter().map(|(_, listed)| listed).collect())
    }

    fn extend(
        &self,
        held: &mut Vec<Held>,
        accounts: &[String],
        lookup: &Lookup,
    ) -> Result<(), Failure> {
        if lookup.is_empty() {
            return Ok(());
        }
        let read = |statement: &str, params| self.query(statement, params);
        let found = copies(read, accounts, lookup)?;
        let known: HashSet<_> = held.iter().map(key).collect();
        let new: Vec<_> = found
            .into_iter()
            .filter(|copy| !known.contains(&key(copy)))
            .collect();
        held.extend(new);
        Ok(())
    }

    /// The Browse rows of some records, by ID.
    pub fn transfer_rows(&self, ids: &[&str]) -> Result<HashMap<String, Row>, Failure> {
        let rows = self.query(
            &format!(
                "UNWIND $ids AS id MATCH (m:AGRMedia {{id: id}}) RETURN {} AS result",
                row_fields()
            ),
            json!({"ids": ids}),
        )?;
        rows.iter()
            .map(|row| read_row(&row[0]).map(|row| (row.position.id.clone(), row)))
            .collect()
    }

    /// How similar each pair of photos looks, or nothing when either has no
    /// current vector.
    pub fn transfer_similarity(&self, pairs: &[(&str, &str)]) -> Result<Vec<Option<f64>>, Failure> {
        let vector = |id| {
            format!(
                "head(COLLECT {{
                    MATCH (m:AGRMedia {{id: {id}}}) MATCH (e:AGRPhotoEmbeddingDinov2 {{media_id: m.id}})
                    USING INDEX SEEK e:AGRPhotoEmbeddingDinov2(media_id) WHERE {} RETURN e.values
                }})",
                current_embedding("m", "e")
            )
        };
        let rows = self.query(
            &format!(
                "UNWIND range(0, size($pairs) - 1) AS at
                 WITH at, $pairs[at][0] AS first, $pairs[at][1] AS second
                 WITH at, {} AS a, {} AS b
                 RETURN [at, CASE WHEN a IS NOT NULL AND b IS NOT NULL THEN vector.similarity.cosine(a, b) END] AS result
                 ORDER BY at",
                vector("first"),
                vector("second")
            ),
            json!({"pairs": pairs}),
        )?;
        Ok(rows.iter().map(|row| row[0][1].as_f64()).collect())
    }
}

/// Every copy that a lookup finds.
fn copies(
    read: impl Fn(&str, Value) -> Result<Vec<Vec<Value>>, Failure>,
    accounts: &[String],
    lookup: &Lookup,
) -> Result<Vec<Held>, Failure> {
    let mut held = vec![];
    let mut after = Value::Null;
    loop {
        let rows = read(&statement(), parameters(accounts, lookup, &after))?;
        for row in &rows {
            held.extend(read_held(&row[0])?);
        }
        match rows.last() {
            Some(row) if rows.len() == COPIES => after = row[0][0].clone(),
            _ => return Ok(held),
        }
    }
}

fn pair(pool: &Pool, (source, destination): (usize, usize)) -> Pair {
    Pair {
        source: pool.held()[source].side(),
        destination: pool.held()[destination].side(),
        stamp: pool.stamp(source, destination),
    }
}

/// Where the reviewed items are in a pool, with their place in the request.
fn items(
    pool: &Pool,
    place: impl Fn(&Held) -> Option<usize>,
) -> impl Iterator<Item = (usize, usize)> {
    let found = pool.held().iter().enumerate();
    found.filter_map(move |(at, held)| Some((at, place(held)?)))
}

fn key(held: &Held) -> (String, String) {
    (held.media.clone(), held.account.clone())
}

fn parameters(accounts: &[String], lookup: &Lookup, after: &Value) -> Value {
    json!({
        "accounts": accounts, "media": lookup.media, "minutes": lookup.minutes,
        "utc": lookup.utc, "local": lookup.local, "after": after, "limit": COPIES,
    })
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// Returns nothing for a copy whose kind is unknown, since it can't match.
fn read_held(row: &Value) -> Result<Option<Held>, Failure> {
    let kind = match row[3].as_str() {
        Some("photo") => Kind::Photo,
        Some("video") => Kind::Video,
        _ => return Ok(None),
    };
    let facts = row[10]
        .as_array()
        .ok_or(Failure::Protocol)?
        .iter()
        // A viewer item whose page was never read says nothing.
        .filter(|facts| !facts.is_null())
        .map(|facts| {
            Facts::new(
                kind,
                text(&facts[1]),
                facts[2].as_u64().zip(facts[3].as_u64()),
                facts[4].as_i64(),
                facts[5].as_str(),
                facts[0] == true,
            )
        })
        .collect();
    Ok(Some(Held {
        media: text(&row[1]).ok_or(Failure::Protocol)?,
        account: text(&row[2]).ok_or(Failure::Protocol)?,
        kind,
        capture_ms: row[4].as_i64(),
        bytes: [&row[5], &row[6]].into_iter().filter_map(text).collect(),
        facts,
        duration_ms: row[7].as_u64(),
        historical: row[8] == true,
        corrected: row[9] == true,
    }))
}

#[cfg(test)]
mod tests;
