use crate::{
    browse_images,
    browse_worker::{
        self, Action, Data, LANES, Lane, REMOVED_PAGE, RemovalAction, RemovalData, Reply, Request,
    },
    job_controller,
    job_worker::Command,
};
use agr_domain::{
    browse::{
        AccountOption, Cursor, DateNode, DateRow, Details, Direction, Located, Position, Row,
        Selection, SelectionBase,
    },
    import::Account,
    jobs::{Payload, Request as JobRequest},
    removal::{self, AllowReimport, Remove},
};
use agr_library::{
    Failure,
    browse::{DateFilter, PAGE_SIZE},
    new_id,
};
mod corrections;
mod presentation;
mod search;
mod themes;
mod transfers;
mod window;
pub(crate) use presentation::details_json;
use presentation::{located_notice, row_json};

#[cfg(test)]
use agr_domain::browse::{Page, ViewerPosition};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QTimeZone};
use serde_json::json;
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
        #[qproperty(QString, correction, READ = correction, NOTIFY = correction_changed)]
        #[qproperty(QString, transfers, READ = transfers, NOTIFY = transfers_changed)]
        #[qproperty(QString, transfer_rows, READ = transfer_rows, NOTIFY = transfer_rows_changed, cxx_name = "transferRows")]
        #[qproperty(QString, status_coverage, READ = status_coverage, NOTIFY = status_coverage_changed, cxx_name = "statusCoverage")]
        type BrowseController = super::BrowseControllerRust;

        fn view(&self) -> QString;
        fn rows(&self) -> QString;
        fn correction(&self) -> QString;
        fn transfers(&self) -> QString;
        fn transfer_rows(&self) -> QString;
        fn status_coverage(&self) -> QString;
        #[qsignal]
        #[cxx_name = "statusCoverageChanged"]
        fn status_coverage_changed(self: Pin<&mut BrowseController>);

        #[qinvokable]
        #[cxx_name = "openCorrection"]
        fn open_correction(self: Pin<&mut BrowseController>, media: &QString);
        #[qinvokable]
        #[cxx_name = "saveCorrection"]
        fn save_correction(self: Pin<&mut BrowseController>, changes: &QString);
        #[qinvokable]
        #[cxx_name = "openCorrectionMerge"]
        fn open_correction_merge(self: Pin<&mut BrowseController>, job: &QString);
        #[qinvokable]
        #[cxx_name = "resolveCorrectionMerge"]
        fn resolve_correction_merge(self: Pin<&mut BrowseController>, selection: &QString);
        #[qinvokable]
        #[cxx_name = "dismissCorrection"]
        fn dismiss_correction(self: Pin<&mut BrowseController>);

        #[qsignal]
        #[cxx_name = "correctionChanged"]
        fn correction_changed(self: Pin<&mut BrowseController>);

        #[qinvokable]
        #[cxx_name = "openTransfers"]
        fn open_transfers(self: Pin<&mut BrowseController>, job: &QString);
        #[qinvokable]
        #[cxx_name = "setTransferView"]
        fn set_transfer_view(self: Pin<&mut BrowseController>, other: &QString, incoming: bool);
        #[qinvokable]
        #[cxx_name = "showDecided"]
        fn show_decided(self: Pin<&mut BrowseController>, decided: bool);
        #[qinvokable]
        #[cxx_name = "moreTransfers"]
        fn more_transfers(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "decideTransfer"]
        fn decide_transfer(
            self: Pin<&mut BrowseController>,
            item: &QString,
            other: &QString,
            account: &QString,
            decision: &QString,
        );
        #[qinvokable]
        #[cxx_name = "prepareTransfers"]
        fn prepare_transfers(self: Pin<&mut BrowseController>, items: &QString);
        #[qinvokable]
        #[cxx_name = "prepareUndo"]
        fn prepare_undo(self: Pin<&mut BrowseController>, keys: &QString);
        #[qinvokable]
        #[cxx_name = "undoTransfer"]
        fn undo_transfer(self: Pin<&mut BrowseController>, key: &QString);
        #[qinvokable]
        #[cxx_name = "confirmTransfers"]
        fn confirm_transfers(self: Pin<&mut BrowseController>, decision: &QString);
        #[qinvokable]
        #[cxx_name = "cancelTransfers"]
        fn cancel_transfers(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "stopTransfers"]
        fn stop_transfers(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "retryTransfers"]
        fn retry_transfers(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "setHistorical"]
        fn set_historical(self: Pin<&mut BrowseController>, shown: bool);

        #[qsignal]
        #[cxx_name = "transfersChanged"]
        fn transfers_changed(self: Pin<&mut BrowseController>);
        #[qsignal]
        #[cxx_name = "transferRowsChanged"]
        fn transfer_rows_changed(self: Pin<&mut BrowseController>);
        #[qsignal]
        #[cxx_name = "transfersCommitted"]
        fn transfers_committed(self: Pin<&mut BrowseController>);

        #[qinvokable]
        fn bind(self: Pin<&mut BrowseController>, library: &QString);
        #[qinvokable]
        #[cxx_name = "bindSearch"]
        fn bind_search(self: Pin<&mut BrowseController>, library: &QString);
        #[qinvokable]
        #[cxx_name = "bindThemes"]
        fn bind_themes(self: Pin<&mut BrowseController>, library: &QString);
        #[qinvokable]
        #[cxx_name = "setThemeKind"]
        fn set_theme_kind(self: Pin<&mut BrowseController>, kind: &QString);
        #[qinvokable]
        #[cxx_name = "filterThemes"]
        fn filter_themes(self: Pin<&mut BrowseController>, name: &QString);
        /// Show the themes in one list, or concepts with their contents inside.
        #[qinvokable]
        #[cxx_name = "setThemesFlat"]
        fn set_themes_flat(self: Pin<&mut BrowseController>, flat: bool);
        /// Open or close a concept in the tree.
        #[qinvokable]
        #[cxx_name = "toggleConcept"]
        fn toggle_concept(self: Pin<&mut BrowseController>, key: &QString);
        /// Every concept, for the owner to choose one.
        #[qinvokable]
        fn concepts(self: &BrowseController) -> QString;
        /// Move the chosen theme, or a name that joined the chosen concept, to
        /// a concept, or to none when it is empty.
        #[qinvokable]
        #[cxx_name = "placeTheme"]
        fn place_theme(self: Pin<&mut BrowseController>, name: &QString, concept: &QString);
        #[qinvokable]
        #[cxx_name = "moreThemes"]
        fn more_themes(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "chooseTheme"]
        fn choose_theme(self: Pin<&mut BrowseController>, key: &QString);
        /// Search one account, or all of them when it is empty.
        #[qinvokable]
        #[cxx_name = "searchFor"]
        fn search_for(self: Pin<&mut BrowseController>, input: &QString, account: &QString);
        #[qinvokable]
        #[cxx_name = "submitSearch"]
        fn submit_search(self: Pin<&mut BrowseController>, query: &QString);
        #[qinvokable]
        #[cxx_name = "findSimilar"]
        fn find_similar(self: Pin<&mut BrowseController>, anchor: &QString, account: &QString);
        #[qinvokable]
        #[cxx_name = "retrySearch"]
        fn retry_search(self: Pin<&mut BrowseController>, details: bool);
        #[qinvokable]
        fn refresh(self: Pin<&mut BrowseController>);
        #[qinvokable]
        fn poll(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "refreshStatus"]
        fn refresh_status(self: Pin<&mut BrowseController>, force: bool);
        #[qinvokable]
        #[cxx_name = "previewViewerItem"]
        fn preview_viewer_item(self: Pin<&mut BrowseController>, account: &QString, item: &QString);
        #[qinvokable]
        #[cxx_name = "setAccount"]
        fn set_account(self: Pin<&mut BrowseController>, account: &QString);
        #[qinvokable]
        #[cxx_name = "setOrder"]
        fn set_order(self: Pin<&mut BrowseController>, order: &QString);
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
        #[qinvokable]
        #[cxx_name = "requestRemoval"]
        fn request_removal(
            self: Pin<&mut BrowseController>,
            id: &QString,
            revision: &QString,
            epoch: &QString,
        );
        #[qinvokable]
        #[cxx_name = "loadRemoved"]
        fn load_removed(self: Pin<&mut BrowseController>, more: bool);
        #[qinvokable]
        #[cxx_name = "allowReimport"]
        fn allow_reimport(self: Pin<&mut BrowseController>, id: &QString);
        #[qinvokable]
        #[cxx_name = "selectDateNodes"]
        fn select_date_nodes(self: Pin<&mut BrowseController>, keys: &QString);
        #[qinvokable]
        #[cxx_name = "prepareRemoval"]
        fn prepare_removal(self: Pin<&mut BrowseController>, from_tree: bool, summary: &QString);
        /// Resolve the list selection, then emit `reviewResolved`.
        #[qinvokable]
        #[cxx_name = "prepareReview"]
        fn prepare_review(self: Pin<&mut BrowseController>);
        /// `items` is a JSON list of the selected item IDs.
        #[qsignal]
        #[cxx_name = "reviewResolved"]
        fn review_resolved(self: Pin<&mut BrowseController>, items: QString);
        #[qinvokable]
        #[cxx_name = "confirmRemoval"]
        fn confirm_removal(self: Pin<&mut BrowseController>);
        #[qinvokable]
        #[cxx_name = "cancelRemoval"]
        fn cancel_removal(self: Pin<&mut BrowseController>);

        #[qsignal]
        #[cxx_name = "viewChanged"]
        fn view_changed(self: Pin<&mut BrowseController>);
        #[qsignal]
        #[cxx_name = "rowsChanged"]
        fn rows_changed(self: Pin<&mut BrowseController>);
        #[qsignal]
        #[cxx_name = "removalCommitted"]
        fn removal_committed(self: Pin<&mut BrowseController>, restore_focus: bool);
        #[qsignal]
        #[cxx_name = "recoveryRequested"]
        fn recovery_requested(self: Pin<&mut BrowseController>);
    }

    impl cxx_qt::Threading for BrowseController {}
}

