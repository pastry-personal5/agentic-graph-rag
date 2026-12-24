//! Search uses a separate controller instance and the Browse read/removal lanes.

use super::themes::Themes;
use super::{Action, Lane, Position, QString, Selection, SelectionBase, ffi, row_json};
use crate::browse_worker::SimilarityReply;
use agr_domain::search::live::{Cursor, Page, Query};
use agr_domain::{browse::Row, similarity::Unavailable};
use agr_library::similarity::{Continuation, Coverage};
use cxx_qt::CxxQtType;
use serde_json::{Value, json};
use std::{collections::HashSet, pin::Pin};

#[derive(Default)]
pub(super) struct State {
    query: Option<Query>,
    invalid: bool,
    pub(super) window_failed: bool,
    pub(super) detail_failed: bool,
    pub(super) poll_failed: bool,
    pub(super) cursor: Option<Cursor>,
    pub(super) restore: HashSet<String>,
    pub(super) restore_current: Option<String>,
    pub(super) similar: Option<Similarity>,
    pub(super) themes: Option<Themes>,
}

pub(super) struct Similarity {
    anchor: String,
    pub(super) refresh_pending: bool,
    pub(super) source: Option<Row>,
    cursor: Option<Continuation>,
    coverage: Option<Coverage>,
    approximate: bool,
    capped: bool,
    unavailable: Option<Unavailable>,
}

impl State {
    pub(super) fn has_more(&self) -> bool {
        self.cursor.is_some()
            || self
                .similar
                .as_ref()
                .is_some_and(|mode| mode.cursor.is_some())
            || self.themes.as_ref().is_some_and(Themes::has_more)
    }
}

impl super::BrowseControllerRust {
    pub(super) fn search_view(&self) -> Option<Value> {
        let state = self.search.as_ref()?;
        if state.themes.is_some() {
            return self.theme_view();
        }
        let status = if self.library.is_empty() {
            "unavailable"
        } else if state.invalid && state.similar.is_none() {
            "invalid"
        } else if state.window_failed {
            "failed"
        } else if self.window_loading && self.rows.is_empty() {
            "loading"
        } else if state
            .similar
            .as_ref()
            .is_some_and(|mode| mode.refresh_pending)
        {
            "refreshPending"
        } else if state.poll_failed {
            "refreshFailed"
        } else if self.view_revision.is_some() && self.accounts.is_empty() {
            "libraryEmpty"
        } else if state.query.is_none() && state.similar.is_none() {
            "idle"
        } else if self.rows.is_empty() {
            "empty"
        } else {
            "ready"
        };
        Some(json!({
            "status": status,
            "more": state.has_more(),
            "similar": state.similar.as_ref().map(|mode| json!({
                "source":mode.source.as_ref().map(|row| row_json(row, self.image_epoch)),
                "coverage":mode.coverage.map(|c| json!({"indexed":c.indexed,"total":c.total})),
                "approximate":mode.approximate, "capped":mode.capped,
                "reason":mode.unavailable.map(|reason| match reason {
                    Unavailable::AnchorMissing => "anchorMissing",
                    Unavailable::AnchorUnindexed => "anchorUnindexed",
                    Unavailable::IndexPopulating => "indexPopulating",
                    Unavailable::IndexUnavailable => "indexUnavailable",
                })
            })),
            "loadingMore": self.window_loading && !self.rows.is_empty(),
            "detailFailed": state.detail_failed,
        }))
    }
}

impl ffi::BrowseController {
    pub(super) fn bind_search(mut self: Pin<&mut Self>, library: &QString) {
        self.as_mut()
            .rust_mut()
            .search
            .get_or_insert_with(State::default);
        self.bind(library);
    }

    pub(super) fn find_similar(mut self: Pin<&mut Self>, anchor: &QString, account: &QString) {
        let anchor = anchor.to_string();
        if anchor.is_empty() {
            return;
        }
        {
            let mut state = self.as_mut().rust_mut();
            let account = account.to_string();
            state.scope = (!account.is_empty()).then_some(account);
            let search = state.search.get_or_insert_with(State::default);
            search.similar = Some(Similarity {
                anchor,
                refresh_pending: false,
                source: None,
                cursor: None,
                coverage: None,
                approximate: false,
                capped: false,
                unavailable: None,
            });
        }
        self.as_mut().restart_search(false);
        self.publish(true);
    }

