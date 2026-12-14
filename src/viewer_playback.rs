//! Adapts the worker's serialized viewer calls to page probes on the Qt thread.

use agentic_graph_rag_core::{
    import::{Place, exif_time},
    jobs::UpdateReason,
    update::{
        Call, Details, Next, Operation, Reply, STORED_PHOTO_LIMIT, Stop, VerifiedItem,
        ViewerReceiver,
    },
};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const REQUEST_TIME: Duration = Duration::from_secs(24);
const INFO_TIME: Duration = Duration::from_secs(3);
const POSTER_BYTES: usize = 16 * 1024;
const FILE_NAME: &str = "photo";

#[derive(Default)]
pub struct Driver {
    receiver: Option<ViewerReceiver>,
    pending: Option<Pending>,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Probe,
    ReadInfo,
    CloseInfo,
    Poster,
    Advance,
    Settle,
    Menu,
    FindDownload,
    Download,
    VerifyFile,
}

struct Pending {
    call: Call,
    phase: Phase,
    deadline: Instant,
    in_flight: Option<u64>,
    settled: Option<VerifiedItem>,
    info: Option<Details>,
    info_deadline: Option<Instant>,
    expected_address: Option<Value>,
    directory: Option<DownloadDirectory>,
    click_dispatched: bool,
    accepted: bool,
    downloaded: bool,
    file_verified: bool,
    end_seen: bool,
}

struct DownloadDirectory(PathBuf);

impl Drop for DownloadDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Driver {
    pub fn attach(&mut self, receiver: ViewerReceiver) {
        self.detach();
        self.receiver = Some(receiver);
    }

    pub fn detach(&mut self) {
        self.pending = None;
        self.receiver = None;
    }

    pub fn invalidate(&mut self) {
        self.pending = None;
        if let Some(receiver) = &self.receiver {
            receiver.invalidate_document();
        }
    }

    pub fn ready(&self) -> bool {
        self.receiver.is_some() && self.pending.is_none()
    }

    pub fn command(&mut self) -> Option<Value> {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| !pending.may_settle() || Instant::now() >= pending.deadline)
            && let Some(pending) = self.pending.take()
        {
            let reason = if matches!(pending.call.operation, Operation::Download(_)) {
                UpdateReason::PhotoDownloadUnavailable
            } else {
                UpdateReason::ViewerUnavailable
            };
            pending.call.finish(Err(reason.into()));
        }
        if self.pending.is_none() {
            self.pending = Some(Pending {
                call: self.receiver.as_ref()?.try_recv()?,
                phase: Phase::Probe,
                deadline: Instant::now() + REQUEST_TIME,
                in_flight: None,
                settled: None,
                info: None,
                info_deadline: None,
                expected_address: None,
                directory: None,
                click_dispatched: false,
                accepted: false,
                downloaded: false,
                file_verified: false,
                end_seen: false,
            });
        }
        let pending = self.pending.as_mut()?;
        if pending.in_flight.is_some() || pending.phase == Phase::Download && pending.accepted {
            return None;
        }

        // A dispatched download click produces at most one file request.
        if pending.phase == Phase::Download && pending.click_dispatched {
            return None;
        }

