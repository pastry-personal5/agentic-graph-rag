use crate::{
    browse_images,
    browse_worker::{self, Action, Data, Lane, Reply, Request},
    local_library::{Failure, browse::PAGE_SIZE},
};
use agentic_graph_rag_core::{
    browse::{
        AccountOption, Cursor, Details, Direction, Located, Page, Position, Row, Selection,
        SelectionBase,
    },
    import::Origin,
};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, pin::Pin};

const RETAINED_ROWS: usize = PAGE_SIZE * 3;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, view, READ = view, NOTIFY = view_changed)]
        #[qproperty(QString, rows, READ = rows, NOTIFY = rows_changed)]
        type BrowseController = super::BrowseControllerRust;

        fn view(&self) -> QString;
        fn rows(&self) -> QString;

        #[qinvokable]
        fn bind(self: Pin<&mut BrowseController>, library: &QString);
        #[qinvokable]
        fn refresh(self: Pin<&mut BrowseController>);
        #[qinvokable]
        fn poll(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "setAccount"]
        fn set_account(self: Pin<&mut BrowseController>, account: &QString);
        #[qinvokable]
        #[cxx_name = "rememberViewport"]
        fn remember_viewport(self: Pin<&mut BrowseController>, id: &QString, offset: f64);
        #[qinvokable]
        #[cxx_name = "loadMore"]
        fn load_more(self: Pin<&mut BrowseController>, older: bool);
        #[qinvokable]
        fn select(self: Pin<&mut BrowseController>, id: &QString, toggle: bool, range: bool);
        #[qinvokable]
        fn step(self: Pin<&mut BrowseController>, older: bool, range: bool, focus_only: bool);
        #[qinvokable]
        #[cxx_name = "selectAll"]
        fn select_all(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "clearSelection"]
        fn clear_selection(self: Pin<&mut BrowseController>);
        #[qinvokable]
        fn reveal(self: Pin<&mut BrowseController>, id: &QString, account: &QString);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut BrowseController>);
        #[qsignal]
        #[cxx_name = "rowsChanged"]
        fn rows_changed(self: Pin<&mut BrowseController>);
        #[qsignal]
        #[cxx_name = "recoveryRequested"]
        fn recovery_requested(self: Pin<&mut BrowseController>);
    }

    impl cxx_qt::Threading for BrowseController {}
}

#[derive(Default)]
pub struct BrowseControllerRust {
    library: String,
    saved_library: String,
    session: u64,
    sequence: u64,
    pending: [Option<(u64, Action)>; 4],
    latest: [u64; 4],
    in_flight: Option<(u64, u64)>,
    window_loading: bool,
    pending_step: Option<Step>,

    root: Option<PathBuf>,
    image_epoch: u64,
    accounts: Vec<AccountOption>,
    accounts_revision: Option<u64>,
    scope: Option<String>,
    rows: Vec<Row>,
    earlier: Option<Cursor>,
    later: Option<Cursor>,
    view_revision: Option<u64>,
    known_revision: u64,
    viewport: Option<(Position, f64)>,
    current: Option<Position>,
    focus: Option<Position>,
    range_anchor: Option<Position>,
    selection: Selection,
    selection_version: u64,
    reload_selection_version: u64,
    count: Option<u64>,
    count_revision: Option<u64>,
    details: Option<Details>,
    notice: &'static str,
    error: Option<Lane>,
    scroll_id: String,
    scroll_epoch: u64,
    reveal_epoch: u64,
}

struct Step {
    from: String,
    range: bool,
    focus_only: bool,
    direction: Direction,
}

