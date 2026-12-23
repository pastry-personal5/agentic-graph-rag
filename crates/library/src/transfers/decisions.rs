//! Records what the owner decided about moves and copies, and derives from it
//! which copies are historical.

use super::{Lookup, copies};
use crate::{
    Failure, Fault, Writable, browse::Browse, corrections::Problem, interrupt, jobs,
    neo4j::Transaction, writes,
};
use agr_domain::{
    import::Digest,
    transfers::{CHUNK, Change, Command, Decision, Outcome, Pair, Pool, Side, Transfer},
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Record IDs and decisions per read, well below the transport's limit.
const NAMED: usize = 1_000;
const KEYS: usize = 10_000;

/// A later update found the item in the account it moved out of. Importing the
/// same export again is not a new sighting.
const SEEN_AGAIN: &str = "EXISTS {
    MATCH (s:AGRSource {account_id: t.source_account})-[:AGR_SOURCE_OF]->(:AGRMedia {id: t.source_media})
    MATCH (r:AGRReceipt {occurrence: s.key})
    MATCH (j:AGRJob|AGRUpdateSession {id: r.job_id}) WHERE j.created_ms > t.decided_ms
}";

fn fields(seen_again: &str) -> String {
    format!(
        "[t.key, t.kind, t.source_media, t.source_account, t.destination_media,
          t.destination_account, t.decided_ms, t.ended_ms, {seen_again}]"
    )
}

fn transfer(value: &Value) -> Result<Transfer, Failure> {
    let read = || {
        let text = |at: usize| value[at].as_str().map(str::to_owned);
        Some(Transfer {
            key: text(0)?,
            decision: serde_json::from_value(value[1].clone()).ok()?,
            source: Side {
                media: text(2)?,
                account: text(3)?,
            },
            destination: Side {
                media: text(4)?,
                account: text(5)?,
            },
            decided_ms: value[6].as_u64()?,
            ended_ms: value[7].as_u64(),
            seen_again: value[8] == true,
        })
    };
    read().ok_or(Failure::Protocol)
}

/// The active decisions that name any of these records.
pub(super) fn active(
    read: impl Fn(&str, Value) -> Result<Vec<Vec<Value>>, Failure>,
    media: &[&str],
) -> Result<Vec<Transfer>, Failure> {
    let statement = format!(
        "UNWIND $media AS id
         CALL (id) {{
             MATCH (t:AGRTransfer {{source_media: id}}) USING INDEX SEEK t:AGRTransfer(source_media)
             WHERE t.ended_ms IS NULL RETURN t
             UNION
             MATCH (t:AGRTransfer {{destination_media: id}}) USING INDEX SEEK t:AGRTransfer(destination_media)
             WHERE t.ended_ms IS NULL RETURN t
         }}
         WITH DISTINCT t RETURN {} AS result",
        fields("false")
    );
    // A decision about two records can come back with either.
    let mut found = HashMap::new();
    for media in media.chunks(NAMED) {
        for row in read(&statement, json!({"media": media}))? {
            let transfer = transfer(&row[0])?;
            found.insert(transfer.key.clone(), transfer);
        }
    }
    Ok(found.into_values().collect())
}

/// Which decisions a list shows. Every account matches an absent one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Between {
    pub source: Option<String>,
    pub destination: Option<String>,
}

const BETWEEN: &str = "MATCH (t:AGRTransfer) WHERE t.ended_ms IS NULL
     AND ($source IS NULL OR t.source_account = $source)
     AND ($destination IS NULL OR t.destination_account = $destination)";
const NEXT: &str = "AND ($after IS NULL OR t.decided_ms < $decided OR (t.decided_ms = $decided AND t.key < $after))
     WITH t ORDER BY t.decided_ms DESC, t.key DESC LIMIT $limit";

impl Browse {
    pub fn transfer_total(&self, between: &Between) -> Result<u64, Failure> {
        let rows = self.query(
            &format!("{BETWEEN} RETURN count(t) AS result"),
            json!({"source": between.source, "destination": between.destination}),
        )?;
        rows.first()
            .and_then(|row| row[0].as_u64())
            .ok_or(Failure::Protocol)
    }

