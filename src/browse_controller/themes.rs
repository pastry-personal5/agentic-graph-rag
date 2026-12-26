//! Themes: a list of shared labels and the items of the chosen one.
//!
//! A refresh keeps the rows on screen until the new ones arrive. Only the poll
//! of a visible view starts one, so a hidden view reads nothing.

use super::{Action, BrowseControllerRust, Lane, Position, QString, Selection, SelectionBase, ffi};
use agr_domain::{
    concepts,
    themes::{Continuation, Kind, LIST_PAGE, Layout, List, Page, Theme},
};
use agr_library::browse::PAGE_SIZE;
use cxx_qt::CxxQtType;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

/// The shortest time between two list reads while a job keeps publishing. It
/// starts over when a read ends, so that a slow list leaves time for other reads.
const PACE: Duration = Duration::from_secs(10);

pub(super) struct Themes {
    kind: Kind,
    filter: String,
    list: Option<Arc<List>>,
    /// How many themes the owner loaded.
    shown: usize,
    chosen: Option<Theme>,
    layout: Layout,
    /// The keys of the open concepts.
    open: HashSet<String>,
    /// How the owner's last change of concept went.
    placing: &'static str,
    /// The name of a chosen theme that no longer has items to show.
    gone: Option<String>,
    next: Option<Continuation>,
    loading: bool,
    /// The library revision at which the list could not be read.
    failed: Option<u64>,
    /// The library changed during the last read.
    raced: bool,
    pub(super) last_read: Option<Instant>,
}

impl Default for Themes {
    fn default() -> Self {
        Self {
            kind: Kind::All,
            filter: String::new(),
            list: None,
            shown: LIST_PAGE,
            chosen: None,
            layout: Layout::default(),
            open: HashSet::new(),
            placing: "",
            gone: None,
            next: None,
            loading: false,
            failed: None,
            raced: false,
            last_read: None,
        }
    }
}

impl Themes {
    pub(super) fn has_more(&self) -> bool {
        self.next.is_some()
    }

    pub(super) fn next(&self) -> Option<Continuation> {
        self.next.clone()
    }

    pub(super) fn failed(&mut self, revision: u64) {
        self.loading = false;
        self.failed = Some(revision);
    }
}

fn kind_id(kind: Kind) -> &'static str {
    match kind {
        Kind::All => "",
        Kind::Themes => "theme",
        Kind::Activities => "activity",
        Kind::Things => "thing",
    }
}

impl BrowseControllerRust {
    pub(super) fn themes(&self) -> Option<&Themes> {
        self.search.as_ref()?.themes.as_ref()
    }

    pub(super) fn themes_mut(&mut self) -> Option<&mut Themes> {
        self.search.as_mut()?.themes.as_mut()
    }

    /// Let the next poll read at once, after a change that the owner made.
    pub(super) fn hurry_themes(&mut self) {
        if let Some(mode) = self.themes_mut() {
            mode.last_read = None;
            mode.failed = None;
        }
    }

    /// Drop the list and rows of another account, kind or set of records. The
    /// chosen theme stays, and its items return if the new list has it.
    pub(super) fn clear_themes(&mut self) {
        let Some(mode) = self.themes_mut() else {
            return;
        };
        mode.list = None;
        mode.shown = LIST_PAGE;
        mode.gone = None;
        mode.raced = false;
        mode.loading = false;
        self.hurry_themes();
        self.pending[Lane::Tree as usize] = None;
        self.latest[Lane::Tree as usize] = 0;
        self.clear_theme_items();
    }

    fn clear_theme_items(&mut self) {
        for lane in [Lane::Window, Lane::Details, Lane::Resolve] {
            self.pending[lane as usize] = None;
            self.latest[lane as usize] = 0;
        }
        if let Some(search) = &mut self.search {
            search.window_failed = false;
            search.detail_failed = false;
            if let Some(mode) = &mut search.themes {
                mode.next = None;
            }
        }
        self.window_loading = false;
        self.bulk = None;
        self.bulk_resolving = false;
        self.rows.clear();
        self.view_revision = None;
        self.details = None;
        self.current = None;
        self.current_media = None;
        self.focus = None;
        self.range_anchor = None;
        self.selection = Selection::default();
        self.count = Some(0);
        self.count_revision = None;
        self.notice = "";
        self.bump_images();
    }