        let phase = match pending.phase {
            Phase::Probe | Phase::VerifyFile => "probe",
            Phase::ReadInfo => "read_info",
            Phase::CloseInfo => "close_info",
            Phase::Poster => "poster",
            Phase::Advance => "next",
            Phase::Settle => "settle",
            Phase::Menu => "menu",
            Phase::FindDownload => "find_download",
            Phase::Download => {
                pending.click_dispatched = true;
                "download"
            }
        };
        let guard = match (&pending.call.operation, pending.expected_address.as_ref()) {
            (
                Operation::Read(item)
                | Operation::Fetch(item)
                | Operation::Next(item)
                | Operation::Download(item),
                Some(address),
            ) if pending.phase != Phase::Settle => {
                json!({"item": item.item_id, "address": address})
            }
            _ => Value::Null,
        };
        self.serial += 1;
        pending.in_flight = Some(self.serial);
        let script = format!(
            "({driver})({{phase:{phase}, expected:{guard}, probe:() => ({probe}), readInfo:({info})}})",
            driver = include_str!("viewer-playback.js"),
            phase = json!(phase),
            probe = include_str!("viewer-probe.js"),
            info = include_str!("viewer-details.js"),
        );
        Some(json!({"ticket": self.serial.to_string(), "script": script}))
    }

    pub fn answer(
        &mut self,
        ticket: &str,
        raw: &str,
        verify: impl FnOnce(&Value) -> Result<VerifiedItem, Stop>,
        staging: Option<&Path>,
    ) {
        let Some(pending) = &mut self.pending else {
            return;
        };
        if ticket.parse::<u64>().ok() != pending.in_flight || pending.in_flight.is_none() {
            return;
        }
        let may_settle = pending.may_settle();
        pending.in_flight = None;
        let result = if !may_settle {
            Some(Err(Stop::NotRunning))
        } else {
            pending.answer(raw, verify, staging)
        };
        if pending.phase == Phase::VerifyFile && pending.downloaded && pending.file_verified {
            if let Some(pending) = self.pending.take()
                && let Some(directory) = pending.directory
            {
                std::thread::spawn(move || {
                    let result = read_download(&directory.0);
                    drop(directory);
                    pending.call.finish(result);
                });
            }
        } else if let Some(result) = result {
            self.finish(result);
        }
    }

    pub fn download_directory(&self) -> Option<&Path> {
        let pending = self.pending.as_ref()?;
        if pending.phase != Phase::Download
            || !pending.click_dispatched
            || !pending.call.is_current()
        {
            return None;
        }
        Some(&pending.directory.as_ref()?.0)
    }

    pub fn accept_download(&mut self) -> Option<&Path> {
        self.download_directory()?;
        let pending = self.pending.as_mut()?;
        if pending.accepted {
            return None;
        }
        pending.accepted = true;
        Some(&pending.directory.as_ref()?.0)
    }

    pub fn download_finished(&mut self, succeeded: bool) {
        let Some(pending) = &mut self.pending else {
            return;
        };
        if !pending.accepted || pending.phase != Phase::Download {
            return;
        }
        if !succeeded {
            self.finish(Err(UpdateReason::PhotoDownloadUnavailable.into()));
        } else {
            pending.downloaded = true;
            if pending.in_flight.is_none() {
                pending.phase = Phase::VerifyFile;
            }
        }
    }

    fn finish(&mut self, result: Result<Reply, Stop>) {
        if let Some(pending) = self.pending.take() {
            pending.call.finish(result);
        }
    }
}

impl Pending {
    fn may_settle(&self) -> bool {
        self.call.is_current()
            || self.call.is_pending()
                && match self.phase {
                    Phase::Advance => self.in_flight.is_some(),
                    Phase::Settle => true,
                    _ => false,
                }
    }

