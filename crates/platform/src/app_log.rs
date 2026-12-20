//! Desktop application diagnostics with automatic rotation and retention.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DAY_MS: u64 = 24 * 60 * 60 * 1_000;
const RETENTION_MS: u64 = 7 * DAY_MS;
const SEGMENT_BYTES: usize = 10 * 1024 * 1024;
const SCAN_INTERVAL: Duration = Duration::from_secs(60);
const QUEUE_CAPACITY: usize = 512;
const PREFIX: &str = "agentic-graph-rag-";
const LOG_LEVEL_ENV: &str = "AGENTIC_GRAPH_RAG_LOG_LEVEL";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

fn log_level(value: Option<&str>) -> Level {
    let normalized = value.unwrap_or_default().trim().to_ascii_lowercase();
    match normalized.as_str() {
        "trace" => Level::Trace,
        "debug" => Level::Debug,
        "warn" => Level::Warn,
        "error" => Level::Error,
        _ => Level::Info,
    }
}

struct Event {
    level: Level,
    component: &'static str,
    code: &'static str,
    details: String,
}

/// Owns the background writer. Dropping the last owner drains accepted events.
pub struct AppLog {
    minimum_level: Level,
    sender: Option<SyncSender<Event>>,
    worker: Option<JoinHandle<()>>,
}

impl AppLog {
    /// Opens a dedicated, owner-only log directory under a trusted parent.
    pub fn start(directory: PathBuf) -> io::Result<Self> {
        let setting = std::env::var(LOG_LEVEL_ENV).ok();
        Self::start_with_level(directory, log_level(setting.as_deref()))
    }

    pub fn start_with_level(directory: PathBuf, minimum_level: Level) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)?;
        let mut files = LogFiles {
            directory,
            active: None,
            sequence: 0,
            next_expiry: None,
            max_bytes: SEGMENT_BYTES,
        };
        files.prune(unix_millis())?;

        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let worker = thread::Builder::new()
            .name("app-log".into())
            .spawn(move || write_events(files, receiver))?;
        Ok(Self {
            minimum_level,
            sender: Some(sender),
            worker: Some(worker),
        })
    }

    /// Queues static diagnostic codes without doing file I/O on the caller's thread.
    /// Returns false for filtered events, invalid codes, a full queue, or a stopped worker.
    pub fn record(&self, level: Level, component: &'static str, code: &'static str) -> bool {
        self.enqueue(level, component, code, String::new())
    }

    #[cfg(target_os = "macos")]
    pub fn trace_enabled(&self) -> bool {
        self.minimum_level == Level::Trace
    }

    /// Queues an AI event with fields assembled from local codes and counters.
    #[cfg(target_os = "macos")]
    pub fn record_ai_trace(&self, code: &'static str, details: String) -> bool {
        self.enqueue(Level::Trace, "ai_backend", code, details)
    }

    /// Records an Analyze outcome using application-authored diagnostic codes.
    pub fn record_analysis_trace(
        &self,
        event: &'static str,
        stage: &'static str,
        reason: &str,
        call_id: Option<u64>,
    ) {
        let mut details = format!("stage={stage} reason={reason}");
        if let Some(call_id) = call_id {
            details.push_str(&format!(" call_id={call_id}"));
        }
        self.enqueue(Level::Trace, "analyze", event, details);
    }

    /// Records response validation using application-authored diagnostic fields.
    pub fn record_analysis_response(
        &self,
        event: &'static str,
        reason: &'static str,
        call_id: Option<u64>,
        metadata: &str,
    ) {
        let mut details = format!("stage=response reason={reason}");
        if let Some(call_id) = call_id {
            details.push_str(&format!(" call_id={call_id}"));
        }
        details.push(' ');
        details.push_str(metadata);
        self.enqueue(Level::Trace, "analyze", event, details);
    }

    fn enqueue(
        &self,
        level: Level,
        component: &'static str,
        code: &'static str,
        details: String,
    ) -> bool {
        if level < self.minimum_level || details.contains(['\r', '\n']) {
            return false;
        }
        self.sender.as_ref().is_some_and(|sender| {
            valid_code(component)
                && valid_code(code)
                && sender
                    .try_send(Event {
                        level,
                        component,
                        code,
                        details,
                    })
                    .is_ok()
        })
    }
}

