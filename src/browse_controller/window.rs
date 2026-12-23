//! Retained timeline window and selection reconciliation.
use super::{BrowseControllerRust, Lane, RETAINED_ROWS, Step, located_notice};
use crate::browse_images;
use agr_domain::browse::{
    Cursor, CursorOrder, Direction, Located, Page, Position, Row, Selection, SelectionBase,
};
use std::collections::HashMap;

impl BrowseControllerRust {
    pub(super) fn change_scope(&mut self, scope: Option<String>) {
        self.scope = scope;
        self.viewport = None;
        self.focus = None;
        self.range_anchor = None;
        self.notice = "";
        self.pending_step = None;
        self.clear_window();
        self.selection = Selection::default();
        self.selection_version += 1;
        // A resolve reads the date filter when it is sent, so a scope change
        // would resolve different items than the sheet's summary names.
        self.bulk_resolving = false;
        for lane in [
            Lane::Window,
            Lane::Details,
            Lane::Count,
            Lane::Poll,
            Lane::Resolve,
        ] {
            self.pending[lane as usize] = None;
            self.latest[lane as usize] = 0;
        }
    }

    /// A gap stands for hidden records, so nothing can point at it.
    pub(super) fn lookup(&self, id: &str) -> Option<&Position> {
        self.rows
            .iter()
            .find(|row| row.position.id == id && !row.is_gap())
            .map(|row| &row.position)
    }

    pub(super) fn clear_window(&mut self) {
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

    pub(super) fn bump_images(&mut self) {
        browse_images::release(self.image_epoch);
        self.image_epoch = browse_images::next_epoch();
    }

    pub(super) fn restore_selection(&mut self, current: Located<Position>, range: SelectionBase) {
        let single_viewer_row = self.viewer_order
            && self.selection.overrides.is_empty()
            && matches!(self.selection.base, SelectionBase::Single(_));
        self.notice = if matches!(current, Located::Missing) && self.current.is_none() {
            ""
        } else {
            located_notice(&current)
        };
        self.current = match current {
            Located::Found(key) => Some(key),
            _ => None,
        };
        if matches!(self.selection.base, SelectionBase::Range { .. })
            && range == SelectionBase::Explicit
            || self.selection == Selection::default()
            || single_viewer_row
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

    pub(super) fn replace(&mut self, page: Page) {
        self.rows = page.rows;
        self.earlier = page.earlier;
        self.later = page.later;
    }

    pub(super) fn extend(&mut self, page: Page, cursor: &Cursor) -> Option<(Position, Step)> {
        let direction = cursor.direction;
        let (same, opposite) = match direction {
            Direction::Earlier => (page.earlier.is_some(), self.later.is_some()),
            Direction::Later => (page.later.is_some(), self.earlier.is_some()),
        };
        let mut rows = if self.viewer_order {
            let previous = std::mem::take(&mut self.rows);
            let (mut rows, mut below) = match direction {
                Direction::Earlier => (previous, page.rows),
                Direction::Later => (page.rows, previous),
            };
            // One run of hidden records can reach across two pages.
            if let (Some(last), Some(next)) = (rows.last(), below.first())
                && let Some(joined) = last.join_gap(next)
            {
                rows.pop();
                below[0] = joined;
            }
            rows.append(&mut below);
            rows
        } else {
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
            rows
        };
        let excess = rows.len().saturating_sub(RETAINED_ROWS);
        if direction == Direction::Earlier {
            rows.drain(..excess);
        } else {
            rows.truncate(RETAINED_ROWS);
        }
        let edge = |row: &Row, direction| Cursor {
            position: row.position.clone(),
            direction,
            order: match (&cursor.order, &row.viewer) {
                (CursorOrder::Viewer { revision, .. }, Some(viewer)) => CursorOrder::Viewer {
                    revision: *revision,
                    position: match &viewer.gap {
                        Some(gap) if direction == Direction::Earlier => gap.end.clone(),
                        _ => viewer.position.clone(),
                    },
                },
                _ => CursorOrder::Capture,
            },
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
        let next = self.beside(index, direction == Direction::Earlier)?;
        Some((self.rows[next].position.clone(), step))
    }

    /// The nearest row on one side that isn't a gap.
    pub(super) fn beside(&self, index: usize, older: bool) -> Option<usize> {
        let shown = |at: &usize| !self.rows[*at].is_gap();
        if older {
            (index + 1..self.rows.len()).find(shown)
        } else {
            (0..index).rev().find(shown)
        }
    }
}