impl ffi::BrowseController {
    fn view(&self) -> QString {
        let state = self.rust();
        let focused = state
            .focus
            .as_ref()
            .map(|key| key.id.as_str())
            .unwrap_or("");
        let anchor = state
            .viewport
            .as_ref()
            .map(|(key, offset)| (&key.id, *offset));
        let selected: HashMap<_, _> = state
            .rows
            .iter()
            .filter(|row| state.selection.contains(&row.position))
            .map(|row| (row.position.id.as_str(), true))
            .collect();
        QString::from(json!({
            "status": if state.library.is_empty() { "unavailable" }
                else if state.error.is_some() { "error" }
                else if state.view_revision.is_none() { "loading" }
                else if state.rows.is_empty() { "empty" }
                else { "ready" },
            "paging": state.window_loading && state.view_revision.is_some(),
            "changed": state.view_revision.is_some_and(|revision| state.known_revision > revision),
            "accounts": state.accounts.iter().map(|a| json!({"id": a.id, "address": a.address})).collect::<Vec<_>>(),
            "account": state.scope.as_deref().unwrap_or(""),
            "earlier": state.earlier.is_some(),
            "later": state.later.is_some(),
            "viewport": anchor.map(|(id, _)| id.as_str()).unwrap_or(""),
            "offset": anchor.map_or(0.0, |(_, offset)| offset),
            "current": state.current.as_ref().map(|key| key.id.as_str()).unwrap_or(""),
            "focus": focused,
            "scroll": state.scroll_id,
            "scrollEpoch": state.scroll_epoch,
            "revealEpoch": state.reveal_epoch,
            "selected": selected,
            "count": state.count,
            "countRevision": state.count_revision,
            "bulkSelection": matches!(state.selection.base, SelectionBase::All | SelectionBase::Range { .. })
                || state.count.is_some_and(|count| count > 1)
                || (state.count.is_none() && !state.selection.overrides.is_empty()),
            "details": state.details.as_ref().map(|details| details_json(details, state.image_epoch)),
            "notice": state.notice,
        }).to_string().as_str())
    }

    fn rows(&self) -> QString {
        let state = self.rust();
        let rows: Vec<_> = state
            .rows
            .iter()
            .map(|row| row_json(row, state.image_epoch))
            .collect();
        QString::from(json!(rows).to_string().as_str())
    }

    fn bind(mut self: Pin<&mut Self>, library: &QString) {
        let library = library.to_string();
        if self.library == library {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.session += 1;
            state.pending = [const { None }; 4];
            state.window_loading = false;
            state.pending_step = None;
            state.error = None;
            state.notice = "";
            state.library = library;
            state.root = None;
            state.clear_window();
            if !state.library.is_empty() && state.library != state.saved_library {
                state.saved_library = state.library.clone();
                state.scope = None;
                state.viewport = None;
                state.current = None;
                state.focus = None;
                state.range_anchor = None;
                state.selection = Selection::default();
                state.accounts.clear();
            }
            state.bump_images();
        }
        if !self.library.is_empty() {
            self.as_mut().reload();
        }
        self.publish(true);
    }

    fn refresh(mut self: Pin<&mut Self>) {
        if !self.library.is_empty() {
            self.as_mut().reload();
            self.view_changed();
        }
    }

    fn poll(mut self: Pin<&mut Self>) {
        if self.library.is_empty() {
            return;
        }
        if self.view_revision.is_none() && !self.window_loading && self.error.is_some() {
            self.as_mut().reload();
        } else {
            let revision = self.accounts_revision;
            self.enqueue(Action::Poll(revision));
        }
    }

    fn set_account(mut self: Pin<&mut Self>, account: &QString) {
        let account = account.to_string();
        let scope = (!account.is_empty()).then_some(account);
        if self.scope == scope
            || scope
                .as_ref()
                .is_some_and(|id| !self.accounts.iter().any(|a| &a.id == id))
        {
            return;
        }
        self.as_mut().rust_mut().change_scope(scope);
        self.as_mut().reload();
        self.publish(true);
    }

    fn remember_viewport(mut self: Pin<&mut Self>, id: &QString, offset: f64) {
        if offset.is_finite()
            && let Some(key) = self.lookup(&id.to_string()).cloned()
        {
            self.as_mut().rust_mut().viewport = Some((key, offset));
        }
    }

    fn load_more(mut self: Pin<&mut Self>, older: bool) {
        if self.window_loading || self.error.is_some() {
            return;
        }
        let cursor = if older { &self.earlier } else { &self.later };
        if let Some(cursor) = cursor.clone() {
            self.as_mut().enqueue(Action::Extend(cursor));
            self.view_changed();
        }
    }

    fn select(mut self: Pin<&mut Self>, id: &QString, toggle: bool, range: bool) {
        if let Some(key) = self.lookup(&id.to_string()).cloned() {
            self.as_mut().choose(key, toggle, range);
            self.publish(false);
        }
    }