impl Drop for AppLog {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn write_events(mut files: LogFiles, receiver: Receiver<Event>) {
    let mut next_scan = Instant::now() + SCAN_INTERVAL;
    let mut reported_error = false;
    loop {
        let now = unix_millis();
        if Instant::now() >= next_scan || files.next_expiry.is_some_and(|expiry| now >= expiry) {
            if let Err(error) = files.prune(now) {
                files.next_expiry = None;
                report_error(&mut reported_error, error);
            }
            next_scan = Instant::now() + SCAN_INTERVAL;
        }

        let until_scan = next_scan.saturating_duration_since(Instant::now());
        let wait = files.next_expiry.map_or(until_scan, |expiry| {
            until_scan.min(Duration::from_millis(expiry.saturating_sub(unix_millis())))
        });
        match receiver.recv_timeout(wait) {
            Ok(event) => {
                let timestamp = unix_millis();
                let mut line = format!(
                    "unix_ms={timestamp} level={:?} component={} event={}",
                    event.level, event.component, event.code
                );
                if !event.details.is_empty() {
                    line.push(' ');
                    line.push_str(&event.details);
                }
                line.push('\n');
                if let Err(error) = files.write(timestamp, line.as_bytes()) {
                    report_error(&mut reported_error, error);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn report_error(reported: &mut bool, error: io::Error) {
    if !*reported {
        *reported = true;
        let _ = writeln!(
            io::stderr().lock(),
            "Application log I/O failed ({:?})",
            error.kind()
        );
    }
}

fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        })
}

fn unix_millis() -> u64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}

struct Segment {
    first: u64,
    file: File,
    bytes: usize,
}

struct LogFiles {
    directory: PathBuf,
    active: Option<Segment>,
    sequence: u64,
    next_expiry: Option<u64>,
    max_bytes: usize,
}

impl LogFiles {
    fn write(&mut self, now: u64, line: &[u8]) -> io::Result<()> {
        if self.active.as_ref().is_none_or(|segment| {
            segment.first > now
                || segment.first / DAY_MS != now / DAY_MS
                || segment.bytes + line.len() > self.max_bytes
        }) {
            self.active = Some(self.open(now)?);
            self.track_expiry(now);
        }

        if let Some(segment) = &mut self.active {
            if let Err(error) = segment.file.write_all(line) {
                self.active = None;
                return Err(error);
            }
            segment.bytes += line.len();
        }
        Ok(())
    }

    fn open(&mut self, now: u64) -> io::Result<Segment> {
        check_private_directory(&self.directory)?;
        loop {
            let name = format!("{PREFIX}{now}-{}-{}.log", std::process::id(), self.sequence);
            self.sequence += 1;
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(self.directory.join(name))
            {
                Ok(file) => {
                    return Ok(Segment {
                        first: now,
                        file,
                        bytes: 0,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn prune(&mut self, now: u64) -> io::Result<()> {
        check_private_directory(&self.directory)?;
        if self
            .active
            .as_ref()
            .is_some_and(|segment| expiry(segment.first) <= now)
        {
            self.active = None;
        }
        self.next_expiry = None;

        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(first) = name.to_str().and_then(segment_start) else {
                continue;
            };
            let result = entry.file_type().and_then(|kind| {
                if kind.is_file() {
                    if expiry(first) <= now {
                        fs::remove_file(entry.path())?;
                    } else {
                        self.track_expiry(first);
                    }
                }
                Ok(())
            });
            if let Err(error) = result
                && error.kind() != io::ErrorKind::NotFound
            {
                return Err(error);
            }
        }
        Ok(())
    }

    fn track_expiry(&mut self, first: u64) {
        let expiry = expiry(first);
        self.next_expiry = Some(
            self.next_expiry
                .map_or(expiry, |current| current.min(expiry)),
        );
    }
}

fn check_private_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    let private = metadata.is_dir() && metadata.permissions().mode() & 0o077 == 0;
    #[cfg(target_os = "macos")]
    let private = {
        use std::os::unix::fs::MetadataExt;

        private && metadata.uid() == crate::uid() && crate::no_allow_acl(path)
    };
    if !private {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "application log directory must be a private directory",
        ));
    }
    Ok(())
}

fn segment_start(name: &str) -> Option<u64> {
    let stem = name.strip_prefix(PREFIX)?.strip_suffix(".log")?;
    let (first, remaining) = stem.split_once('-')?;
    let (pid, sequence) = remaining.split_once('-')?;
    if [first, pid, sequence]
        .into_iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    pid.parse::<u32>().ok()?;
    sequence.parse::<u64>().ok()?;
    first.parse().ok()
}

fn expiry(first: u64) -> u64 {
    first.saturating_add(RETENTION_MS)
}

#[cfg(test)]
#[path = "app_log_tests.rs"]
mod tests;
