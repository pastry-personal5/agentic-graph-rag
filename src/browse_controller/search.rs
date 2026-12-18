//! Search uses a separate controller instance and the Browse read/removal lanes.

use super::{Action, Lane, Position, QString, Selection, SelectionBase, ffi};
use agr_domain::search::live::{Cursor, Page, Query};
use cxx_qt::CxxQtType;
use serde_json::{Value, json};
use std::{collections::HashSet, pin::Pin};

#[derive(Default)]
pub(super) struct State {
    query: Option<Query>,
    invalid: bool,
    pub(super) cursor: Option<Cursor>,
    pub(super) restore: HashSet<String>,
    pub(super) restore_current: Option<String>,
}

impl super::BrowseControllerRust {
    pub(super) fn search_view(&self) -> Option<Value> {
        let state = self.search.as_ref()?;
        let status = if self.library.is_empty() {
            "unavailable"
        } else if state.invalid {
            "invalid"
        } else if self.error == Some(Lane::Window) {
            "failed"
        } else if self.window_loading && self.rows.is_empty() {
            "loading"
        } else if self.view_revision.is_some() && self.accounts.is_empty() {
            "libraryEmpty"
        } else if state.query.is_none() {
            "idle"
        } else if self.rows.is_empty() {
            "empty"
        } else {
            "ready"
        };
        Some(json!({
            "status": status,
            "more": state.cursor.is_some(),
            "loadingMore": self.window_loading && !self.rows.is_empty(),
            "detailFailed": self.error == Some(Lane::Details),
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

    pub(super) fn submit_search(mut self: Pin<&mut Self>, input: &QString) {
        {
            let mut state = self.as_mut().rust_mut();
            let Some(search) = &mut state.search else {
                return;
            };
            let query = Query::parse(&input.to_string());
            search.invalid = query.is_err();
            search.query = query.ok().filter(|query| !query.is_empty());
        }
        self.as_mut().restart_search(false);
        self.publish(false);
    }

    pub(super) fn retry_search(mut self: Pin<&mut Self>) {
        if self.window_loading {
            return;
        }
        if self.error == Some(Lane::Details) {
            if let Some(current) = self.current.clone() {
                self.as_mut().open_details(current);
            }
        } else if let Some(search) = &self.search {
            let cursor = search.cursor.clone();
            self.as_mut().read_search(cursor);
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
            state.view_revision = None;
            state.error = None;
            state.bump_images();
        }
        self.as_mut().read_search(None);
        self.rows_changed();
    }

    pub(super) fn read_search(mut self: Pin<&mut Self>, cursor: Option<Cursor>) {
        if self.library.is_empty() {
            return;
        }
        let query = self
            .search
            .as_ref()
            .and_then(|search| search.query.clone())
            .unwrap_or_default();
        self.as_mut().rust_mut().error = None;
        self.enqueue(Action::Search { query, cursor });
    }

    pub(super) fn accept_search(
        mut self: Pin<&mut Self>,
        page: Option<Page>,
        action: Action,
    ) -> bool {
        let Action::Search { cursor, .. } = action else {
            unreachable!()
        };
        let Some(page) = page else {
            // Retry a raced continuation from the new revision. A repeatedly
            // changing first page leaves an explicit retry instead of spinning.
            if cursor.is_some() {
                self.restart_search(true);
            } else {
                self.as_mut().rust_mut().error = Some(Lane::Window);
            }
            return true;
        };
        if cursor.is_none()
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
            if cursor.is_none() {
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
            if search.cursor.is_none() {
                search.restore.clear();
                search.restore_current = None;
            }
            state
                .selection
                .overrides
                .extend(restored.into_iter().map(|id| (id, true)));
            state.rows.extend(page.rows);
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
