//! Figures about one job's Describe requests. They are read in short steps
//! beside recording, so an open window never delays an import.
use super::*;
use crate::execution::{decode, effective_effort};
use agr_domain::ai::Effort;
use std::{collections::HashSet, time::Instant};

const STAGES: [&str; 2] = ["photo_description", "video_description"];
/// The kinds of a request's final record.
const FINAL: [&str; 3] = ["response", "rejection", "fixture_response"];
/// Follows the final record of a sent request, once its pause is over.
const SLEPT: &str = "slept";
const PAGE: usize = 2000;
/// A read this long lets recording commit before it goes on.
const STEP: Duration = Duration::from_millis(40);
/// No Describe request runs longer: its limit is 300 seconds, plus the queue.
const LONGEST_REQUEST_MS: i64 = 10 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backend {
    pub kind: &'static str,
    pub model: String,
    pub effort: Option<String>,
}

/// The newest completed response.
#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    /// The time that all requests for its photo or video were running.
    pub item_ms: u64,
    pub response_ms: f64,
    pub output_tokens_per_second: Option<f64>,
}

/// Averages over the requests still in the log. `None` means not recorded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    /// Distinct photos and videos with a completed response.
    pub items: u64,
    /// The time at least one request was running.
    pub busy_ms: u64,
    /// `items` and `busy_ms` of the requests that ended after each given time.
    pub recent: [(u64, u64); 3],
    /// The time the job only slept, with no request running: in total, then in
    /// the pauses that ended after each given time.
    pub sleep_only_ms: Option<[u64; 4]>,
    /// The time slept for each finished photo or video. Pauses at the same
    /// time all count.
    pub sleep_per_item_ms: Option<f64>,
    /// The time slept for each request, where one without a logged pause has 0.
    pub sleep_per_request_ms: f64,
    pub latest: Option<Latest>,
    pub response_ms: Option<f64>,
    pub output_tokens_per_second: Option<f64>,
    pub input_tokens: Option<f64>,
    pub output_tokens: Option<f64>,
    pub prompt_bytes: Option<f64>,
    pub image_bytes: Option<f64>,
    pub output_bytes: Option<f64>,
    /// The newest running request's profile, else the last one used.
    pub backend: Option<Backend>,
    pub working: bool,
    /// Whether the log has been read to its end.
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    /// The original file was sent unchanged.
    NotNeeded,
    Took(Duration),
}

/// The requests that produced one saved text. A video has one per frame, and
/// the times, tokens and sizes are their totals.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRequests {
    pub count: u64,
    /// Photos only. `None` when it was not recorded.
    pub conversion: Option<Conversion>,
    pub response_ms: f64,
    pub effort: Option<String>,
    /// The width and height of the image sent.
    pub dimensions: Option<[u64; 2]>,
    /// `None` unless every request reported it.
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub prompt_bytes: u64,
    pub image_bytes: u64,
    pub output_bytes: u64,
}

impl Store {
    /// `None` when any of the requests is no longer in the log.
    pub fn text_requests(
        &self,
        library: &str,
        attempts: &[String],
    ) -> rusqlite::Result<Option<TextRequests>> {
        let Some(db) = self.open_to_read()? else {
            return Ok(None);
        };
        let tx = db.unchecked_transaction()?;
        let now: i64 = tx.query_row(
            "SELECT max(observed,?1) FROM clock",
            [(self.clock)()],
            |row| row.get(0),
        )?;
        let mut record =
            tx.prepare("SELECT payload FROM records WHERE library=?1 AND id=?2 AND expires>?3")?;
        let mut read = |id: String| {
            record
                .query_row(params![library, id, now], |row| row.get::<_, String>(0))
                .optional()
        };
        let mut total: Option<TextRequests> = None;
        for attempt in attempts {
            let (Some(sent), Some(reply)) = (
                read(format!("exchange:{attempt}"))?,
                read(format!("exchange:{attempt}:terminal"))?,
            ) else {
                return Ok(None);
            };
            let sent: Value = serde_json::from_str(&sent).unwrap_or_default();
            let Some(answer) = answer(&sent, &reply) else {
                return Ok(None);
            };
            let sum = total.get_or_insert_with(|| {
                let provenance = &sent["provenance"];
                TextRequests {
                    count: 0,
                    conversion: if provenance["reused_original"] == true {
                        Some(Conversion::NotNeeded)
                    } else {
                        duration(&provenance["conversion"]).map(Conversion::Took)
                    },
                    response_ms: 0.0,
                    effort: backend(&sent).and_then(|backend| backend.effort),
                    dimensions: serde_json::from_value(provenance["dimensions"].clone()).ok(),
                    input_tokens: Some(0),
                    output_tokens: Some(0),
                    prompt_bytes: 0,
                    image_bytes: 0,
                    output_bytes: 0,
                }
            });
            let add = |sum: Option<u64>, next: Option<u64>| Some(sum? + next?);
            sum.count += 1;
            sum.response_ms += answer.ms;
            sum.input_tokens = add(sum.input_tokens, answer.input_tokens);
            sum.output_tokens = add(sum.output_tokens, answer.output_tokens);
            sum.prompt_bytes += answer.prompt_bytes;
            sum.image_bytes += answer.image_bytes;
            sum.output_bytes += answer.output_bytes;
        }
        Ok(total)
    }
}

