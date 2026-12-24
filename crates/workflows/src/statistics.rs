//! What the Statistics window shows about one import.

use crate::Services;
use agr_ai::exchanges::{
    RETENTION_MS,
    figures::{Figures, RequestLog},
};
use agr_domain::{
    ai::Throttle,
    jobs::{Calls, Job, State},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The recent periods, in milliseconds.
const PERIODS: [u64; 3] = [60_000, 5 * 60_000, 15 * 60_000];

/// `None` in any value means that it was not recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed {
    pub entries_per_second: Option<f64>,
    pub items_per_second: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pace {
    pub entry_ms: Option<f64>,
    pub item_ms: Option<f64>,
    pub output_tokens_per_second: Option<f64>,
    pub response_ms: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Statistics {
    /// The whole import, then its last 1, 5 and 15 minutes. The time includes
    /// the pauses after AI calls.
    pub speeds: [Speed; 4],
    pub speeds_without_sleep: [Speed; 4],
    /// The average of the whole import, then the newest batch and response.
    pub paces: [Pace; 2],
    /// Only while the import runs.
    pub remaining_ms: Option<u64>,
    pub requests: Figures,
}

/// Read the figures of `job`, reusing what `log` already holds for it.
pub fn read(
    services: &Services,
    job: &Job,
    throttle: Throttle,
    log: &mut Option<RequestLog>,
) -> Option<Statistics> {
    let library = &services.library;
    let (importing_ms, waiting, text_left) = library.import_effort(&job.id).ok()?;
    let running = job.state == State::Running;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    let since = recent_since(job.settled_ms, now);
    let [one, five, fifteen, newest] = library.recent_imports(&job.id, since).ok()?;
    let requests = match &services.ai {
        Some(ai) => {
            if log
                .as_ref()
                .is_none_or(|log| log.library != library.library_id || log.job != job.id)
            {
                *log = Some(RequestLog::new(&library.library_id, &job.id));
            }
            log.as_mut()?
                .read(&ai.exchanges, running.then_some(job.generation), since)
                .ok()?
        }
        None => Figures {
            complete: true,
            ..Figures::default()
        },
    };
    let progress = job.progress.unwrap_or_default();
    // Entries already in the library need no text or sleep, so they would make
    // the import look faster than it is.
    let new = progress.cursor.saturating_sub(progress.totals.reused);
    let imported = (
        new,
        importing_ms.unwrap_or(0) * new / progress.cursor.max(1),
    );
    let described = (requests.items, requests.busy_ms);
    let [one_items, five_items, fifteen_items] = requests.recent;
    let periods = [
        (imported, described),
        (one, one_items),
        (five, five_items),
        (fifteen, fifteen_items),
    ];
    let speed = |(entries, items)| Speed {
        entries_per_second: per_second(entries),
        items_per_second: per_second(items),
    };
    let starts = [job.started_ms.unwrap_or(0), since[0], since[1], since[2]];
    let slept = sleep(&requests, job.calls, starts, now);
    let latest = requests.latest.as_ref();
    Some(Statistics {
        speeds: std::array::from_fn(|period| {
            slept[period].map_or(Speed::default(), |slept| {
                let (entries, items) = periods[period];
                speed((with_sleep(entries, slept), with_sleep(items, slept)))
            })
        }),
        speeds_without_sleep: periods.map(speed),
        paces: [
            Pace {
                entry_ms: ms_each(imported),
                item_ms: ms_each(described),
                output_tokens_per_second: requests.output_tokens_per_second,
                response_ms: requests.response_ms,
            },
            Pace {
                entry_ms: ms_each(newest),
                item_ms: latest.map(|latest| latest.item_ms as f64),
                output_tokens_per_second: latest.and_then(|latest| latest.output_tokens_per_second),
                response_ms: latest.map(|latest| latest.response_ms),
            },
        ],
        remaining_ms: running
            .then(|| {
                remaining(
                    Work {
                        processed: progress.cursor,
                        left: progress.total.saturating_sub(progress.cursor),
                        texts: text_left.map(|left| waiting + left),
                    },
                    importing_ms,
                    &requests,
                    throttle,
                )
            })
            .flatten(),
        requests,
    })
}

/// Where the recent periods start. They end now, or when the import ended.
fn recent_since(settled_ms: Option<u64>, now: u64) -> [u64; 3] {
    PERIODS.map(|period| settled_ms.unwrap_or(now).saturating_sub(period))
}

/// The time that sleep added to each period, or `None` when the log does not
/// tell. It keeps requests and pauses for a limited time.
fn sleep(requests: &Figures, calls: Calls, starts: [u64; 4], now: u64) -> [Option<u64>; 4] {
    let called = requests.items + calls.described + calls.failed > 0;
    let slept = requests.sleep_only_ms.or((!called).then_some([0; 4]));
    std::array::from_fn(|period| {
        let logged = !called || starts[period] + RETENTION_MS as u64 > now;
        slept.filter(|_| logged).map(|slept| slept[period])
    })
}

/// A period without any work of its own stays without a speed.
fn with_sleep((count, ms): (u64, u64), slept: u64) -> (u64, u64) {
    (count, if ms > 0 { ms + slept } else { 0 })
}

/// The time each of `count` took, when there is any to average.
fn ms_each((count, ms): (u64, u64)) -> Option<f64> {
    (count > 0 && ms > 0).then(|| ms as f64 / count as f64)
}

fn per_second(counted: (u64, u64)) -> Option<f64> {
    ms_each(counted).map(|ms| 1000.0 / ms)
}

struct Work {
    processed: u64,
    left: u64,
    /// The photos and videos that still need text, imported or not. Items that
    /// already have it in the library are left out.
    texts: Option<u64>,
}

/// The entries left, plus the text that they and earlier entries still need.
fn remaining(
    work: Work,
    importing_ms: Option<u64>,
    requests: &Figures,
    throttle: Throttle,
) -> Option<u64> {
    if work.processed == 0 {
        return None;
    }
    let import = importing_ms? as f64 / work.processed as f64 * work.left as f64;
    let items = work.texts? as f64;
    if items == 0.0 {
        return Some(import as u64);
    }
    let response = requests.response_ms.filter(|ms| *ms > 0.0)?;
    let pause = throttle
        .pause(Duration::from_secs_f64(response / 1000.0))
        .as_secs_f64()
        * 1000.0;
    // Parallel requests can run during each other's pauses, so scale the time
    // with sleep from the logged pauses to the current setting.
    let slept = requests.sleep_only_ms.map_or(0, |slept| slept[0]);
    let per_item = (requests.busy_ms + slept) as f64 / requests.items as f64;
    let scale = (response + pause) / (response + requests.sleep_per_request_ms);
    Some((import + items * per_item * scale) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_speeds_end_now_or_when_the_import_ended() {
        let now = 10_000_000;
        assert_eq!(recent_since(None, now), [9_940_000, 9_700_000, 9_100_000]);
        assert_eq!(recent_since(Some(400_000), now), [340_000, 100_000, 0]);
    }

    #[test]
    fn a_speed_and_a_pace_need_a_count_and_a_time() {
        assert_eq!(per_second((50, 4000)), Some(12.5));
        assert_eq!(ms_each((50, 4000)), Some(80.0));
        assert_eq!((per_second((0, 4000)), ms_each((50, 0))), (None, None));
    }

    #[test]
    fn sleep_is_added_only_where_the_log_still_covers_it() {
        let now = 2 * RETENTION_MS as u64;
        let recent = [now - 9000, now - 1000, now - 5000, now - 9000];
        let old = [1, now - 1000, now - 5000, now - 9000];
        let calls = Calls {
            described: 2,
            ..Calls::default()
        };
        let figures = |items, sleep_only_ms| Figures {
            items,
            sleep_only_ms,
            ..Figures::default()
        };
        let slept = figures(2, Some([40, 10, 20, 30]));
        let all = [Some(40), Some(10), Some(20), Some(30)];
        assert_eq!(sleep(&slept, calls, recent, now), all);
        // The first requests of a long import have expired.
        let later = [None, Some(10), Some(20), Some(30)];
        assert_eq!(sleep(&slept, calls, old, now), later);
        // Requests from before pauses were logged.
        assert_eq!(sleep(&figures(2, None), calls, recent, now), [None; 4]);
        // Without AI calls there is no sleep, however old the import is.
        let none = figures(0, None);
        assert_eq!(sleep(&none, Calls::default(), [1; 4], now), [Some(0); 4]);
        assert_eq!(sleep(&none, calls, [1; 4], now), [None; 4], "all expired");

        assert_eq!(per_second(with_sleep((50, 4000), 6000)), Some(5.0));
        assert_eq!(per_second(with_sleep((50, 0), 6000)), None);
    }

    #[test]
    fn the_time_remaining_covers_waiting_text_and_pauses() {
        let requests = Figures {
            items: 10,
            busy_ms: 20_000,
            response_ms: Some(4000.0),
            ..Figures::default()
        };
        let work = |processed, left, texts| Work {
            processed,
            left,
            texts: Some(texts),
        };
        let estimate = |work, throttle| remaining(work, Some(1000), &requests, throttle);
        // 50 entries at 10 ms, and 25 more items at 2 s each.
        let half = || work(100, 50, 25);
        assert_eq!(estimate(half(), Throttle::Off), Some(50_500));
        assert_eq!(estimate(half(), Throttle::Seconds(4)), Some(100_500));
        assert_eq!(estimate(half(), Throttle::Auto), Some(75_500));
        // The last batch still waits for text.
        assert_eq!(estimate(work(100, 0, 20), Throttle::Off), Some(40_000));
        assert_eq!(estimate(work(100, 0, 0), Throttle::Off), Some(0));
        // Two parallel requests that take turns: one sleeps for 4 s while the
        // other runs for 4 s, so an item takes 4 s and no time is only slept.
        let turns = Figures {
            items: 10,
            busy_ms: 40_000,
            sleep_only_ms: Some([0; 4]),
            sleep_per_request_ms: 4000.0,
            response_ms: Some(4000.0),
            ..Figures::default()
        };
        // The same requests and sleep, one at a time.
        let single = Figures {
            sleep_only_ms: Some([40_000; 4]),
            ..turns.clone()
        };
        let texts = |figures, throttle| remaining(work(100, 0, 20), Some(1000), figures, throttle);
        assert_eq!(texts(&turns, Throttle::Seconds(4)), Some(80_000));
        assert_eq!(texts(&turns, Throttle::Off), Some(40_000));
        assert_eq!(texts(&single, Throttle::Seconds(4)), Some(160_000));
        assert_eq!(texts(&single, Throttle::Off), Some(80_000));
        // Nothing to base an estimate on.
        assert_eq!(estimate(work(0, 100, 0), Throttle::Off), None);
        let none = Figures::default();
        let first = || work(50, 50, 50);
        assert_eq!(remaining(first(), Some(1000), &none, Throttle::Off), None);
        assert_eq!(remaining(half(), None, &requests, Throttle::Off), None);
        let unknown = Work {
            texts: None,
            ..half()
        };
        assert_eq!(estimate(unknown, Throttle::Off), None);
        // 1,400 of 1,450 entries were already in the library, but the rest are
        // new: 942 entries at 10 ms, and 950 items at 2 s each and 4 s of sleep.
        assert_eq!(
            remaining(
                work(1450, 942, 950),
                Some(14_500),
                &requests,
                Throttle::Seconds(4)
            ),
            Some(3_809_420)
        );
        // Without an AI backend, or with text for every entry, only the entries count.
        let plain = work(100, 50, 0);
        assert_eq!(
            remaining(plain, Some(1000), &none, Throttle::Off),
            Some(500)
        );
    }
}