#[derive(Default)]
pub struct BrowseControllerRust {
    status_snapshot: Option<agr_domain::status::Snapshot>,
    status_revision: Option<u64>,
    status_updated: u64,
    status_loading: bool,
    status_refreshing: bool,
    status_force_pending: bool,
    status_failed: bool,
    correction_state: serde_json::Value,
    correction_merge: serde_json::Value,
    correction_draft: Option<agr_domain::corrections::Snapshot>,
    correction_request: (String, String),
    review: transfers::Review,
    library: String,
    search: Option<search::State>,
    /// Whether reads include historical records. Off at each launch.
    historical: bool,
    saved_library: String,
    session: u64,
    sequence: u64,
    pending: [Option<(u64, Action)>; LANES],
    latest: [u64; LANES],
    in_flight: Option<(u64, u64)>,
    window_loading: bool,
    pending_step: Option<Step>,

    root: Option<PathBuf>,
    image_epoch: u64,
    accounts: Vec<AccountOption>,
    accounts_revision: Option<u64>,
    scope: Option<String>,
    viewer_order: bool,
    rows: Vec<Row>,
    earlier: Option<Cursor>,
    later: Option<Cursor>,
    view_revision: Option<u64>,
    known_revision: u64,
    viewport: Option<(Position, f64)>,
    current: Option<Position>,
    current_media: Option<String>,
    focus: Option<Position>,
    range_anchor: Option<Position>,
    selection: Selection,
    selection_version: u64,
    reload_selection_version: u64,
    count: Option<u64>,
    count_revision: Option<u64>,
    details: Option<Details>,
    viewer_preview: Option<(String, String, Row)>,
    notice: &'static str,
    error: Option<Lane>,
    scroll_id: String,
    scroll_epoch: u64,
    reveal_epoch: u64,

    removed: Vec<removal::Removed>,
    removed_more: bool,
    removal_busy: bool,
    removal_notice: &'static str,

    /// Selected capture date tree nodes. Empty shows the whole library.
    date_nodes: Vec<DateNode>,
    date_tree: Vec<DateRow>,
    /// Account addresses when the tree loaded, so the tree keeps its labels
    /// until its next load even if an account loses its last item.
    tree_addresses: Vec<(String, String)>,
    tree_revision: Option<u64>,
    bulk: Option<Bulk>,
    bulk_resolving: bool,
    /// The selection is for a review, not a removal.
    bulk_review: bool,
    bulk_summary: String,
}