    /// Active decisions, newest first, after the last one shown.
    pub fn transfer_decisions(
        &self,
        between: &Between,
        after: Option<&Transfer>,
        limit: usize,
    ) -> Result<Vec<Transfer>, Failure> {
        self.query(
            &format!("{BETWEEN} {NEXT} RETURN {} AS result", fields(SEEN_AGAIN)),
            json!({
                "source": between.source, "destination": between.destination, "limit": limit,
                "after": after.map(|last| &last.key), "decided": after.map(|last| last.decided_ms),
            }),
        )?
        .iter()
        .map(|row| transfer(&row[0]))
        .collect()
    }

    /// The keys of every active decision, for an undo of all of them.
    pub fn transfer_keys(&self, between: &Between) -> Result<Vec<String>, Failure> {
        let mut keys: Vec<String> = vec![];
        let (mut after, mut decided) = (Value::Null, Value::Null);
        loop {
            let rows = self.query(
                &format!("{BETWEEN} {NEXT} RETURN [t.key, t.decided_ms] AS result"),
                json!({
                    "source": between.source, "destination": between.destination,
                    "after": after, "decided": decided, "limit": KEYS,
                }),
            )?;
            for row in &rows {
                keys.push(row[0][0].as_str().ok_or(Failure::Protocol)?.to_owned());
            }
            match rows.last() {
                Some(row) if rows.len() == KEYS => {
                    after = row[0][0].clone();
                    decided = row[0][1].clone();
                }
                _ => return Ok(keys),
            }
        }
    }

    /// Every decision that names a record, newest first, ended ones included.
    pub fn transfer_history(&self, media: &str) -> Result<Vec<Transfer>, Failure> {
        self.query(
            &format!(
                "CALL () {{
                     MATCH (t:AGRTransfer {{source_media: $media}}) USING INDEX SEEK t:AGRTransfer(source_media) RETURN t
                     UNION
                     MATCH (t:AGRTransfer {{destination_media: $media}}) USING INDEX SEEK t:AGRTransfer(destination_media) RETURN t
                 }}
                 WITH t ORDER BY t.decided_ms DESC, t.key DESC LIMIT 50
                 RETURN {} AS result",
                fields(SEEN_AGAIN)
            ),
            json!({"media": media}),
        )?
        .iter()
        .map(|row| transfer(&row[0]))
        .collect()
    }

    /// How many hidden copies become current when these records are removed.
    pub fn transfer_returns(&self, media: &[String]) -> Result<u64, Failure> {
        let removed: HashSet<_> = media.iter().map(String::as_str).collect();
        let mut returns = HashSet::new();
        for media in media.chunks(NAMED) {
            let rows = self.query(
                "UNWIND $media AS id
                 MATCH (t:AGRTransfer {destination_media: id}) USING INDEX SEEK t:AGRTransfer(destination_media)
                 WHERE t.kind = 'move' AND t.ended_ms IS NULL
                 RETURN [t.source_media, t.source_account] AS result",
                json!({"media": media}),
            )?;
            for row in rows {
                let source = row[0][0].as_str().ok_or(Failure::Protocol)?;
                if !removed.contains(source) {
                    returns.insert(row[0].to_string());
                }
            }
        }
        Ok(returns.len() as u64)
    }
}