    pub(super) fn search_for(mut self: Pin<&mut Self>, input: &QString, account: &QString) {
        let account = account.to_string();
        self.as_mut().rust_mut().scope = (!account.is_empty()).then_some(account);
        self.submit_search(input);
    }

    pub(super) fn submit_search(mut self: Pin<&mut Self>, input: &QString) {
        {
            let mut state = self.as_mut().rust_mut();
            let Some(search) = &mut state.search else {
                return;
            };
            search.similar = None;
            let query = Query::parse(&input.to_string());
            search.invalid = query.is_err();
            search.query = query.ok().filter(|query| !query.is_empty());
        }
        self.as_mut().restart_search(false);
        self.publish(false);
    }

    pub(super) fn retry_search(mut self: Pin<&mut Self>, details: bool) {
        let Some(search) = &self.search else {
            return;
        };
        if details {
            if search.detail_failed
                && let Some(current) = self.current.clone()
            {
                self.as_mut().open_details(current);
            }
        } else if search.themes.is_some() {
            self.as_mut().retry_themes();
        } else if !self.window_loading {
            if search.window_failed {
                let cursor = search.cursor.clone();
                self.as_mut().read_search(cursor);
            } else if search.poll_failed || search.similar.is_some() {
                self.as_mut().restart_search(true);
            }
        }
        self.view_changed();
    }

    pub(super) fn restart_search(mut self: Pin<&mut Self>, preserve: bool) {
        self.as_mut().invalidate_details();
        {
            let mut state = self.as_mut().rust_mut();
            if state.search.is_none() {
                return;
            }
            debug_assert!(state.themes().is_none(), "Themes keep their rows");
            let current = state.current.as_ref().map(|key| key.id.clone());
            let selected = preserve.then(|| {
                state
                    .rows
                    .iter()
                    .filter(|row| state.selection.contains(&row.position))
                    .map(|row| row.position.id.clone())
                    .collect::<Vec<_>>()
            });
            let search = state.search.as_mut().expect("Search mode");
            search.cursor = None;
            if let Some(mode) = &mut search.similar {
                mode.cursor = None;
                mode.coverage = None;
                mode.approximate = false;
                mode.capped = false;
                mode.unavailable = None;
                mode.refresh_pending = false;
            }
            search.window_failed = false;
            search.detail_failed = false;
            search.poll_failed = false;
            if let Some(selected) = selected {
                search.restore.extend(selected);
                if current.is_some() {
                    search.restore_current = current;
                }
            } else {
                search.restore.clear();
                search.restore_current = None;
            }
            state.bulk = None;
            state.bulk_resolving = false;
            state.pending[Lane::Resolve as usize] = None;
            state.latest[Lane::Resolve as usize] = 0;
            state.rows.clear();
            state.focus = None;
            state.current = None;
            state.current_media = None;
            state.range_anchor = None;
            state.selection = Selection::default();
            state.count = Some(0);
            state.count_revision = None;
            state.notice = "";
            state.view_revision = None;
            state.error = None;
            state.bump_images();
        }
        self.as_mut().read_search(None);
        self.rows_changed();
    }

    pub(super) fn read_search(self: Pin<&mut Self>, cursor: Option<Cursor>) {
        if self.library.is_empty() {
            return;
        }
        if let Some(mode) = self
            .search
            .as_ref()
            .and_then(|search| search.similar.as_ref())
        {
            let anchor = mode.anchor.clone();
            let cursor = mode.cursor.clone();
            self.enqueue(Action::Similar { anchor, cursor });
            return;
        }
        if let Some(mode) = self.themes() {
            if let Some(next) = mode.next() {
                self.enqueue(Action::MoreThemeItems(next));
            }
            return;
        }
        let query = self
            .search
            .as_ref()
            .and_then(|search| search.query.clone())
            .unwrap_or_default();
        self.enqueue(Action::Search { query, cursor });
    }

    pub(super) fn accept_search(self: Pin<&mut Self>, page: Option<Page>, action: Action) -> bool {
        let Action::Search { cursor, .. } = action else {
            unreachable!()
        };
        self.accept_result_page(page, cursor.is_some())
    }