    fn step(mut self: Pin<&mut Self>, older: bool, range: bool, focus_only: bool) {
        let from = self
            .focus
            .as_ref()
            .and_then(|focus| self.rows.iter().position(|row| row.position.id == focus.id));
        let next = match from {
            Some(index) if older => Some(index + 1),
            Some(index) => index.checked_sub(1),
            None => self
                .viewport
                .as_ref()
                .and_then(|(key, _)| self.rows.iter().position(|row| row.position.id == key.id))
                .or(Some(0)),
        };
        if let Some(row) = next.and_then(|index| self.rows.get(index)) {
            let next = row.position.clone();
            self.as_mut().apply_step(next, range, focus_only);
            self.publish(false);
        } else if let Some(index) = from {
            let direction = if older {
                Direction::Earlier
            } else {
                Direction::Later
            };
            let possible = if older {
                self.earlier.is_some()
            } else {
                self.later.is_some()
            };
            if possible {
                let from = self.rows[index].position.id.clone();
                self.as_mut().rust_mut().pending_step = Some(Step {
                    from,
                    range,
                    focus_only,
                    direction,
                });
                self.load_more(older);
            }
        }
    }

    fn select_all(mut self: Pin<&mut Self>) {
        if self.rows.is_empty() {
            return;
        }
        let mut state = self.as_mut().rust_mut();
        state.selection = Selection {
            base: SelectionBase::All,
            ..Selection::default()
        };
        state.selection_version += 1;
        self.as_mut().load_count();
        self.view_changed();
    }

    fn clear_selection(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.selection = state
            .current
            .as_ref()
            .map_or_else(Selection::default, |key| Selection::single(&key.id));
        state.range_anchor = state.current.clone();
        state.selection_version += 1;
        self.as_mut().load_count();
        self.view_changed();
    }

    fn reveal(mut self: Pin<&mut Self>, id: &QString, account: &QString) {
        if self.library.is_empty() || id.is_empty() {
            return;
        }
        self.as_mut().enqueue(Action::Reveal {
            id: id.to_string(),
            account: (!account.is_empty()).then(|| account.to_string()),
        });
        self.view_changed();
    }

    fn reload(mut self: Pin<&mut Self>) {
        let action = Action::Reload {
            viewport: self.viewport.as_ref().map(|(key, _)| key.clone()),
            current: self.current.as_ref().map(|key| key.id.clone()),
            selection: self.selection.base.clone(),
        };
        let version = self.selection_version;
        {
            let mut state = self.as_mut().rust_mut();
            state.reload_selection_version = version;
            state.pending_step = None;
            state.error = None;
        }
        self.enqueue(action);
    }

    fn choose(mut self: Pin<&mut Self>, key: Position, toggle: bool, range: bool) {
        {
            let mut state = self.as_mut().rust_mut();
            if range {
                let start = state
                    .range_anchor
                    .clone()
                    .or_else(|| state.current.clone())
                    .unwrap_or_else(|| key.clone());
                state.range_anchor = Some(start.clone());
                state.selection.range(start, key.clone());
            } else {
                if toggle {
                    state.selection.toggle(&key);
                } else {
                    state.selection = Selection::single(&key.id);
                }
                state.range_anchor = Some(key.clone());
            }
            state.selection_version += 1;
            state.pending_step = None;
            state.focus = Some(key.clone());
            state.notice = "";
        }
        self.as_mut().open_details(key);
        self.load_count();
    }

    fn apply_step(mut self: Pin<&mut Self>, key: Position, range: bool, focus_only: bool) {
        {
            let mut state = self.as_mut().rust_mut();
            state.scroll_id = key.id.clone();
            state.scroll_epoch += 1;
            state.focus = Some(key.clone());
        }
        if !focus_only {
            self.choose(key, false, range);
        }
    }

    fn open_details(mut self: Pin<&mut Self>, key: Position) {
        let id = key.id.clone();
        let mut state = self.as_mut().rust_mut();
        if state
            .current
            .as_ref()
            .is_some_and(|current| current.id == id)
            && state.details.is_some()
        {
            return;
        }
        state.current = Some(key);
        state.details = None;
        self.enqueue(Action::Details(id));
    }