    fn answer(
        &mut self,
        raw: &str,
        verify: impl FnOnce(&Value) -> Result<VerifiedItem, Stop>,
        staging: Option<&Path>,
    ) -> Option<Result<Reply, Stop>> {
        if self.phase == Phase::ReadInfo
            && self
                .info_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.info = None;
            self.phase = Phase::CloseInfo;
            return None;
        }
        let value: Value = match (raw.len() <= 64 * 1024)
            .then(|| serde_json::from_str(raw).ok())
            .flatten()
        {
            Some(value) => value,
            None => return Some(Err(UpdateReason::ViewerUnavailable.into())),
        };
        let Some(state) = value["state"].as_str() else {
            return Some(Err(UpdateReason::ViewerUnavailable.into()));
        };
        if std::env::var_os("AGR_OWNER_SLIDESHOW_TRACE").is_some()
            && let Some(fields) = value["diagnostic"].as_array()
        {
            let counts: Vec<_> = fields
                .iter()
                .map(|field| field.as_u64().or_else(|| field.as_bool().map(u64::from)))
                .collect();
            eprintln!(
                "owner slideshow {:?} state={state} counts={counts:?}",
                self.phase
            );
        }
        if self.phase == Phase::Advance && state == "sent" {
            self.phase = Phase::Settle;
            return None;
        }
        if state == "waiting" {
            self.end_seen = false;
            self.settled = None;
            if self.phase == Phase::ReadInfo {
                self.info = None;
            }
            if self.phase == Phase::Download && !self.accepted {
                self.phase = Phase::FindDownload;
                self.click_dispatched = false;
            }
            return None;
        }
        let item = match verify(&value["observation"]) {
            Ok(item) => item,
            Err(stop) => return Some(Err(stop)),
        };
        let expected = match &self.call.operation {
            Operation::Current {
                account,
                item: expected,
            }
            | Operation::Open {
                account,
                item: expected,
            } => {
                if item.account_id != *account || item.item_id != *expected {
                    return Some(Err(UpdateReason::ViewerMoved.into()));
                }
                None
            }
            Operation::Verify(expected)
            | Operation::Read(expected)
            | Operation::Fetch(expected)
            | Operation::Download(expected)
            | Operation::Next(expected) => Some(expected),
        };
        if let Some(expected) = expected {
            if item.account_id != expected.account_id {
                return Some(Err(UpdateReason::ViewerAccount.into()));
            }
            // A synchronous click reply still describes the source document. Qt
            // may already be reporting the new route when that callback arrives.
            let next_reply = self.phase == Phase::Settle;
            if item.document != expected.document
                || !next_reply && (item.route != expected.route || item.item_id != expected.item_id)
            {
                return Some(Err(UpdateReason::ViewerMoved.into()));
            }
        }

        match (self.phase, state) {
            (Phase::Probe | Phase::Settle | Phase::VerifyFile, "ready") => {
                if self.settled.as_ref() != Some(&item) {
                    self.settled = Some(item);
                    return None;
                }
                self.settled = None;
                self.expected_address = Some(value["observation"]["address"].clone());
                match (&self.call.operation, self.phase) {
                    (Operation::Current { .. } | Operation::Verify(_), Phase::Probe) => {
                        Some(Ok(Reply::Item(item)))
                    }
                    (Operation::Read(_), Phase::Probe) => {
                        self.phase = Phase::ReadInfo;
                        self.info_deadline = Some(Instant::now() + INFO_TIME);
                        None
                    }
                    (Operation::Fetch(_), Phase::Probe) => {
                        self.phase = Phase::Poster;
                        None
                    }
                    (Operation::Next(_), Phase::Probe) => {
                        self.phase = Phase::Advance;
                        None
                    }
                    (Operation::Next(_), Phase::Settle) => Some(Ok(Reply::Next(Next::Item(item)))),
                    (Operation::Download(_), Phase::VerifyFile) => {
                        self.file_verified = true;
                        None
                    }
                    (Operation::Download(_), Phase::Probe) => {
                        let Some(directory) = staging.and_then(new_directory) else {
                            return Some(Err(UpdateReason::PhotoDownloadUnavailable.into()));
                        };
                        self.directory = Some(directory);
                        self.phase = Phase::Menu;
                        None
                    }
                    _ => Some(Err(UpdateReason::ViewerUnavailable.into())),
                }
            }
            (Phase::ReadInfo, "info") => {
                let seen = details(&value);
                if self.info.as_ref() == Some(&seen) {
                    self.phase = Phase::CloseInfo;
                } else {
                    self.info = Some(seen);
                }
                None
            }
            (Phase::ReadInfo, "info_unavailable") => {
                self.info = None;
                self.phase = Phase::CloseInfo;
                None
            }
            (Phase::CloseInfo, "info_closed") => Some(Ok(Reply::Details(self.info.take()))),
            (Phase::Poster, "poster") => Some(Ok(Reply::Image(poster(&value)))),
            (Phase::Advance, "end") if self.end_seen => Some(Ok(Reply::Next(Next::End(item)))),
            (Phase::Advance, "end") => {
                self.end_seen = true;
                None
            }
            (Phase::Menu, "menu") => {
                self.phase = Phase::FindDownload;
                None
            }
            (Phase::FindDownload, "download_ready") => {
                self.phase = Phase::Download;
                None
            }
            (Phase::Download, "sent") => {
                if self.downloaded {
                    self.phase = Phase::VerifyFile;
                }
                None
            }
            (_, "moved") => Some(Err(UpdateReason::ViewerMoved.into())),
            _ => Some(Err(match self.call.operation {
                Operation::Download(_) => UpdateReason::PhotoDownloadUnavailable,
                _ => UpdateReason::ViewerUnavailable,
            }
            .into())),
        }
    }
}