    pub(super) fn theme_view(&self) -> Option<Value> {
        let search = self.search.as_ref()?;
        let mode = search.themes.as_ref()?;
        let (matches, more) = mode.list.as_ref().map_or((vec![], false), |list| {
            list.page(&mode.filter, mode.layout, &mode.open, mode.shown)
        });
        let list = mode.list.as_ref();
        let status = if self.library.is_empty() {
            "unavailable"
        } else if let Some(list) = list {
            match () {
                () if !matches.is_empty() => "ready",
                () if !list.themes.is_empty() => "noMatch",
                () if list.total == 0 => "libraryEmpty",
                () if list.described == 0 => "undescribed",
                () if list.described == list.waiting => "unanalyzed",
                () => "noShared",
            }
        } else if mode.failed.is_some() {
            "failed"
        } else if mode.raced {
            "updating"
        } else {
            "loading"
        };
        let behind = list.is_some_and(|list| list.revision < self.known_revision)
            || self
                .view_revision
                .is_some_and(|revision| revision < self.known_revision);
        let items = if self.library.is_empty() {
            "unavailable"
        } else if mode.chosen.is_none() {
            if mode.gone.is_some() { "gone" } else { "idle" }
        } else if search.window_failed {
            "failed"
        } else if !self.rows.is_empty() {
            "ready"
        } else if mode.failed.is_some() {
            "failed"
        } else if mode.raced {
            "updating"
        } else {
            "loading"
        };
        Some(json!({
            "status": items,
            "more": search.has_more(),
            "loadingMore": self.window_loading && !self.rows.is_empty(),
            "detailFailed": search.detail_failed,
            "themes": {
                "status": status,
                "kind": kind_id(mode.kind),
                "filter": mode.filter,
                "key": mode.chosen.as_ref().map(|theme| &theme.key),
                "name": mode.chosen.as_ref().map(|theme| &theme.name).or(mode.gone.as_ref()),
                "items": mode.chosen.as_ref().map_or(0, |theme| theme.items),
                "rows": matches.iter().map(|row| json!({
                    "key": row.theme.key, "name": row.theme.name, "items": row.theme.items, "depth": row.depth,
                    "disclosure": row.open.map_or("", |open| if open { "open" } else { "closed" }),
                })).collect::<Vec<_>>(),
                "flat": mode.layout == Layout::Flat,
                "concept": mode.chosen.as_ref().is_some_and(|theme| theme.concept),
                // What the owner can place: the theme, or the names in a concept.
                "names": mode.chosen.as_ref().map_or(&[][..], Theme::names).iter().map(|name| json!({
                    "key": name.key, "name": name.name,
                    // Null until the name is placed, and empty when no concept fits.
                    "placement": name.placement.map(|placement| placement.concept.unwrap_or_default()),
                })).collect::<Vec<_>>(),
                "placing": mode.placing,
                "more": more,
                "waiting": list.map_or(0, |list| list.waiting),
                "unplaced": list.map_or(0, |list| list.unplaced),
                "updating": behind && mode.failed.is_none(),
                "outOfDate": mode.failed.is_some() && list.is_some(),
            },
        }))
    }
}

impl ffi::BrowseController {
    pub(super) fn bind_themes(mut self: Pin<&mut Self>, library: &QString) {
        self.as_mut()
            .rust_mut()
            .search
            .get_or_insert_default()
            .themes
            .get_or_insert_default();
        self.bind(library);
    }

    pub(super) fn set_theme_kind(mut self: Pin<&mut Self>, kind: &QString) {
        let kind = kind.to_string();
        let all = [Kind::All, Kind::Themes, Kind::Activities, Kind::Things];
        let Some(kind) = all.into_iter().find(|known| kind_id(*known) == kind) else {
            return;
        };
        {
            let mut state = self.as_mut().rust_mut();
            let Some(mode) = state.themes_mut().filter(|mode| mode.kind != kind) else {
                return;
            };
            mode.kind = kind;
        }
        self.as_mut().restart_themes();
        self.publish(true);
    }

    pub(super) fn filter_themes(mut self: Pin<&mut Self>, name: &QString) {
        {
            let mut state = self.as_mut().rust_mut();
            let Some(mode) = state.themes_mut() else {
                return;
            };
            mode.filter = name.to_string();
            mode.shown = LIST_PAGE;
        }
        self.view_changed();
    }

    pub(super) fn set_themes_flat(mut self: Pin<&mut Self>, flat: bool) {
        if let Some(mode) = self.as_mut().rust_mut().themes_mut() {
            mode.layout = if flat { Layout::Flat } else { Layout::Tree };
            mode.shown = LIST_PAGE;
        }
        self.view_changed();
    }