impl Writable {
    /// Commit up to [`CHUNK`] decisions or undos together.
    pub fn transfer(&self, command: &Command) -> Result<Outcome, Problem> {
        if self.library_id != command.library {
            return Err(Failure::WrongLibrary.into());
        }
        if !agr_domain::corrections::text(&command.key, 128, false)
            || !(1..=CHUNK).contains(&command.change.len())
        {
            return Err(Problem::Invalid("changes"));
        }
        let payload = serde_json::to_vec(command).map_err(|_| Failure::Protocol)?;
        let args = json!({
            "key": format!("transfer:{}", command.key),
            "binding": Digest::of(&payload).to_string(), "now": jobs::now_ms(),
        });
        let store = self.store();
        let tx = store.lock(&self.library_id)?;
        if let Some(outcome) = receipt(&tx, &args)? {
            return Ok(outcome);
        }
        let (recorded, touched) = match &command.change {
            Change::Decide {
                decision,
                job,
                together,
                pairs,
            } => decide(&tx, &args, *decision, job, *together, pairs)?,
            Change::Undo(keys) => {
                let rows = tx.run(
                    "UNWIND $keys AS key MATCH (t:AGRTransfer {key: key}) WHERE t.ended_ms IS NULL
                     SET t.ended_ms = $now RETURN DISTINCT t.key, t.source_media",
                    json!({"keys": keys, "now": args["now"]}),
                )?;
                let media = rows.iter().filter_map(|row| row[1].as_str());
                (rows.len(), media.map(str::to_owned).collect())
            }
        };
        let outcome = Outcome {
            recorded: recorded as u64,
            skipped: (command.change.len() - recorded) as u64,
        };
        if recorded > 0 {
            settle(&tx, &touched)?;
            writes::advance_visible(&tx)?;
        }
        tx.run(
            "CREATE (:AGRReceipt {key: $key, binding: $binding, operation: 'transfer', outcome: $outcome})",
            json!({"key": args["key"], "binding": args["binding"], "outcome": json!(outcome).to_string()}),
        )?;
        interrupt(Fault::BeforeCommit)?;
        if tx
            .commit()
            .and_then(|()| interrupt(Fault::CommitReplyLost))
            .is_err()
        {
            return receipt(&store.lock(&self.library_id)?, &args)?
                .ok_or(Problem::Library(Failure::Unavailable));
        }
        Ok(outcome)
    }
}

