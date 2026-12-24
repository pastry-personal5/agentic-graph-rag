//! What the Statistics window shows about one import.

use crate::Services;
use agr_ai::exchanges::figures::{Figures, RequestLog};
use agr_domain::{
    ai::Throttle,
    jobs::{Job, State},
};
use std::time::Duration;

/// `None` in any value means that it was not recorded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Statistics {
    pub entries_per_second: Option<f64>,
    pub items_per_second: Option<f64>,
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
    let requests = match &services.ai {
        Some(ai) => {
            if log
                .as_ref()
                .is_none_or(|log| log.library != library.library_id || log.job != job.id)
            {
                *log = Some(RequestLog::new(&library.library_id, &job.id));
            }
            log.as_mut()?
                .read(&ai.exchanges, running.then_some(job.generation))
                .ok()?
        }
        None => Figures {
            complete: true,
            ..Figures::default()
        },
    };
    let progress = job.progress.unwrap_or_default();
    let per_second =
        |count: u64, ms: u64| (count > 0 && ms > 0).then(|| count as f64 * 1000.0 / ms as f64);
    Some(Statistics {
        entries_per_second: importing_ms.and_then(|ms| per_second(progress.cursor, ms)),
        items_per_second: per_second(requests.items, requests.busy_ms),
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