fn poster(value: &Value) -> Option<Vec<u8>> {
    let hex = value["jpeg"].as_str()?;
    if hex.is_empty() || hex.len() > POSTER_BYTES * 2 {
        return None;
    }
    let (pairs, remainder) = hex.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        })
        .collect()
}

fn details(value: &Value) -> Details {
    let text = |field, limit| {
        value[field]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty() && text.len() <= limit)
    };
    let (instant_ms, local_time) = text("time", 19)
        .map(|time| exif_time(time, None, text("offset", 6)))
        .unwrap_or_default();
    Details {
        filename: text("filename", 1024).map(str::to_owned),
        caption: text("caption", 8192).map(str::to_owned),
        dimensions: value["width"]
            .as_u64()
            .zip(value["height"].as_u64())
            .filter(|(width, height)| *width > 0 && *height > 0),
        instant_ms,
        local_time,
        place: value["latitude"]
            .as_f64()
            .zip(value["longitude"].as_f64())
            .and_then(|(latitude, longitude)| Place::new(latitude, longitude, None)),
    }
}

fn new_directory(root: &Path) -> Option<DownloadDirectory> {
    let path = root.join(crate::local_library::new_id().ok()?);
    crate::local_library::private_directory(&path).ok()?;
    Some(DownloadDirectory(path))
}

