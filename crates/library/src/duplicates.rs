//! Items of a finished import that other accounts also hold. Copies that a
//! confirmed move left behind no longer count.

use super::{
    Failure, Writable,
    browse::{read_row, row_fields},
};
use agr_domain::browse::{Duplicate, Duplicates, Position};
use serde_json::json;
use std::collections::HashSet;

/// Items `m` of one export that a different account holds too. The sources of
/// an export stay the same when it is imported again.
const SHARED: &str =
    "MATCH (s:AGRSource {account_id: $account, fingerprint: $fingerprint})-[:AGR_SOURCE_OF]->(m:AGRMedia)
     WITH DISTINCT m
     WHERE EXISTS { MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy) WHERE c.account_id <> $account AND NOT coalesce(c.historical, false) }
     AND NOT EXISTS { MATCH (m)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: $account, historical: true}) }";

const VISITED: &str =
    "MATCH (r:AGRReceipt {job_id: $job}) WHERE r.step IS NOT NULL AND r.occurrence IS NOT NULL
    MATCH (s:AGRSource {key: r.occurrence})-[:AGR_SOURCE_OF]->(seen:AGRMedia)
    WHERE NOT EXISTS { MATCH (seen)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: $account, historical: true}) }";
const CONFIRMED: &str = "WITH DISTINCT seen AS m WHERE EXISTS {
    MATCH (m)<-[:AGR_COPY_OF]-(c:AGRCopy) WHERE c.account_id <> $account AND NOT coalesce(c.historical, false)
}";
const LIKELY: &str = "CALL (s) {
     MATCH (other:AGRSource {match_utc: s.match_utc}) RETURN other
     UNION
     MATCH (other:AGRSource {match_local: s.match_local}) RETURN other
    }
    WITH seen, other WHERE other.account_id <> $account
    MATCH (other)-[:AGR_SOURCE_OF]->(m:AGRMedia)
    WHERE m <> seen AND (m.digest IS NULL OR seen.digest IS NULL OR m.digest = seen.digest)
    AND NOT EXISTS { MATCH (m)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: $account}) }
    AND NOT EXISTS { MATCH (m)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: other.account_id, historical: true}) }
    WITH DISTINCT m";
const PAGE: &str = "WITH m WHERE $after IS NULL
    OR ($instant IS NULL AND m.capture_ms IS NULL AND m.id < $after)
    OR ($instant IS NOT NULL AND (m.capture_ms IS NULL OR m.capture_ms < $instant
        OR (m.capture_ms = $instant AND m.id < $after)))
    WITH m ORDER BY m.capture_ms IS NULL, m.capture_ms DESC, m.id DESC LIMIT $limit";

impl Writable {
    pub fn update_copies(
        &self,
        job: &str,
        likely: bool,
        after: Option<&Position>,
        limit: usize,
    ) -> Result<Option<Duplicates>, Failure> {
        let store = self.store();
        let found = store.select(
            "MATCH (j:AGRJob|AGRUpdateSession {id: $job, kind: 'update'}) RETURN j.update_account,
             COUNT { MATCH (a:AGRAccount) WHERE a.id <> j.update_account AND a.imported = true }",
            json!({"job": job}),
        )?;
        let Some(row) = found.first() else {
            return Ok(None);
        };
        let other_accounts = row[1].as_u64().ok_or(Failure::Protocol)?;
        let matching = if likely { LIKELY } else { CONFIRMED };
        let total = store.select(
            &format!("{VISITED} {matching} RETURN count(m)"),
            json!({"job": job, "account": row[0]}),
        )?;
        let total = total
            .first()
            .and_then(|row| row[0].as_u64())
            .ok_or(Failure::Protocol)?;
        let rows = store.select(
            &format!("{VISITED} {matching} {PAGE} RETURN {}", row_fields()),
            json!({"job": job, "account": row[0], "limit": limit.clamp(1, 100),
                "after": after.map(|key| &key.id), "instant": after.and_then(|key| key.instant_ms)}),
        )?.iter().map(|row| read_row(&row[0]).map(|row| Duplicate { row, differs: false })).collect::<Result<Vec<_>, _>>()?;
        Ok(Some(Duplicates {
            rows,
            total,
            other_accounts,
        }))
    }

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
            .select(&format!("{SHARED} {PAGE} RETURN {}", row_fields()), params)?
            .iter()
            .map(|row| read_row(&row[0]))
            .collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<_> = rows.iter().map(|row| &row.position.id).collect();
        // The report needs only the difference flag. Compare the winning values
        // on the server so albums with repeated long captions stay pageable.
        let differing = store.select(
            "UNWIND $ids AS id MATCH (m:AGRMedia {id: id})<-[:AGR_SOURCE_OF]-(s:AGRSource)<-[:AGR_OBSERVED_IN]-(o:AGRObservation)
             WHERE o.origin <> 'viewer' OR o.key = s.viewer_observation
             WITH id, s, o ORDER BY CASE o.origin WHEN 'sidecar' THEN 0 WHEN 'embedded' THEN 1 ELSE 2 END,
                coalesce(-o.observed_ms, 0), s.key
             WITH id, s.account_id AS account, head(collect(o.instant_ms)) AS instant,
                head(collect(o.local_time)) AS local, head(collect(o.caption)) AS caption
             WITH id, count(DISTINCT floor(toFloat(instant) / 1000)) AS times,
                count(DISTINCT local) AS local_times,
                count(DISTINCT replace(replace(caption, '\\r\\n', '\\n'), '\\r', '\\n')) AS captions
             WHERE times > 1 OR local_times > 1 OR captions > 1 RETURN id",
            json!({"ids": ids}),
        )?;
        let differing: HashSet<_> = differing.iter().filter_map(|row| row[0].as_str()).collect();
        Ok(Some(Duplicates {
            rows: rows
                .into_iter()
                .map(|row| Duplicate {
                    differs: differing.contains(row.position.id.as_str()),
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
