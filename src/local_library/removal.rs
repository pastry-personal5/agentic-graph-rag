//! Removal markers and erasure of a shared media record.

use super::{Failure, Fault, Writable, interrupt, jobs, neo4j::Transaction, updates, writes};
use agentic_graph_rag_core::{
    import::Hasher,
    removal::{Account, AllowReimport, Position, Problem, RemovalStore, Remove, Removed},
    update,
};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::WrongLibrary => Self::WrongLibrary,
            _ => Self::Unavailable,
        }
    }
}

fn receipt(
    transaction: &Transaction<'_>,
    key: &str,
    binding: &str,
) -> Result<Option<Position>, Problem> {
    let rows = transaction.run(
        "MATCH (r:AGRReceipt {key: $key}) RETURN r.binding, r.group_id, r.removed_ms",
        json!({"key": key}),
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    if row[0] != binding {
        return Err(Problem::Stale);
    }
    Ok(Some(Position {
        group_id: row[1].as_str().ok_or(Failure::Protocol)?.into(),
        removed_ms: row[2].as_u64().ok_or(Failure::Protocol)?,
    }))
}

fn settle(
    library: &Writable,
    transaction: Transaction<'_>,
    key: &str,
    binding: &str,
) -> Result<(), Problem> {
    interrupt(Fault::BeforeCommit)?;
    if transaction
        .commit()
        .and_then(|()| interrupt(Fault::CommitReplyLost))
        .is_err()
    {
        let store = library.store();
        let transaction = store.lock(&library.library_id)?;
        receipt(&transaction, key, binding)?.ok_or(Problem::Unavailable)?;
    }
    Ok(())
}

pub(super) fn marked(
    transaction: &Transaction<'_>,
    account: &str,
    keys: &[&str],
) -> Result<HashSet<String>, Failure> {
    transaction.run(
        "UNWIND $keys AS key MATCH (m:AGRRemovalMarker {key: key, account_id: $account}) RETURN m.key",
        json!({"keys": keys, "account": account}),
    )?.iter().map(|row| row[0].as_str().map(str::to_owned).ok_or(Failure::Protocol)).collect()
}

impl RemovalStore for Writable {
    fn remove(&self, request: &Remove) -> Result<Position, Problem> {
        if self.library_id != request.library_id {
            return Err(Problem::WrongLibrary);
        }
        let key = format!("remove:{}", request.command_id);
        let binding = Hasher::new("agr-remove-v1")
            .field(request.library_id.as_bytes())
            .field(request.media_id.as_bytes())
            .field(&request.revision.to_be_bytes())
            .finish()
            .to_string();
        let _files = self.lock_files()?;
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        if let Some(position) = receipt(&transaction, &key, &binding)? {
            return Ok(position);
        }
        let rows = transaction.run(
            "MATCH (l:AGRLibrary {key: 'library'})
             OPTIONAL MATCH (m:AGRMedia {id: $media})
             RETURN l.revision, m.id, m.thumbnail, [(m)<-[:AGR_COPY_OF]-(c:AGRCopy) | c.account_id]",
            json!({"media": request.media_id}),
        )?;
        let row = rows.first().ok_or(Failure::Protocol)?;
        if row[0] != request.revision {
            return Err(Problem::Stale);
        }
        if row[1].is_null() {
            return Err(Problem::Missing);
        }
        let thumbnail = row[2].as_str();
        let accounts = row[3].as_array().ok_or(Failure::Protocol)?;
        let sources = transaction.run(
            "MATCH (m:AGRMedia {id: $media})<-[:AGR_SOURCE_OF]-(s:AGRSource)
             RETURN s.key, s.account_id, coalesce(s.kind, 'takeout'), s.viewer_item,
                s.viewer_item IS NOT NULL AND NOT EXISTS {
                    MATCH (same:AGRSource {account_id: s.account_id, viewer_item: s.viewer_item})-[:AGR_SOURCE_OF]->(other:AGRMedia)
                    WHERE other <> m
                }",
            json!({"media": request.media_id}),
        )?;
        let mut markers = BTreeMap::new();
        let mut source_keys = Vec::with_capacity(sources.len());
        for row in &sources {
            let source = row[0].as_str().ok_or(Failure::Protocol)?;
            source_keys.push(source);
            let Some(account) = row[1].as_str() else {
                continue;
            };
            let kind = row[2].as_str().ok_or(Failure::Protocol)?;
            markers.insert(source.to_owned(), (account, kind));
            if kind == "takeout"
                && row[4] == true
                && let Some(viewer) = row[3].as_str()
            {
                markers.insert(update::source_key(account, viewer), (account, "viewer"));
            }
        }
        let markers: Vec<_> = markers
            .into_iter()
            .map(|(key, (account, kind))| json!({"key": key, "account": account, "kind": kind}))
            .collect();
        let position = Position {
            group_id: request.command_id.clone(),
            removed_ms: jobs::now_ms(),
        };
        // A conflicting viewer binding may have been removed first. Its marker
        // still belongs to that group even if only this Takeout source remains.
        transaction.run(
            "CREATE (g:AGRRemoval {id: $group, removed_ms: $now, accounts: $accounts})
             CREATE (:AGRReceipt {key: $receipt, operation: 'remove', binding: $binding, group_id: $group, removed_ms: $now})
             WITH g UNWIND $markers AS row
             WITH g, row WHERE NOT EXISTS { (:AGRRemovalMarker {key: row.key}) }
             CREATE (:AGRRemovalMarker {key: row.key, account_id: row.account, kind: row.kind})-[:AGR_MARKED_IN]->(g)",
            json!({"group": position.group_id, "now": position.removed_ms, "accounts": accounts,
                "receipt": key, "binding": binding, "markers": markers}),
        )?;
        super::analysis::purge(&transaction, &request.media_id)?;
        let boundaries = cut_boundaries(&transaction, &source_keys)?;
        for statement in [
            "MATCH (m:AGRMedia {id:$media}) WHERE m.capture_place_cache IS NOT NULL
             MERGE (:AGRPlaceCacheRemoval {key:m.capture_place_cache})",
            "UNWIND $keys AS key MATCH (w:AGRPlaceWork {source:key}) DETACH DELETE w",
            "UNWIND $keys AS key MATCH (j:AGRJob|AGRUpdateSession {update_occurrence: key}) REMOVE j.update_occurrence",
            "UNWIND $keys AS key MATCH (r:AGRReceipt {occurrence: key}) REMOVE r.occurrence",
            "UNWIND $keys AS key MATCH (:AGRSource {key: key})<-[:AGR_OBSERVED_IN]-(o:AGRObservation) DETACH DELETE o",
            "UNWIND $keys AS key MATCH (s:AGRSource {key: key}) DETACH DELETE s",
            "MATCH (i:AGRIssue {media_id: $media}) DETACH DELETE i",
            "MATCH (:AGRMedia {id: $media})<-[:AGR_COPY_OF]-(c:AGRCopy) DETACH DELETE c",
            "MATCH (:AGRMedia {id: $media})<-[:AGR_TEXT_OF]-(g:AGRGeneratedText) DETACH DELETE g",
            "MATCH (m:AGRMedia {id: $media}) DETACH DELETE m",
            // Fence the item's tasks. A later reply settles its attempt only.
            "MATCH (t:AGRTask {item: $media}) WHERE t.state <> 'done'
             SET t.state = 'failed', t.lease = null, t.wait = null",
            "MATCH (t:AGRTask {item: $media})
             REMOVE t.photo_source, t.photo_stage, t.photo_revision, t.photo_position, t.analysis_feedback
             WITH t MATCH (a:AGRAttempt {task: t.key}) SET a.revision = '' REMOVE a.result",
        ] {
            transaction.run(
                statement,
                json!({"keys": source_keys, "media": request.media_id}),
            )?;
        }
        let boundaries: Vec<_> = boundaries.iter().map(String::as_str).collect();
        updates::positions(&transaction, &boundaries, position.removed_ms)?;
        // The file lock prevents a new reference between this check and unlink.
        // Decide before commit so a failed graph read cannot mask a committed removal.
        let orphan = if let Some(digest) = thumbnail {
            let referenced = transaction.run(
                "MATCH (m:AGRMedia {thumbnail: $digest}) RETURN m.id LIMIT 1",
                json!({"digest": digest}),
            )?;
            referenced.is_empty().then_some(digest)
        } else {
            None
        };
        writes::advance_suppression(&transaction)?;
        settle(self, transaction, &key, &binding)?;
        // Recovery retries orphan cleanup on reopen, including failed unlinks.
        if interrupt(Fault::StoppedAfterCommit).is_ok()
            && let Some(digest) = orphan
        {
            let _ = self.unlink_thumbnail(digest);
        }
        drop(_files);
        let _ = self.clean_place_cache();
        Ok(position)
    }

    fn allow_reimport(&self, request: &AllowReimport) -> Result<(), Problem> {
        if self.library_id != request.library_id {
            return Err(Problem::WrongLibrary);
        }
        let key = format!("allow-reimport:{}", request.command_id);
        let binding = Hasher::new("agr-allow-reimport-v1")
            .field(request.library_id.as_bytes())
            .field(request.group_id.as_bytes())
            .finish()
            .to_string();
        let store = self.store();
        let transaction = store.lock(&self.library_id)?;
        if receipt(&transaction, &key, &binding)?.is_some() {
            return Ok(());
        }
        let rows = transaction.run(
            "MATCH (g:AGRRemoval {id: $group}) RETURN g.removed_ms",
            json!({"group": request.group_id}),
        )?;
        let removed_ms = rows.first().ok_or(Problem::Missing)?[0]
            .as_u64()
            .ok_or(Failure::Protocol)?;
        transaction.run(
            "MATCH (g:AGRRemoval {id: $group})
             OPTIONAL MATCH (m:AGRRemovalMarker)-[:AGR_MARKED_IN]->(g) DETACH DELETE m",
            json!({"group": request.group_id}),
        )?;
        transaction.run(
            "MATCH (g:AGRRemoval {id: $group}) DETACH DELETE g
             CREATE (:AGRReceipt {key: $receipt, operation: 'allow_reimport', binding: $binding,
                                  group_id: $group, removed_ms: $removed_ms})",
            json!({"group": request.group_id, "receipt": key, "binding": binding, "removed_ms": removed_ms}),
        )?;
        writes::advance_suppression(&transaction)?;
        settle(self, transaction, &key, &binding)
    }

    fn removed(&self, after: Option<&Position>, limit: usize) -> Result<Vec<Removed>, Problem> {
        let rows = self.store().select(
            "MATCH (:AGRLibrary {key: 'library', id: $library})
             MATCH (g:AGRRemoval) WHERE g.removed_ms < $before OR (g.removed_ms = $before AND g.id < $id)
             WITH g ORDER BY g.removed_ms DESC, g.id DESC LIMIT $limit
             RETURN g.id, g.removed_ms, COLLECT {
                 UNWIND g.accounts AS account_id MATCH (a:AGRAccount {id: account_id})
                 RETURN a {.address, takeout: EXISTS { (:AGRRemovalMarker {account_id: account_id, kind: 'takeout'})-[:AGR_MARKED_IN]->(g) },
                    viewer: EXISTS { (:AGRRemovalMarker {account_id: account_id, kind: 'viewer'})-[:AGR_MARKED_IN]->(g) }} AS account
                 ORDER BY account.address
             }",
            json!({"library": self.library_id, "before": after.map_or(i64::MAX as u64, |cursor| cursor.removed_ms),
                "id": after.map_or("", |cursor| &cursor.group_id), "limit": limit.clamp(1, 100)}),
        )?;
        rows.iter()
            .map(|row| {
                let accounts = row[2]
                    .as_array()
                    .ok_or(Failure::Protocol)?
                    .iter()
                    .map(|account| {
                        Some(Account {
                            address: account["address"].as_str()?.into(),
                            takeout: account["takeout"].as_bool()?,
                            viewer: account["viewer"].as_bool()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or(Failure::Protocol)?;
                Ok(Removed {
                    position: Position {
                        group_id: row[0].as_str().ok_or(Failure::Protocol)?.into(),
                        removed_ms: row[1].as_u64().ok_or(Failure::Protocol)?,
                    },
                    accounts,
                })
            })
            .collect()
    }
}

fn cut_boundaries(transaction: &Transaction<'_>, sources: &[&str]) -> Result<Vec<String>, Failure> {
    let rows = transaction.run(
        "UNWIND $sources AS key MATCH (s:AGRSource {key: key})
         OPTIONAL MATCH (before)-[:AGR_NEXT]->(s)
         OPTIONAL MATCH (s)-[:AGR_NEXT]->(after)
         RETURN before.key, after.key",
        json!({"sources": sources}),
    )?;
    let before: Vec<_> = rows.iter().filter_map(|row| row[0].as_str()).collect();
    let after: Vec<_> = rows.iter().filter_map(|row| row[1].as_str()).collect();
    let mut affected: Vec<String> = before
        .iter()
        .chain(&after)
        .map(|key| (*key).into())
        .collect();
    for (statement, endpoints) in [
        (
            "UNWIND $keys AS key MATCH (:AGRSource {key: key})-[p:AGR_NEXT_PENDING]->() DELETE p",
            before,
        ),
        (
            "UNWIND $keys AS key MATCH (a)-[p:AGR_NEXT_PENDING]->(:AGRSource {key: key}) DELETE p RETURN a.key",
            after,
        ),
    ] {
        let changed = transaction.run(statement, json!({"keys": endpoints}))?;
        affected.extend(
            changed
                .iter()
                .filter_map(|row| row[0].as_str().map(str::to_owned)),
        );
    }
    // Clearing the incident edges will also remove pending flags on other sources.
    let pending = transaction.run(
        "UNWIND $keys AS key MATCH (a)-[:AGR_NEXT_PENDING]->(:AGRSource {key: key}) RETURN DISTINCT a.key",
        json!({"keys": sources}),
    )?;
    affected.extend(
        pending
            .iter()
            .filter_map(|row| row[0].as_str().map(str::to_owned)),
    );
    Ok(affected)
}

#[cfg(test)]
#[path = "removal_fixture.rs"]
mod fixture;
