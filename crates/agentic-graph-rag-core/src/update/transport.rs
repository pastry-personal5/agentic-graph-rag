//! Single-request handoff between the job runner and a viewer-owned thread.

use super::{Details, Next, Request, Stop, VerifiedItem, ViewerSource};
use crate::jobs::{Cancel, Claim, UpdateReason};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc},
    time::{Duration, Instant},
};

const CHECK_INTERVAL: Duration = Duration::from_millis(250);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    driver: u64,
    document: u64,
    sender: Option<mpsc::Sender<Call>>,
    pending: Option<u64>,
    ticket: u64,
    closing: bool,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Default)]
pub struct ViewerPort(Arc<Mutex<State>>);

pub struct ViewerReceiver {
    state: Arc<Mutex<State>>,
    driver: u64,
    inbox: mpsc::Receiver<Call>,
}

pub struct Call {
    pub claim: Claim,
    pub step: u64,
    pub operation: Operation,
    ticket: u64,
    cancel: Cancel,
    state: Weak<Mutex<State>>,
    response: Option<mpsc::SyncSender<Result<Reply, Stop>>>,
}

pub enum Operation {
    Open { account: String, item: String },
    Current { account: String, item: String },
    Verify(VerifiedItem),
    Read(VerifiedItem),
    Fetch(VerifiedItem),
    Download(VerifiedItem),
    Next(VerifiedItem),
}

pub enum Reply {
    Item(VerifiedItem),
    Details(Option<Details>),
    Image(Option<Vec<u8>>),
    Download(Vec<u8>),
    Next(Next),
}

impl ViewerPort {
    pub fn attach(&self) -> ViewerReceiver {
        let (sender, inbox) = mpsc::channel();
        let mut state = lock(&self.0);
        state.driver += 1;
        state.sender = (!state.closing).then_some(sender);
        state.pending = None;
        ViewerReceiver {
            state: self.0.clone(),
            driver: state.driver,
            inbox,
        }
    }

    pub fn attached(&self) -> bool {
        lock(&self.0).sender.is_some()
    }

    pub fn close_app(&self) {
        let mut state = lock(&self.0);
        state.closing = true;
        state.sender = None;
        state.pending = None;
    }

    pub fn app_closing(&self) -> bool {
        lock(&self.0).closing
    }

