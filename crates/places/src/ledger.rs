//! Durable admission, quota and uncertain-attempt settlement.
use super::{DAY, geoapify_clock, now_ms, open, settings};
use agr_domain::jobs::PlaceBlock;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{
    ffi::{CStr, c_long},
    path::Path,
    time::Duration,
};

const DAILY: i64 = 3_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Usage {
    pub available: i64,
    pub next: Option<i64>,
    pub provider_retry_unknown: bool,
}
pub fn usage(directory: &Path) -> Option<Usage> {
    let path = directory.join("geoapify-usage.sqlite3");
    if !path.exists() {
        return Some(Usage {
            available: DAILY,
            next: None,
            provider_retry_unknown: false,
        });
    }
    if !settings::private_file(&path) {
        return None;
    }
    let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::ZERO).ok()?;
    // A previous ledger may predate the clock or in-flight accounting schema.
    // Initialize it locally before using it, with no provider request.
    let db = if db
        .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
        .ok()?
        == 0
    {
        let db = open(&path).ok()?;
        db.busy_timeout(Duration::ZERO).ok()?;
        initialize_ledger(&db).ok()?;
        db
    } else {
        db
    };
    let pending: bool = db
        .query_row("SELECT EXISTS(SELECT 1 FROM inflight)", [], |row| {
            row.get(0)
        })
        .ok()?;
    if pending && let Ok(_dispatch) = settings::lock_file(&directory.join("geoapify-dispatch.lock"))
    {
        let mut writable = open(&path).ok()?;
        writable.busy_timeout(Duration::ZERO).ok()?;
        recover_inflight(&mut writable).ok()?;
    }
    let now = ledger_time(&db)?;
    let (left, next) = availability(&db, now, 1).ok()?;
    let provider_retry_unknown = db
        .query_row("SELECT EXISTS(SELECT 1 FROM unknown_retry)", [], |row| {
            row.get(0)
        })
        .unwrap_or(false);
    Some(Usage {
        available: left,
        next: (next > now).then(|| now_ms().saturating_add(next - now)),
        provider_retry_unknown,
    })
}

