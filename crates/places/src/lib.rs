//! Capture-place lookup through Geoapify: HTTPS transport, app-local request
//! admission and quota, and the per-library reverse-geocode cache. `web` sends
//! Analyze's text searches over the same transport.

mod cache;
mod geometry;
mod ledger;
pub mod web;
use cache::Cache;
pub use cache::forget;
pub use ledger::{Usage, usage};
use ledger::{
    availability, initialize_ledger, ledger_time, recover_inflight, reserve, settle_request,
};
#[cfg(test)]
use {
    cache::SUCCESS_TTL,
    geometry::{Shape, edge_margin},
};

use agr_domain::{
    import::{Digest, Place},
    jobs::{Cancel, PlaceBlock},
};
use agr_platform::files as settings;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::{CString, c_char, c_long},
    fs::OpenOptions,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DAY: i64 = 86_400_000;
const REVERSE_BYTES: usize = 64 * 1024;
const GEOMETRY_BYTES: usize = 2 * 1024 * 1024;
const RETRY_WINDOW: Duration = Duration::from_secs(2);

unsafe extern "C" {
    fn geoapify_clock(boot: *mut c_char, capacity: usize) -> i64;
    fn https_send(
        url: *const c_char,
        headers: *const c_char,
        post: *const c_char,
        timeout_ms: c_long,
        body: *mut u8,
        capacity: usize,
        length: *mut usize,
        retry_seconds: *mut c_long,
        sent: *mut c_long,
    ) -> c_long;
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Label {
    pub text: String,
    pub level: String,
    pub feature: Option<String>,
    pub attribution: Option<String>,
}

pub struct Lookup {
    pub label: Option<Label>,
    pub exact_key: String,
    seed: Option<[f64; 2]>,
    cacheable: bool,
}

#[cfg(any(test, feature = "test-support"))]
pub type FixtureTransport = fn(&str) -> Result<Vec<u8>, PlaceBlock>;

pub struct Service {
    directory: PathBuf,
    config: PathBuf,
    key: Option<String>,
    lookups: Mutex<()>,
    #[cfg(any(test, feature = "test-support"))]
    fixture: Option<FixtureTransport>,
}

fn configured_key(environment: Option<String>, config: &Path, service: &str) -> Option<String> {
    environment
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
        .or_else(|| agr_platform::config::backend_key(config, service))
}

pub fn has_configured_key(config: &Path) -> bool {
    configured_key(std::env::var("GEOAPIFY_API_KEY").ok(), config, "geoapify").is_some()
}

impl Service {
    /// The web search client with the same private configuration.
    pub fn web(&self) -> web::Client {
        web::Client::new(self.config.clone())
    }

    pub fn new(directory: PathBuf, config: PathBuf) -> Self {
        let key = std::env::var("GEOAPIFY_API_KEY").ok();
        Self {
            directory,
            config,
            key,
            lookups: Mutex::new(()),
            #[cfg(any(test, feature = "test-support"))]
            fixture: None,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn scripted(directory: PathBuf, fixture: FixtureTransport) -> Self {
        let mut service = Self::new(directory.clone(), directory.join("global_config.yaml"));
        service.key = Some("Synthetic-Geoapify".into());
        service.fixture = Some(fixture);
        service
    }

    pub fn has_key(&self) -> bool {
        self.credential().is_some()
    }

    fn credential(&self) -> Option<String> {
        configured_key(self.key.clone(), &self.config, "geoapify")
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
                Err(agr_platform::Error::Busy) if cost > 1 => return Err(PlaceBlock::Unavailable),
                Err(agr_platform::Error::Busy) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => return Err(PlaceBlock::Accounting),
            }
        };
        #[cfg(any(test, feature = "test-support"))]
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
        #[cfg(any(test, feature = "test-support"))]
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
        let mut sent = 0;
        let status = if cancel.is_set() {
            -1
        } else {
            // The live buffers remain valid for the full, synchronous request.
            unsafe {
                https_send(
                    url.as_ptr(),
                    c"".as_ptr(),
                    std::ptr::null(),
                    6000,
                    body.as_mut_ptr(),
                    maximum,
                    &mut length,
                    &mut retry,
                    &mut sent,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    use agr_platform::testing::TempDirectory;

    #[test]
    #[ignore = "requires the configured Geoapify Free credential and HTTPS access"]
    fn geoapify_qualifies_one_public_coordinate() {
        let scratch = TempDirectory::new();
        let config = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../config/global_config.yaml"
        ));
        let config = config.to_path_buf();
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
            configured_key(Some(" Synthetic-ENV ".into()), &config, "geoapify").as_deref(),
            Some("Synthetic-ENV")
        );
        assert_eq!(
            configured_key(Some(" ".into()), &config, "geoapify").as_deref(),
            Some("Synthetic-YAML")
        );
        assert_eq!(
            configured_key(None, &root.0.join("missing"), "geoapify"),
            None
        );
        for invalid in [
            "[]",
            "config: {backend: {geoapify: {api_key: 15}}}",
            "config: {backend: {geoapify: {api_key: ' '}}}",
        ] {
            settings::write_private(&root.0, "global_config.yaml", invalid.as_bytes()).unwrap();
            assert_eq!(configured_key(None, &config, "geoapify"), None);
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
                                Err(agr_platform::Error::Busy) => std::thread::yield_now(),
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
        const NAME: &str =
            "tests::separate_processes_share_admission_across_keys_and_library_caches";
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