    fn request(&self, request: &Request<'_>, operation: Operation) -> Result<Reply, Stop> {
        request.check()?;
        let unavailable = || Stop::from(UpdateReason::ViewerUnavailable);
        let (response, inbox) = mpsc::sync_channel(1);
        let (sender, ticket, driver, document) = {
            let mut state = lock(&self.0);
            let sender = state
                .sender
                .clone()
                .filter(|_| state.pending.is_none())
                .ok_or_else(unavailable)?;
            state.ticket += 1;
            state.pending = Some(state.ticket);
            (sender, state.ticket, state.driver, state.document)
        };
        sender
            .send(Call {
                claim: request.claim.clone(),
                step: request.step,
                operation,
                ticket,
                cancel: request.cancel.clone(),
                state: Arc::downgrade(&self.0),
                response: Some(response),
            })
            .map_err(|_| unavailable())?;
        let check_epoch = || {
            request.check()?;
            let state = lock(&self.0);
            if state.closing {
                return Err(Stop::NotRunning);
            }
            if state.sender.is_none() || state.driver != driver || state.document != document {
                return Err(unavailable());
            }
            Ok(())
        };
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        loop {
            check_epoch()?;
            let timeout = deadline
                .saturating_duration_since(Instant::now())
                .min(CHECK_INTERVAL);
            if timeout.is_zero() {
                return Err(unavailable());
            }
            match inbox.recv_timeout(timeout) {
                Ok(reply) => {
                    check_epoch()?;
                    return reply;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(unavailable()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl ViewerReceiver {
    pub fn try_recv(&self) -> Option<Call> {
        while let Ok(call) = self.inbox.try_recv() {
            if lock(&self.state).pending == Some(call.ticket) {
                return Some(call);
            }
        }
        None
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Option<Call> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let call = self.inbox.recv_timeout(remaining).ok()?;
            if lock(&self.state).pending == Some(call.ticket) {
                return Some(call);
            }
        }
    }

    /// The old page can no longer move the active viewer.
    pub fn invalidate_document(&self) {
        let mut state = lock(&self.state);
        if state.driver == self.driver {
            state.document += 1;
            state.pending = None;
        }
    }
}

impl Drop for ViewerReceiver {
    fn drop(&mut self) {
        let mut state = lock(&self.state);
        if state.driver == self.driver {
            state.sender = None;
            state.pending = None;
        }
    }
}

impl Call {
    pub fn is_current(&self) -> bool {
        !self.cancel.is_set() && self.is_pending()
    }

    pub fn is_pending(&self) -> bool {
        self.state
            .upgrade()
            .is_some_and(|state| lock(&state).pending == Some(self.ticket))
    }

    pub fn finish(mut self, reply: Result<Reply, Stop>) {
        if self.release()
            && let Some(response) = self.response.take()
        {
            let _ = response.send(reply);
        }
    }

    fn release(&self) -> bool {
        let Some(state) = self.state.upgrade() else {
            return false;
        };
        let mut state = lock(&state);
        if state.pending != Some(self.ticket) {
            return false;
        }
        state.pending = None;
        true
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.release();
    }
}

impl ViewerSource for ViewerPort {
    fn open(&self, request: &Request<'_>, account: &str, item: &str) -> Result<VerifiedItem, Stop> {
        match self.request(
            request,
            Operation::Open {
                account: account.into(),
                item: item.into(),
            },
        )? {
            Reply::Item(item) => Ok(item),
            _ => Err(UpdateReason::ViewerUnavailable.into()),
        }
    }

    fn current(
        &self,
        request: &Request<'_>,
        account: &str,
        item: &str,
    ) -> Result<VerifiedItem, Stop> {
        match self.request(
            request,
            Operation::Current {
                account: account.into(),
                item: item.into(),
            },
        )? {
            Reply::Item(item) => Ok(item),
            _ => Err(UpdateReason::ItemUnavailable.into()),
        }
    }

    fn settle(&self, request: &Request<'_>) -> Result<(), Stop> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        loop {
            request.check()?;
            {
                let state = lock(&self.0);
                if state.sender.is_none() {
                    return Err(UpdateReason::ViewerUnavailable.into());
                }
                if state.pending.is_none() {
                    return Ok(());
                }
            }
            let remaining = deadline
                .saturating_duration_since(Instant::now())
                .min(CHECK_INTERVAL);
            if remaining.is_zero() {
                return Err(UpdateReason::ViewerUnavailable.into());
            }
            std::thread::sleep(remaining);
        }
    }

    fn verify(&self, request: &Request<'_>, expected: &VerifiedItem) -> Result<VerifiedItem, Stop> {
        match self.request(request, Operation::Verify(expected.clone()))? {
            Reply::Item(item) => Ok(item),
            _ => Err(UpdateReason::ViewerUnavailable.into()),
        }
    }

    fn read(
        &self,
        request: &Request<'_>,
        expected: &VerifiedItem,
    ) -> Result<Option<Details>, Stop> {
        match self.request(request, Operation::Read(expected.clone()))? {
            Reply::Details(details) => Ok(details),
            _ => Err(UpdateReason::ViewerUnavailable.into()),
        }
    }

    fn fetch(
        &self,
        request: &Request<'_>,
        expected: &VerifiedItem,
    ) -> Result<Option<Vec<u8>>, Stop> {
        match self.request(request, Operation::Fetch(expected.clone()))? {
            Reply::Image(image) => Ok(image),
            _ => Err(UpdateReason::ViewerUnavailable.into()),
        }
    }

    fn download(&self, request: &Request<'_>, expected: &VerifiedItem) -> Result<Vec<u8>, Stop> {
        match self.request(request, Operation::Download(expected.clone()))? {
            Reply::Download(bytes) => Ok(bytes),
            _ => Err(UpdateReason::PhotoDownloadUnavailable.into()),
        }
    }

    fn next(&self, request: &Request<'_>, expected: &VerifiedItem) -> Result<Next, Stop> {
        match self.request(request, Operation::Next(expected.clone()))? {
            Reply::Next(next) => Ok(next),
            _ => Err(UpdateReason::ViewerUnavailable.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::Cancel;

    fn claim(generation: u64) -> Claim {
        Claim {
            job_id: "fixture".into(),
            generation,
        }
    }

    #[test]
    fn abandoned_request_blocks_the_next_job_until_the_call_is_settled() {
        let port = ViewerPort::default();
        let viewer = port.attach();
        let old = Cancel::default();
        let current = Cancel::default();
        std::thread::scope(|scope| {
            let running = scope.spawn(|| {
                port.open(
                    &Request {
                        claim: &claim(1),
                        step: 1,
                        cancel: &old,
                    },
                    "account",
                    "one",
                )
            });
            let first = viewer.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(first.claim.generation, 1);
            old.set();
            assert_eq!(running.join().unwrap(), Err(Stop::NotRunning));
            assert_eq!(
                port.open(
                    &Request {
                        claim: &claim(2),
                        step: 1,
                        cancel: &current
                    },
                    "account",
                    "two"
                ),
                Err(UpdateReason::ViewerUnavailable.into())
            );
            first.finish(Err(UpdateReason::ViewerMoved.into()));

            let running = scope.spawn(|| {
                port.open(
                    &Request {
                        claim: &claim(2),
                        step: 1,
                        cancel: &current,
                    },
                    "account",
                    "two",
                )
            });
            let call = viewer.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(call.claim.generation, 2);
            call.finish(Ok(Reply::Item(VerifiedItem {
                account_id: "account".into(),
                item_id: "two".into(),
                kind: None,
                document: 1,
                route: 2,
            })));
            assert_eq!(running.join().unwrap().unwrap().item_id, "two");
        });
    }

    #[test]
    fn detached_or_replaced_viewer_releases_a_waiter_before_the_old_call_replies() {
        let port = ViewerPort::default();
        for detach in [false, true] {
            let viewer = port.attach();
            std::thread::scope(|scope| {
                let (finished, observed) = mpsc::channel();
                let port = &port;
                scope.spawn(move || {
                    let result = port.open(
                        &Request {
                            claim: &claim(1),
                            step: 1,
                            cancel: &Cancel::default(),
                        },
                        "account",
                        "one",
                    );
                    let _ = finished.send(result);
                });
                let call = viewer.recv_timeout(Duration::from_secs(2)).unwrap();
                if detach {
                    drop(viewer);
                } else {
                    viewer.invalidate_document();
                }
                let result = observed.recv_timeout(Duration::from_secs(2));
                call.finish(Err(UpdateReason::ViewerMoved.into()));
                assert_eq!(result.unwrap(), Err(UpdateReason::ViewerUnavailable.into()));
            });
        }
    }
}