pub(super) fn initialize_ledger(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS request (
        id INTEGER PRIMARY KEY, at INTEGER NOT NULL, cost INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS hold (id INTEGER PRIMARY KEY CHECK(id=1), until INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS unknown_retry (id INTEGER PRIMARY KEY CHECK(id=1));
        CREATE TABLE IF NOT EXISTS inflight (id INTEGER PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS clock (
            id INTEGER PRIMARY KEY CHECK(id=1), boot TEXT NOT NULL, wall INTEGER NOT NULL, uptime INTEGER NOT NULL);")?;
    let (boot, uptime) = boot_clock().ok_or(rusqlite::Error::InvalidQuery)?;
    // On reboot, advance only by known uptime from the most recent persisted
    // submission. A clock correction during downtime cannot release credits.
    db.execute(
        "INSERT INTO clock VALUES(1,?1,coalesce((SELECT max(at) FROM request),?2),?3)
         ON CONFLICT(id) DO UPDATE SET boot=excluded.boot,
         wall=max(clock.wall,excluded.wall), uptime=0 WHERE clock.boot<>excluded.boot",
        params![boot, now_ms(), uptime],
    )?;
    db.pragma_update(None, "user_version", 1)?;
    Ok(())
}

pub(super) fn recover_inflight(db: &mut Connection) -> rusqlite::Result<()> {
    // Holding the dispatch lock proves no live request owns these rows. A
    // crashed process may have sent the request, so retain it from recovery.
    let now = ledger_time(db).ok_or(rusqlite::Error::InvalidQuery)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "UPDATE request SET at=max(at,?1) WHERE id IN (SELECT id FROM inflight)",
        [now],
    )?;
    tx.execute("DELETE FROM inflight", [])?;
    tx.commit()
}

pub(super) fn settle_request(
    db: &mut Connection,
    id: i64,
    status: c_long,
    retry: c_long,
) -> Result<(), PlaceBlock> {
    let now = ledger_time(db).ok_or(PlaceBlock::Accounting)?;
    let mut settle = || -> rusqlite::Result<()> {
        let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if status < 0 {
            transaction.execute("DELETE FROM request WHERE id=?1", [id])?;
        } else {
            transaction.execute(
                "UPDATE request SET at=max(at,?2) WHERE id=?1",
                params![id, now],
            )?;
        }
        if matches!(status, 429 | 503) && retry >= 0 {
            let until = now.saturating_add(retry.saturating_mul(1000));
            transaction.execute(
                "INSERT INTO hold VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET until=max(until,excluded.until)",
                [until],
            )?;
        }
        if status == 429 && retry < 0 {
            transaction.execute("INSERT OR IGNORE INTO unknown_retry VALUES(1)", [])?;
        } else if status == 200 || (status == 429 && retry >= 0) {
            transaction.execute("DELETE FROM unknown_retry", [])?;
        }
        transaction.execute("DELETE FROM inflight WHERE id=?1", [id])?;
        transaction.commit()
    };
    settle().map_err(|_| PlaceBlock::Accounting)
}

fn boot_clock() -> Option<(String, i64)> {
    let mut boot = [0; 64];
    // The platform writes only to this fixed buffer.
    let uptime = unsafe { geoapify_clock(boot.as_mut_ptr(), boot.len()) };
    if uptime < 0 {
        return None;
    }
    let boot = CStr::from_bytes_until_nul(&boot.map(|byte| byte as u8))
        .ok()?
        .to_str()
        .ok()?
        .to_owned();
    Some((boot, uptime))
}

pub(super) fn ledger_time(db: &Connection) -> Option<i64> {
    let (boot, uptime) = boot_clock()?;
    let saved = db
        .query_row("SELECT boot,wall,uptime FROM clock WHERE id=1", [], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .ok()?;
    if saved.0 != boot {
        let last: Option<i64> = db
            .query_row("SELECT max(at) FROM request", [], |row| row.get(0))
            .ok()?;
        return Some(saved.1.max(last.unwrap_or(saved.1)).saturating_add(uptime));
    }
    (uptime >= saved.2).then_some(saved.1.saturating_add(uptime.saturating_sub(saved.2)))
}

pub(super) fn availability(db: &Connection, now: i64, cost: i64) -> rusqlite::Result<(i64, i64)> {
    let cutoff = now - DAY;
    let used: i64 = db.query_row(
        "SELECT coalesce(sum(cost),0) FROM request WHERE at>?1 OR id IN (SELECT id FROM inflight)",
        [cutoff],
        |r| r.get(0),
    )?;
    let available = (DAILY - used).max(0);
    let hold = db
        .query_row("SELECT until FROM hold WHERE id=1", [], |r| {
            r.get::<_, i64>(0)
        })
        .optional()?
        .unwrap_or(0);
    let next = if available < cost {
        db.query_row(
            "WITH active AS (
                SELECT id,cost,CASE WHEN id IN (SELECT id FROM inflight) THEN max(at,?2) ELSE at END AS at
                FROM request WHERE at>?1 OR id IN (SELECT id FROM inflight)
            ) SELECT min(at) FROM (
                SELECT at,sum(cost) OVER (ORDER BY at,id) AS released FROM active
            ) WHERE released>=?3",
            params![cutoff, now, cost - available],
            |r| r.get::<_, i64>(0),
        )? + DAY
    } else {
        now
    };
    Ok((available, hold.max(next)))
}

pub(super) fn reserve(
    db: &mut Connection,
    now: i64,
    cost: i64,
) -> Result<(Option<i64>, i64), PlaceBlock> {
    let mut operation = || -> rusqlite::Result<_> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (available, next) = availability(&tx, now, cost)?;
        if available < cost || next > now {
            return Ok(Err(if available < cost {
                PlaceBlock::Credits
            } else {
                PlaceBlock::Limited
            }));
        }
        let fifth = tx
            .query_row(
                "SELECT at FROM request WHERE at>?1 OR id IN (SELECT id FROM inflight) ORDER BY at DESC,id DESC LIMIT 1 OFFSET 4",
                [now - 1000],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        if let Some(fifth) = fifth {
            return Ok(Ok((None, fifth + 1000 - now)));
        }
        tx.execute("DELETE FROM request WHERE at<=?1", [now - DAY])?;
        tx.execute(
            "INSERT INTO request(at,cost) VALUES(?1,?2)",
            params![now, cost],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO inflight VALUES(?1)", [id])?;
        tx.commit()?;
        Ok(Ok((Some(id), 0)))
    };
    operation().map_err(|_| PlaceBlock::Accounting)?
}
