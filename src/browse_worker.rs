//! Reads Browse independently of the job queue and its write locks.

use crate::browse_controller::ffi::BrowseController;
use agr_domain::{
    browse::{
        AccountOption, Cursor, CursorOrder, DateRow, Details, Located, Page, Position, Row,
        Selection, SelectionBase, date_rows,
    },
    removal::{self, RemovalStore},
    search::live::{Cursor as SearchCursor, Page as SearchPage, Query},
    similarity::{Cutoff, DISPLAY_CUTOFF, Ranking, Unavailable},
};
use agr_library::{
    Connection, Failure,
    browse::{Browse, DateFilter},
    similarity::{Continuation, Coverage, SimilarResult},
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
    Search {
        query: Query,
        cursor: Option<SearchCursor>,
    },
    Similar {
        anchor: String,
        cursor: Option<Continuation>,
    },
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
    ViewerReload {
        viewport: Option<String>,
        current: Option<String>,
        media: Option<String>,
        selection: SelectionBase,
    },
    Details(String),
    ViewerPreview {
        account: String,
        item: String,
    },
    Count(Selection),
    ViewerCount(Selection),
    Poll(Option<u64>),
    Status(Option<u64>),
    Removal(RemovalAction),
    Correction(CorrectionAction),
    /// The capture date tree, dated in this time zone.
    DateTree(String),
    /// The items a bulk removal would remove. `accounts` names the selected
    /// accounts; empty means every account.
    Resolve {
        selection: Selection,
        viewer: bool,
        accounts: Vec<String>,
        revision: Option<u64>,
    },
}

pub enum CorrectionAction {
    Open(String),
    Save(agr_domain::corrections::Command),
    OpenMerge(String),
    ResolveMerge {
        key: String,
        stamp: String,
        choices: serde_json::Value,
    },
}

pub const REMOVED_PAGE: usize = 48;

pub enum RemovalAction {
    List(Option<removal::Position>),
    Remove(removal::Remove),
    Allow(removal::AllowReimport),
}

pub enum RemovalData {
    Listed {
        rows: Vec<removal::Removed>,
        append: bool,
    },
    Erased {
        id: String,
    },
    Allowed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Removal,
    Correction,
    /// Separate from removal commands, so neither supersedes the other.
    Resolve,
    Window,
    Details,
    Count,
    Preview,
    Poll,
    Tree,
    Status,
}

pub const LANES: usize = 10;

impl Action {
    pub fn lane(&self) -> Lane {
        match self {
            Self::Reload { .. }
            | Self::ViewerReload { .. }
            | Self::Reveal { .. }
            | Self::Search { .. }
            | Self::Similar { .. }
            | Self::Extend(_) => Lane::Window,
            Self::Details(_) => Lane::Details,
            Self::ViewerPreview { .. } => Lane::Preview,
            Self::Count(_) | Self::ViewerCount(_) => Lane::Count,
            Self::Poll(_) => Lane::Poll,
            Self::Status(_) => Lane::Status,
            Self::Removal(_) => Lane::Removal,
            Self::Correction(_) => Lane::Correction,
            Self::Resolve { .. } => Lane::Resolve,
            Self::DateTree(_) => Lane::Tree,
        }
    }
}

pub struct Request {
    pub library: String,
    pub session: u64,
    pub id: u64,
    pub scope: Option<String>,
    pub filter: Option<DateFilter>,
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
    Correction(serde_json::Value),
    Searched(Option<SearchPage>),
    Similar(Box<SimilarityReply>),
    StaleSelection,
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
    StaleViewerPage,
    Details(Box<Located<Details>>),
    ViewerPreview(Option<Row>),
    Count(u64),
    Polled(Option<Vec<AccountOption>>),
    Status(Option<agr_domain::status::Snapshot>),
    Removal(Result<RemovalData, removal::Problem>),
    DateTree(Vec<DateRow>),
    Resolved {
        ids: Vec<String>,
        /// Items that also have a copy in an account outside the selection.
        elsewhere: u64,
    },
}

