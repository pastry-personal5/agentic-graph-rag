//! Geoapify transport, app-local admission and per-library reuse.

use super::settings;
use agentic_graph_rag_core::{
    import::{Digest, Place},
    jobs::{Cancel, PlaceBlock},
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::{CStr, CString, c_char, c_long},
    fs::OpenOptions,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DAILY: i64 = 3_000;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Usage {
    pub available: i64,
    pub next: Option<i64>,
    pub provider_retry_unknown: bool,
}
const DAY: i64 = 86_400_000;
const SUCCESS_TTL: i64 = 30 * DAY;
const CACHE_BYTES: i64 = 128_000_000_000;
const REVERSE_BYTES: usize = 64 * 1024;
const GEOMETRY_BYTES: usize = 2 * 1024 * 1024;
const RETRY_WINDOW: Duration = Duration::from_secs(2);

unsafe extern "C" {
    fn geoapify_clock(boot: *mut c_char, capacity: usize) -> i64;
    fn geoapify_get(
        url: *const c_char,
        body: *mut u8,
        capacity: usize,
        length: *mut usize,
        retry_seconds: *mut c_long,
    ) -> c_long;
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Label {
    pub text: String,
    pub level: String,
    pub feature: Option<String>,
    pub attribution: Option<String>,
}

pub(crate) struct Lookup {
    pub label: Option<Label>,
    pub exact_key: String,
    seed: Option<[f64; 2]>,
    cacheable: bool,
}

#[cfg(test)]
type FixtureTransport = fn(&str) -> Result<Vec<u8>, PlaceBlock>;

pub(crate) struct Service {
    directory: PathBuf,
    config: PathBuf,
    key: Option<String>,
    lookups: Mutex<()>,
    #[cfg(test)]
    fixture: Option<FixtureTransport>,
}

fn configured_key(environment: Option<String>, config: &Path) -> Option<String> {
    environment
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
        .or_else(|| settings::geoapify_key(config))
}

pub(crate) fn has_configured_key(config: &Path) -> bool {
    configured_key(std::env::var("GEOAPIFY_API_KEY").ok(), config).is_some()
}

impl Service {
    pub fn new(directory: PathBuf, config: PathBuf) -> Self {
        let key = std::env::var("GEOAPIFY_API_KEY").ok();
        Self {
            directory,
            config,
            key,
            lookups: Mutex::new(()),
            #[cfg(test)]
            fixture: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn scripted(directory: PathBuf, fixture: FixtureTransport) -> Self {
        let mut service = Self::new(directory.clone(), directory.join("global_config.yaml"));
        service.key = Some("Synthetic-Geoapify".into());
        service.fixture = Some(fixture);
        service
    }

    pub fn has_key(&self) -> bool {
        self.credential().is_some()
    }

    fn credential(&self) -> Option<String> {
        configured_key(self.key.clone(), &self.config)
    }

    #[cfg(test)]
    fn lookup(
        &self,
        root: &Path,
        point: Place,
        accuracy: Option<f64>,
        cache_ready: bool,
        cancel: &Cancel,
        ready: impl Fn() -> bool,
    ) -> Result<Lookup, PlaceBlock> {
        if cache_ready && let Some(result) = self.reuse(root, point, accuracy) {
            return Ok(result);
        }
        self.lookup_provider(point, cache_ready, cancel, ready)
    }

    pub fn reuse(&self, root: &Path, point: Place, accuracy: Option<f64>) -> Option<Lookup> {
        let (lat, lon, exact_key) = coordinate_key(point);
        let cache = Cache::open(root).ok()?;
        let now = now_ms();
        if let Some(result) = cache.exact(&exact_key, now).ok().flatten() {
            return Some(Lookup {
                label: result,
                exact_key,
                seed: None,
                cacheable: false,
            });
        }
        if let Some(label) = cache.containing(lon, lat, now, accuracy).ok().flatten() {
            return Some(Lookup {
                label: Some(label),
                exact_key,
                seed: None,
                cacheable: false,
            });
        }
        None
    }

    pub fn lookup_provider(
        &self,
        point: Place,
        cache_ready: bool,
        cancel: &Cancel,
        ready: impl Fn() -> bool,
    ) -> Result<Lookup, PlaceBlock> {
        let _dispatch = self.lookups.lock().map_err(|_| PlaceBlock::Unavailable)?;
        let (lat, lon, exact_key) = coordinate_key(point);
        let key = escaped(&self.credential().ok_or(PlaceBlock::Credentials)?);
        let url = format!(
            "https://api.geoapify.com/v1/geocode/reverse?lat={lat}&lon={lon}&type=city&limit=1&format=json&apiKey={key}"
        );
        let mut attempts = 0;
        let mut remaining_wait = RETRY_WINDOW;
        let label = loop {
            attempts += 1;
            let reply = self.send(&url, 1, REVERSE_BYTES, cancel, &ready);
            let result = reply.and_then(parse_reverse);
            match result {
                Err(reason @ (PlaceBlock::Unavailable | PlaceBlock::Limited)) if attempts < 3 => {
                    let delay = Duration::from_millis(250 * attempts);
                    let delay = if reason == PlaceBlock::Limited {
                        let Some(wait) = self.retry_delay() else {
                            return Err(reason);
                        };
                        delay.max(wait)
                    } else {
                        delay
                    };
                    if delay > remaining_wait || !wait_for_retry(delay, cancel) {
                        return Err(reason);
                    }
                    remaining_wait -= delay;
                }
                result => break result?,
            }
        };
        Ok(Lookup {
            label,
            exact_key,
            seed: Some([lon, lat]),
            cacheable: cache_ready,
        })
    }

    pub fn remember(&self, root: &Path, result: &Lookup) {
        if !result.cacheable {
            return;
        }
        if let Ok(cache) = Cache::open(root)
            && cache.remember(result).is_ok()
            && let (Some(point), Some(label)) = (result.seed, result.label.as_ref())
            && label.level == "city"
            && label.feature.is_some()
        {
            let _ = cache.note_seed(label, &result.exact_key, point);
        }
    }

    pub fn enrich_boundary(&self, root: &Path, cancel: &Cancel) {
        if cancel.is_set()
            || !usage(&self.directory).is_some_and(|usage| {
                usage.available > 2 && usage.next.is_none() && !usage.provider_retry_unknown
            })
        {
            return;
        }
        let Ok(_dispatch) = self.lookups.try_lock() else {
            return;
        };
        let Some(key) = self.credential() else {
            return;
        };
        let Ok(cache) = Cache::open(root) else {
            return;
        };
        let now = now_ms();
        let Ok(Some((feature, label, seeds))) = cache.geometry_candidate(now) else {
            return;
        };
        let url = format!(
            "https://api.geoapify.com/v2/place-details?id={}&features=details,details.full_geometry&apiKey={}",
            escaped(&feature),
            escaped(&key)
        );
        if let Ok(body) = self.send(&url, 2, GEOMETRY_BYTES, cancel, || true)
            && !cancel.is_set()
        {
            let _ = cache.add_boundary(&label, seeds, now, &body);
            let _ = cache.finish_boundary(&feature, now);
        }
    }

    fn ledger(&self) -> rusqlite::Result<Connection> {
        let database = open(&self.directory.join("geoapify-usage.sqlite3"))?;
        initialize_ledger(&database)?;
        Ok(database)
    }

    fn retry_delay(&self) -> Option<Duration> {
        let database = self.ledger().ok()?;
        let now = ledger_time(&database)?;
        let (available, next) = availability(&database, now, 1).ok()?;
        (available > 0).then(|| Duration::from_millis(next.saturating_sub(now) as u64))
    }

    pub fn resume_ready(&self, reason: PlaceBlock) -> bool {
        match reason {
            PlaceBlock::Credentials | PlaceBlock::Rejected => self.has_key(),
            PlaceBlock::Credits | PlaceBlock::Limited => {
                usage(&self.directory).is_some_and(|usage| usage.next.is_none())
            }
            PlaceBlock::Unavailable | PlaceBlock::Accounting => true,
        }
    }

    pub fn cached(&self, root: &Path, point: Place, accuracy: Option<f64>) -> bool {
        if !root.join("capture-places-v1.sqlite3").exists() {
            return false;
        }
        self.reuse(root, point, accuracy).is_some()
    }

    fn send(
        &self,
        url: &str,
        cost: i64,
        maximum: usize,
        cancel: &Cancel,
        ready: impl FnOnce() -> bool,
    ) -> Result<Vec<u8>, PlaceBlock> {
        // Serialize the actual transport handoff across libraries and processes,
        // so a delayed reservation cannot bunch up with later submissions.
        let _dispatch = loop {
            if cancel.is_set() {
                return Err(PlaceBlock::Unavailable);
            }
            match settings::lock_file(&self.directory.join("geoapify-dispatch.lock")) {
                Ok(lock) => break lock,
                Err(super::Failure::Busy) if cost > 1 => return Err(PlaceBlock::Unavailable),
                Err(super::Failure::Busy) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => return Err(PlaceBlock::Accounting),
            }
        };
        #[cfg(test)]
        let fixture_url = url;
        let url = CString::new(url).map_err(|_| PlaceBlock::Unavailable)?;
        let mut database = self.ledger().map_err(|_| PlaceBlock::Accounting)?;
        recover_inflight(&mut database).map_err(|_| PlaceBlock::Accounting)?;
        let id = loop {
            if cancel.is_set() {
                return Err(PlaceBlock::Unavailable);
            }
            let now = ledger_time(&database).ok_or(PlaceBlock::Accounting)?;
            let (id, wait) = reserve(&mut database, now, cost)?;
            if let Some(id) = id {
                break id;
            }
            if cost > 1 {
                return Err(PlaceBlock::Unavailable);
            }
            std::thread::sleep(Duration::from_millis(wait.clamp(1, 100) as u64));
        };
        if cancel.is_set() || !ready() {
            settle_request(&mut database, id, -1, -1)?;
            return Err(PlaceBlock::Unavailable);
        }
        #[cfg(test)]
        if let Some(fixture) = self.fixture {
            let result = fixture(fixture_url);
            let status = match &result {
                Ok(_) => 200,
                Err(PlaceBlock::Limited) => 429,
                Err(PlaceBlock::Rejected) => 403,
                Err(_) => 0,
            };
            settle_request(&mut database, id, status, -1)?;
            return result;
        }
        let mut body = vec![0; maximum];
        let mut length = 0;
        let mut retry = -1;
        let status = if cancel.is_set() {
            -1
        } else {
            // The live buffers remain valid for the full, synchronous request.
            unsafe {
                geoapify_get(
                    url.as_ptr(),
                    body.as_mut_ptr(),
                    maximum,
                    &mut length,
                    &mut retry,
                )
            }
        };
        settle_request(&mut database, id, status, retry)?;
        body.truncate(length);
        match status {
            200 => Ok(body),
            401 | 403 => Err(PlaceBlock::Rejected),
            429 => Err(PlaceBlock::Limited),
            503 if retry >= 0 => Err(PlaceBlock::Limited),
            _ => Err(PlaceBlock::Unavailable),
        }
    }
}

fn wait_for_retry(delay: Duration, cancel: &Cancel) -> bool {
    let started = std::time::Instant::now();
    while !cancel.is_set() {
        let remaining = delay.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return true;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    }
    false
}

pub(crate) fn usage(directory: &Path) -> Option<Usage> {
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

fn initialize_ledger(db: &Connection) -> rusqlite::Result<()> {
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

fn recover_inflight(db: &mut Connection) -> rusqlite::Result<()> {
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

fn settle_request(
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

fn ledger_time(db: &Connection) -> Option<i64> {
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

fn availability(db: &Connection, now: i64, cost: i64) -> rusqlite::Result<(i64, i64)> {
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

fn reserve(db: &mut Connection, now: i64, cost: i64) -> Result<(Option<i64>, i64), PlaceBlock> {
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

fn open(path: &Path) -> rusqlite::Result<Connection> {
    if !path.exists() {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
        {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(rusqlite::Error::InvalidPath(path.into())),
        }
    }
    if !settings::private_file(path) {
        return Err(rusqlite::Error::InvalidPath(path.into()));
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(Duration::from_secs(2))?;
    Ok(db)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn coordinate_key(point: Place) -> (f64, f64, String) {
    let lat = if point.latitude == 0.0 {
        0.0
    } else {
        point.latitude
    };
    let lon = match point.longitude {
        0.0 => 0.0,
        -180.0 => 180.0,
        value => value,
    };
    let key = Digest::of(format!("geoapify-city-default-v1:{lat},{lon}").as_bytes()).to_string();
    (lat, lon, key)
}

fn escaped(text: &str) -> String {
    use std::fmt::Write;
    let mut output = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            output.push(char::from(byte));
        } else {
            let _ = write!(output, "%{byte:02X}");
        }
    }
    output
}

fn parse_reverse(body: Vec<u8>) -> Result<Option<Label>, PlaceBlock> {
    let json: Value = serde_json::from_slice(&body).map_err(|_| PlaceBlock::Unavailable)?;
    let results = json["results"].as_array().ok_or(PlaceBlock::Unavailable)?;
    let mut selected = None;
    for row in results {
        if !row.is_object()
            || row
                .get("datasource")
                .is_some_and(|value| !value.is_null() && !value.is_object())
            || ["city", "state", "country", "result_type", "place_id"]
                .iter()
                .any(|field| invalid_text(&row[*field]))
            || invalid_text(&row["datasource"]["attribution"])
        {
            return Err(PlaceBlock::Unavailable);
        }
        let coordinates = row["lat"].as_f64().zip(row["lon"].as_f64());
        if (row.get("lat").is_some() || row.get("lon").is_some())
            && coordinates
                .and_then(|(lat, lon)| Place::new(lat, lon, None))
                .is_none()
        {
            return Err(PlaceBlock::Unavailable);
        }
        if !["city", "state", "country", "result_type"]
            .into_iter()
            .any(|key| row.get(key).is_some_and(Value::is_string))
            && coordinates.is_none()
        {
            return Err(PlaceBlock::Unavailable);
        }
        let mut parts = Vec::new();
        let mut level = "";
        for field in ["city", "state", "country"] {
            if let Some(text) = field_text(row, field) {
                if parts.is_empty() {
                    level = field;
                }
                if !parts
                    .iter()
                    .any(|existing: &String| existing.to_lowercase() == text.to_lowercase())
                {
                    parts.push(text);
                }
            }
        }
        if !parts.is_empty() && selected.is_none() {
            selected = Some(Label {
                text: parts.join(", "),
                level: level.into(),
                feature: field_text(row, "place_id").filter(|_| row["result_type"] == level),
                attribution: field_text(&row["datasource"], "attribution"),
            });
        }
    }
    Ok(selected)
}

fn field_text(row: &Value, key: &str) -> Option<String> {
    let text = row[key].as_str()?.trim();
    (!text.is_empty() && text.len() <= 512 && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

fn invalid_text(value: &Value) -> bool {
    !value.is_null()
        && value
            .as_str()
            .is_none_or(|text| text.len() > 512 || text.chars().any(char::is_control))
}

type GeometryCandidate = (String, Label, [[f64; 2]; 2]);

struct Cache(Connection);

impl Cache {
    fn open(root: &Path) -> rusqlite::Result<Self> {
        Self::with_limit(root, CACHE_BYTES)
    }

    fn with_limit(root: &Path, capacity: i64) -> rusqlite::Result<Self> {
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

    fn exact(&self, key: &str, now: i64) -> rusqlite::Result<Option<Option<Label>>> {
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

    fn remember(&self, result: &Lookup) -> rusqlite::Result<()> {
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

    fn note_seed(&self, label: &Label, key: &str, [x, y]: [f64; 2]) -> rusqlite::Result<()> {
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

    fn prune_seeds(&self, now: i64) -> rusqlite::Result<()> {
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

    fn geometry_candidate(&self, now: i64) -> rusqlite::Result<Option<GeometryCandidate>> {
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

    fn evict_boundaries(&self, now: i64, under_pressure: bool) -> rusqlite::Result<()> {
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

    fn finish_boundary(&self, feature: &str, now: i64) -> rusqlite::Result<()> {
        let tx = self.0.unchecked_transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO geometry_checked VALUES(?1,?2)",
            params![feature, now + SUCCESS_TTL],
        )?;
        tx.execute("DELETE FROM seed WHERE feature=?1", [feature])?;
        tx.commit()
    }

    fn add_boundary(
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

    fn containing(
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

type Ring = Vec<[f64; 2]>;
type Polygon = Vec<Ring>;

#[derive(Deserialize, Serialize)]
struct Shape(Vec<Polygon>);

impl Shape {
    fn parse(value: &Value) -> Option<Self> {
        let coordinates = value["coordinates"].clone();
        let parts: Vec<Polygon> = match value["type"].as_str()? {
            "Polygon" => vec![serde_json::from_value(coordinates).ok()?],
            "MultiPolygon" => serde_json::from_value(coordinates).ok()?,
            _ => return None,
        };
        let mut count = 0;
        for polygon in &parts {
            if polygon.is_empty() {
                return None;
            }
            for ring in polygon {
                count += ring.len();
                if ring.len() < 4 || ring.first() != ring.last() || count > 50_000 {
                    return None;
                }
            }
        }
        Some(Self(parts))
    }

    fn bounds(&self) -> Option<[f64; 4]> {
        let mut bounds = [180.0_f64, -180.0_f64, 90.0_f64, -90.0_f64];
        for &[x, y] in self.0.iter().flatten().flatten() {
            if !(-180.0..=180.0).contains(&x) || !(-85.0..=85.0).contains(&y) {
                return None;
            }
            bounds = [
                bounds[0].min(x),
                bounds[1].max(x),
                bounds[2].min(y),
                bounds[3].max(y),
            ];
        }
        (bounds[1] > bounds[0] && bounds[3] > bounds[2] && bounds[1] - bounds[0] < 180.0)
            .then_some(bounds)
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        let inside = |ring: &Ring| {
            ring.windows(2).fold(false, |hit, edge| {
                let [[a, b], [c, d]] = [edge[0], edge[1]];
                hit ^ ((b > y) != (d > y) && x < (c - a) * (y - b) / (d - b) + a)
            })
        };
        self.0.iter().any(|polygon| {
            polygon.first().is_some_and(inside) && !polygon.iter().skip(1).any(inside)
        })
    }

    fn near_edge(&self, x: f64, y: f64, accuracy: Option<f64>) -> bool {
        let Some([margin_x, margin_y]) = edge_margin(y, accuracy) else {
            return true;
        };
        self.0.iter().flatten().any(|ring| {
            ring.windows(2).any(|edge| {
                let [[a, b], [c, d]] = [edge[0], edge[1]];
                if x < a.min(c) - margin_x
                    || x > a.max(c) + margin_x
                    || y < b.min(d) - margin_y
                    || y > b.max(d) + margin_y
                {
                    return false;
                }
                let ax = (a - x) / margin_x;
                let ay = (b - y) / margin_y;
                let dx = (c - a) / margin_x;
                let dy = (d - b) / margin_y;
                let length = dx * dx + dy * dy;
                let fraction = if length > 0.0 {
                    (-(ax * dx + ay * dy) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (ax + fraction * dx).hypot(ay + fraction * dy) <= 2.0_f64.sqrt()
            })
        })
    }
}

fn edge_margin(y: f64, accuracy: Option<f64>) -> Option<[f64; 2]> {
    // A conservative radius for fixes that give no horizontal accuracy.
    let margin_y = accuracy.map_or(0.01, |meters| (meters / 110_000.0).max(0.0001));
    (y.abs() + margin_y < 85.0).then(|| {
        let margin_x = margin_y / (y.abs() + margin_y).to_radians().cos();
        [margin_x, margin_y]
    })
}

pub(super) fn forget(root: &Path, key: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use crate::takeout_import::fixtures::TempDirectory;

    #[test]
    #[ignore = "requires the configured Geoapify Free credential and HTTPS access"]
    fn geoapify_qualifies_one_public_coordinate() {
        let scratch = TempDirectory::new();
        let config = std::path::absolute("config/global_config.yaml").unwrap();
        let service = Service::new(scratch.0.clone(), config);
        let key = escaped(&service.credential().expect("Geoapify key is unavailable"));
        let url = format!(
            "https://api.geoapify.com/v1/geocode/reverse?lat=52.5200&lon=13.4050&type=city&limit=1&format=json&apiKey={key}"
        );
        let body = service
            .send(&url, 1, REVERSE_BYTES, &Cancel::default(), || true)
            .expect("public Geoapify lookup");
        let label = parse_reverse(body).unwrap().expect("public place");
        assert!(label.text.contains("Berlin"));
        assert_eq!(
            usage(&scratch.0),
            Some(Usage {
                available: 2999,
                next: None,
                provider_retry_unknown: false
            })
        );
    }

    #[test]
    fn credential_precedence_ignores_blank_environment() {
        let root = TempDirectory::new();
        let config = root.0.join("global_config.yaml");
        settings::write_private(
            &root.0,
            "global_config.yaml",
            b"config: {backend: {geoapify: {api_key: 'Synthetic-YAML'}}}",
        )
        .unwrap();
        assert_eq!(
            configured_key(Some(" Synthetic-ENV ".into()), &config).as_deref(),
            Some("Synthetic-ENV")
        );
        assert_eq!(
            configured_key(Some(" ".into()), &config).as_deref(),
            Some("Synthetic-YAML")
        );
        assert_eq!(configured_key(None, &root.0.join("missing")), None);
        for invalid in [
            "[]",
            "config: {backend: {geoapify: {api_key: 15}}}",
            "config: {backend: {geoapify: {api_key: ' '}}}",
        ] {
            settings::write_private(&root.0, "global_config.yaml", invalid.as_bytes()).unwrap();
            assert_eq!(configured_key(None, &config), None);
        }
    }

    #[test]
    fn usage_recovers_a_legacy_ledger_and_uncertain_submissions() {
        let root = TempDirectory::new();
        let path = root.0.join("geoapify-usage.sqlite3");
        let db = open(&path).unwrap();
        db.execute_batch("CREATE TABLE request(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, cost INTEGER NOT NULL);").unwrap();
        db.execute("INSERT INTO request(at,cost) VALUES(?1,2)", [now_ms()])
            .unwrap();
        drop(db);
        assert_eq!(usage(&root.0).unwrap().available, 2998);
        let mut db = open(&path).unwrap();
        let now = ledger_time(&db).unwrap();
        let id = reserve(&mut db, now, 1).unwrap().0.unwrap();
        settle_request(&mut db, id, -1, -1).unwrap();
        assert_eq!(usage(&root.0).unwrap().available, 2998);
        let id = reserve(&mut db, now, 1).unwrap().0.unwrap();
        // Simulate a crash after reserving: the next usage observation can
        // reconcile because the dispatch lock is no longer held.
        drop(db);
        assert_eq!(usage(&root.0).unwrap().available, 2997);
        let mut db = open(&path).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM inflight", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            db.query_row("SELECT cost FROM request WHERE id=?1", [id], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let id = reserve(&mut db, now, 1).unwrap().0.unwrap();
        settle_request(&mut db, id, 429, -1).unwrap();
        let display = usage(&root.0).unwrap();
        assert_eq!(display.available, 2996);
        assert!(display.next.is_none());
        assert!(display.provider_retry_unknown);
        let id = reserve(&mut db, now, 2).unwrap().0.unwrap();
        settle_request(&mut db, id, 429, 60).unwrap();
        let display = usage(&root.0).unwrap();
        assert_eq!(display.available, 2994);
        assert!(display.next.unwrap() > now_ms());
        assert!(!display.provider_retry_unknown);
        assert_eq!(reserve(&mut db, now, 1), Err(PlaceBlock::Limited));
    }

    #[test]
    fn cache_reopens_with_exact_and_spatial_reuse_under_a_small_cap() {
        let root = TempDirectory::new();
        let label = Label {
            text: "Test City".into(),
            level: "city".into(),
            feature: Some("test".into()),
            attribution: None,
        };
        const CAP: i64 = 300_000;
        let cache = Cache::with_limit(&root.0, CAP).unwrap();
        let result = Lookup {
            label: Some(label.clone()),
            exact_key: "exact".into(),
            seed: None,
            cacheable: true,
        };
        cache.remember(&result).unwrap();
        let body = json!({"features":[{"properties":{"place_id":"test","feature_type":"details"},
            "geometry":{"type":"Polygon","coordinates":[[[0.0,0.0],[1.0,0.0],[1.0,1.0],[0.0,1.0],[0.0,0.0]]]}}]});
        cache
            .add_boundary(
                &label,
                [[0.3, 0.3], [0.4, 0.4]],
                now_ms(),
                body.to_string().as_bytes(),
            )
            .unwrap();
        drop(cache);
        let cache = Cache::with_limit(&root.0, CAP).unwrap();
        assert_eq!(
            cache
                .exact("exact", now_ms())
                .unwrap()
                .unwrap()
                .unwrap()
                .text,
            "Test City"
        );
        assert_eq!(
            cache
                .containing(0.5, 0.5, now_ms(), None)
                .unwrap()
                .unwrap()
                .text,
            "Test City"
        );
        assert!(
            cache
                .containing(0.0, 0.5, now_ms(), None)
                .unwrap()
                .is_none()
        );
        let overlap = Label {
            feature: Some("overlap".into()),
            ..label.clone()
        };
        let overlapping = body.to_string().replace("\"test\"", "\"overlap\"");
        cache
            .add_boundary(
                &overlap,
                [[0.3, 0.3], [0.4, 0.4]],
                now_ms(),
                overlapping.as_bytes(),
            )
            .unwrap();
        assert!(
            cache
                .containing(0.5, 0.5, now_ms(), None)
                .unwrap()
                .is_none()
        );
        assert!(
            cache
                .exact("exact", now_ms() + SUCCESS_TTL + 1)
                .unwrap()
                .is_none()
        );
        let no_match = Lookup {
            label: None,
            exact_key: "no-match".into(),
            seed: None,
            cacheable: true,
        };
        cache.remember(&no_match).unwrap();
        assert!(matches!(
            cache.exact("no-match", now_ms()).unwrap(),
            Some(None)
        ));
        assert!(
            cache
                .exact("no-match", now_ms() + DAY + 1)
                .unwrap()
                .is_none()
        );
        for sequence in 0..150 {
            let result = Lookup {
                label: Some(Label {
                    text: "A".repeat(1200),
                    ..label.clone()
                }),
                exact_key: format!("coordinate-{sequence}"),
                seed: None,
                cacheable: true,
            };
            cache.remember(&result).unwrap();
            let total = std::fs::read_dir(&root.0)
                .unwrap()
                .map(|entry| entry.unwrap().metadata().unwrap().len())
                .sum::<u64>();
            assert!(total <= CAP as u64);
        }
        // Inspect the rollback journal while a transaction still owns it.
        // SQLite's page cap covers indexes as well as table data.
        let transaction = cache.0.unchecked_transaction().unwrap();
        transaction
            .execute("UPDATE exact SET accessed=accessed+1", [])
            .unwrap();
        assert!(root.0.join("capture-places-v1.sqlite3-journal").exists());
        let peak = std::fs::read_dir(&root.0)
            .unwrap()
            .map(|entry| entry.unwrap().metadata().unwrap().len())
            .sum::<u64>();
        assert!(peak <= CAP as u64);
        transaction.rollback().unwrap();
        assert!(forget(&root.0, "coordinate-149"));
        assert!(cache.exact("coordinate-149", now_ms()).unwrap().is_none());
        drop(cache);
        std::thread::scope(|scope| {
            for worker in 0..2 {
                let root = &root.0;
                let label = &label;
                scope.spawn(move || {
                    for index in 0..20 {
                        // Match the library runner's cross-process writer gate.
                        let _lock = loop {
                            match settings::lock_file(&root.join("capture-place.lock")) {
                                Ok(lock) => break lock,
                                Err(super::super::Failure::Busy) => std::thread::yield_now(),
                                Err(error) => panic!("cache lock: {error:?}"),
                            }
                        };
                        let cache = Cache::with_limit(root, CAP).unwrap();
                        let result = Lookup {
                            label: Some(label.clone()),
                            exact_key: format!("worker-{worker}-{index}"),
                            seed: None,
                            cacheable: true,
                        };
                        cache.remember(&result).unwrap();
                        let total = std::fs::read_dir(root)
                            .unwrap()
                            .map(|entry| entry.unwrap().metadata().unwrap().len())
                            .sum::<u64>();
                        assert!(total <= CAP as u64);
                    }
                });
            }
        });
    }

    #[test]
    fn repeated_verified_locality_reduces_required_reverse_requests() {
        let root = TempDirectory::new();
        let service = Service::scripted(root.0.clone(), |url| {
            if url.contains("/v2/place-details") {
                return Ok(br#"{"features":[{"properties":{"place_id":"fixture","feature_type":"details"},"geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1],[0,0]]]}}]}"#.to_vec());
            }
            Ok(br#"{"results":[{"city":"Fixture City","result_type":"city","place_id":"fixture"}]}"#.to_vec())
        });
        let cancel = Cancel::default();
        for lon in [0.15, 0.25] {
            let point = Place::new(0.5, lon, None).unwrap();
            let result = service
                .lookup(&root.0, point, None, true, &cancel, || true)
                .unwrap();
            service.remember(&root.0, &result);
        }
        assert_eq!(usage(&root.0).unwrap().available, 2998);
        service.enrich_boundary(&root.0, &cancel);
        assert_eq!(usage(&root.0).unwrap().available, 2996);
        for lon in [0.35, 0.45, 0.55, 0.65, 0.75] {
            let point = Place::new(0.5, lon, None).unwrap();
            let result = service
                .lookup(&root.0, point, None, true, &cancel, || true)
                .unwrap();
            assert_eq!(result.label.unwrap().text, "Fixture City");
        }
        assert_eq!(usage(&root.0).unwrap().available, 2996);
        let ledger = service.ledger().unwrap();
        ledger
            .execute(
                "INSERT INTO request(at,cost) VALUES(?1,2996)",
                [ledger_time(&ledger).unwrap()],
            )
            .unwrap();
        assert_eq!(usage(&root.0).unwrap().available, 0);
        let reopened = Service::scripted(root.0.clone(), |_| {
            panic!("cache hit must not send a request")
        });
        for lon in [0.15, 0.85] {
            let result = reopened
                .lookup(
                    &root.0,
                    Place::new(0.5, lon, None).unwrap(),
                    None,
                    true,
                    &cancel,
                    || true,
                )
                .unwrap();
            assert_eq!(result.label.unwrap().text, "Fixture City");
        }
        assert!(matches!(
            reopened.lookup(
                &root.0,
                Place::new(5.0, 5.0, None).unwrap(),
                None,
                true,
                &cancel,
                || true
            ),
            Err(PlaceBlock::Credits)
        ));
        let mut offline = reopened;
        offline.key = None;
        let point = Place::new(0.5, 0.15, None).unwrap();
        assert!(offline.cached(&root.0, point, None));
        assert!(
            offline
                .lookup(&root.0, point, None, true, &cancel, || true)
                .is_ok()
        );
        assert!(matches!(
            offline.lookup(
                &root.0,
                Place::new(5.0, 5.0, None).unwrap(),
                None,
                true,
                &cancel,
                || true
            ),
            Err(PlaceBlock::Credentials)
        ));
    }

    #[test]
    fn rejects_a_malformed_response_without_caching_a_no_match() {
        for body in [
            r#"[]"#,
            r#"{"results":[null]}"#,
            r#"{"results":[{"city":15}]}"#,
            r#"{"results":[{"result_type":15}]}"#,
            r#"{"results":[{"result_type":"city","city":"\u0000"}]}"#,
            r#"{"results":[{"city":"Fixture","datasource":{"attribution":15}}]}"#,
            r#"{"results":[{"lat":0}]}"#,
            r#"{"results":[{"country":"Fixture","lat":100,"lon":0}]}"#,
            r#"{"results":[{"city":"Truncated"}"#,
        ] {
            assert!(matches!(
                parse_reverse(body.as_bytes().to_vec()),
                Err(PlaceBlock::Unavailable)
            ));
        }
        assert!(
            parse_reverse(br#"{"results":[]}"#.to_vec())
                .unwrap()
                .is_none()
        );
        let result = parse_reverse(br#"{"results":[{"city":"Busan","state":"Busan","country":"South Korea","result_type":"city","place_id":"point"}]}"#.to_vec())
            .unwrap().unwrap();
        assert_eq!(result.text, "Busan, South Korea");
        assert_eq!(result.feature.as_deref(), Some("point"));
        let root = TempDirectory::new();
        let service = Service::scripted(root.0.clone(), |_| Ok(br#"{"results":["#.to_vec()));
        let point = Place::new(0.0, 0.0, None).unwrap();
        assert!(matches!(
            service.lookup(&root.0, point, None, true, &Cancel::default(), || true),
            Err(PlaceBlock::Unavailable)
        ));
        assert_eq!(usage(&root.0).unwrap().available, 2997);
        assert!(!service.cached(&root.0, point, None));
    }

    #[test]
    fn temporary_throttling_retries_but_long_holds_preserve_the_stop() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
        let root = TempDirectory::new();
        let service = Service::scripted(root.0.clone(), |_| {
            if ATTEMPTS.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(PlaceBlock::Limited)
            } else {
                Ok(br#"{"results":[]}"#.to_vec())
            }
        });
        let mut db = service.ledger().unwrap();
        let now = ledger_time(&db).unwrap();
        let id = reserve(&mut db, now, 1).unwrap().0.unwrap();
        settle_request(&mut db, id, 429, 60).unwrap();
        let point = Place::new(1.0, 2.0, None).unwrap();
        assert!(matches!(
            service.lookup(&root.0, point, None, true, &Cancel::default(), || true),
            Err(PlaceBlock::Limited)
        ));
        assert_eq!(ATTEMPTS.load(Ordering::SeqCst), 0);
        db.execute("UPDATE hold SET until=?1", [ledger_time(&db).unwrap() + 50])
            .unwrap();
        assert!(
            service
                .lookup(&root.0, point, None, true, &Cancel::default(), || true)
                .is_ok()
        );
        assert_eq!(ATTEMPTS.load(Ordering::SeqCst), 2);
        assert_eq!(usage(&root.0).unwrap().available, 2997);
        assert!(!usage(&root.0).unwrap().provider_retry_unknown);
    }

    #[test]
    fn boundary_seeds_require_current_agreeing_exact_results() {
        let root = TempDirectory::new();
        let cache = Cache::open(&root.0).unwrap();
        let label = Label {
            text: "Original City".into(),
            level: "city".into(),
            feature: Some("fixture".into()),
            attribution: None,
        };
        let changed = Label {
            text: "Renamed City".into(),
            ..label.clone()
        };
        let remember = |key: &str, label: &Label, point| {
            cache
                .remember(&Lookup {
                    label: Some(label.clone()),
                    exact_key: key.into(),
                    seed: Some(point),
                    cacheable: true,
                })
                .unwrap();
            cache.note_seed(label, key, point).unwrap();
        };
        remember("first", &label, [0.1, 0.2]);
        remember("second", &changed, [0.3, 0.4]);
        assert!(cache.geometry_candidate(now_ms()).unwrap().is_none());
        remember("third", &changed, [0.5, 0.6]);
        cache
            .0
            .execute("UPDATE exact SET until=0 WHERE key='second'", [])
            .unwrap();
        assert!(cache.geometry_candidate(now_ms()).unwrap().is_none());
        remember("fourth", &changed, [0.6, 0.7]);
        remember("fifth", &changed, [0.7, 0.8]);
        assert!(cache.geometry_candidate(now_ms()).unwrap().is_some());
        cache
            .0
            .execute("DELETE FROM exact WHERE key='fourth'", [])
            .unwrap();
        assert_eq!(
            cache
                .0
                .query_row("SELECT count(*) FROM seed", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn optional_geometry_failure_preserves_exact_reuse_and_does_not_block_new_points() {
        let root = TempDirectory::new();
        let service = Service::scripted(root.0.clone(), |url| {
            if url.contains("/v2/place-details") {
                return Err(PlaceBlock::Unavailable);
            }
            Ok(br#"{"results":[{"city":"Fixture City","result_type":"city","place_id":"fixture"}]}"#.to_vec())
        });
        let cancel = Cancel::default();
        for lon in [2.0, 22.0] {
            let result = service
                .lookup(
                    &root.0,
                    Place::new(1.0, lon, None).unwrap(),
                    None,
                    true,
                    &cancel,
                    || true,
                )
                .unwrap();
            service.remember(&root.0, &result);
        }
        service.enrich_boundary(&root.0, &cancel);
        assert_eq!(usage(&root.0).unwrap().available, 2996);
        service.enrich_boundary(&root.0, &cancel);
        let result = service
            .lookup(
                &root.0,
                Place::new(1.0, 42.0, None).unwrap(),
                None,
                true,
                &cancel,
                || true,
            )
            .unwrap();
        service.remember(&root.0, &result);
        assert_eq!(usage(&root.0).unwrap().available, 2995);
        for lon in [2.0, 22.0, 42.0] {
            assert!(service.cached(&root.0, Place::new(1.0, lon, None).unwrap(), None));
            assert!(
                service
                    .lookup(
                        &root.0,
                        Place::new(1.0, lon, None).unwrap(),
                        None,
                        true,
                        &cancel,
                        || true
                    )
                    .is_ok()
            );
        }
        assert_eq!(usage(&root.0).unwrap().available, 2995);
    }

    #[test]
    fn shared_admission_respects_cost_pacing_and_expiry() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE request(id INTEGER PRIMARY KEY,at INTEGER,cost INTEGER);
            CREATE TABLE hold(id INTEGER PRIMARY KEY,until INTEGER);
            CREATE TABLE inflight(id INTEGER PRIMARY KEY);",
        )
        .unwrap();
        for _ in 0..5 {
            assert!(reserve(&mut db, 4_000, 1).unwrap().0.is_some());
            db.execute("DELETE FROM inflight", []).unwrap();
        }
        assert_eq!(reserve(&mut db, 4_999, 1), Ok((None, 1)));
        assert!(reserve(&mut db, 5_000, 1).unwrap().0.is_some());
        db.execute("DELETE FROM inflight", []).unwrap();
        db.execute("INSERT INTO request(at,cost) VALUES(5_000,2993)", [])
            .unwrap();
        assert_eq!(reserve(&mut db, 6_000, 2), Err(PlaceBlock::Credits));
        assert_eq!(availability(&db, 6_000, 2).unwrap(), (1, DAY + 4_000));
        assert!(reserve(&mut db, DAY + 4_000, 2).unwrap().0.is_some());
    }

    #[test]
    fn separate_processes_share_admission_across_keys_and_library_caches() {
        const FIXTURE: &str = "AGR_M34_QUOTA_PROCESS_FIXTURE";
        const NAME: &str = "local_library::geoapify::tests::separate_processes_share_admission_across_keys_and_library_caches";
        if let Some(directory) = std::env::var_os(FIXTURE) {
            let directory = PathBuf::from(directory);
            let library = directory.join(format!("library-{}", std::process::id()));
            std::fs::create_dir(&library).unwrap();
            let mut service = Service::scripted(directory, |_| Ok(br#"{"results":[]}"#.to_vec()));
            service.key = Some(format!("Synthetic-{}", std::process::id()));
            for lon in [1.0, 2.0, 3.0] {
                let result = service
                    .lookup(
                        &library,
                        Place::new(1.0, lon, None).unwrap(),
                        None,
                        true,
                        &Cancel::default(),
                        || true,
                    )
                    .unwrap();
                service.remember(&library, &result);
            }
            return;
        }
        let root = TempDirectory::new();
        let service = Service::scripted(root.0.clone(), |_| {
            panic!("quota must prevent the optional request")
        });
        let db = service.ledger().unwrap();
        let now = ledger_time(&db).unwrap();
        db.execute("INSERT INTO request(at,cost) VALUES(?1,2993)", [now - 2000])
            .unwrap();
        let child = || {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--quiet"])
                .env(FIXTURE, &root.0)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut first = child();
        let mut second = child();
        assert!(first.wait().unwrap().success());
        assert!(second.wait().unwrap().success());
        let times = db
            .prepare("SELECT at FROM request WHERE cost=1 ORDER BY at")
            .unwrap()
            .query_map([], |row| row.get::<_, i64>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(times.len(), 6);
        assert!(times[5] - times[0] >= 1000);
        assert_eq!(usage(&root.0).unwrap().available, 1);
        assert_eq!(
            service.send(
                "https://api.geoapify.com/v2/place-details",
                2,
                GEOMETRY_BYTES,
                &Cancel::default(),
                || true
            ),
            Err(PlaceBlock::Credits)
        );
    }

    #[test]
    fn geographic_reuse_requires_safe_containment_and_avoids_holes() {
        let shape = Shape::parse(&json!({"type":"Polygon","coordinates":[
            [[0.0,0.0],[1.0,0.0],[1.0,1.0],[0.0,1.0],[0.0,0.0]],
            [[0.4,0.4],[0.6,0.4],[0.6,0.6],[0.4,0.6],[0.4,0.4]]
        ]}))
        .unwrap();
        assert_eq!(shape.bounds(), Some([0.0, 1.0, 0.0, 1.0]));
        assert!(shape.contains(0.1, 0.3));
        assert!(!shape.contains(0.5, 0.5));
        assert!(!shape.contains(1.1, 0.3));
        assert!(shape.near_edge(0.005, 0.2, None));
        assert!(shape.near_edge(0.399, 0.5, None));
        assert!(!shape.near_edge(0.1, 0.3, None));
        assert!(edge_margin(88.0, None).is_none());
        let across_antimeridian = Shape::parse(&json!({"type":"Polygon","coordinates":[[[179.0,0.0],[-179.0,0.0],[-179.0,1.0],[179.0,1.0],[179.0,0.0]]]})).unwrap();
        assert!(across_antimeridian.bounds().is_none());
        let east = coordinate_key(Place::new(0.0, 180.0, None).unwrap()).2;
        let west = coordinate_key(Place::new(-0.0, -180.0, None).unwrap()).2;
        assert_eq!(east, west);
    }
}