    pub(super) fn toggle_concept(mut self: Pin<&mut Self>, key: &QString) {
        let key = key.to_string();
        if let Some(mode) = self.as_mut().rust_mut().themes_mut()
            && !mode.open.remove(&key)
        {
            mode.open.insert(key);
        }
        self.view_changed();
    }

    pub(super) fn concepts(&self) -> QString {
        let rows = concepts::all().iter().map(|concept| {
            json!({"id": concept.id, "name": concept.name, "group": concept.group,
                "depth": concepts::path(concept.id).len() - 1})
        });
        QString::from(&Value::from_iter(rows).to_string())
    }

    pub(super) fn place_theme(mut self: Pin<&mut Self>, name: &QString, concept: &QString) {
        let name = name.to_string();
        let concept = Some(concept.to_string()).filter(|id| !id.is_empty());
        let labels = {
            let mut state = self.as_mut().rust_mut();
            let Some(mode) = state.themes_mut() else {
                return;
            };
            let mut names = mode.chosen.iter().flat_map(Theme::names);
            let named = names.find(|theme| theme.key == name);
            let Some(labels) = named.map(|theme| theme.labels.clone()) else {
                return;
            };
            if mode.placing == "saving" {
                return;
            }
            mode.placing = "saving";
            labels
        };
        self.as_mut().view_changed();
        self.enqueue(Action::PlaceLabels { labels, concept });
    }

    pub(super) fn accept_placement(mut self: Pin<&mut Self>, saved: bool) {
        if let Some(mode) = self.as_mut().rust_mut().themes_mut() {
            mode.placing = if saved { "saved" } else { "failed" };
        }
        if saved {
            self.as_mut().rust_mut().hurry_themes();
            self.as_mut().refresh_themes();
        }
        self.view_changed();
    }

    pub(super) fn more_themes(mut self: Pin<&mut Self>) {
        if let Some(mode) = self.as_mut().rust_mut().themes_mut() {
            mode.shown += LIST_PAGE;
        }
        self.view_changed();
    }

    pub(super) fn choose_theme(mut self: Pin<&mut Self>, key: &QString) {
        let key = key.to_string();
        let behind = {
            let mut state = self.as_mut().rust_mut();
            let known = state.known_revision;
            let Some(mode) = state.themes_mut() else {
                return;
            };
            if mode.chosen.as_ref().is_some_and(|theme| theme.key == key) {
                return;
            }
            let Some(list) = mode.list.clone() else {
                return;
            };
            let Some(theme) = list.theme(&key) else {
                return;
            };
            mode.chosen = Some(theme.clone());
            mode.placing = "";
            mode.gone = None;
            mode.raced = false;
            let behind = list.revision < known;
            state.clear_theme_items();
            behind
        };
        if behind {
            // The items must match the counts beside them.
            self.as_mut().rust_mut().hurry_themes();
            self.as_mut().refresh_themes();
        } else {
            self.as_mut().read_theme_items();
        }
        self.publish(true);
    }

    /// Read again after the owner changed what the list covers.
    pub(super) fn restart_themes(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clear_themes();
        self.read_themes();
    }

    pub(super) fn retry_themes(mut self: Pin<&mut Self>) {
        let Some(mode) = self.themes() else {
            return;
        };
        // A failed refresh leaves the continuation of the earlier list.
        let same_list = mode.next.as_ref().is_some_and(|next| {
            let list = mode.list.as_ref().map(|list| list.revision);
            list == Some(next.items.list.revision)
        });
        if mode.failed.is_some() {
            self.as_mut().rust_mut().hurry_themes();
            self.read_themes();
        } else if self
            .search
            .as_ref()
            .is_some_and(|search| search.window_failed)
        {
            if same_list {
                self.read_search(None);
            } else {
                self.read_theme_items();
            }
        }
    }

    /// Read the list if the library changed, at most once in each `PACE`.
    pub(super) fn refresh_themes(mut self: Pin<&mut Self>) {
        let known = self.known_revision;
        let Some(mode) = self.themes() else {
            return;
        };
        let current = mode
            .list
            .as_ref()
            .is_some_and(|list| list.revision == known);
        let waiting =
            mode.failed == Some(known) || mode.last_read.is_some_and(|last| last.elapsed() < PACE);
        if !current && !waiting && !mode.loading && !self.window_loading {
            self.as_mut().read_themes();
        }
    }

