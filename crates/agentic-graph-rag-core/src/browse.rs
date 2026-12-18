//! Capture timeline contracts shared by the desktop and local read adapter.

use crate::import::{AccountValues, Origin, Place};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountOption {
    pub id: String,
    pub address: String,
    pub imported: bool,
}

/// Natural key order is the reverse of display order. An absent instant
/// sorts below every comparable instant, regardless of the wall-clock value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub instant_ms: Option<i64>,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbnailRef {
    pub digest: String,
    pub recipe: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub position: Position,
    pub viewer: Option<ViewerRow>,
    /// Every account that holds the item, by address.
    pub accounts: Vec<AccountOption>,
    pub filename: String,
    pub title: Option<String>,
    pub kind: String,
    pub local_time: Option<String>,
    pub thumbnail: Option<ThumbnailRef>,
}

impl Row {
    pub fn media_id(&self) -> &str {
        self.viewer
            .as_ref()
            .map_or(&self.position.id, |row| &row.media_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewerRow {
    pub media_id: String,
    pub position: ViewerPosition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewerPosition {
    Linked {
        head: String,
        head_ms: u64,
        occurrence: String,
    },
    Isolated(String),
    Takeout(String),
}

impl ViewerPosition {
    pub fn row_id(&self) -> String {
        match self {
            Self::Linked { occurrence, .. } | Self::Isolated(occurrence) => {
                format!("v:{occurrence}")
            }
            Self::Takeout(media) => format!("m:{media}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CursorOrder {
    #[default]
    Capture,
    Viewer {
        revision: u64,
        position: ViewerPosition,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    pub row: Row,
    /// What each account recorded, if they disagree.
    pub account_values: Vec<AccountValues>,
    pub capture_origin: Option<Origin>,
    pub capture_source: Option<String>,
    pub caption: Option<String>,
    pub description: Option<String>,
    pub description_revision: Option<String>,
    pub capture_place: Option<String>,
    pub capture_place_attribution: Option<String>,
    pub location: Option<Place>,
    pub location_from_viewer: bool,
    pub format: Option<String>,
    pub dimensions: Option<(u64, u64)>,
    pub duration_ms: Option<i64>,
    pub poster_ms: Option<i64>,
}

/// An item that several accounts hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Duplicate {
    pub row: Row,
    /// Whether the accounts recorded different dates or captions.
    pub differs: bool,
}

/// One page of the copies that an import found.
#[derive(Clone, Debug, PartialEq)]
pub struct Duplicates {
    pub rows: Vec<Duplicate>,
    pub total: u64,
    /// Other accounts with items in the library.
    pub other_accounts: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Earlier,
    Later,
}

/// A cursor is exclusive and can be used only with its original read session,
/// account, order and direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub library_id: String,
    pub session: u64,
    pub account_id: Option<String>,
    pub direction: Direction,
    pub position: Position,
    pub order: CursorOrder,
}

#[derive(Debug)]
pub struct Page {
    pub rows: Vec<Row>,
    pub earlier: Option<Cursor>,
    pub later: Option<Cursor>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Located<T> {
    Found(T),
    OutsideAccount,
    Missing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SelectionBase {
    #[default]
    Explicit,
    Single(String),
    All,
    Range {
        low: Position,
        high: Position,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub base: SelectionBase,
    pub overrides: BTreeMap<String, bool>,
}

impl Selection {
    pub fn single(id: &str) -> Self {
        Self {
            base: SelectionBase::Single(id.to_owned()),
            overrides: BTreeMap::new(),
        }
    }

    pub fn contains(&self, key: &Position) -> bool {
        self.overrides
            .get(&key.id)
            .copied()
            .unwrap_or_else(|| self.includes_by_default(key))
    }

    pub fn includes_by_default(&self, key: &Position) -> bool {
        match &self.base {
            SelectionBase::Explicit => false,
            SelectionBase::Single(id) => &key.id == id,
            SelectionBase::All => true,
            SelectionBase::Range { low, high } => (low..=high).contains(&key),
        }
    }

    pub fn toggle(&mut self, key: &Position) {
        let selected = !self.contains(key);
        if selected == self.includes_by_default(key) {
            self.overrides.remove(&key.id);
        } else {
            self.overrides.insert(key.id.clone(), selected);
        }
    }

    pub fn range(&mut self, first: Position, last: Position) {
        let (low, high) = if first <= last {
            (first, last)
        } else {
            (last, first)
        };
        self.base = SelectionBase::Range { low, high };
    }
}