/// A resolved bulk removal waiting for the owner's confirmation.
struct Bulk {
    ids: Vec<String>,
    elsewhere: u64,
    returns: u64,
    summary: String,
    revision: Option<u64>,
}

/// The Mac's time zone, which dates items without a local capture time.
fn zone() -> String {
    let id = QTimeZone::system_time_zone_id();
    match std::str::from_utf8(id.as_slice()) {
        Ok(id) if !id.is_empty() => id.to_owned(),
        _ => "UTC".to_owned(),
    }
}

/// A stable key for a tree node, which QML uses to track its selection.
fn node_key(node: &DateNode) -> String {
    let part = |value: Option<String>| value.unwrap_or_default();
    format!(
        "{}/{}/{}/{}/{}",
        part(node.account.clone()),
        part(node.year.map(|v| v.to_string())),
        part(node.month.map(|v| v.to_string())),
        part(node.day.map(|v| v.to_string())),
        if node.unknown { "unknown" } else { "" },
    )
}

struct Step {
    from: String,
    range: bool,
    focus_only: bool,
    direction: Direction,
}

impl BrowseControllerRust {
    fn clear_status_snapshot(&mut self) {
        self.status_snapshot = None;
        self.status_revision = None;
        self.status_updated = 0;
    }

    fn read_failed(&mut self, lane: Lane) {
        if let Some(search) = &mut self.search {
            match lane {
                Lane::Window => search.window_failed = true,
                Lane::Details => search.detail_failed = true,
                Lane::Poll => search.poll_failed = true,
                Lane::Tree => {
                    if let Some(mode) = &mut search.themes {
                        mode.failed(self.known_revision);
                    }
                }
                _ => {}
            }
        } else {
            self.error = Some(lane);
        }
    }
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
        let removal = json!({
            "busy": state.removal_busy, "notice": state.removal_notice,
            "more": state.removed_more,
            "rows": state.removed.iter().map(|row| json!({
                "id": row.position.group_id, "time": row.position.removed_ms,
                "accounts": row.accounts.iter().map(|account| json!({
                    "address": account.address, "takeout": account.takeout, "viewer": account.viewer,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        });
        QString::from(json!({
            "status": if state.library.is_empty() { "unavailable" }
                else if state.error.is_some() { "error" }
                else if state.view_revision.is_none() { "loading" }
                else if state.rows.is_empty() { "empty" }
                else { "ready" },
            "search": state.search_view(),
            "paging": state.window_loading && state.view_revision.is_some(),
            "changed": state.view_revision.is_some_and(|revision| state.known_revision > revision),
            "accounts": state.accounts.iter().map(|a| json!({"id": a.id, "address": a.address, "imported": a.imported})).collect::<Vec<_>>(),
            "account": state.scope.as_deref().unwrap_or(""),
            "order": if state.viewer_order { "viewer" } else { "capture" },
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
            "allSelected": matches!(state.selection.base, SelectionBase::All)
                && state.selection.overrides.is_empty(),
            "count": state.count,
            "countRevision": state.count_revision,
            "bulkSelection": matches!(state.selection.base, SelectionBase::All | SelectionBase::Range { .. })
                || state.count.is_some_and(|count| count > 1)
                || (state.count.is_none() && !state.selection.overrides.is_empty()),
            "historical": state.historical,
            "details": state.details.as_ref().map(|details| details_json(details, &state.accounts, state.image_epoch)),
            "viewerPreview": state.viewer_preview.as_ref().map(|(account, item, row)| json!({
                "account": account, "item": item, "image": browse_images::source(state.image_epoch, row.thumbnail.as_ref()),
            })),
            "revision": state.known_revision.to_string(),
            "notice": state.notice,
            "removeRevision": state.view_revision.map(|revision| revision.to_string()),
            // Changes whenever the active library identity changes, so a
            // confirmation captured against an earlier library goes stale.
            "libraryEpoch": state.session.to_string(),
            "dateTree": state.date_tree.iter().map(|row| {
                let address = row.node.account.as_ref().and_then(|id| state.tree_addresses.iter().find(|(known, _)| known == id)).map(|(_, address)| address.as_str());
                json!({
                    "key": node_key(&row.node), "depth": row.depth, "count": row.count, "leaf": row.leaf,
                    "account": row.node.account, "address": address, "year": row.node.year,
                    "month": row.node.month, "day": row.node.day, "unknown": row.node.unknown,
                })
            }).collect::<Vec<_>>(),
            "dateNodes": state.date_nodes.iter().map(node_key).collect::<Vec<_>>(),
            "bulk": {
                "resolving": state.bulk_resolving,
                "count": state.bulk.as_ref().map(|bulk| bulk.ids.len()),
                "elsewhere": state.bulk.as_ref().map_or(0, |bulk| bulk.elsewhere),
                "returns": state.bulk.as_ref().map_or(0, |bulk| bulk.returns),
                "summary": state.bulk.as_ref().map_or("", |bulk| bulk.summary.as_str()),
            },
            "removal": removal,
        }).to_string().as_str())
    }

    fn status_coverage(&self) -> QString {
        let state = self.rust();
        let actionable = !state.library.is_empty()
            && !state.status_failed
            && state.status_revision == Some(state.known_revision)
            && state.status_snapshot.is_some();
        QString::from(json!({
            "snapshot": state.status_snapshot,
            "updated": state.status_updated,
            "actionable": actionable,
            "state": if state.library.is_empty() { "unavailable" }
                else if state.status_loading && (state.status_snapshot.is_none() || state.status_refreshing) {
                    if state.status_snapshot.is_some() { "refreshing" } else { "loading" }
                }
                else if state.status_failed { if state.status_snapshot.is_some() { "stale" } else { "unavailable" } }
                else if state.status_snapshot.is_none() { "loading" }
                else if !actionable { "stale" }
                else { "ready" },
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
        if !self.correction_state.is_null() && self.correction_state["status"] != "idle" {
            self.as_mut().dismiss_correction();
        }
        self.as_mut().clear_transfers();
        {
            let mut state = self.as_mut().rust_mut();
            state.session += 1;
            state.clear_status_snapshot();
            state.status_loading = false;
            state.status_refreshing = false;
            state.status_force_pending = false;
            state.status_failed = false;
            state.known_revision = 0;
            state.pending = [const { None }; LANES];
            state.date_tree.clear();
            state.tree_revision = None;
            state.bulk = None;
            state.bulk_resolving = false;
            state.viewer_preview = None;
            state.window_loading = false;
            state.pending_step = None;
            state.error = None;
            state.notice = "";
            state.library = library;
            state.root = None;
            state.removal_busy = false;
            state.removed.clear();
            state.removed_more = false;
            state.removal_notice = "";
            state.clear_window();
            if let Some(search) = state.search.as_mut() {
                let themes = search.themes.is_some().then(Default::default);
                *search = search::State::default();
                search.themes = themes;
                state.current = None;
                state.current_media = None;
                state.focus = None;
                state.range_anchor = None;
                state.selection = Selection::default();
                state.accounts.clear();
                state.scope = None;
            }
            if !state.library.is_empty() && state.library != state.saved_library {
                state.saved_library = state.library.clone();
                state.scope = None;
                state.viewport = None;
                state.current = None;
                state.current_media = None;
                state.viewer_order = false;
                state.focus = None;
                state.range_anchor = None;
                state.selection = Selection::default();
                state.accounts.clear();
                state.date_nodes.clear();
            }
            state.bump_images();
        }
        if !self.library.is_empty() {
            self.as_mut().reload();
        }
        self.as_mut().status_coverage_changed();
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
        if self.search.is_none()
            && self.view_revision.is_none()
            && !self.window_loading
            && self.error.is_some()
        {
            self.as_mut().reload();
        } else if !self.window_loading
            && self
                .search
                .as_ref()
                .and_then(|search| search.similar.as_ref())
                .is_some_and(|mode| mode.refresh_pending)
        {
            self.as_mut().restart_search(true);
            self.publish(true);
        } else {
            let revision = self.accounts_revision;
            self.enqueue(Action::Poll(revision));
        }
    }

    fn refresh_status(mut self: Pin<&mut Self>, force: bool) {
        if self.library.is_empty() {
            return;
        }
        if self.status_loading {
            self.as_mut().rust_mut().status_force_pending |= force;
            return;
        }
        let revision = if force || self.status_failed {
            None
        } else {
            self.status_revision
        };
        {
            let mut state = self.as_mut().rust_mut();
            state.status_loading = true;
            state.status_refreshing = revision.is_none();
        }
        self.as_mut().enqueue(Action::Status(revision));
        if revision.is_none() || self.status_failed {
            self.status_coverage_changed();
        }
    }

    fn preview_viewer_item(mut self: Pin<&mut Self>, account: &QString, item: &QString) {
        let (account, item) = (account.to_string(), item.to_string());
        let lane = Lane::Preview as usize;
        {
            let mut state = self.as_mut().rust_mut();
            state.viewer_preview = None;
            state.pending[lane] = None;
            state.latest[lane] = 0;
        }
        if !self.library.is_empty() && !account.is_empty() && !item.is_empty() {
            self.as_mut()
                .enqueue(Action::ViewerPreview { account, item });
        }
        self.publish(false);
    }

    fn request_removal(
        mut self: Pin<&mut Self>,
        id: &QString,
        revision: &QString,
        epoch: &QString,
    ) {
        if self.removal_busy || self.library.is_empty() {
            return;
        }
        let id = id.to_string();
        // Revalidate the whole snapshot the sheet captured: the library
        // identity, the visible revision and the open details. A stale
        // confirmation requires a fresh deliberate Remove.
        let bound = epoch
            .to_string()
            .parse::<u64>()
            .is_ok_and(|epoch| epoch == self.session);
        let valid = revision
            .to_string()
            .parse::<u64>()
            .ok()
            .filter(|rev| Some(*rev) == self.view_revision);
        let Some(revision) = valid.filter(|_| {
            bound
                && self
                    .details
                    .as_ref()
                    .is_some_and(|d| d.row.position.id == id)
        }) else {
            self.as_mut().rust_mut().removal_notice = "stale";
            self.refresh();
            return;
        };
        let Ok(command_id) = new_id() else {
            return self.removal_error("unavailable");
        };
        let request = Remove {
            command_id,
            library_id: self.library.clone(),
            media_id: id,
            revision,
        };
        self.removal_command(RemovalAction::Remove(request));
    }

    fn load_removed(self: Pin<&mut Self>, more: bool) {
        let after = if more {
            let Some(row) = self.removed.last().filter(|_| self.removed_more) else {
                return;
            };
            Some(row.position.clone())
        } else {
            None
        };
        self.removal_command(RemovalAction::List(after));
    }

    fn allow_reimport(self: Pin<&mut Self>, id: &QString) {
        let group_id = id.to_string();
        if !self
            .removed
            .iter()
            .any(|row| row.position.group_id == group_id)
        {
            return;
        }
        let Ok(command_id) = new_id() else {
            return self.removal_error("unavailable");
        };
        let request = AllowReimport {
            command_id,
            library_id: self.library.clone(),
            group_id,
        };
        self.removal_command(RemovalAction::Allow(request));
    }

    fn select_date_nodes(mut self: Pin<&mut Self>, keys: &QString) {
        let keys: Vec<String> = serde_json::from_str(&keys.to_string()).unwrap_or_default();
        let mut nodes: Vec<DateNode> = self
            .date_tree
            .iter()
            .filter(|row| keys.contains(&node_key(&row.node)))
            .map(|row| row.node.clone())
            .collect();
        if nodes.iter().any(DateNode::is_everything) {
            nodes.clear();
        }
        if nodes == self.date_nodes {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.date_nodes = nodes;
            state.current = None;
            state.current_media = None;
            let scope = state.scope.clone();
            state.change_scope(scope);
        }
        self.as_mut().invalidate_details();
        self.as_mut().reload();
        self.publish(true);
    }

    /// Resolve the selected tree nodes, or the list selection, to the items a
    /// bulk removal would remove, for the confirmation sheet.
    fn prepare_removal(self: Pin<&mut Self>, from_tree: bool, summary: &QString) {
        self.resolve_selection(from_tree, summary.to_string(), false);
    }

    fn prepare_review(self: Pin<&mut Self>) {
        self.resolve_selection(false, String::new(), true);
    }

    fn resolve_selection(mut self: Pin<&mut Self>, from_tree: bool, summary: String, review: bool) {
        if self.library.is_empty() || (from_tree && self.viewer_order) {
            return;
        }
        let revision = if self.search.is_some() {
            let Some(revision) = self
                .view_revision
                .filter(|rev| *rev == self.known_revision)
                .filter(|_| !self.window_loading && self.count.is_some_and(|count| count > 1))
            else {
                return;
            };
            Some(revision)
        } else {
            None
        };
        let accounts = if self.viewer_order || self.search.is_some() {
            self.scope.iter().cloned().collect()
        } else if self.date_nodes.iter().all(|node| node.account.is_some()) {
            let mut accounts: Vec<_> = self
                .date_nodes
                .iter()
                .filter_map(|n| n.account.clone())
                .collect();
            accounts.dedup();
            accounts
        } else {
            vec![]
        };
        let selection = if from_tree {
            Selection {
                base: SelectionBase::All,
                ..Selection::default()
            }
        } else {
            self.selection.clone()
        };
        {
            let mut state = self.as_mut().rust_mut();
            state.bulk = None;
            state.bulk_resolving = true;
            state.bulk_summary = summary;
            state.bulk_review = review;
        }
        let viewer = self.viewer_order;
        self.as_mut().enqueue(Action::Resolve {
            selection,
            viewer,
            accounts,
            revision,
        });
        self.view_changed();
    }

    fn confirm_removal(mut self: Pin<&mut Self>) {
        let Some(bulk) = self.as_mut().rust_mut().bulk.take() else {
            return;
        };
        self.as_mut().view_changed();
        if bulk.ids.is_empty() {
            return;
        }
        if bulk
            .revision
            .is_some_and(|rev| self.view_revision != Some(rev) || self.known_revision != rev)
        {
            return self.removal_error("stale");
        }
        let Ok(id) = new_id() else {
            return self.removal_error("unavailable");
        };
        job_controller::send_update_command(Command::Start(JobRequest {
            id,
            account: Account {
                address: String::new(),
                key: String::new(),
            },
            payload: Payload::Remove {
                summary: bulk.summary,
                media_ids: bulk.ids,
            },
            limit: 0,
        }));
    }

    fn cancel_removal(mut self: Pin<&mut Self>) {
        {
            let mut state = self.as_mut().rust_mut();
            state.bulk = None;
            state.bulk_resolving = false;
        }
        self.view_changed();
    }

    fn removal_command(mut self: Pin<&mut Self>, action: RemovalAction) {
        if self.removal_busy || self.library.is_empty() {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.removal_busy = true;
            state.removal_notice = "";
        }
        self.as_mut().enqueue(Action::Removal(action));
        self.view_changed();
    }

    fn removal_error(mut self: Pin<&mut Self>, code: &'static str) {
        {
            let mut state = self.as_mut().rust_mut();
            state.removal_busy = false;
            state.removal_notice = code;
            state.bulk_resolving = false;
        }
        self.view_changed();
    }

    /// Show or hide the records that confirmed moves left behind.
    fn set_historical(mut self: Pin<&mut Self>, shown: bool) {
        if self.historical == shown {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            state.historical = shown;
            state.tree_revision = None;
            state.clear_themes();
            // Cursors and selections belong to one set of records.
            if state.search.is_none() {
                let scope = state.scope.clone();
                state.change_scope(scope);
            }
        }
        if !self.library.is_empty() {
            self.as_mut().reload();
        }
        self.publish(true);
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
        if self.search.is_some() {
            self.as_mut().rust_mut().scope = scope;
            if self.themes().is_some() {
                self.as_mut().restart_themes();
            } else {
                self.as_mut().restart_search(false);
            }
        } else {
            self.as_mut().rust_mut().change_scope(scope);
            self.as_mut().reload();
        }
        self.publish(true);
    }

    fn set_order(mut self: Pin<&mut Self>, order: &QString) {
        let viewer = match order.to_string().as_str() {
            "viewer" => true,
            "capture" => false,
            _ => return,
        };
        if viewer == self.viewer_order {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            let media = state
                .current_media
                .clone()
                .or_else(|| state.details.as_ref().map(|d| d.row.media_id().to_owned()));
            let scope = state.scope.clone();
            state.change_scope(scope);
            state.current = media.clone().map(|id| Position {
                instant_ms: None,
                id,
            });
            state.current_media = media;
            state.viewer_order = viewer;
        }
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
        if self.window_loading {
            return;
        }
        if let Some(search) = &self.search {
            if search.window_failed || search.poll_failed {
                return;
            }
            if older && search.has_more() {
                let cursor = search.cursor.clone();
                self.as_mut().read_search(cursor);
                self.view_changed();
            }
            return;
        }
        if self.error.is_some() {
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
            Some(index) => self.beside(index, older),
            None => self
                .viewport
                .as_ref()
                .and_then(|(key, _)| self.rows.iter().position(|row| row.position.id == key.id))
                .or_else(|| self.rows.iter().position(|row| !row.is_gap())),
        };
        if let Some(row) = next.and_then(|index| self.rows.get(index)) {
            let next = row.position.clone();
            self.as_mut().apply_step(next, range, focus_only);
            self.publish(false);
        } else if let Some(index) = from {
            if self.search.is_some() {
                return;
            }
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
        state.selection = if state.search.is_some() {
            Selection {
                base: SelectionBase::Explicit,
                overrides: state
                    .rows
                    .iter()
                    .map(|row| (row.position.id.clone(), true))
                    .collect(),
            }
        } else {
            Selection {
                base: SelectionBase::All,
                ..Selection::default()
            }
        };
        if let Some(search) = &mut state.search {
            search.restore.clear();
            search.restore_current = None;
        }
        state.selection_version += 1;
        self.as_mut().load_count();
        self.view_changed();
    }

    fn clear_selection(mut self: Pin<&mut Self>) {
        if self.search.is_some() && self.current.is_none() {
            if let Some(key) = self
                .rows
                .iter()
                .find(|row| self.selection.contains(&row.position))
                .map(|row| row.position.clone())
            {
                self.as_mut().choose_result(key, false, false);
                self.publish(false);
            }
            return;
        }
        let mut state = self.as_mut().rust_mut();
        state.selection = state
            .current
            .as_ref()
            .map_or_else(Selection::default, |key| Selection::single(&key.id));
        state.range_anchor = state.current.clone();
        if let Some(search) = &mut state.search {
            search.restore.clear();
            search.restore_current = None;
        }
        state.selection_version += 1;
        self.as_mut().load_count();
        self.view_changed();
    }

    fn reveal(mut self: Pin<&mut Self>, id: &QString, account: &QString) {
        if self.library.is_empty() || id.is_empty() {
            return;
        }
        if self.viewer_order {
            self.as_mut().set_order(&QString::from("capture"));
        }
        // Capture order shows every account, so reveal the item there with the
        // whole library selected in the date tree. The account stays the
        // choice for Google Photos order.
        if !self.date_nodes.is_empty() {
            let mut state = self.as_mut().rust_mut();
            state.date_nodes.clear();
            let scope = state.scope.clone();
            state.change_scope(scope);
        }
        self.as_mut().enqueue(Action::Reveal {
            id: id.to_string(),
            account: (!account.is_empty()).then(|| account.to_string()),
        });
        self.view_changed();
    }

    fn reload(mut self: Pin<&mut Self>) {
        if self.themes().is_some() {
            self.as_mut().rust_mut().hurry_themes();
            return;
        }
        if self.search.is_some() {
            self.as_mut().restart_search(true);
            return;
        }
        let action = if self.viewer_order {
            Action::ViewerReload {
                viewport: self.viewport.as_ref().map(|(key, _)| key.id.clone()),
                current: self.current.as_ref().map(|key| key.id.clone()),
                media: self.current_media.clone(),
                selection: self.selection.base.clone(),
            }
        } else {
            Action::Reload {
                viewport: self.viewport.as_ref().map(|(key, _)| key.clone()),
                current: self.current.as_ref().map(|key| key.id.clone()),
                selection: self.selection.base.clone(),
            }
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
        if self.search.is_some() {
            self.choose_result(key, toggle, range);
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            if range {
                let start = state
                    .range_anchor
                    .clone()
                    .or_else(|| state.current.clone())
                    .unwrap_or_else(|| key.clone());
                state.range_anchor = Some(start.clone());
                if state.viewer_order {
                    let first = state
                        .rows
                        .iter()
                        .position(|row| row.position.id == start.id);
                    let last = state.rows.iter().position(|row| row.position.id == key.id);
                    state.selection = match first.zip(last) {
                        Some((first, last)) => Selection {
                            base: SelectionBase::Explicit,
                            overrides: state.rows[first.min(last)..=first.max(last)]
                                .iter()
                                .map(|row| (row.position.id.clone(), true))
                                .collect(),
                        },
                        None => Selection::single(&key.id),
                    };
                } else {
                    state.selection.range(start, key.clone());
                }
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
        let media = if state.viewer_order {
            state
                .rows
                .iter()
                .find(|row| row.position.id == id)
                .map(|row| row.media_id().to_owned())
                .or_else(|| state.current_media.clone())
        } else {
            Some(id)
        };
        state.current = Some(key);
        state.current_media.clone_from(&media);
        state.details = None;
        if let Some(media) = media {
            self.enqueue(Action::Details(media));
        }
    }

    fn load_count(mut self: Pin<&mut Self>) {
        if self.search.is_some() {
            let count = self
                .rows
                .iter()
                .filter(|row| self.selection.contains(&row.position))
                .count();
            let mut state = self.as_mut().rust_mut();
            state.count = Some(count as u64);
            state.count_revision = state.view_revision;
            return;
        }
        let selection = self.selection.clone();
        self.as_mut().rust_mut().count = None;
        let action = if self.viewer_order {
            Action::ViewerCount(selection)
        } else {
            Action::Count(selection)
        };
        self.enqueue(action);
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
            if let Some(search) = &mut state.search {
                if lane == Lane::Window as usize {
                    search.window_failed = false;
                } else if lane == Lane::Details as usize {
                    search.detail_failed = false;
                }
            }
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
        // Capture order reads every account; the date tree does the scoping.
        let (scope, filter) = if state.viewer_order || state.search.is_some() {
            (state.scope.clone(), None)
        } else {
            let filter = (!state.date_nodes.is_empty()).then(|| DateFilter {
                nodes: state.date_nodes.clone(),
                zone: zone(),
            });
            (None, filter)
        };
        let request = Request {
            library: state.library.clone(),
            session,
            id,
            scope,
            filter,
            historical: state.historical,
            receiver,
            action,
        };
        if browse_worker::sender().is_some_and(|sender| sender.send(request).is_ok()) {
            state.in_flight = Some((session, id));
        } else {
            state.window_loading = false;
            if lane == Lane::Status {
                state.status_loading = false;
                state.status_failed = true;
                self.status_coverage_changed();
            } else if lane == Lane::Correction {
                state.correction_state = json!({"status":"unavailable"});
                self.correction_changed();
            } else if lane == Lane::Removal {
                state.removal_busy = false;
                state.removal_notice = "unavailable";
            } else if lane == Lane::Resolve {
                state.bulk_resolving = false;
                state.removal_notice = "unavailable";
            } else if lane == Lane::Transfer {
                self.transfers_failed();
            } else if lane != Lane::Preview {
                state.read_failed(lane);
            }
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
        if lane == Lane::Status {
            let mut state = self.as_mut().rust_mut();
            state.status_loading = false;
            let mut changed = state.status_refreshing || state.status_failed;
            state.status_refreshing = false;
            let force_pending = std::mem::take(&mut state.status_force_pending);
            let wrong_library = matches!(result, Err(Failure::WrongLibrary));
            match result {
                Ok(reply)
                    if reply.started == reply.observed
                        && reply.observed >= state.known_revision =>
                {
                    state.known_revision = reply.observed;
                    match reply.data {
                        Data::Status(Some(snapshot)) => {
                            changed = true;
                            state.status_snapshot = Some(snapshot);
                            state.status_revision = Some(reply.observed);
                            state.status_updated = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis()
                                as u64;
                            state.status_failed = false;
                        }
                        Data::Status(None) if state.status_revision == Some(reply.observed) => {
                            state.status_failed = false;
                        }
                        _ => {
                            changed = true;
                            state.status_failed = true;
                        }
                    }
                }
                Err(Failure::WrongLibrary) => {
                    changed = true;
                    state.clear_status_snapshot();
                    state.status_failed = true;
                }
                Ok(reply) => {
                    changed = true;
                    state.known_revision = state.known_revision.max(reply.observed);
                    state.status_failed = true;
                }
                _ => {
                    changed = true;
                    state.status_failed = true;
                }
            }
            if changed {
                self.as_mut().status_coverage_changed();
            }
            if wrong_library {
                self.as_mut().recovery_requested();
            } else if force_pending {
                self.as_mut().refresh_status(true);
            }
            self.dispatch();
            return;
        }
        let reply = match result {
            Ok(reply) => reply,
            Err(error) => {
                if matches!(error, Failure::WrongLibrary) {
                    let mut state = self.as_mut().rust_mut();
                    state.clear_status_snapshot();
                    state.status_failed = true;
                    self.as_mut().status_coverage_changed();
                }
                // A theme read that missed its deadline is slow. The polls of
                // the capture-order view notice a lost connection.
                let slow = error == Failure::Unavailable
                    && matches!(
                        action,
                        Action::Themes(_) | Action::ThemeItems { .. } | Action::MoreThemeItems(_)
                    );
                let recover = !slow
                    && matches!(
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
                if matches!(action, Action::PlaceLabels { .. }) {
                    self.as_mut().accept_placement(false);
                } else if lane == Lane::Correction {
                    self.as_mut()
                        .accept_correction(json!({"status":"unavailable"}));
                } else if lane == Lane::Removal {
                    self.as_mut().removal_error("unavailable");
                } else if lane == Lane::Resolve {
                    {
                        let mut state = self.as_mut().rust_mut();
                        state.bulk_resolving = false;
                        state.removal_notice = "unavailable";
                    }
                    self.as_mut().view_changed();
                } else if lane == Lane::Transfer {
                    self.as_mut().transfers_failed();
                } else if lane != Lane::Preview {
                    self.as_mut().rust_mut().read_failed(lane);
                    self.as_mut().view_changed();
                }
                if recover {
                    self.as_mut().recovery_requested();
                }
                self.dispatch();
                return;
            }
        };
        let status_became_stale = {
            let mut state = self.as_mut().rust_mut();
            let status_became_stale = state.status_revision == Some(state.known_revision)
                && reply.observed > state.known_revision;
            state.root = Some(reply.root);
            state.known_revision = state.known_revision.max(reply.observed);
            if let Some(search) = &mut state.search {
                if matches!(lane, Lane::Poll | Lane::Window) {
                    search.poll_failed = false;
                }
            } else if state.error == Some(lane) || lane == Lane::Window {
                state.error = None;
            }
            status_became_stale
        };
        if status_became_stale {
            self.as_mut().status_coverage_changed();
        }
        let mut window_changed = false;
        match reply.data {
            Data::Status(_) => unreachable!(),
            Data::Correction(result) => {
                if result["status"] == "saved" {
                    self.as_mut().refresh();
                }
                self.as_mut().accept_correction(result);
            }
            Data::Placed(saved) => self.as_mut().accept_placement(saved),
            Data::Transfer(data) => self.as_mut().accept_transfers(action, data),
            Data::Searched(page) => {
                window_changed = self.as_mut().accept_search(page, action);
            }
            Data::Similar(reply) => {
                window_changed = self.as_mut().accept_similarity(*reply, action);
            }
            Data::Themes(list) => {
                window_changed = self.as_mut().accept_themes(list);
            }
            Data::ThemeItems(page) => {
                window_changed = self.as_mut().accept_theme_items(page, &action);
            }
            Data::StaleSelection => {
                self.as_mut().rust_mut().bulk_resolving = false;
                self.as_mut().removal_error("stale");
                self.as_mut().reload();
            }
            Data::Reloaded {
                page,
                accounts,
                current,
                range,
            } => {
                {
                    let mut state = self.as_mut().rust_mut();
                    state.view_revision = Some(if state.viewer_order {
                        reply.started
                    } else {
                        reply.baseline
                    });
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
                self.as_mut().refresh_tree(reply.baseline);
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
                        state.notice = located_notice(&other);
                        state.selection = Selection::default();
                        state.range_anchor = None;
                        state.selection_version += 1;
                        let hidden = matches!(other, Located::Hidden);
                        state.current_media = hidden.then(|| id.clone());
                        self.as_mut().invalidate_details();
                        // A link still opens a record that the list leaves out.
                        if hidden {
                            self.as_mut().enqueue(Action::Details(id));
                        }
                        self.as_mut().load_count();
                    }
                }
                // A reveal can replace the reload that would count the tree.
                self.as_mut().refresh_tree(reply.baseline);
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
            Data::StaleViewerPage => self.as_mut().reload(),
            Data::Details(_)
                if self.search.is_some()
                    && self.themes().is_none()
                    && self.view_revision != Some(reply.observed) =>
            {
                self.as_mut().restart_search(true);
                window_changed = true;
            }
            Data::Details(details) => match *details {
                Located::Found(details) => {
                    let mut state = self.as_mut().rust_mut();
                    state.current_media = Some(details.row.media_id().into());
                    if !state.viewer_order {
                        state.current = Some(details.row.position.clone());
                    }
                    state.details = Some(details);
                }
                other => {
                    let mut state = self.as_mut().rust_mut();
                    state.current = None;
                    state.current_media = None;
                    state.details = None;
                    state.notice = located_notice(&other);
                }
            },
            Data::Count(count) => {
                if reply.started == reply.observed {
                    let mut state = self.as_mut().rust_mut();
                    state.count = Some(count);
                    state.count_revision = Some(reply.started);
                }
            }
            Data::ViewerPreview(row) => {
                let Action::ViewerPreview { account, item } = action else {
                    unreachable!();
                };
                self.as_mut().rust_mut().viewer_preview = row.map(|row| (account, item, row));
            }
            Data::Polled(accounts) => {
                if let Some(accounts) = accounts {
                    let mut state = self.as_mut().rust_mut();
                    state.accounts = accounts;
                    state.accounts_revision = Some(reply.started);
                }
                if self.themes().is_some() {
                    self.as_mut().refresh_themes();
                } else if self.search.is_some()
                    && !self.window_loading
                    && self
                        .view_revision
                        .is_some_and(|rev| self.known_revision != rev)
                {
                    self.as_mut().restart_search(true);
                    window_changed = true;
                }
                if self.count.is_none()
                    && self.latest[Lane::Count as usize] != 0
                    && self.pending[Lane::Count as usize].is_none()
                {
                    self.as_mut().load_count();
                }
            }
            Data::DateTree(rows) => {
                let mut state = self.as_mut().rust_mut();
                state.date_tree = rows;
                state.tree_addresses = state
                    .accounts
                    .iter()
                    .map(|account| (account.id.clone(), account.address.clone()))
                    .collect();
                let known: Vec<_> = state.date_tree.iter().map(|row| row.node.clone()).collect();
                let before = state.date_nodes.len();
                state.date_nodes.retain(|node| known.contains(node));
                let pruned = state.date_nodes.len() != before;
                if pruned {
                    let scope = state.scope.clone();
                    state.change_scope(scope);
                    self.as_mut().reload();
                    window_changed = true;
                }
            }
            Data::Resolved {
                ids,
                elsewhere,
                returns,
            } => {
                let Action::Resolve { revision, .. } = action else {
                    unreachable!()
                };
                if revision.is_some_and(|rev| rev != reply.observed || rev != reply.started) {
                    self.as_mut().rust_mut().bulk_resolving = false;
                    self.as_mut().removal_error("stale");
                    self.as_mut().reload();
                    self.dispatch();
                    return;
                }
                let mut state = self.as_mut().rust_mut();
                // A canceled or newer request takes no result.
                let wanted = std::mem::take(&mut state.bulk_resolving);
                if std::mem::take(&mut state.bulk_review) {
                    if wanted && !ids.is_empty() {
                        let items = json!(ids).to_string();
                        self.as_mut().review_resolved(QString::from(&items));
                    }
                    self.as_mut().view_changed();
                    return self.dispatch();
                }
                let summary = std::mem::take(&mut state.bulk_summary);
                state.bulk = Some(Bulk {
                    ids,
                    elsewhere,
                    returns,
                    summary,
                    revision,
                });
            }
            Data::Removal(result) => {
                self.as_mut().rust_mut().removal_busy = false;
                match result {
                    Ok(RemovalData::Listed { mut rows, append }) => {
                        let mut state = self.as_mut().rust_mut();
                        state.removed_more = rows.len() > REMOVED_PAGE;
                        rows.truncate(REMOVED_PAGE);
                        if !append {
                            state.removed.clear();
                        }
                        state.removed.extend(rows);
                    }
                    Ok(RemovalData::Allowed) => {
                        self.as_mut().load_removed(false);
                    }
                    Ok(RemovalData::Erased { id }) => {
                        self.as_mut().after_erasure(&id);
                        window_changed = true;
                    }
                    Err(problem) => {
                        let code = match problem {
                            removal::Problem::Stale => "stale",
                            removal::Problem::Missing => "missing",
                            _ => "unavailable",
                        };
                        self.as_mut().removal_error(code);
                        if code != "unavailable" {
                            self.as_mut().reload();
                        }
                    }
                }
            }
        }
        self.as_mut().publish(window_changed);
        self.dispatch();
    }

    fn after_erasure(mut self: Pin<&mut Self>, id: &str) {
        let selected = self.current_media.as_deref() == Some(id)
            || self.current.as_ref().is_some_and(|row| row.id == id);
        if selected {
            self.as_mut().invalidate_details();
        }
        {
            let mut state = self.as_mut().rust_mut();
            if state
                .viewer_preview
                .as_ref()
                .is_some_and(|(_, _, row)| row.media_id() == id)
            {
                state.viewer_preview = None;
            }
            let removed = state.rows.iter().position(|row| row.media_id() == id);
            state.rows.retain(|row| row.media_id() != id);
            let nearby = removed
                .and_then(|index| state.rows.get(index).or_else(|| state.rows.last()))
                .map(|row| row.position.clone());
            if selected {
                state.current = nearby.clone();
                state.current_media = nearby
                    .as_ref()
                    .and_then(|key| state.rows.iter().find(|row| row.position.id == key.id))
                    .map(|row| row.media_id().to_owned());
                state.focus = nearby;
                state.selection = state
                    .current
                    .as_ref()
                    .map_or_else(Selection::default, |row| Selection::single(&row.id));
                state.range_anchor = None;
            }
            state.bump_images();
        }
        self.as_mut().removal_committed(selected);
        // Themes keep their rows until a paced refresh, so open the next item now.
        if selected
            && self.themes().is_some()
            && let Some(media) = self.current_media.clone()
        {
            self.as_mut().enqueue(Action::Details(media));
        }
        self.reload();
    }

    fn refresh_tree(mut self: Pin<&mut Self>, revision: u64) {
        if self.tree_revision != Some(revision) {
            self.as_mut().rust_mut().tree_revision = Some(revision);
            self.enqueue(Action::DateTree(zone()));
        }
    }

    fn invalidate_details(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.details = None;
        state.pending[Lane::Details as usize] = None;
        state.latest[Lane::Details as usize] = 0;
        if let Some(search) = &mut state.search {
            search.detail_failed = false;
        }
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
                .chain(state.viewer_preview.iter().map(|(_, _, row)| row))
                .chain(
                    state
                        .search
                        .iter()
                        .filter_map(|search| search.similar.as_ref())
                        .filter_map(|mode| mode.source.as_ref()),
                )
                .filter_map(|row| row.thumbnail.as_ref()),
        );
        self.as_mut().view_changed();
        if rows_changed {
            self.rows_changed();
        }
    }
}

#[cfg(test)]
#[path = "browse_controller_tests.rs"]
pub(crate) mod tests;
