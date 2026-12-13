//! Items of a finished import that other accounts also hold.

use super::{
    Failure, Writable,
    browse::{OBSERVED, account_values, read_row, row_fields},
};
use agentic_graph_rag_core::browse::{Duplicate, Duplicates, Position};
use serde_json::json;

/// Items `m` of one export that a different account holds too. The sources of
/// an export stay the same when it is imported again.
const SHARED: &str =
    "MATCH (s:AGRSource {account_id: $account, fingerprint: $fingerprint})-[:AGR_SOURCE_OF]->(m:AGRMedia)
     WITH DISTINCT m
     WHERE EXISTS { MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy) WHERE c.account_id <> $account }";

impl Writable {
    /// Page the copies that a job's import found, newest first, with unknown
    /// times last. Returns nothing until the import has finished.
    pub fn duplicates(
        &self,
        job_id: &str,
        after: Option<&Position>,
        limit: usize,
    ) -> Result<Option<Duplicates>, Failure> {
        let store = self.store();
        let found = store.select(
            "MATCH (i:AGRImport {request_id: $id, state: 'finished'})
             RETURN i.account_id, i.fingerprint,
                 COUNT { MATCH (a:AGRAccount) WHERE a.id <> i.account_id
                     AND EXISTS { MATCH (c:AGRCopy) WHERE c.account_id = a.id } }",
            json!({ "id": job_id }),
        )?;
        let Some(import) = found.first() else {
            return Ok(None);
        };
        let params = json!({
            "account": import[0], "fingerprint": import[1],
            "after": after.map(|key| &key.id),
            "instant": after.and_then(|key| key.instant_ms),
            "limit": limit.clamp(1, 100),
        });
        let total = store.select(
            &format!("{SHARED} RETURN count(m)"),
            json!({ "account": import[0], "fingerprint": import[1] }),
        )?;
        let rows = store
            .select(
                &format!(
                    "{SHARED}
                     WITH m WHERE $after IS NULL
                         OR ($instant IS NULL AND m.capture_ms IS NULL AND m.id < $after)
                         OR ($instant IS NOT NULL AND (m.capture_ms IS NULL OR m.capture_ms < $instant
                             OR (m.capture_ms = $instant AND m.id < $after)))
                     WITH m ORDER BY m.capture_ms IS NULL, m.capture_ms DESC, m.id DESC LIMIT $limit
                     RETURN {}",
                    row_fields()
                ),
                params,
            )?
            .iter()
            .map(|row| read_row(&row[0]))
            .collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<_> = rows.iter().map(|row| &row.position.id).collect();
        let mut values = account_values(&store.select(
            &format!("UNWIND $ids AS id MATCH (m:AGRMedia {{id: id}}) {OBSERVED}"),
            json!({ "ids": ids }),
        )?)?;
        Ok(Some(Duplicates {
            rows: rows
                .into_iter()
                .map(|row| Duplicate {
                    values: values.remove(&row.position.id).unwrap_or_default(),
                    row,
                })
                .collect(),
            total: total
                .first()
                .and_then(|row| row[0].as_u64())
                .ok_or(Failure::Protocol)?,
            other_accounts: import[2].as_u64().ok_or(Failure::Protocol)?,
        }))
    }
}
