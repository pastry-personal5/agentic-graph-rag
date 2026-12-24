//! What the Statistics window shows about one import.

use crate::Services;
use agr_ai::exchanges::figures::{Figures, RequestLog};
use agr_domain::{
    ai::Throttle,
    jobs::{Job, State},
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
    /// The whole import, then its last 1, 5 and 15 minutes.
    pub speeds: [Speed; 4],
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
    let (importing_ms, waiting) = library.import_effort(&job.id).ok()?;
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
    let imported = (progress.cursor, importing_ms.unwrap_or(0));
    let described = (requests.items, requests.busy_ms);
    let speed = |entries, items| Speed {
        entries_per_second: per_second(entries),
        items_per_second: per_second(items),
    };
    let latest = requests.latest.as_ref();
    Some(Statistics {
        speeds: [
            speed(imported, described),
            speed(one, requests.recent[0]),
            speed(five, requests.recent[1]),
            speed(fifteen, requests.recent[2]),
        ],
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
                        described: job.calls.described,
                        waiting,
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
    described: u64,
    waiting: u64,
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
    let processed = work.processed as f64;
    let import = importing_ms? as f64 / processed * work.left as f64;
    // Waiting items count too, or the first batches would look almost free.
    let described_share = (work.described + work.waiting) as f64 / processed;
    let items = work.waiting as f64 + work.left as f64 * described_share;
    if items == 0.0 {
        return Some(import as u64);
    }
    let response = requests.response_ms.filter(|ms| *ms > 0.0)?;
    let pause = throttle
        .pause(Duration::from_secs_f64(response / 1000.0))
        .as_secs_f64()
        * 1000.0;
    let per_item = requests.busy_ms as f64 / requests.items as f64;
    Some((import + items * per_item * (response + pause) / response) as u64)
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
    fn the_time_remaining_covers_waiting_text_and_pauses() {
        let requests = Figures {
            items: 10,
            busy_ms: 20_000,
            response_ms: Some(4000.0),
            ..Figures::default()
        };
        let work = |processed, left, described, waiting| Work {
            processed,
            left,
            described,
            waiting,
        };
        let estimate = |work, throttle| remaining(work, Some(1000), &requests, throttle);
        // 50 entries at 10 ms, and 25 more items at 2 s each.
        let half = || work(100, 50, 50, 0);
        assert_eq!(estimate(half(), Throttle::Off), Some(50_500));
        assert_eq!(estimate(half(), Throttle::Seconds(4)), Some(100_500));
        assert_eq!(estimate(half(), Throttle::Auto), Some(75_500));
        // The last batch still waits for text.
        assert_eq!(estimate(work(100, 0, 80, 20), Throttle::Off), Some(40_000));
        assert_eq!(estimate(work(100, 0, 100, 0), Throttle::Off), Some(0));
        // Nothing to base an estimate on.
        assert_eq!(estimate(work(0, 100, 0, 0), Throttle::Off), None);
        let none = Figures::default();
        let first = || work(50, 50, 0, 50);
        assert_eq!(remaining(first(), Some(1000), &none, Throttle::Off), None);
        assert_eq!(remaining(half(), None, &requests, Throttle::Off), None);
        // Without an AI backend only the entries count.
        let plain = work(100, 50, 0, 0);
        assert_eq!(
            remaining(plain, Some(1000), &none, Throttle::Off),
            Some(500)
        );
    }
}