fn duration(value: &Value) -> Option<Duration> {
    Some(Duration::new(
        value["secs"].as_u64()?,
        u32::try_from(value["nanos"].as_u64()?).ok()?,
    ))
}

struct Finished {
    item: String,
    started: i64,
    ended: i64,
    expires: i64,
    answer: Option<Answer>,
}

struct Answer {
    ms: f64,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    prompt_bytes: u64,
    image_bytes: u64,
    output_bytes: u64,
}

struct Sleep {
    started: i64,
    ended: i64,
    expires: i64,
}

/// Where one kind of record was last read. Several records can share a time.
#[derive(Clone, Default)]
struct Position {
    captured: i64,
    ids: HashSet<String>,
}

/// The finished requests of one job, extended with new ones by each read.
pub struct RequestLog {
    pub library: String,
    pub job: String,
    finished: Vec<Finished>,
    sleeps: Vec<Sleep>,
    positions: Vec<Position>,
    last: Option<(i64, Backend)>,
    removals: (i64, i64),
}

impl RequestLog {
    pub fn new(library: &str, job: &str) -> Self {
        Self {
            library: library.into(),
            job: job.into(),
            finished: vec![],
            sleeps: vec![],
            positions: vec![Position::default(); STAGES.len() * (FINAL.len() + 1)],
            last: None,
            removals: (0, 0),
        }
    }

