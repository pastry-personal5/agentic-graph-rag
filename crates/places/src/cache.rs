//! Private per-library exact and spatial capture-place cache.
use super::{
    DAY, Label, Lookup,
    geometry::{Shape, edge_margin},
    now_ms, open,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::path::Path;

const CACHE_BYTES: i64 = 128_000_000_000;
pub(super) const SUCCESS_TTL: i64 = 30 * DAY;

type GeometryCandidate = (String, Label, [[f64; 2]; 2]);

pub(super) struct Cache(pub(super) Connection);

impl Cache {
    pub(super) fn open(root: &Path) -> rusqlite::Result<Self> {
        Self::with_limit(root, CACHE_BYTES)
    }

    pub(super) fn with_limit(root: &Path, capacity: i64) -> rusqlite::Result<Self> {
        let db = open(&root.join("capture-places-v1.sqlite3"))?;
        db.pragma_update(None, "journal_mode", "DELETE")?;
        db.pragma_update(None, "secure_delete", "ON")?;
        // Leave room for the rollback journal and SQLite's per-page overhead.
        // Temporary query data stays in memory and there is no full-file VACUUM.
        let page_size = db.pragma_query_value(None, "page_size", |row| row.get::<_, i64>(0))?;
        db.pragma_update(None, "temp_store", "MEMORY")?;
        db.pragma_update(None, "max_page_count", capacity / 3 / page_size)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS exact(key TEXT PRIMARY KEY, result TEXT NOT NULL, until INTEGER NOT NULL, accessed INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS exact_expiry ON exact(until);
            CREATE INDEX IF NOT EXISTS exact_recency ON exact(accessed);
            CREATE TABLE IF NOT EXISTS boundary(id INTEGER PRIMARY KEY, feature TEXT UNIQUE NOT NULL, shape TEXT NOT NULL, result TEXT NOT NULL, until INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS geometry_checked(feature TEXT PRIMARY KEY, until INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS seed(feature TEXT PRIMARY KEY, first_key TEXT NOT NULL,
                x1 REAL NOT NULL, y1 REAL NOT NULL, label TEXT NOT NULL, second_key TEXT, x2 REAL, y2 REAL,
                until INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS seed_first_key ON seed(first_key);
            CREATE INDEX IF NOT EXISTS seed_second_key ON seed(second_key);
            CREATE TRIGGER IF NOT EXISTS exact_seed_cleanup AFTER DELETE ON exact BEGIN
                DELETE FROM seed WHERE first_key=old.key OR second_key=old.key;
            END;
            CREATE VIRTUAL TABLE IF NOT EXISTS bounds USING rtree(id,min_x,max_x,min_y,max_y);
            PRAGMA user_version=1;")?;
        Ok(Self(db))
    }

    pub(super) fn exact(&self, key: &str, now: i64) -> rusqlite::Result<Option<Option<Label>>> {
        let value = self
            .0
            .query_row(
                "SELECT result FROM exact WHERE key=?1 AND until>?2",
                params![key, now],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        let value = value.and_then(|value| serde_json::from_str(&value).ok());
        if value.is_some() {
            let _ = self.0.execute(
                "UPDATE exact SET accessed=?2 WHERE key=?1",
                params![key, now],
            );
        }
        Ok(value)
    }

    pub(super) fn remember(&self, result: &Lookup) -> rusqlite::Result<()> {
        let now = now_ms();
        self.0.execute(
            "DELETE FROM exact WHERE key IN (SELECT key FROM exact WHERE until<=?1 LIMIT 32)",
            [now],
        )?;
        let write = || {
            self.0.execute(
                "INSERT OR REPLACE INTO exact VALUES (?1,?2,?3,?4)",
                params![
                    result.exact_key,
                    serde_json::to_string(&result.label).unwrap_or_default(),
                    now + if result.label.is_some() {
                        SUCCESS_TTL
                    } else {
                        DAY
                    },
                    now,
                ],
            )
        };
        if let Err(error) = write() {
            if error.sqlite_error_code() != Some(rusqlite::ErrorCode::DiskFull) {
                return Err(error);
            }
            self.evict_boundaries(now, true)?;
            self.0.execute(
                "DELETE FROM exact WHERE key IN (SELECT key FROM exact ORDER BY accessed LIMIT 16)",
                [],
            )?;
            write()?;
        }
        Ok(())
    }

    pub(super) fn note_seed(
        &self,
        label: &Label,
        key: &str,
        [x, y]: [f64; 2],
    ) -> rusqlite::Result<()> {
        let now = now_ms();
        let label_json = serde_json::to_string(label).unwrap_or_default();
        let tx = self.0.unchecked_transaction()?;
        // A locality can be renamed or its structured label can change.
        // Require two current, agreeing exact observations before spending
        // credits on geometry for that feature.
        tx.execute(
            "DELETE FROM seed WHERE feature=?1 AND (label<>?2 OR NOT EXISTS (
                 SELECT 1 FROM exact WHERE key=first_key AND until>?3 AND result=seed.label)
                 OR (second_key IS NOT NULL AND NOT EXISTS (
                 SELECT 1 FROM exact WHERE key=second_key AND until>?3 AND result=seed.label)))",
            params![label.feature, label_json, now],
        )?;
        tx.execute(
            "INSERT INTO seed(feature,first_key,x1,y1,label,until)
             SELECT ?1,?2,?3,?4,?5,0 WHERE NOT EXISTS(
                 SELECT 1 FROM geometry_checked WHERE feature=?1 AND until>?6)
             ON CONFLICT(feature) DO UPDATE SET second_key=excluded.first_key,
                 x2=excluded.x1,y2=excluded.y1
             WHERE seed.first_key<>excluded.first_key AND seed.second_key IS NULL",
            params![label.feature, key, x, y, label_json, now],
        )?;
        tx.commit()
    }

    pub(super) fn prune_seeds(&self, now: i64) -> rusqlite::Result<()> {
        self.0.execute(
            "DELETE FROM seed WHERE feature IN (
                SELECT feature FROM seed WHERE NOT EXISTS (
                    SELECT 1 FROM exact WHERE key=first_key AND until>?1 AND result=seed.label)
                OR (second_key IS NOT NULL AND NOT EXISTS (
                    SELECT 1 FROM exact WHERE key=second_key AND until>?1 AND result=seed.label))
                LIMIT 32)",
            [now],
        )?;
        Ok(())
    }

    pub(super) fn geometry_candidate(
        &self,
        now: i64,
    ) -> rusqlite::Result<Option<GeometryCandidate>> {
        self.prune_seeds(now)?;
        let tx = self.0.unchecked_transaction()?;
        let row = tx
            .query_row(
                "SELECT seed.feature,seed.label,x1,y1,x2,y2 FROM seed
                 JOIN exact AS first ON first.key=seed.first_key AND first.result=seed.label
                 JOIN exact AS second ON second.key=seed.second_key AND second.result=seed.label
                 WHERE seed.until<=?1 AND first.until>?1 AND second.until>?1
                 ORDER BY seed.until,seed.feature LIMIT 1",
                [now],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        [[row.get(2)?, row.get(3)?], [row.get(4)?, row.get(5)?]],
                    ))
                },
            )
            .optional()?;
        let Some((feature, label, points)) = row else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE seed SET until=?1 WHERE feature=?2",
            params![now + 3_600_000, feature],
        )?;
        tx.commit()?;
        Ok(serde_json::from_str(&label)
            .ok()
            .map(|label| (feature, label, points)))
    }

    pub(super) fn evict_boundaries(&self, now: i64, under_pressure: bool) -> rusqlite::Result<()> {
        let tx = self.0.unchecked_transaction()?;
        let removed = {
            let mut delete = tx.prepare(
                "DELETE FROM boundary WHERE id IN (
                SELECT id FROM boundary WHERE until<=?1 OR ?2 ORDER BY until LIMIT 16
            ) RETURNING id",
            )?;
            delete
                .query_map(params![now, under_pressure], |row| row.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in removed {
            tx.execute("DELETE FROM bounds WHERE id=?1", [id])?;
        }
        tx.execute(
            "DELETE FROM geometry_checked WHERE feature IN (
                 SELECT feature FROM geometry_checked WHERE until<=?1 LIMIT 32)",
            [now],
        )?;
        tx.commit()
    }

    pub(super) fn finish_boundary(&self, feature: &str, now: i64) -> rusqlite::Result<()> {
        let tx = self.0.unchecked_transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO geometry_checked VALUES(?1,?2)",
            params![feature, now + SUCCESS_TTL],
        )?;
        tx.execute("DELETE FROM seed WHERE feature=?1", [feature])?;
        tx.commit()
    }

    pub(super) fn add_boundary(
        &self,
        label: &Label,
        points: [[f64; 2]; 2],
        now: i64,
        body: &[u8],
    ) -> Option<()> {
        let feature = label.feature.as_deref()?;
        let document: Value = serde_json::from_slice(body).ok()?;
        let candidate = document["features"].as_array()?.iter().find(|entry| {
            entry["properties"]["place_id"] == feature
                && entry["properties"]["feature_type"] == "details"
        })?;
        let geometry = Shape::parse(&candidate["geometry"])?;
        let [min_x, max_x, min_y, max_y] = geometry.bounds()?;
        if !points
            .into_iter()
            .all(|[x, y]| geometry.contains(x, y) && !geometry.near_edge(x, y, None))
        {
            return None;
        }
        let shape = serde_json::to_string(&geometry).ok()?;
        let label = serde_json::to_string(label).ok()?;
        self.evict_boundaries(now, false).ok()?;
        let tx = self.0.unchecked_transaction().ok()?;
        let id: i64 = tx.query_row("INSERT INTO boundary(feature,shape,result,until) VALUES(?1,?2,?3,?4)
            ON CONFLICT(feature) DO UPDATE SET shape=excluded.shape,result=excluded.result,until=excluded.until RETURNING id",
            params![feature,shape,label,now+SUCCESS_TTL], |row| row.get(0)).ok()?;
        tx.execute(
            "INSERT OR REPLACE INTO bounds VALUES(?1,?2,?3,?4,?5)",
            params![id, min_x, max_x, min_y, max_y],
        )
        .ok()?;
        tx.commit().ok()
    }

    pub(super) fn containing(
        &self,
        x: f64,
        y: f64,
        now: i64,
        accuracy: Option<f64>,
    ) -> rusqlite::Result<Option<Label>> {
        let Some([margin_x, margin_y]) = edge_margin(y, accuracy) else {
            return Ok(None);
        };
        if x.abs() + margin_x >= 180.0 {
            return Ok(None);
        }
        let mut query = self.0.prepare(
            "SELECT shape,result FROM bounds JOIN boundary USING(id)
            WHERE min_x<=?1 AND max_x>=?2 AND min_y<=?3 AND max_y>=?4 AND until>?5 LIMIT 17",
        )?;
        let mut rows = query.query(params![
            x + margin_x,
            x - margin_x,
            y + margin_y,
            y - margin_y,
            now
        ])?;
        let mut selected = None;
        let mut candidates = 0;
        while let Some(row) = rows.next()? {
            candidates += 1;
            let shape = serde_json::from_str::<Shape>(&row.get::<_, String>(0)?).ok();
            let label = serde_json::from_str::<Label>(&row.get::<_, String>(1)?).ok();
            let (Some(shape), Some(label)) = (shape, label) else {
                return Ok(None);
            };
            if candidates > 16 || shape.near_edge(x, y, accuracy) {
                return Ok(None);
            }
            if shape.contains(x, y) && selected.replace(label).is_some() {
                return Ok(None);
            }
        }
        Ok(selected)
    }
}

pub fn forget(root: &Path, key: &str) -> bool {
    let path = root.join("capture-places-v1.sqlite3");
    !path.exists()
        || Cache::open(root).is_ok_and(|cache| {
            let clean = || -> rusqlite::Result<()> {
                let tx = cache.0.unchecked_transaction()?;
                tx.execute("DELETE FROM exact WHERE key=?1", [key])?;
                tx.execute(
                    "DELETE FROM seed WHERE first_key=?1 OR second_key=?1",
                    [key],
                )?;
                tx.commit()
            };
            clean().is_ok()
        })
}