    fn read_themes(mut self: Pin<&mut Self>) {
        if self.library.is_empty() {
            return;
        }
        let kind = {
            let mut state = self.as_mut().rust_mut();
            let Some(mode) = state.themes_mut() else {
                return;
            };
            mode.loading = true;
            mode.failed = None;
            mode.last_read = Some(Instant::now());
            mode.kind
        };
        self.enqueue(Action::Themes(kind));
    }

    /// Read as many items as are on screen, so that no loaded row is lost.
    fn read_theme_items(self: Pin<&mut Self>) {
        let take = self.rows.len().max(PAGE_SIZE);
        let Some(mode) = self.themes() else {
            return;
        };
        if let Some((list, theme)) = mode.list.clone().zip(mode.chosen.as_ref()) {
            let key = theme.key.clone();
            self.enqueue(Action::ThemeItems { list, key, take });
        }
    }

    /// Whether the rows changed.
    pub(super) fn accept_themes(mut self: Pin<&mut Self>, list: Option<Arc<List>>) -> bool {
        {
            let mut state = self.as_mut().rust_mut();
            let Some(mode) = state.themes_mut() else {
                return false;
            };
            mode.loading = false;
            // An owner's change during the read still hurries the next one.
            mode.last_read = mode.last_read.map(|_| Instant::now());
            mode.raced = list.is_none();
            let Some(list) = list else {
                return false;
            };
            let found = mode.chosen.as_ref().and_then(|chosen| list.again(chosen));
            let gone = match (&mut mode.chosen, found) {
                (Some(chosen), Some(theme)) => {
                    chosen.clone_from(theme);
                    false
                }
                (Some(chosen), None) => {
                    mode.gone = Some(std::mem::take(&mut chosen.name));
                    mode.chosen = None;
                    true
                }
                (None, _) => false,
            };
            mode.list = Some(list.clone());
            state.accounts.clone_from(&list.accounts);
            state.accounts_revision = Some(list.revision);
            state.scope.clone_from(&list.request.account);
            if gone {
                state.clear_theme_items();
            }
            if state.themes().is_some_and(|mode| mode.chosen.is_none()) {
                state.view_revision = Some(list.revision);
                return gone;
            }
        }
        self.read_theme_items();
        false
    }

    /// Whether the rows changed.
    pub(super) fn accept_theme_items(
        mut self: Pin<&mut Self>,
        page: Option<Page>,
        action: &Action,
    ) -> bool {
        let Some(page) = page else {
            // The library moved. The next refresh reads the list first.
            if let Some(mode) = self.as_mut().rust_mut().themes_mut() {
                mode.raced = true;
            }
            return false;
        };
        let current = {
            let mut state = self.as_mut().rust_mut();
            let Some(mode) = state.themes_mut() else {
                return false;
            };
            mode.next = page.next;
            mode.raced = false;
            let revision = match action {
                Action::ThemeItems { list, .. } => list.revision,
                Action::MoreThemeItems(_) => {
                    state.rows.extend(page.rows);
                    return true;
                }
                _ => unreachable!(),
            };
            state.view_revision = Some(revision);
            state.rows = page.rows;
            let kept = state
                .rows
                .iter()
                .filter(|row| state.selection.contains(&row.position))
                .map(|row| row.position.clone())
                .collect::<Vec<_>>();
            state.selection = Selection {
                base: SelectionBase::Explicit,
                overrides: kept.iter().map(|key| (key.id.clone(), true)).collect(),
            };
            let find = |key: &Option<Position>| {
                key.as_ref().and_then(|key| state.lookup(&key.id)).cloned()
            };
            // The current item can leave the theme before the other ones.
            let current = find(&state.current).or_else(|| kept.first().cloned());
            let focus = find(&state.focus).or_else(|| current.clone());
            let anchor = find(&state.range_anchor).or_else(|| current.clone());
            state.focus = focus;
            state.range_anchor = anchor;
            let media = current.as_ref().map(|key| key.id.clone());
            // Keep the details of the same item until the new ones arrive.
            if state.current_media != media {
                state.details = None;
            }
            state.current_media.clone_from(&media);
            state.current = current;
            media
        };
        match current {
            Some(id) => self.as_mut().enqueue(Action::Details(id)),
            None => self.as_mut().invalidate_details(),
        }
        self.load_count();
        true
    }
}