    pub(super) fn accept_similarity(
        mut self: Pin<&mut Self>,
        reply: SimilarityReply,
        action: Action,
    ) -> bool {
        let Action::Similar { cursor, .. } = action else {
            unreachable!()
        };
        if reply.result.is_none() {
            if cursor.is_some() {
                self.restart_search(true);
            } else if let Some(mode) = self
                .as_mut()
                .rust_mut()
                .search
                .as_mut()
                .and_then(|search| search.similar.as_mut())
            {
                // Wait until the next view poll before retrying a raced
                // first page. Continuous indexing can advance the revision
                // faster than the reader can materialize a ranking.
                mode.refresh_pending = true;
            }
            return true;
        }
        if let Some(mode) = self
            .as_mut()
            .rust_mut()
            .search
            .as_mut()
            .and_then(|search| search.similar.as_mut())
        {
            if cursor.is_none() {
                mode.source = reply.anchor;
                mode.coverage = reply.coverage;
            }
            mode.cursor = reply.next;
            mode.approximate = reply.approximate;
            mode.capped = reply.capped;
            mode.unavailable = reply.unavailable;
        }
        self.accept_result_page(reply.result, cursor.is_some())
    }

    fn accept_result_page(
        mut self: Pin<&mut Self>,
        page: Option<Page>,
        continuation: bool,
    ) -> bool {
        let Some(page) = page else {
            // Retry a raced continuation from the new revision. A repeatedly
            // changing first page leaves an explicit retry instead of spinning.
            if continuation {
                self.restart_search(true);
            } else {
                self.as_mut().rust_mut().read_failed(Lane::Window);
            }
            return true;
        };
        if !continuation
            && self
                .scope
                .as_ref()
                .is_some_and(|id| !page.accounts.iter().any(|a| &a.id == id))
        {
            self.as_mut().rust_mut().scope = None;
            self.restart_search(true);
            return true;
        }
        let current = {
            let mut state = self.as_mut().rust_mut();
            state.view_revision = Some(page.revision);
            if !continuation {
                state.accounts_revision = Some(page.revision);
                state.accounts = page.accounts;
            }
            let search = state.search.as_mut().expect("Search mode");
            search.cursor = page.next;
            let mut restored = Vec::new();
            let mut current = None;
            for row in &page.rows {
                if search.restore.remove(&row.position.id) {
                    restored.push(row.position.id.clone());
                }
                if search.restore_current.as_ref() == Some(&row.position.id) {
                    current = Some(row.position.clone());
                    search.restore_current = None;
                }
            }
            if !search.has_more() {
                search.restore.clear();
                search.restore_current = None;
            }
            let awaiting_current = search.restore_current.is_some();
            state
                .selection
                .overrides
                .extend(restored.into_iter().map(|id| (id, true)));
            state.rows.extend(page.rows);
            if current.is_none() && state.current.is_none() && !awaiting_current {
                current = state
                    .rows
                    .iter()
                    .find(|row| state.selection.contains(&row.position))
                    .map(|row| row.position.clone());
            }
            if current.is_some() {
                state.focus.clone_from(&current);
            }
            current
        };
        if let Some(current) = current {
            self.as_mut().open_details(current);
        }
        self.as_mut().load_count();
        true
    }

    pub(super) fn choose_result(
        mut self: Pin<&mut Self>,
        key: Position,
        toggle: bool,
        range: bool,
    ) {
        let current = {
            let mut state = self.as_mut().rust_mut();
            if let Some(search) = &mut state.search {
                search.restore.clear();
                search.restore_current = None;
            }
            if range {
                let start = state
                    .range_anchor
                    .as_ref()
                    .or(state.current.as_ref())
                    .unwrap_or(&key);
                let indices =
                    |key: &Position| state.rows.iter().position(|row| row.position.id == key.id);
                if let Some((a, b)) = indices(start).zip(indices(&key)) {
                    let anchor = start.clone();
                    state.selection = Selection {
                        base: SelectionBase::Explicit,
                        overrides: state.rows[a.min(b)..=a.max(b)]
                            .iter()
                            .map(|row| (row.position.id.clone(), true))
                            .collect(),
                    };
                    state.range_anchor = Some(anchor);
                }
            } else {
                if toggle {
                    state.selection.toggle(&key);
                } else {
                    state.selection = Selection::single(&key.id);
                }
                state.range_anchor = Some(key.clone());
            }
            state.focus = Some(key.clone());
            state.notice = "";
            let current = if state.selection.contains(&key) {
                Some(key)
            } else {
                state
                    .rows
                    .iter()
                    .find(|row| state.selection.contains(&row.position))
                    .map(|row| row.position.clone())
            };
            if current.is_none() {
                state.current = None;
                state.current_media = None;
            }
            current
        };
        if let Some(current) = current {
            self.as_mut().open_details(current);
        } else {
            self.as_mut().invalidate_details();
        }
        self.load_count();
    }
}
