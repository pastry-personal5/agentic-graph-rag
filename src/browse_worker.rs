//! Reads Browse independently of the job queue and its write locks.

use crate::{
    browse_controller::ffi::BrowseController,
    local_library::{Connection, Failure, browse::Browse},
};
use agentic_graph_rag_core::browse::{
    AccountOption, Cursor, Details, Located, Page, Position, Selection, SelectionBase,
};
use cxx_qt::CxxQtThread;
use std::{
    cell::RefCell,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

pub enum Action {
    Reload {
        viewport: Option<Position>,
        current: Option<String>,
        selection: SelectionBase,
    },
    Reveal {
        id: String,
        account: Option<String>,
    },
    Extend(Cursor),
    Details(String),
    Count(Selection),
    Poll(Option<u64>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Window,
    Details,
    Count,
    Poll,
}

impl Action {
    pub fn lane(&self) -> Lane {
        match self {
            Self::Reload { .. } | Self::Reveal { .. } | Self::Extend(_) => Lane::Window,
            Self::Details(_) => Lane::Details,
            Self::Count(_) => Lane::Count,
            Self::Poll(_) => Lane::Poll,
        }
    }
}

pub struct Request {
    pub library: String,
    pub session: u64,
    pub id: u64,
    pub scope: Option<String>,
    pub receiver: CxxQtThread<BrowseController>,
    pub action: Action,
}

pub struct Reply {
    pub root: PathBuf,
    pub baseline: u64,
    pub started: u64,
    pub observed: u64,
    pub data: Data,
}

pub enum Data {
    Reloaded {
        page: Page,
        accounts: Vec<AccountOption>,
        current: Located<Position>,
        range: SelectionBase,
    },
    Revealed {
        found: Located<Page>,
        accounts: Vec<AccountOption>,
    },
    Extended(Page),
    Details(Box<Located<Details>>),
    Count(u64),
    Polled(Option<Vec<AccountOption>>),
}

impl Action {
    fn read(&self, db: &Browse, scope: Option<&str>) -> Result<Reply, Failure> {
        if let Self::Poll(known) = self {
            let revision = db.revision()?;
            let accounts = if *known == Some(revision) {
                None
            } else {
                Some(db.accounts()?)
            };
            return Ok(Reply {
                root: db.root().to_owned(),
                baseline: revision,
                started: revision,
                observed: if accounts.is_some() {
                    db.revision()?
                } else {
                    revision
                },
                data: Data::Polled(accounts),
            });
        }
        let read = db.consistent(|db| {
            Ok(match self {
                Self::Reload {
                    viewport,
                    current,
                    selection,
                } => {
                    let current = match current {
                        Some(id) => position(db, scope, id)?,
                        None => Located::Missing,
                    };
                    let mut page = None;
                    if let Some(key) = viewport
                        && let Located::Found(around) = db.around(scope, &key.id)?
                    {
                        page = Some(around);
                    }
                    if page.is_none()
                        && let Located::Found(key) = &current
                        && let Located::Found(around) = db.around(scope, &key.id)?
                    {
                        page = Some(around);
                    }
                    if page.is_none()
                        && let Some(key) = viewport
                    {
                        let around = db.around_position(scope, key, None)?;
                        if !around.rows.is_empty() {
                            page = Some(around);
                        }
                    }
                    let page = match page {
                        Some(page) => page,
                        None => db.page(scope, None)?,
                    };
                    let range = match selection {
                        SelectionBase::Range { low, high } => {
                            match (
                                position(db, scope, &low.id)?,
                                position(db, scope, &high.id)?,
                            ) {
                                (Located::Found(a), Located::Found(b)) => {
                                    let (low, high) = if a <= b { (a, b) } else { (b, a) };
                                    SelectionBase::Range { low, high }
                                }
                                _ => SelectionBase::Explicit,
                            }
                        }
                        other => other.clone(),
                    };
                    Data::Reloaded {
                        page,
                        accounts: db.accounts()?,
                        current,
                        range,
                    }
                }
                Self::Reveal { id, account } => Data::Revealed {
                    found: db.around(account.as_deref().or(scope), id)?,
                    accounts: db.accounts()?,
                },
                Self::Extend(cursor) => Data::Extended(db.page(scope, Some(cursor))?),
                Self::Details(id) => Data::Details(Box::new(db.details(scope, id)?)),
                Self::Count(selection) => Data::Count(db.count(scope, selection)?),
                Self::Poll(_) => unreachable!(),
            })
        })?;
        Ok(Reply {
            started: read.started,
            baseline: read.baseline,
            observed: read.observed,
            data: read.value,
            root: db.root().to_owned(),
        })
    }
}

fn position(db: &Browse, scope: Option<&str>, id: &str) -> Result<Located<Position>, Failure> {
    Ok(match db.find_row(scope, id)? {
        Located::Found(row) => Located::Found(row.position),
        Located::OutsideAccount => Located::OutsideAccount,
        Located::Missing => Located::Missing,
    })
}

thread_local! {
    static SENDER: RefCell<Option<Sender<Request>>> = const { RefCell::new(None) };
}

pub fn sender() -> Option<Sender<Request>> {
    SENDER.with(|sender| sender.borrow().clone())
}

#[cfg(test)]
pub fn fixture_sender(sender: Option<Sender<Request>>) {
    SENDER.with(|handle| handle.replace(sender));
}

pub struct BrowseWorker(Option<JoinHandle<()>>);

impl BrowseWorker {
    pub fn start(connection: Arc<Mutex<Connection>>) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Request>();
        let worker = thread::Builder::new()
            .name("browse".into())
            .spawn(move || {
                let mut opened = None;
                let mut epoch = None;
                while let Ok(request) = receiver.recv() {
                    if request.receiver.is_destroyed() {
                        continue;
                    }
                    let Request {
                        library,
                        session,
                        id,
                        scope,
                        receiver,
                        action,
                    } = request;
                    if epoch != Some(session) {
                        epoch = Some(session);
                        opened = None;
                    }
                    let result = (|| {
                        if opened.is_none() {
                            opened = Some(
                                connection
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .open_for_browse(&library, session)?,
                            );
                        }
                        action.read(
                            opened.as_ref().ok_or(Failure::Unavailable)?,
                            scope.as_deref(),
                        )
                    })();
                    if result.is_err() {
                        opened = None;
                    }
                    let _ =
                        receiver.queue(move |controller| controller.complete(id, action, result));
                }
            })?;
        SENDER.with(|handle| handle.replace(Some(sender)));
        Ok(Self(Some(worker)))
    }
}

impl Drop for BrowseWorker {
    fn drop(&mut self) {
        SENDER.with(|handle| handle.replace(None));
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}