    fn load_count(mut self: Pin<&mut Self>) {
        let selection = self.selection.clone();
        self.as_mut().rust_mut().count = None;
        self.enqueue(Action::Count(selection));
    }

    fn enqueue(mut self: Pin<&mut Self>, action: Action) {
        let lane = action.lane() as usize;
        {
            let mut state = self.as_mut().rust_mut();
            state.sequence += 1;
            let id = state.sequence;
            state.latest[lane] = id;
            state.pending[lane] = Some((id, action));
            state.window_loading |= lane == Lane::Window as usize;
        }
        self.dispatch();
    }

    fn dispatch(mut self: Pin<&mut Self>) {
        if self.in_flight.is_some() || self.library.is_empty() {
            return;
        }
        let receiver = self.qt_thread();
        let mut state = self.as_mut().rust_mut();
        let Some((id, action)) = state.pending.iter_mut().find_map(Option::take) else {
            return;
        };
        let lane = action.lane();
        let session = state.session;
        let request = Request {
            library: state.library.clone(),
            session,
            id,
            scope: state.scope.clone(),
            receiver,
            action,
        };
        if browse_worker::sender().is_some_and(|sender| sender.send(request).is_ok()) {
            state.in_flight = Some((session, id));
        } else {
            state.window_loading = false;
            state.error = Some(lane);
        }
    }

    pub fn complete(
        mut self: Pin<&mut Self>,
        id: u64,
        action: Action,
        result: Result<Reply, Failure>,
    ) {
        let Some((session, running)) = self.in_flight else {
            return;
        };
        if running != id {
            return;
        }
        self.as_mut().rust_mut().in_flight = None;
        let lane = action.lane();
        if session != self.session || self.latest[lane as usize] != id {
            self.dispatch();
            return;
        }
        if lane == Lane::Window {
            self.as_mut().rust_mut().window_loading = false;
        }
        let reply = match result {
            Ok(reply) => reply,
            Err(error) => {
                let recover = matches!(
                    error,
                    Failure::WrongLibrary
                        | Failure::Unavailable
                        | Failure::Credentials
                        | Failure::Peer
                        | Failure::Database
                        | Failure::UpgradeRequired
                        | Failure::Endpoint
                        | Failure::Certificate
                        | Failure::ServerVersion
                        | Failure::RequiredIndex
                );
                self.as_mut().rust_mut().error = Some(lane);
                self.as_mut().view_changed();
                if recover {
                    self.as_mut().recovery_requested();
                }
                self.dispatch();
                return;
            }
        };
        {
            let mut state = self.as_mut().rust_mut();
            state.root = Some(reply.root);
            state.known_revision = state.known_revision.max(reply.observed);
            if state.error == Some(lane) || lane == Lane::Window {
                state.error = None;
            }
        }
        let mut window_changed = false;
        match reply.data {
            Data::Reloaded {
                page,
                accounts,
                current,
                range,
            } => {
                {
                    let mut state = self.as_mut().rust_mut();
                    state.view_revision = Some(reply.baseline);
                    state.accounts_revision = Some(reply.started);
                    state.accounts = accounts;
                    state.replace(page);
                    state.bump_images();
                    if state.selection_version == state.reload_selection_version {
                        state.restore_selection(current, range);
                    }
                    state.details = None;
                    state.focus = state
                        .focus
                        .take()
                        .filter(|key| state.lookup(&key.id).is_some())
                        .or_else(|| {
                            state
                                .current
                                .clone()
                                .filter(|key| state.lookup(&key.id).is_some())
                        });
                }
                if let Some(key) = self.current.clone() {
                    self.as_mut().open_details(key);
                } else {
                    self.as_mut().invalidate_details();
                }
                self.as_mut().load_count();
                window_changed = true;
            }
            Data::Revealed { found, accounts } => {
                let Action::Reveal { id, account } = action else {
                    unreachable!()
                };
                match found {
                    Located::Found(page) => {
                        let mut state = self.as_mut().rust_mut();
                        if account.is_some() && account != state.scope {
                            state.change_scope(account);
                        }
                        state.accounts = accounts;
                        state.accounts_revision = Some(reply.started);
                        state.known_revision = reply.observed;
                        state.view_revision.get_or_insert(reply.baseline);
                        state.replace(page);
                        state.viewport = None;
                        state.reveal_epoch += 1;
                        let key = state.lookup(&id).cloned();
                        if let Some(key) = key {
                            self.as_mut().apply_step(key, false, false);
                        }
                        window_changed = true;
                    }
                    other => {
                        let mut state = self.as_mut().rust_mut();
                        state.current = None;
                        state.notice = if matches!(other, Located::OutsideAccount) {
                            "outside"
                        } else {
                            "missing"
                        };
                        state.selection = Selection::default();
                        state.range_anchor = None;
                        state.selection_version += 1;
                        self.as_mut().invalidate_details();
                        self.as_mut().load_count();
                    }
                }
            }
            Data::Extended(page) => {
                let Action::Extend(cursor) = action else {
                    unreachable!()
                };
                let step = self.as_mut().rust_mut().extend(page, &cursor);
                if let Some((key, step)) = step {
                    self.as_mut().apply_step(key, step.range, step.focus_only);
                }
                window_changed = true;
            }
            Data::Details(details) => match *details {
                Located::Found(details) => {
                    let mut state = self.as_mut().rust_mut();
                    state.current = Some(details.row.position.clone());
                    state.details = Some(details);
                }
                other => {
                    let mut state = self.as_mut().rust_mut();
                    state.current = None;
                    state.details = None;
                    state.notice = if matches!(other, Located::OutsideAccount) {
                        "outside"
                    } else {
                        "missing"
                    };
                }
            },
            Data::Count(count) => {
                if reply.started == reply.observed {
                    let mut state = self.as_mut().rust_mut();
                    state.count = Some(count);
                    state.count_revision = Some(reply.started);
                }
            }
            Data::Polled(accounts) => {
                if let Some(accounts) = accounts {
                    let mut state = self.as_mut().rust_mut();
                    state.accounts = accounts;
                    state.accounts_revision = Some(reply.started);
                }
                if self.count.is_none()
                    && self.latest[Lane::Count as usize] != 0
                    && self.pending[Lane::Count as usize].is_none()
                {
                    self.as_mut().load_count();
                }
            }
        }
        self.as_mut().publish(window_changed);
        self.dispatch();
    }