pub struct SimilarityReply {
    pub result: Option<SearchPage>,
    pub anchor: Option<Row>,
    pub next: Option<Continuation>,
    pub coverage: Option<Coverage>,
    pub approximate: bool,
    pub capped: bool,
    pub unavailable: Option<Unavailable>,
}

impl Action {
    fn read(&self, db: &Browse, scope: Option<&str>) -> Result<Reply, Failure> {
        if let Self::Search { query, cursor } = self {
            let read = db.search(query, scope, cursor.as_ref())?;
            return Ok(Reply {
                root: db.root().to_owned(),
                baseline: read.baseline,
                started: read.started,
                observed: read.observed,
                data: Data::Searched(read.value),
            });
        }
        if let Self::Similar { anchor, cursor } = self {
            let baseline = db.revision()?;
            let cutoff = Cutoff::new(DISPLAY_CUTOFF).expect("raw cosine cutoff");
            let result = db.similar_photos(
                anchor,
                scope,
                cutoff,
                agr_library::browse::PAGE_SIZE,
                cursor.as_ref(),
            )?;
            let (source, coverage, accounts) = if cursor.is_none() {
                let source = match db.find_row(None, anchor)? {
                    Located::Found(row) => Some(row),
                    _ => None,
                };
                (source, Some(db.similarity_coverage(scope)?), db.accounts()?)
            } else {
                (None, None, vec![])
            };
            let observed = db.revision()?;
            let mut reply = SimilarityReply {
                result: None,
                anchor: source,
                next: None,
                coverage,
                approximate: false,
                capped: false,
                unavailable: None,
            };
            if baseline == observed {
                match result {
                    SimilarResult::Page(page) if page.revision == observed => {
                        reply.next = page.next;
                        reply.approximate = page.ranking == Ranking::Approximate;
                        reply.capped = page.has_more_matches;
                        reply.result = Some(SearchPage {
                            rows: page.rows.into_iter().map(|item| item.row).collect(),
                            accounts,
                            next: None,
                            revision: observed,
                        });
                    }
                    SimilarResult::Unavailable(reason) => {
                        reply.unavailable = Some(reason);
                        reply.result = Some(SearchPage {
                            rows: vec![],
                            accounts,
                            next: None,
                            revision: observed,
                        });
                    }
                    _ => {}
                }
            }
            return Ok(Reply {
                root: db.root().to_owned(),
                baseline,
                started: baseline,
                observed,
                data: Data::Similar(Box::new(reply)),
            });
        }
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
        if let Self::Status(known) = self {
            let revision = db.revision()?;
            if *known == Some(revision) {
                return Ok(Reply {
                    root: db.root().to_owned(),
                    baseline: revision,
                    started: revision,
                    observed: revision,
                    data: Data::Status(None),
                });
            }
            let read = db.consistent(|db| db.status_coverage())?;
            return Ok(Reply {
                root: db.root().to_owned(),
                baseline: read.baseline,
                started: read.started,
                observed: read.observed,
                data: Data::Status(Some(read.value)),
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
                        Some(id) if db.in_filter(id)? => position(db, scope, id)?,
                        _ => Located::Missing,
                    };
                    let mut page = None;
                    if let Some(key) = viewport
                        && db.in_filter(&key.id)?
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
                // Capture order reads every account; the account only picks
                // the Google Photos order scope afterward.
                Self::Reveal { id, .. } => Data::Revealed {
                    found: db.around(scope, id)?,
                    accounts: db.accounts()?,
                },
                Self::ViewerReload {
                    viewport,
                    current,
                    media,
                    selection,
                } => {
                    let empty = || Page {
                        rows: vec![],
                        later: None,
                        earlier: None,
                    };
                    let (page, current) = if let Some(account) = scope {
                        let current =
                            db.viewer_anchor(account, current.as_deref(), media.as_deref())?;
                        let anchor = match viewport {
                            Some(key) => db
                                .viewer_anchor(account, Some(key), None)?
                                .or_else(|| current.clone()),
                            None => current.clone(),
                        };
                        let page = match anchor {
                            Some(row) => db.viewer_around(account, row)?,
                            None => db.viewer_page(account, None)?.unwrap_or_else(empty),
                        };
                        (
                            page,
                            current.map_or(Located::Missing, |row| Located::Found(row.position)),
                        )
                    } else {
                        (empty(), Located::Missing)
                    };
                    Data::Reloaded {
                        page,
                        accounts: db.accounts()?,
                        current,
                        range: selection.clone(),
                    }
                }
                Self::Extend(cursor) => match cursor.order {
                    CursorOrder::Capture => Data::Extended(db.page(scope, Some(cursor))?),
                    CursorOrder::Viewer { .. } => db
                        .viewer_page(scope.ok_or(Failure::Protocol)?, Some(cursor))?
                        .map_or(Data::StaleViewerPage, Data::Extended),
                },
                Self::Details(id) => Data::Details(Box::new(db.details(scope, id)?)),
                Self::ViewerPreview { account, item } => {
                    Data::ViewerPreview(db.viewer_preview(account, item)?)
                }
                Self::Count(selection) => Data::Count(db.count(scope, selection)?),
                Self::ViewerCount(selection) => Data::Count(match scope {
                    Some(account) => db.viewer_count(account, selection)?,
                    None => 0,
                }),
                Self::DateTree(zone) => {
                    let accounts: Vec<_> = db.accounts()?.into_iter().map(|a| a.id).collect();
                    Data::DateTree(date_rows(&db.date_counts(zone)?, &accounts))
                }
                Self::Resolve {
                    selection,
                    viewer,
                    accounts,
                    revision,
                } => {
                    if let Some(revision) = revision
                        && db.revision()? != *revision
                    {
                        return Ok(Data::StaleSelection);
                    }
                    let ids = match (viewer, scope) {
                        (true, Some(account)) => db.viewer_resolve(account, selection)?,
                        (true, None) => vec![],
                        (false, _) => db.resolve(scope, selection)?,
                    };
                    let elsewhere = if accounts.is_empty() || ids.is_empty() {
                        0
                    } else {
                        db.held_elsewhere(&ids, accounts)?
                    };
                    Data::Resolved { ids, elsewhere }
                }
                Self::Poll(_) | Self::Status(_) | Self::Search { .. } | Self::Similar { .. } => {
                    unreachable!()
                }
                Self::Removal(_) | Self::Correction(_) => unreachable!(),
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

impl CorrectionAction {
    fn run(
        &self,
        connection: &Mutex<Connection>,
        library: &str,
        db: &Browse,
    ) -> Result<Reply, Failure> {
        use agr_library::corrections::Problem;
        use serde_json::json;
        let baseline = db.revision()?;
        let mut observed = baseline;
        let result = match self {
            Self::Open(media) => match db.correction(media)? {
                Some(snapshot) => json!({"status":"ready", "snapshot":snapshot}),
                None => json!({"status":"missing"}),
            },
            Self::OpenMerge(job) => match db.correction_merge(job)? {
                Some(merge) => json!({"status":"merge_ready", "merge":merge}),
                None => json!({"status":"missing"}),
            },
            Self::Save(_) | Self::ResolveMerge { .. } => {
                let writable = connection
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .open_writable()?;
                if writable.library_id != library {
                    return Err(Failure::WrongLibrary);
                }
                let result = match self {
                    Self::Save(command) => writable.correct(command).map(|revision| {
                        observed = revision;
                        "saved"
                    }),
                    Self::ResolveMerge {
                        key,
                        stamp,
                        choices,
                    } => writable
                        .resolve_correction_merge(key, stamp, choices)
                        .map(|()| "merge_saved"),
                    _ => unreachable!(),
                };
                match result {
                    Ok(status) => json!({"status":status}),
                    Err(Problem::Missing) => json!({"status":"missing"}),
                    Err(Problem::Stale) => json!({"status":"stale"}),
                    Err(Problem::Invalid(field)) => json!({"status":"invalid", "field":field}),
                    Err(Problem::Library(_)) => json!({"status":"unavailable"}),
                }
            }
        };
        Ok(Reply {
            root: db.root().to_owned(),
            baseline,
            started: baseline,
            observed,
            data: Data::Correction(result),
        })
    }
}

impl RemovalAction {
    fn run(
        &self,
        connection: &Mutex<Connection>,
        library: &str,
        db: &Browse,
    ) -> Result<Reply, Failure> {
        let writable = connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .open_writable()?;
        if writable.library_id != library {
            return Err(Failure::WrongLibrary);
        }
        // Allow reimport carries no bound revision, so capture the current
        // revision before the write as its settlement fallback.
        let before = if matches!(self, Self::Allow(_)) {
            db.revision().ok()
        } else {
            None
        };
        let result = match self {
            Self::List(after) => writable
                .removed(after.as_ref(), REMOVED_PAGE + 1)
                .map(|rows| RemovalData::Listed {
                    rows,
                    append: after.is_some(),
                }),
            Self::Remove(request) => writable.remove(request).map(|_| RemovalData::Erased {
                id: request.media_id.clone(),
            }),
            Self::Allow(request) => writable
                .allow_reimport(request)
                .map(|()| RemovalData::Allowed),
        };
        let revision = settled_revision(
            match (self, &result) {
                (Self::Remove(request), Ok(_)) => Some(request.revision),
                _ => None,
            },
            matches!(self, Self::Allow(_)) && result.is_ok(),
            before,
            || db.revision(),
        )?;
        Ok(Reply {
            root: db.root().to_owned(),
            baseline: revision,
            started: revision,
            observed: revision,
            data: Data::Removal(result),
        })
    }
}

/// The revision a settled removal command delivers. A Remove carries the
/// revision it bound, so its reply never depends on a follow-up read. A
/// settled Allow reimport keeps its outcome when that read fails and falls
/// back to the best-effort revision captured before the write, so a failed
/// re-read can never replace the settled result with an error.
fn settled_revision(
    remove_bound: Option<u64>,
    allow_settled: bool,
    before: Option<u64>,
    read: impl FnOnce() -> Result<u64, Failure>,
) -> Result<u64, Failure> {
    if let Some(bound) = remove_bound {
        return Ok(bound + 1);
    }
    match read() {
        Ok(revision) => Ok(revision),
        Err(_) if allow_settled => Ok(before.map_or(0, |revision| revision + 1)),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settled_removal_replies_survive_a_failed_follow_up_read() {
        // A settled Remove delivers its bound revision plus one without
        // reading, even though a read would fail.
        assert_eq!(
            settled_revision(Some(6), false, None, || Err(Failure::Database)),
            Ok(7)
        );
        // A settled Allow keeps its result when the follow-up read fails and
        // falls back to the pre-write revision plus one.
        assert_eq!(
            settled_revision(None, true, Some(4), || Err(Failure::Database)),
            Ok(5)
        );
        // With no pre-write revision the fallback cannot advance the known
        // revision, but the settled result still stands.
        assert_eq!(
            settled_revision(None, true, None, || Err(Failure::Database)),
            Ok(0)
        );
        // A successful follow-up read wins for Allow.
        assert_eq!(settled_revision(None, true, Some(4), || Ok(8)), Ok(8));
        // A failed read still fails a command whose write did not settle.
        assert_eq!(
            settled_revision(None, false, Some(4), || Err(Failure::Database)),
            Err(Failure::Database)
        );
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
                        filter,
                        receiver,
                        action,
                    } = request;
                    let binding = (library.clone(), session);
                    if epoch.as_ref() != Some(&binding) {
                        epoch = Some(binding);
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
                        let db = opened.as_mut().ok_or(Failure::Unavailable)?;
                        db.filter = filter;
                        let db = &*db;
                        match &action {
                            Action::Removal(action) => action.run(&connection, &library, db),
                            Action::Correction(action) => action.run(&connection, &library, db),
                            _ => action.read(db, scope.as_deref()),
                        }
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