fn read_download(directory: &Path) -> Result<Reply, Stop> {
    let failed = || Stop::from(UpdateReason::PhotoDownloadUnavailable);
    let file = File::open(directory.join(FILE_NAME)).map_err(|_| failed())?;
    let meta = file.metadata().map_err(|_| failed())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > STORED_PHOTO_LIMIT as u64 {
        return Err(failed());
    }
    let mut bytes = Vec::new();
    file.take(STORED_PHOTO_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| failed())?;
    if bytes.len() != meta.len() as usize {
        return Err(failed());
    }
    Ok(Reply::Download(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::takeout_import::fixtures::TempDirectory;
    use agentic_graph_rag_core::{
        jobs::{Cancel, Claim},
        update::{Request, ViewerPort, ViewerSource},
        viewer::Kind,
    };

    fn item(id: &str, route: u64) -> VerifiedItem {
        VerifiedItem {
            account_id: "account".into(),
            item_id: id.into(),
            kind: Some(Kind::Photo),
            document: 1,
            route,
        }
    }

    fn command(driver: &mut Driver, phase: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(command) = driver.command() {
                let script = command["script"].as_str().unwrap();
                assert!(script.contains(&format!("phase:\"{phase}\"")));
                return command["ticket"].as_str().unwrap().into();
            }
            assert!(Instant::now() < deadline, "no command for {phase}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn reply(
        driver: &mut Driver,
        ticket: &str,
        state: &str,
        item: &VerifiedItem,
        staging: Option<&Path>,
    ) {
        driver.answer(
            ticket,
            &json!({"state": state, "observation": {"address": "one@example.invalid"}}).to_string(),
            |_| Ok(item.clone()),
            staging,
        );
    }

    #[test]
    fn next_requires_two_settled_destination_observations() {
        let port = ViewerPort::default();
        let mut driver = Driver::default();
        driver.attach(port.attach());
        let source = item("source", 1);
        let destination = item("next", 2);
        let claim = Claim {
            job_id: "fixture".into(),
            generation: 1,
        };
        let request = Request {
            claim: &claim,
            step: 2,
            cancel: &Cancel::default(),
        };
        std::thread::scope(|scope| {
            let run = scope.spawn(|| port.next(&request, &source));
            for _ in 0..2 {
                let ticket = command(&mut driver, "probe");
                reply(&mut driver, &ticket, "ready", &source, None);
            }
            let ticket = command(&mut driver, "next");
            reply(&mut driver, &ticket, "sent", &source, None);
            let first = command(&mut driver, "settle");
            reply(&mut driver, &first, "ready", &destination, None);
            assert!(!run.is_finished());
            let second = command(&mut driver, "settle");
            reply(&mut driver, &first, "ready", &destination, None);
            assert!(!run.is_finished());
            reply(&mut driver, &second, "ready", &destination, None);
            assert!(matches!(run.join().unwrap(), Ok(Next::Item(item)) if item == destination));
        });
    }

    #[test]
    fn read_waits_for_stable_info_and_settles_panel_before_releasing_details() {
        let port = ViewerPort::default();
        let mut driver = Driver::default();
        driver.attach(port.attach());
        let source = item("source", 1);
        let claim = Claim {
            job_id: "fixture".into(),
            generation: 1,
        };
        let request = Request {
            claim: &claim,
            step: 1,
            cancel: &Cancel::default(),
        };
        std::thread::scope(|scope| {
            let run = scope.spawn(|| port.read(&request, &source));
            for _ in 0..2 {
                let ticket = command(&mut driver, "probe");
                reply(&mut driver, &ticket, "ready", &source, None);
            }
            let info = json!({
                "state": "info", "observation": {"address": "one@example.invalid"},
                "filename": "fixture.jpg", "caption": "A synthetic caption",
                "width": 64, "height": 32, "time": "2024:02:29 12:01:00",
                "offset": "+05:45", "latitude": 43.5, "longitude": -72.1,
            });
            let reading = info.to_string();
            for _ in 0..2 {
                let ticket = command(&mut driver, "read_info");
                driver.answer(&ticket, &reading, |_| Ok(source.clone()), None);
                assert!(!run.is_finished());
            }
            let ticket = command(&mut driver, "close_info");
            reply(&mut driver, &ticket, "info_closed", &source, None);
            let result = run.join().unwrap().unwrap().unwrap();
            assert_eq!(result.filename.as_deref(), Some("fixture.jpg"));
            assert_eq!(result.caption.as_deref(), Some("A synthetic caption"));
            assert_eq!(result.dimensions, Some((64, 32)));
            assert_eq!(result.instant_ms, Some(1_709_187_360_000));
            assert_eq!(result.local_time, None);
            assert_eq!(result.place, Place::new(43.5, -72.1, None));
        });
        let local = details(&json!({"time": "2024:02:29 00:01:00"}));
        assert_eq!(local.instant_ms, None);
        assert_eq!(local.local_time.as_deref(), Some("2024-02-29T00:01:00"));
    }

    #[test]
    fn poster_is_bound_to_the_verified_video() {
        let port = ViewerPort::default();
        let mut driver = Driver::default();
        driver.attach(port.attach());
        let source = VerifiedItem {
            kind: Some(Kind::Video),
            ..item("fixture-video", 1)
        };
        let claim = Claim {
            job_id: "fixture".into(),
            generation: 1,
        };
        let request = Request {
            claim: &claim,
            step: 1,
            cancel: &Cancel::default(),
        };
        for (observed, expected) in [
            (source.clone(), Ok(Some(vec![0xff, 0xd8, 0xff, 0xd9]))),
            (
                item("other-photo", 2),
                Err(UpdateReason::ViewerMoved.into()),
            ),
        ] {
            std::thread::scope(|scope| {
                let run = scope.spawn(|| port.fetch(&request, &source));
                for _ in 0..2 {
                    let ticket = command(&mut driver, "probe");
                    reply(&mut driver, &ticket, "ready", &source, None);
                }
                let ticket = command(&mut driver, "poster");
                driver.answer(
                    &ticket,
                    &json!({"state": "poster", "jpeg": "ffd8ffd9"}).to_string(),
                    |_| Ok(observed),
                    None,
                );
                assert_eq!(run.join().unwrap(), expected);
            });
        }
        assert!(poster(&json!({"jpeg": "0g"})).is_none());
        assert!(poster(&json!({"jpeg": "00".repeat(POSTER_BYTES + 1)})).is_none());
    }

    #[test]
    fn download_accepts_one_request_and_rechecks_item_before_releasing_bytes() {
        let port = ViewerPort::default();
        let mut driver = Driver::default();
        driver.attach(port.attach());
        let directory = TempDirectory::new();
        let source = item("source", 1);
        let claim = Claim {
            job_id: "fixture".into(),
            generation: 1,
        };
        let request = Request {
            claim: &claim,
            step: 1,
            cancel: &Cancel::default(),
        };
        std::thread::scope(|scope| {
            let run = scope.spawn(|| port.download(&request, &source));
            for _ in 0..2 {
                let ticket = command(&mut driver, "probe");
                reply(&mut driver, &ticket, "ready", &source, Some(&directory.0));
            }
            let ticket = command(&mut driver, "menu");
            assert!(driver.accept_download().is_none());
            reply(&mut driver, &ticket, "menu", &source, Some(&directory.0));
            let ticket = command(&mut driver, "find_download");
            assert!(driver.accept_download().is_none());
            reply(&mut driver, &ticket, "waiting", &source, Some(&directory.0));
            let ticket = command(&mut driver, "find_download");
            reply(
                &mut driver,
                &ticket,
                "download_ready",
                &source,
                Some(&directory.0),
            );
            let ticket = command(&mut driver, "download");
            let path = driver.accept_download().unwrap().join(FILE_NAME);
            assert!(driver.accept_download().is_none());
            fs::write(&path, b"synthetic stored bytes").unwrap();
            driver.download_finished(true);
            reply(&mut driver, &ticket, "sent", &source, Some(&directory.0));
            for _ in 0..2 {
                let ticket = command(&mut driver, "probe");
                reply(&mut driver, &ticket, "ready", &source, Some(&directory.0));
            }
            assert_eq!(run.join().unwrap().unwrap(), b"synthetic stored bytes");
            assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);
        });
    }

    #[test]
    fn rejected_downloads_discard_staging_and_release_the_request() {
        let port = ViewerPort::default();
        let mut driver = Driver::default();
        driver.attach(port.attach());
        let directory = TempDirectory::new();
        let stage = Some(directory.0.as_path());
        let source = item("source", 1);
        let other = item("other", 2);
        for (generation, size, interrupted, observed, reason) in [
            (1, 32, true, &source, UpdateReason::PhotoDownloadUnavailable),
            (
                2,
                STORED_PHOTO_LIMIT as u64 + 1,
                false,
                &source,
                UpdateReason::PhotoDownloadUnavailable,
            ),
            (3, 32, false, &other, UpdateReason::ViewerMoved),
        ] {
            let claim = Claim {
                job_id: "fixture".into(),
                generation,
            };
            let request = Request {
                claim: &claim,
                step: 2,
                cancel: &Cancel::default(),
            };
            std::thread::scope(|scope| {
                let run = scope.spawn(|| port.download(&request, &source));
                for _ in 0..2 {
                    let ticket = command(&mut driver, "probe");
                    reply(&mut driver, &ticket, "ready", &source, stage);
                }
                let ticket = command(&mut driver, "menu");
                reply(&mut driver, &ticket, "menu", &source, stage);
                let ticket = command(&mut driver, "find_download");
                reply(&mut driver, &ticket, "download_ready", &source, stage);
                let ticket = command(&mut driver, "download");
                let path = driver.accept_download().unwrap().join(FILE_NAME);
                File::create(path).unwrap().set_len(size).unwrap();
                driver.download_finished(!interrupted);
                reply(&mut driver, &ticket, "sent", &source, stage);
                if !interrupted {
                    let confirmations = if observed == &source { 2 } else { 1 };
                    for _ in 0..confirmations {
                        let ticket = command(&mut driver, "probe");
                        reply(&mut driver, &ticket, "ready", observed, stage);
                    }
                }
                assert_eq!(run.join().unwrap(), Err(reason.into()));
                assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);
                assert!(driver.ready());
            });
        }
    }
}