    fn invalidate_details(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.details = None;
        state.pending[Lane::Details as usize] = None;
        state.latest[Lane::Details as usize] = 0;
    }

    fn publish(mut self: Pin<&mut Self>, rows_changed: bool) {
        let state = self.rust();
        browse_images::register(
            state.image_epoch,
            state.root.as_deref(),
            state
                .rows
                .iter()
                .chain(state.details.iter().map(|details| &details.row))
                .filter_map(|row| row.thumbnail.as_ref()),
        );
        self.as_mut().view_changed();
        if rows_changed {
            self.rows_changed();
        }
    }
}

impl BrowseControllerRust {
    fn change_scope(&mut self, scope: Option<String>) {
        self.scope = scope;
        self.viewport = None;
        self.focus = None;
        self.range_anchor = None;
        self.notice = "";
        self.pending_step = None;
        self.clear_window();
        self.selection = Selection::default();
        self.selection_version += 1;
        self.pending = [const { None }; 4];
        self.latest = [0; 4];
    }

    fn lookup(&self, id: &str) -> Option<&Position> {
        self.rows
            .iter()
            .find(|row| row.position.id == id)
            .map(|row| &row.position)
    }

    fn clear_window(&mut self) {
        self.rows.clear();
        self.earlier = None;
        self.later = None;
        self.view_revision = None;
        self.accounts_revision = None;
        self.known_revision = 0;
        self.details = None;
        self.count = None;
        self.count_revision = None;
        self.scroll_id.clear();
    }

    fn bump_images(&mut self) {
        browse_images::release(self.image_epoch);
        self.image_epoch = browse_images::next_epoch();
    }