    /// Read what was logged since the last call. `generation` is the job's
    /// current run, or `None` when it is not running. A long log takes several
    /// calls, and has no figures until one is `complete`. `since` holds the
    /// starts of the recent periods, in milliseconds.
    pub fn read(
        &mut self,
        store: &Store,
        generation: Option<u64>,
        since: [u64; 3],
    ) -> rusqlite::Result<Figures> {
        let Some(db) = store.open_to_read()? else {
            return Ok(Figures {
                complete: true,
                ..Figures::default()
            });
        };
        let tx = db.unchecked_transaction()?;
        let now: i64 = tx.query_row(
            "SELECT max(observed,?1) FROM clock",
            [(store.clock)()],
            |r| r.get(0),
        )?;
        let removals = tx.query_row(
            "SELECT count(*),coalesce(max(removed),0) FROM removals WHERE library=?1",
            [&self.library],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if removals != self.removals {
            // Removal deletes requests, so count what is left again.
            *self = Self::new(&self.library, &self.job);
            self.removals = removals;
        }
        let complete = self.extend(&tx)?;
        let running = match generation {
            Some(generation) if complete => self.running(&tx, now, generation)?,
            _ => None,
        };
        drop(tx);
        self.finished.retain(|request| request.expires > now);
        self.sleeps.retain(|sleep| sleep.expires > now);
        if !complete {
            return Ok(Figures::default());
        }
        let mut figures = self.figures(since);
        figures.complete = true;
        figures.working = running.is_some();
        figures.backend = running.or_else(|| {
            self.last
                .as_ref()
                .filter(|_| !self.finished.is_empty())
                .map(|(_, backend)| backend.clone())
        });
        Ok(figures)
    }

    fn extend(&mut self, tx: &Transaction<'_>) -> rusqlite::Result<bool> {
        let began = Instant::now();
        // Other jobs' records only move the position forward.
        let mut records = tx.prepare(
            "SELECT r.id,r.captured,r.expires,r.item,r.attempt,CASE WHEN r.job=?5 THEN r.payload END
             FROM records r WHERE r.library=?1 AND r.stage=?2 AND r.kind=?3 AND r.captured>=?4
             ORDER BY r.captured,r.id LIMIT ?6",
        )?;
        let mut request =
            tx.prepare("SELECT captured,payload FROM records WHERE library=?1 AND id=?2")?;
        let kinds = STAGES.iter().flat_map(|stage| {
            let kinds = FINAL.iter().chain([&SLEPT]);
            kinds.map(move |kind| (stage, kind))
        });
        for (position, (stage, kind)) in self.positions.iter_mut().zip(kinds) {
            let limit = PAGE + position.ids.len();
            let mut rows = records.query(params![
                self.library,
                stage,
                kind,
                position.captured,
                self.job,
                limit as i64
            ])?;
            let mut read = 0;
            while let Some(row) = rows.next()? {
                read += 1;
                let (id, captured): (String, i64) = (row.get(0)?, row.get(1)?);
                if captured == position.captured && position.ids.contains(&id) {
                    continue;
                }
                if captured > position.captured {
                    position.captured = captured;
                    position.ids.clear();
                }
                position.ids.insert(id);
                let payload: Option<String> = row.get(5)?;
                if *kind == SLEPT {
                    let slept: Value =
                        serde_json::from_str(&payload.unwrap_or_default()).unwrap_or_default();
                    if let Some(ms) = slept["ms"].as_i64() {
                        self.sleeps.push(Sleep {
                            started: captured - ms,
                            ended: captured,
                            expires: row.get(2)?,
                        });
                    }
                } else if let Some(payload) = payload {
                    let attempt: String = row.get(4)?;
                    let sent: Option<(i64, String)> = request
                        .query_row(params![self.library, format!("exchange:{attempt}")], |r| {
                            Ok((r.get(0)?, r.get(1)?))
                        })
                        .optional()?;
                    if let Some((started, sent)) = sent {
                        let sent: Value = serde_json::from_str(&sent).unwrap_or_default();
                        if self.last.as_ref().is_none_or(|(at, _)| *at <= started)
                            && let Some(backend) = backend(&sent)
                        {
                            self.last = Some((started, backend));
                        }
                        self.finished.push(Finished {
                            item: row.get(3)?,
                            started,
                            ended: captured,
                            expires: row.get(2)?,
                            answer: (*kind == "response")
                                .then(|| answer(&sent, &payload))
                                .flatten(),
                        });
                    }
                }
                if began.elapsed() >= STEP {
                    return Ok(false);
                }
            }
            if read == limit {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The newest request of this run without a final record or a settlement.
    fn running(
        &self,
        tx: &Transaction<'_>,
        now: i64,
        generation: u64,
    ) -> rusqlite::Result<Option<Backend>> {
        let mut statement = tx.prepare(
            "SELECT r.captured,r.payload FROM records r
             WHERE r.library=?1 AND r.stage=?2 AND r.kind='request' AND r.captured>=?3 AND r.job=?4 AND r.expires>?5
               AND NOT EXISTS (SELECT 1 FROM records t WHERE t.library=r.library AND t.id=r.id||':terminal')
               AND NOT EXISTS (SELECT 1 FROM records s WHERE s.library=r.library
                   AND s.id='event:'||r.run||':settlement:'||r.attempt)
             ORDER BY r.captured DESC",
        )?;
        let mut newest: Option<(i64, Backend)> = None;
        for stage in STAGES {
            let mut rows = statement.query(params![
                self.library,
                stage,
                now - LONGEST_REQUEST_MS,
                self.job,
                now
            ])?;
            while let Some(row) = rows.next()? {
                let captured: i64 = row.get(0)?;
                let sent: Value =
                    serde_json::from_str(&row.get::<_, String>(1)?).unwrap_or_default();
                // A crash leaves requests of an earlier run unfinished.
                if sent["context"]["binding"]["generation"] == generation
                    && newest.as_ref().is_none_or(|(at, _)| *at < captured)
                    && let Some(backend) = backend(&sent)
                {
                    newest = Some((captured, backend));
                }
            }
        }
        Ok(newest.map(|(_, backend)| backend))
    }

    /// Where the time of a period that starts at `since` begins: the last end of
    /// a request before it. Parallel requests that ended later can have started
    /// long before, while requests outside the period were running.
    fn begins(&self, since: i64) -> i64 {
        let ends = self.finished.iter().map(|request| request.ended);
        ends.filter(|ended| *ended <= since)
            .max()
            .unwrap_or(i64::MIN)
    }

    /// The distinct items with a completed response among the requests that
    /// `counted` selects, and the time after `from` that at least one of those
    /// was running.
    fn effort(&self, from: i64, counted: impl Fn(&Finished) -> bool) -> (u64, u64) {
        let (mut spans, mut items) = (vec![], HashSet::new());
        for request in self.finished.iter().filter(|request| counted(request)) {
            spans.push((request.started.max(from), request.ended));
            if request.answer.is_some() {
                items.insert(request.item.as_str());
            }
        }
        (items.len() as u64, covered(spans))
    }

    /// The time of the pauses that ended after `since`, without the parts in
    /// which another request was running. `busy_ms` is the time of all requests.
    fn sleep_only(&self, busy_ms: u64, since: i64) -> u64 {
        let from = self.begins(since);
        let requests = self.finished.iter().map(|r| (r.started, r.ended));
        let sleeps = self.sleeps.iter().filter(|sleep| sleep.ended > since);
        let sleeps = sleeps.map(|sleep| (sleep.started.max(from), sleep.ended));
        covered(requests.chain(sleeps).collect()) - busy_ms
    }

    fn figures(&self, since: [u64; 3]) -> Figures {
        let (items, busy_ms) = self.effort(i64::MIN, |_| true);
        let latest = self
            .finished
            .iter()
            .filter_map(|request| Some((request, request.answer.as_ref()?)))
            .max_by_key(|(request, _)| request.ended)
            .map(|(latest, answer)| Latest {
                item_ms: self
                    .effort(i64::MIN, |request| request.item == latest.item)
                    .1,
                response_ms: answer.ms,
                output_tokens_per_second: answer
                    .output_tokens
                    .filter(|_| answer.ms > 0.0)
                    .map(|tokens| tokens as f64 / answer.ms * 1000.0),
            });
        let answers: Vec<_> = self
            .finished
            .iter()
            .filter_map(|request| request.answer.as_ref())
            .collect();
        let average = |value: &dyn Fn(&Answer) -> Option<f64>| {
            let values: Vec<_> = answers.iter().filter_map(|answer| value(answer)).collect();
            (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
        };
        let (tokens, ms) = answers
            .iter()
            .filter_map(|answer| Some((answer.output_tokens? as f64, answer.ms)))
            .fold((0.0, 0.0), |sum, next| (sum.0 + next.0, sum.1 + next.1));
        // Requests logged before pauses were have none. shortcut: an import that
        // began then counts only its later pauses, until those requests expire.
        let slept = !self.sleeps.is_empty();
        let sleep_ms: i64 = self.sleeps.iter().map(|s| s.ended - s.started).sum();
        Figures {
            items,
            busy_ms,
            sleep_only_ms: slept.then(|| {
                let [one, five, fifteen] =
                    since.map(|since| self.sleep_only(busy_ms, since as i64));
                [self.sleep_only(busy_ms, i64::MIN), one, five, fifteen]
            }),
            sleep_per_request_ms: sleep_ms as f64 / self.finished.len().max(1) as f64,
            sleep_per_item_ms: (slept && items > 0).then(|| sleep_ms as f64 / items as f64),
            recent: since.map(|since| {
                let since = since as i64;
                self.effort(self.begins(since), |request| request.ended > since)
            }),
            latest,
            response_ms: average(&|answer| Some(answer.ms)),
            output_tokens_per_second: (ms > 0.0).then(|| tokens / ms * 1000.0),
            input_tokens: average(&|answer| Some(answer.input_tokens? as f64)),
            output_tokens: average(&|answer| Some(answer.output_tokens? as f64)),
            prompt_bytes: average(&|answer| Some(answer.prompt_bytes as f64)),
            image_bytes: average(&|answer| Some(answer.image_bytes as f64)),
            output_bytes: average(&|answer| Some(answer.output_bytes as f64)),
            ..Figures::default()
        }
    }
}

/// The time that at least one of the spans covers.
fn covered(mut spans: Vec<(i64, i64)>) -> u64 {
    spans.sort_unstable();
    let (mut total, mut until) = (0, i64::MIN);
    for (started, ended) in spans {
        total += (ended - started.max(until)).max(0);
        until = until.max(ended);
    }
    total as u64
}

fn backend(sent: &Value) -> Option<Backend> {
    let profile = decode(&sent["profile"].to_string())?;
    Some(Backend {
        kind: profile.kind.spec().label,
        effort: effective_effort(&profile).as_ref().map(Effort::code),
        model: profile.model,
    })
}

fn answer(sent: &Value, payload: &str) -> Option<Answer> {
    let received: Value = serde_json::from_str(payload).ok()?;
    if received["status"] != "Completed" {
        return None;
    }
    let bytes = |kind: &str| {
        sent["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|message| message["parts"].as_array().into_iter().flatten())
            .filter(|part| part["type"] == kind)
            .filter_map(|part| part["bytes"].as_u64())
            .sum()
    };
    Some(Answer {
        ms: duration(&received["timings"]["total"])?.as_secs_f64() * 1000.0,
        input_tokens: received["usage"]["input_tokens"].as_u64(),
        output_tokens: received["usage"]["output_tokens"].as_u64(),
        prompt_bytes: bytes("text"),
        image_bytes: bytes("image"),
        output_bytes: received["text"].as_str().map_or(0, str::len) as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_domain::ai::{Grants, Kind, Profile, Task};
    use agr_platform::testing::TempDirectory;
    use std::sync::atomic::{AtomicI64, Ordering};

    /// In the test clock: 3 s, 1 s and 0 s after its start.
    const SINCE: [u64; 3] = [1_003_000, 1_001_000, 1_000_000];

    fn sent(model: &str, generation: u64) -> Value {
        let profile = Profile {
            task: Task::PhotoDescription,
            backend: "backend".into(),
            revision: 1,
            kind: Kind::Omlx,
            profile_home: String::new(),
            endpoint: "http://127.0.0.1:8196".into(),
            think: false,
            model: model.into(),
            effort: Some(Effort::High),
            effort_explicit: Some(true),
            grants: Grants::default(),
        };
        json!({"profile": serde_json::from_str::<Value>(&crate::encode(&profile)).unwrap(),
            "context": {"binding": {"generation": generation}},
            "messages": [{"role": "User", "parts": [{"type": "text", "text": "prompt", "bytes": 100},
                {"type": "image", "bytes": 5000}]}]})
    }

    fn reply(ms: u64, tokens: Option<(u64, u64)>) -> Value {
        json!({"status": "Completed", "text": "0123456789", "timings": {"total": Duration::from_millis(ms)},
            "usage": {"input_tokens": tokens.map(|t| t.0), "output_tokens": tokens.map(|t| t.1)}})
    }

    fn context(item: &str, attempt: &str, generation: u64) -> Context {
        Context {
            library: "library".into(),
            run: format!("job|{item}|photo_description"),
            attempt: Some(attempt.into()),
            stage: "photo_description".into(),
            job: Some("job".into()),
            item: Some(item.into()),
            media: vec![],
            binding: json!({"generation": generation}),
        }
    }

    #[test]
    fn figures_match_overlapping_failed_running_and_expired_requests() {
        static NOW: AtomicI64 = AtomicI64::new(0);
        fn clock() -> i64 {
            NOW.load(Ordering::SeqCst)
        }
        let at = |ms: i64| NOW.store(1_000_000 + ms, Ordering::SeqCst);
        let root = TempDirectory::new();
        let mut store = Store::local(root.0.clone());
        store.clock = clock;
        at(0);
        let mut log = RequestLog::new("library", "job");
        let empty = log.read(&store, Some(2), SINCE).unwrap();
        assert_eq!(
            empty,
            Figures {
                complete: true,
                ..Figures::default()
            }
        );
        let begin = |item: &str, attempt: &str, model: &str, generation| {
            store
                .begin(
                    &context(item, attempt, generation),
                    &sent(model, generation),
                )
                .unwrap()
        };
        let end = |exchange: &Exchange, kind: &str, payload: Value| {
            assert!(store.append(exchange, "terminal", kind, &payload));
        };
        // A crash in run 1 left this one unfinished.
        begin("crashed", "crashed#1", "old", 1);
        let a = begin("a", "a#1", "model", 2);
        at(1000);
        let b = begin("b", "b#1", "newer", 2);
        at(2000);
        end(&a, "response", reply(2000, Some((400, 100))));
        let running = log.read(&store, Some(2), SINCE).unwrap();
        assert!(running.working, "one of two requests is still running");
        assert_eq!(running.latest.unwrap().output_tokens_per_second, Some(50.0));
        assert_eq!(running.backend.unwrap().model, "newer");
        at(4000);
        end(&b, "response", reply(3000, None));
        // An idle gap does not count, a failed request does.
        at(10_000);
        let failed = begin("a", "a#2", "model", 2);
        at(11_000);
        end(&failed, "rejection", json!({"error": "Rejected"}));

        let figures = log.read(&store, Some(2), SINCE).unwrap();
        assert_eq!((figures.items, figures.busy_ms), (2, 5000));
        assert_eq!(
            figures.recent,
            // Only b completed after 3 s, and its time counts from a's end at
            // 2 s. A failed request adds time, not an item.
            [(1, 3000), (2, 5000), (2, 5000)]
        );
        // The rejection is newer, but it completed nothing.
        assert_eq!(
            figures.latest,
            Some(Latest {
                item_ms: 3000,
                response_ms: 3000.0,
                output_tokens_per_second: None,
            })
        );
        assert!(!figures.working && figures.complete);
        assert_eq!(figures.response_ms, Some(2500.0));
        assert_eq!(figures.output_tokens_per_second, Some(50.0));
        assert_eq!(figures.input_tokens, Some(400.0));
        assert_eq!(figures.output_tokens, Some(100.0));
        assert_eq!(figures.prompt_bytes, Some(100.0));
        assert_eq!(figures.image_bytes, Some(5000.0));
        assert_eq!(figures.output_bytes, Some(10.0));
        assert_eq!(
            figures.backend,
            Some(Backend {
                kind: Kind::Omlx.spec().label,
                model: "model".into(),
                effort: Some("high".into())
            })
        );
        assert_eq!(
            (figures.sleep_only_ms, figures.sleep_per_item_ms),
            (None, None),
            "logged before pauses were"
        );
        let fresh = |job: &str| {
            RequestLog::new("library", job)
                .read(&store, Some(2), SINCE)
                .unwrap()
        };
        assert_eq!(fresh("job"), figures, "reading in steps changes nothing");
        assert_eq!(fresh("other").items, 0);
        // The latest item's time covers every frame of a video, without the gaps.
        for (attempt, started, ms) in [("v#1", 12_000, 1000), ("v#2", 14_000, 500)] {
            at(started);
            let mut frame = context("v", attempt, 2);
            frame.job = Some("video".into());
            let frame = store.begin(&frame, &sent("model", 2)).unwrap();
            at(started + ms as i64);
            end(&frame, "response", reply(ms, None));
        }
        let video = fresh("video").latest.unwrap();
        assert_eq!((video.item_ms, video.response_ms), (1500, 500.0));

        // Settlement without a final record ends a request too.
        begin("c", "c#1", "model", 2);
        assert!(log.read(&store, Some(2), SINCE).unwrap().working);
        assert!(!log.read(&store, None, SINCE).unwrap().working);
        Sink::settled(&store, "library", "c#1", "released", None);
        assert!(!log.read(&store, Some(2), SINCE).unwrap().working);

        store.remove_media("library", "b", 1).unwrap();
        assert_eq!(log.read(&store, None, SINCE).unwrap().items, 1);
        at(RETENTION_MS);
        // Request a#1 has expired, and the rejection has no figures.
        let expired = log.read(&store, None, SINCE).unwrap();
        assert_eq!((expired.items, expired.response_ms), (0, None));
        at(RETENTION_MS + 20_000);
        assert_eq!(log.read(&store, None, SINCE).unwrap(), empty);
    }

    #[test]
    fn pauses_count_once_and_only_while_no_request_runs() {
        static NOW: AtomicI64 = AtomicI64::new(0);
        fn clock() -> i64 {
            NOW.load(Ordering::SeqCst)
        }
        let at = |ms: i64| NOW.store(1_000_000 + ms, Ordering::SeqCst);
        let root = TempDirectory::new();
        let mut store = Store::local(root.0.clone());
        store.clock = clock;
        let begin = |ms, item: &str, attempt: &str| {
            at(ms);
            store
                .begin(&context(item, attempt, 1), &sent("model", 1))
                .unwrap()
        };
        let end = |ms, request: &Exchange, took| {
            at(ms);
            assert!(store.append(request, "terminal", "response", &reply(took, None)));
        };
        let slept = |ms, item: &str, attempt: &str, time: u64| {
            at(ms);
            let key = format!("slept:{attempt}");
            let context = context(item, attempt, 1);
            Sink::event(&store, &context, &key, "slept", &json!({"ms": time}));
        };
        let mut log = RequestLog::new("library", "job");
        let mut read = || log.read(&store, Some(1), SINCE).unwrap();
        // Two requests at once. The pause after a overlaps b for 1 s.
        let a = begin(0, "a", "a#1");
        let b = begin(500, "b", "b#1");
        end(1000, &a, 1000);
        end(2000, &b, 1500);
        slept(3000, "a", "a#1", 2000);
        // The pause that ended at 3 s is outside the shortest period.
        assert_eq!(read().sleep_only_ms, Some([1000, 0, 1000, 1000]));
        // It overlaps the pause after a for 1 s.
        slept(4500, "b", "b#1", 2500);
        let figures = read();
        assert_eq!((figures.items, figures.busy_ms), (2, 2000));
        assert_eq!(figures.sleep_only_ms, Some([2500, 2500, 2500, 2500]));
        assert_eq!(figures.sleep_per_item_ms, Some(2250.0));
        assert_eq!(figures.recent[0], (0, 0));
        assert_eq!(
            RequestLog::new("library", "job")
                .read(&store, Some(1), SINCE)
                .unwrap(),
            figures,
            "reading in steps changes nothing"
        );
        let other = RequestLog::new("library", "other")
            .read(&store, Some(1), SINCE)
            .unwrap();
        assert_eq!(other.sleep_only_ms, None, "pauses belong to one job");
        // A call without a pause is known to have none.
        let c = begin(5000, "c", "c#1");
        end(6000, &c, 1000);
        slept(6000, "c", "c#1", 0);
        assert_eq!(read().sleep_per_item_ms, Some(1500.0));

        store.remove_media("library", "b", 1).unwrap();
        assert_eq!(read().sleep_per_item_ms, Some(1000.0));
        at(RETENTION_MS + 4500);
        assert_eq!(read().sleep_only_ms, Some([0; 4]), "only c is left");
        at(RETENTION_MS + 5000);
        assert_eq!(read().sleep_only_ms, None);
    }

    #[test]
    fn recent_figures_keep_the_rate_of_parallel_requests() {
        // Each worker sends a 40 s request, then sleeps for 20 s.
        for workers in 1..=4 {
            let mut log = RequestLog::new("library", "job");
            for index in 0..100 {
                let started = index * 60_000 / workers;
                let ended = started + 40_000;
                log.finished.push(Finished {
                    item: index.to_string(),
                    started,
                    ended,
                    expires: i64::MAX,
                    answer: answer(&sent("model", 1), &reply(40_000, None).to_string()),
                });
                log.sleeps.push(Sleep {
                    started: ended,
                    ended: ended + 20_000,
                    expires: i64::MAX,
                });
            }
            // The period starts as the 80th request ends, so 20 more follow it.
            let since = (79 * 60_000 / workers + 40_000) as u64;
            let figures = log.figures([since; 3]);
            let (items, busy_ms) = figures.recent[0];
            let slept = figures.sleep_only_ms.unwrap()[1];
            // The last pause ends 20 s after the last request.
            let expected = 20 * 60_000 / workers as u64 + 20_000;
            assert_eq!((items, busy_ms + slept), (20, expected), "{workers}");
            assert_eq!(figures.sleep_per_request_ms, 20_000.0);
        }
    }

    #[test]
    fn a_text_has_the_figures_of_its_own_requests() {
        let root = TempDirectory::new();
        let store = Store::local(root.0.clone());
        let log = |attempt: &str, provenance: Value, tokens| {
            let mut request = sent("model", 1);
            request["provenance"] = provenance;
            let exchange = store.begin(&context("a", attempt, 1), &request).unwrap();
            assert!(store.append(&exchange, "terminal", "response", &reply(1500, tokens)));
        };
        let read = |attempts: &[&str]| {
            let attempts: Vec<_> = attempts.iter().map(|id| id.to_string()).collect();
            store.text_requests("library", &attempts).unwrap()
        };
        assert_eq!(read(&["photo#1"]), None);
        let converted = json!({"dimensions": [640, 480], "reused_original": false,
            "conversion": Duration::from_millis(250)});
        log("photo#1", json!({"dimensions": [1, 1]}), Some((1, 1)));
        log("photo#2", converted, Some((400, 100)));
        let photo = TextRequests {
            count: 1,
            conversion: Some(Conversion::Took(Duration::from_millis(250))),
            response_ms: 1500.0,
            effort: Some("high".into()),
            dimensions: Some([640, 480]),
            input_tokens: Some(400),
            output_tokens: Some(100),
            prompt_bytes: 100,
            image_bytes: 5000,
            output_bytes: 10,
        };
        assert_eq!(
            read(&["photo#2"]),
            Some(photo.clone()),
            "a retry has its own figures"
        );
        assert_eq!(
            read(&["photo#1"]).unwrap().conversion,
            None,
            "logged before M6"
        );
        log(
            "same#1",
            json!({"reused_original": true, "conversion": null}),
            None,
        );
        let same = read(&["same#1"]).unwrap();
        assert_eq!(same.conversion, Some(Conversion::NotNeeded));
        assert_eq!((same.input_tokens, same.output_tokens), (None, None));

        // Totals cover all frames of a video, or are left out.
        let video = read(&["photo#1", "photo#2"]).unwrap();
        assert_eq!(
            (video.count, video.response_ms, video.image_bytes),
            (2, 3000.0, 10_000)
        );
        assert_eq!(video.input_tokens, Some(401));
        assert_eq!(read(&["photo#2", "same#1"]).unwrap().output_tokens, None);
        assert_eq!(read(&["photo#2", "gone#1"]), None);
        assert_eq!(read(&[]), None);
    }

    /// Run by hand: `cargo test -p agr-ai --release large_log -- --ignored --nocapture`.
    #[test]
    #[ignore = "writes 100,000 synthetic requests"]
    fn large_log_is_read_in_short_steps() {
        let root = TempDirectory::new();
        let store = Store::local(root.0.clone());
        store.maintain().unwrap();
        let (mut request, mut response) = (sent("model", 1), reply(1500, Some((900, 200))));
        // As long as a real prompt and answer.
        request["messages"][0]["parts"][0]["text"] = json!("p".repeat(3000));
        response["text"] = json!("t".repeat(900));
        store
            .write(|tx, now| {
                for index in 0..100_000i64 {
                    let context = context(&format!("item-{index}"), &format!("{index}#1"), 1);
                    let exchange = Exchange {
                        id: format!("exchange:{index}#1"),
                        context,
                        expires: now + RETENTION_MS,
                    };
                    // Six days of requests, one after another.
                    let started = now - 6 * 86_400_000 + index * 5000;
                    insert(tx, &exchange, &exchange.id, "request", &request, started)?;
                    let id = format!("{}:terminal", exchange.id);
                    insert(tx, &exchange, &id, "response", &response, started + 1500)?;
                    let id = format!("event:{index}:slept");
                    insert(
                        tx,
                        &exchange,
                        &id,
                        SLEPT,
                        &json!({"ms": 2000}),
                        started + 3500,
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let mut log = RequestLog::new("library", "job");
        let (mut steps, mut longest) = (0, Duration::ZERO);
        let began = Instant::now();
        let figures = loop {
            let step = Instant::now();
            let figures = log.read(&store, Some(1), [0; 3]).unwrap();
            longest = longest.max(step.elapsed());
            steps += 1;
            if figures.complete {
                break figures;
            }
        };
        let first = began.elapsed();
        let averages = Instant::now();
        log.figures([0; 3]);
        let averages = averages.elapsed();
        let again = Instant::now();
        assert_eq!(log.read(&store, Some(1), [0; 3]).unwrap(), figures);
        println!(
            "first {first:?} in {steps} steps, longest {longest:?}, refresh {:?}, averages {averages:?}",
            again.elapsed()
        );
        assert_eq!(figures.items, 100_000);
        assert_eq!(figures.sleep_per_item_ms, Some(2000.0));
    }
}