fn receipt(tx: &Transaction<'_>, args: &Value) -> Result<Option<Outcome>, Problem> {
    let rows = tx.run(
        "MATCH (r:AGRReceipt {key: $key}) RETURN r.binding, r.outcome",
        json!({"key": args["key"]}),
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    if row[0] != args["binding"] {
        return Err(Problem::Stale);
    }
    let outcome = row[1].as_str().map(serde_json::from_str);
    Ok(Some(outcome.and_then(Result::ok).ok_or(Failure::Protocol)?))
}

/// Record the pairs that are still what the owner saw. Returns how many, and
/// the records whose state can have changed.
fn decide(
    tx: &Transaction<'_>,
    args: &Value,
    decision: Decision,
    job: &str,
    together: bool,
    pairs: &[Pair],
) -> Result<(usize, BTreeSet<String>), Problem> {
    // Only pairs in a batch are known not to affect each other.
    if !together && pairs.len() > 1 {
        return Err(Problem::Invalid("changes"));
    }
    let media: BTreeSet<_> = pairs
        .iter()
        .flat_map(|pair| [&pair.source.media, &pair.destination.media])
        .cloned()
        .collect();
    let read = |statement: &str, params| tx.run(statement, params);
    let active = active(read, &media.iter().map(String::as_str).collect::<Vec<_>>())?;
    let lookup = Lookup {
        media,
        ..Lookup::default()
    };
    let mut pool = Pool::new(copies(read, &[], &lookup)?);
    pool.decide(active);
    let places: HashMap<_, _> = pool.held().iter().map(super::Held::side).zip(0..).collect();
    let mut used = BTreeSet::new();
    let (mut rows, mut ended, mut touched) = (vec![], BTreeSet::new(), BTreeSet::new());
    for pair in pairs {
        let (Some(&source), Some(&destination)) =
            (places.get(&pair.source), places.get(&pair.destination))
        else {
            continue;
        };
        let (from, to) = (&pool.held()[source], &pool.held()[destination]);
        let Some(evidence) = from.evidence(to) else {
            continue;
        };
        if pool.stamp(source, destination) != pair.stamp {
            continue;
        }
        // A decision since then settled one of the copies another way.
        let settled = [source, destination]
            .iter()
            .any(|at| !pool.decisions(*at).is_empty());
        if together && (settled || !used.insert(source) || !used.insert(destination)) {
            continue;
        }
        let known = pool
            .decisions(source)
            .iter()
            .chain(pool.decisions(destination));
        for known in known {
            if known.ends_with(decision, &pair.source, &pair.destination) {
                ended.insert(known.key.clone());
                touched.insert(known.source.media.clone());
            }
        }
        touched.insert(pair.source.media.clone());
        let key = json!([args["key"], pair.source, pair.destination]).to_string();
        rows.push(json!({
            "key": Digest::of(key.as_bytes()).to_string(), "kind": decision,
            "source_media": pair.source.media, "source_account": pair.source.account,
            "destination_media": pair.destination.media, "destination_account": pair.destination.account,
            "evidence": json!({"group": evidence, "job": job, "source": from.facts, "destination": to.facts})
                .to_string(),
            "decided_ms": args["now"],
        }));
    }
    if !ended.is_empty() {
        tx.run(
            "UNWIND $keys AS key MATCH (t:AGRTransfer {key: key}) SET t.ended_ms = $now",
            json!({"keys": ended, "now": args["now"]}),
        )?;
    }
    if !rows.is_empty() {
        tx.run(
            "UNWIND $rows AS row CREATE (t:AGRTransfer) SET t = row",
            json!({"rows": rows}),
        )?;
    }
    Ok((rows.len(), touched))
}

/// Derive which copies of these records are historical. An active move hides
/// the copy it left, and a record is historical once all its copies are.
pub(crate) fn settle(tx: &Transaction<'_>, media: &BTreeSet<String>) -> Result<(), Failure> {
    if media.is_empty() {
        return Ok(());
    }
    tx.run(
        "UNWIND $media AS id MATCH (m:AGRMedia {id: id})<-[:AGR_COPY_OF]-(c:AGRCopy)
         SET c.historical = CASE WHEN EXISTS {
             MATCH (t:AGRTransfer {source_media: id})
             WHERE t.source_account = c.account_id AND t.kind = 'move' AND t.ended_ms IS NULL
         } THEN true END
         WITH m, count(c) AS copies, count(c.historical) AS hidden
         SET m.historical = CASE WHEN copies = hidden THEN true END",
        json!({"media": media}),
    )
    .map(|_| ())
}

/// Point the decisions about merged records at the ones that were kept. The two
/// sides are in different accounts, so they stay different copies.
pub(crate) fn merge(tx: &Transaction<'_>, changes: &[Value], now: u64) -> Result<(), Failure> {
    for statement in [
        "UNWIND $changes AS row MATCH (t:AGRTransfer {source_media: row.from}) SET t.source_media = row.keep",
        "UNWIND $changes AS row MATCH (t:AGRTransfer {destination_media: row.from}) SET t.destination_media = row.keep",
        // The kept copy leaves by its newest move, unless something moved into
        // it later.
        "UNWIND $changes AS row WITH DISTINCT row.keep AS id
         MATCH (t:AGRTransfer {source_media: id, kind: 'move'}) WHERE t.ended_ms IS NULL AND EXISTS {
             CALL (id, t) {
                 MATCH (newer:AGRTransfer {source_media: id}) WHERE newer.source_account = t.source_account
                 RETURN newer
                 UNION
                 MATCH (newer:AGRTransfer {destination_media: id}) WHERE newer.destination_account = t.source_account
                 RETURN newer
             }
             WITH t, newer WHERE newer.kind = 'move' AND newer.ended_ms IS NULL
               AND (newer.decided_ms > t.decided_ms OR (newer.decided_ms = t.decided_ms AND newer.key > t.key))
             RETURN newer
           }
         WITH collect(t) AS ended UNWIND ended AS t SET t.ended_ms = $now",
    ] {
        tx.run(statement, json!({"changes": changes, "now": now}))?;
    }
    let kept = changes.iter().filter_map(|row| row["keep"].as_str());
    settle(tx, &kept.map(str::to_owned).collect())
}

/// Delete the decisions that name a removed record. What it hid is current again.
pub(crate) fn forget(tx: &Transaction<'_>, media: &str) -> Result<(), Failure> {
    let rows = tx.run(
        "CALL () {
             MATCH (t:AGRTransfer {source_media: $media}) RETURN t
             UNION
             MATCH (t:AGRTransfer {destination_media: $media}) RETURN t
         }
         WITH t, t.source_media AS source DELETE t RETURN DISTINCT source",
        json!({"media": media}),
    )?;
    let sources = rows.iter().filter_map(|row| row[0].as_str());
    settle(tx, &sources.map(str::to_owned).collect())
}
