//! Web search for one run of an Analyze job: which service is asked, and the
//! route from the dispatcher to it.

use agr_domain::{
    jobs::{
        Cancel,
        tasks::{Attempt, Call, Lease, Provider, Reply},
    },
    web::{self, Problem, Route, Search, Source},
};
use agr_places::web::Client;
use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Web<'a> {
    pub client: Option<&'a Client>,
    route: Mutex<Route>,
    /// Wikipedia didn't answer in this run.
    down: AtomicBool,
}

impl<'a> Web<'a> {
    pub fn new(client: Option<&'a Client>) -> Self {
        Self {
            client,
            ..Self::default()
        }
    }

    /// Why Tavily can't be asked now.
    pub fn away(&self) -> Option<Problem> {
        if !self.client.is_some_and(Client::has_key) {
            return Some(Problem::NoKey);
        }
        let route = self.route.lock().unwrap_or_else(PoisonError::into_inner);
        route.reason(Instant::now())
    }

    pub fn answers(&self, source: Source) -> bool {
        source == Source::Tavily || !self.down.load(Ordering::SeqCst)
    }

    fn search(&self, source: Source, search: &Search, signature: &str) -> Reply {
        let Some(client) = self.client else {
            return Reply::UnsentPermanent;
        };
        let answer = |result| Reply::Answer(web::answer(signature, source, result));
        match (client.search(source, search), source) {
            (Ok(pages), _) => answer(Ok(&pages)),
            (Err(problem), Source::Wikipedia) => Reply::Later {
                sent: problem != Problem::Unsent,
                wait: problem.wikipedia_wait(),
            },
            (Err(problem), Source::Tavily) => {
                let mut route = self.route.lock().unwrap_or_else(PoisonError::into_inner);
                route.note(problem, Instant::now());
                match problem {
                    Problem::NoKey | Problem::Unsent => Reply::UnsentPermanent,
                    // It may have been answered and charged.
                    Problem::Unavailable => Reply::Unknown,
                    Problem::Refused | Problem::Exhausted | Problem::Busy(_) => {
                        answer(Err(problem))
                    }
                }
            }
        }
    }
}

/// Sends searches to the web and every other call to the AI service. Searches
/// stay out of the AI history.
pub(crate) struct Routed<'a, P> {
    pub ai: P,
    pub web: &'a Web<'a>,
    pub cancel: &'a Cancel,
}

impl<P: Provider> Provider for Routed<'_, P> {
    fn send(&self, attempt: &Attempt, call: &Call) -> Reply {
        self.ai.send(attempt, call)
    }

    fn send_leased(&self, lease: &Lease, attempt: &Attempt, call: &Call) -> (Reply, Option<u64>) {
        match call {
            Call::Search { .. } if self.cancel.is_set() => (Reply::Unsent, None),
            Call::Search {
                source,
                search,
                signature,
            } => (self.web.search(*source, search, signature), None),
            _ => self.ai.send_leased(lease, attempt, call),
        }
    }

    fn ready(&self) -> bool {
        self.ai.ready()
    }

    fn decision(&self, lease: &Lease, attempt: Option<&str>, stage: &str) {
        if stage == "web_search_wait" {
            self.web.down.store(true, Ordering::SeqCst);
        }
        if !lease.search {
            self.ai.decision(lease, attempt, stage);
        }
    }

    fn slept(&self, lease: &Lease, attempt: &str, time: Duration) {
        self.ai.slept(lease, attempt, time);
    }
}
