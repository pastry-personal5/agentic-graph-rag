use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "agentic-log-test-{}-{}-{id}",
            std::process::id(),
            unix_millis()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn segment(&self, first: u64) -> PathBuf {
        self.0.join(format!("{PREFIX}{first}-123-0.log"))
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rotates_by_size_and_utc_day() {
    let directory = TestDirectory::new();
    let mut files = LogFiles {
        directory: directory.0.clone(),
        active: None,
        sequence: 0,
        next_expiry: None,
        max_bytes: 6,
    };
    files.write(DAY_MS - 2, b"a\n").unwrap();
    files.write(DAY_MS - 2, b"b\n").unwrap();
    files.write(DAY_MS - 2, b"c\n").unwrap();
    files.write(DAY_MS - 1, b"d\n").unwrap();
    files.write(DAY_MS, b"e\n").unwrap();
    drop(files);

    let mut entries: Vec<_> = fs::read_dir(&directory.0)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            let metadata = fs::metadata(&path).unwrap();
            assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
            (
                segment_start(name).unwrap(),
                fs::read_to_string(path).unwrap(),
            )
        })
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        [
            (DAY_MS - 2, "a\nb\nc\n".into()),
            (DAY_MS - 1, "d\n".into()),
            (DAY_MS, "e\n".into()),
        ]
    );
}

#[test]
fn prunes_expired_segments_at_startup_and_preserves_other_entries() {
    let directory = TestDirectory::new();
    let now = unix_millis();
    let expired = directory.segment(now - RETENTION_MS);
    let recent = directory.segment(now - 2 * DAY_MS);
    let unrelated = directory.0.join("other.log");
    let link = directory.segment(now - RETENTION_MS - 1);
    for path in [&expired, &recent, &unrelated] {
        fs::write(path, b"log\n").unwrap();
    }
    std::os::unix::fs::symlink(&unrelated, &link).unwrap();

    let logger = AppLog::start(directory.0.clone()).unwrap();
    assert!(!expired.exists());
    assert!(recent.exists());
    assert!(fs::symlink_metadata(link).unwrap().is_symlink());
    assert_eq!(fs::read(unrelated).unwrap(), b"log\n");
    drop(logger);
}

#[test]
fn expires_a_segment_while_the_writer_is_idle() {
    let directory = TestDirectory::new();
    let expires = unix_millis() + 250;
    let segment = directory.segment(expires - RETENTION_MS);
    fs::write(&segment, b"old\n").unwrap();
    let logger = AppLog::start(directory.0.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while segment.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!segment.exists());
    assert!(unix_millis() >= expires);
    drop(logger);
}

#[test]
fn drains_events_on_shutdown_and_rejects_free_form_messages() {
    let directory = TestDirectory::new();
    let path = directory.0.join("logs");
    let logger = AppLog::start_with_level(path.clone(), Level::Debug).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(logger.record(Level::Info, "app", "startup"));
    assert!(logger.record(Level::Debug, "search", "page_received"));
    assert!(logger.record(Level::Warn, "search", "timed-out"));
    assert!(logger.record(Level::Error, "app", "worker_failed"));
    assert!(!logger.record(Level::Warn, "app", "bad\nmessage"));
    drop(logger);

    let lines: String = fs::read_dir(path)
        .unwrap()
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    for entry in [
        "level=Info component=app event=startup",
        "level=Debug component=search event=page_received",
        "level=Warn component=search event=timed-out",
        "level=Error component=app event=worker_failed",
    ] {
        assert!(lines.contains(entry));
    }
    assert_eq!(lines.lines().count(), 4);
}

#[test]
fn parses_log_levels_and_filters_below_the_minimum() {
    assert_eq!(log_level(None), Level::Info);
    assert_eq!(log_level(Some("unknown")), Level::Info);
    assert_eq!(log_level(Some("info")), Level::Info);
    assert_eq!(log_level(Some(" TRACE ")), Level::Trace);
    assert_eq!(log_level(Some(" DEBUG ")), Level::Debug);
    assert_eq!(log_level(Some("warn")), Level::Warn);
    assert_eq!(log_level(Some("error")), Level::Error);

    let directory = TestDirectory::new();
    let logger = AppLog::start_with_level(directory.0.clone(), Level::Warn).unwrap();
    assert!(!logger.record(Level::Trace, "app", "trace_event"));
    assert!(!logger.record(Level::Debug, "app", "debug_event"));
    assert!(!logger.record(Level::Info, "app", "info_event"));
    assert!(logger.record(Level::Warn, "app", "warn_event"));
    assert!(logger.record(Level::Error, "app", "error_event"));
    drop(logger);

    let lines: String = fs::read_dir(&directory.0)
        .unwrap()
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert!(lines.contains("event=warn_event"));
    assert!(lines.contains("event=error_event"));
    assert_eq!(lines.lines().count(), 2);
}

#[test]
fn rejects_a_non_private_or_symlinked_directory() {
    let directory = TestDirectory::new();
    let shared = directory.0.join("shared");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
    let alias = directory.0.join("alias");
    std::os::unix::fs::symlink(&directory.0, &alias).unwrap();

    for path in [shared, alias] {
        let error = AppLog::start(path).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }
}

#[test]
fn analyze_trace_respects_log_level() {
    let directory = TestDirectory::new();
    let logger = AppLog::start_with_level(directory.0.clone(), Level::Info).unwrap();
    logger.record_analysis_trace("job_blocked", "queue", "call_limit", None);
    logger.record_analysis_response(
        "response_rejected",
        "unknown_input",
        Some(42),
        "action=failed claim=2 citation=1 input=9 inputs=3",
    );
    drop(logger);
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);

    let logger = AppLog::start_with_level(directory.0.clone(), Level::Trace).unwrap();
    logger.record_analysis_response(
        "response_rejected",
        "unknown_input",
        Some(42),
        "action=failed claim=2 citation=1 input=9 inputs=3",
    );
    drop(logger);
    let trace: String = fs::read_dir(&directory.0)
        .unwrap()
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert!(trace.contains(
        "component=analyze event=response_rejected stage=response reason=unknown_input call_id=42 action=failed claim=2 citation=1 input=9 inputs=3"
    ));
}