    fn restore_selection(&mut self, current: Located<Position>, range: SelectionBase) {
        self.notice = if matches!(current, Located::OutsideAccount) {
            "outside"
        } else if matches!(current, Located::Missing) && self.current.is_some() {
            "missing"
        } else {
            ""
        };
        self.current = match current {
            Located::Found(key) => Some(key),
            _ => None,
        };
        if matches!(self.selection.base, SelectionBase::Range { .. })
            && range == SelectionBase::Explicit
            || self.selection == Selection::default()
        {
            self.selection = self
                .current
                .as_ref()
                .map_or_else(Selection::default, |key| Selection::single(&key.id));
            self.range_anchor = self.current.clone();
        } else {
            self.selection.base = range;
            if let SelectionBase::Range { low, high } = &self.selection.base
                && let Some(anchor) = &mut self.range_anchor
            {
                *anchor = if anchor.id == low.id {
                    low.clone()
                } else {
                    high.clone()
                };
            }
        }
    }

    fn replace(&mut self, page: Page) {
        self.rows = page.rows;
        self.earlier = page.earlier;
        self.later = page.later;
    }

    fn extend(&mut self, page: Page, cursor: &Cursor) -> Option<(Position, Step)> {
        let direction = cursor.direction;
        let (same, opposite) = match direction {
            Direction::Earlier => (page.earlier.is_some(), self.later.is_some()),
            Direction::Later => (page.later.is_some(), self.earlier.is_some()),
        };
        let mut by_id: HashMap<_, _> = self
            .rows
            .drain(..)
            .map(|row| (row.position.id.clone(), row))
            .collect();
        by_id.extend(
            page.rows
                .into_iter()
                .map(|row| (row.position.id.clone(), row)),
        );
        let mut rows: Vec<_> = by_id.into_values().collect();
        rows.sort_unstable_by(|a, b| b.position.cmp(&a.position));
        let excess = rows.len().saturating_sub(RETAINED_ROWS);
        if direction == Direction::Earlier {
            rows.drain(..excess);
        } else {
            rows.truncate(RETAINED_ROWS);
        }
        let edge = |row: &Row, direction| Cursor {
            position: row.position.clone(),
            direction,
            ..cursor.clone()
        };
        let (later, earlier) = match direction {
            Direction::Earlier => (opposite || excess > 0, same),
            Direction::Later => (same, opposite || excess > 0),
        };
        self.later = rows
            .first()
            .filter(|_| later)
            .map(|row| edge(row, Direction::Later));
        self.earlier = rows
            .last()
            .filter(|_| earlier)
            .map(|row| edge(row, Direction::Earlier));
        self.rows = rows;

        let step = self.pending_step.take()?;
        if step.direction != direction
            || self
                .focus
                .as_ref()
                .is_none_or(|focus| focus.id != step.from)
        {
            return None;
        }
        let index = self
            .rows
            .iter()
            .position(|row| row.position.id == step.from)?;
        let next = if direction == Direction::Earlier {
            index.checked_add(1)
        } else {
            index.checked_sub(1)
        };
        let next = self.rows.get(next?)?.position.clone();
        Some((next, step))
    }
}

fn row_json(row: &Row, image_epoch: u64) -> Value {
    json!({
        "id": row.position.id,
        "instant": row.position.instant_ms,
        "localTime": row.local_time,
        "kind": row.kind,
        "accounts": row.accounts.iter().map(|account| &account.address).collect::<Vec<_>>(),
        "image": browse_images::source(image_epoch, row.thumbnail.as_ref()),
    })
}

fn details_json(details: &Details, image_epoch: u64) -> Value {
    json!({
        "row": row_json(&details.row, image_epoch),
        "origin": details.capture_origin.map(|origin| match origin {
            Origin::Sidecar => "sidecar",
            Origin::Embedded => "embedded",
        }),
        "accountValues": details.account_values.iter().map(|seen| json!({
            "account": seen.address, "instant": seen.instant_ms,
            "localTime": seen.local_time, "caption": seen.caption,
        })).collect::<Vec<_>>(),
        "caption": details.caption,
        "location": details.location.map(|p| json!({"lat": p.latitude, "lon": p.longitude, "alt": p.altitude})),
        "format": details.format,
        "size": details.dimensions,
        "duration": details.duration_ms,
        "poster": details.poster_ms,
    })
}

#[cfg(test)]
#[path = "browse_controller_tests.rs"]
pub(crate) mod tests;
