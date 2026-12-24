//! Capture timeline contracts shared by the desktop and local read adapter.

use crate::import::{AccountValues, Origin, Place};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountOption {
    pub id: String,
    pub address: String,
    pub imported: bool,
    /// Whether this account's copy of the item is what a confirmed move left
    /// behind. False outside an item.
    pub historical: bool,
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
    /// Whether every account's copy is historical.
    pub historical: bool,
}

impl Row {
    /// Whether the item is historical in one account, or in all of them.
    pub fn historical_in(&self, account: Option<&str>) -> bool {
        match account {
            None => self.historical,
            Some(id) => self
                .accounts
                .iter()
                .any(|account| account.id == id && account.historical),
        }
    }

    /// A run of hidden occurrences between the visible rows of one account.
    pub fn gap(position: ViewerPosition) -> Self {
        Self {
            position: Position {
                instant_ms: None,
                id: position.gap_id(),
            },
            viewer: Some(ViewerRow {
                media_id: String::new(),
                gap: Some(Gap {
                    end: position.clone(),
                    count: 1,
                }),
                position,
            }),
            accounts: vec![],
            filename: String::new(),
            title: None,
            kind: "gap".into(),
            local_time: None,
            thumbnail: None,
            historical: false,
        }
    }

    pub fn is_gap(&self) -> bool {
        self.viewer.as_ref().is_some_and(|row| row.gap.is_some())
    }

    /// One gap for two that touch, where `self` is displayed before `next`.
    pub fn join_gap(&self, next: &Self) -> Option<Self> {
        let first = self.viewer.as_ref()?;
        let last = next.viewer.as_ref()?.gap.as_ref()?;
        let count = first.gap.as_ref()?.count + last.count;
        let mut joined = Self::gap(first.position.clone());
        joined.viewer.as_mut()?.gap = Some(Gap {
            end: last.end.clone(),
            count,
        });
        Some(joined)
    }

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
    pub gap: Option<Gap>,
}

/// Hidden historical records in one place of an observed order. The row's
/// position is the first of them in display order and `end` the last, so a
/// cursor on either side continues past the whole run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub end: ViewerPosition,
    pub count: u64,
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

    pub fn gap_id(&self) -> String {
        format!("g:{}", self.row_id())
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
    pub owner_capture: Option<String>,
    pub owner_title: bool,
    pub owner_description: bool,
    pub owner_place: bool,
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
    /// Effective findings for a video, with their frame timestamps.
    pub findings: Vec<Finding>,
    /// What the owner decided about moves and copies, newest first.
    pub transfers: Vec<crate::transfers::Transfer>,
    /// Hidden copies that become current when this item is removed.
    pub returns: u64,
}

/// One effective finding and the elapsed offsets of the frames it cites,
/// in elapsed order without repeats.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub predicate: String,
    pub value: String,
    /// What a place or maker link is about.
    pub subject: Option<String>,
    pub offsets: Vec<crate::media::Offset>,
    pub web: Vec<crate::web::Cited>,
    pub owner: bool,
    pub rejected: bool,
    /// An undo brought this value back.
    pub restored: bool,
    /// The review change that wrote this version.
    pub change: Option<String>,
    pub competing: Vec<String>,
    pub unresolved: Vec<String>,
}

impl Finding {
    pub fn new(predicate: String, value: String, mut offsets: Vec<crate::media::Offset>) -> Self {
        let elapsed = |o: &crate::media::Offset| (i128::from(o.value), i128::from(o.timescale));
        offsets.sort_by(|a, b| {
            let ((av, at), (bv, bt)) = (elapsed(a), elapsed(b));
            (av * bt).cmp(&(bv * at))
        });
        // Offsets are normalized, so equal times are equal values.
        offsets.dedup();
        Self {
            predicate,
            value,
            subject: None,
            offsets,
            web: vec![],
            owner: false,
            rejected: false,
            restored: false,
            change: None,
            competing: vec![],
            unresolved: vec![],
        }
    }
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

/// A cursor is exclusive and can be used only with its original read epoch,
/// account, order and direction. The epoch covers the session and whether
/// historical records are shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub library_id: String,
    pub epoch: u64,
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
    /// The view leaves the item out: a historical record while those are off,
    /// or an open item outside the date filter.
    Hidden,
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

/// A node of the capture date tree. No account means every account; no year
/// means the account's whole library. Unknown nodes hold items without a
/// capture date.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateNode {
    pub account: Option<String>,
    pub year: Option<u16>,
    pub month: Option<u8>,
    pub day: Option<u8>,
    pub unknown: bool,
}

impl DateNode {
    /// The start of a `YYYY-MM-DD` capture date that this node matches.
    pub fn prefix(&self) -> String {
        match (self.year, self.month, self.day) {
            (Some(year), Some(month), Some(day)) => format!("{year:04}-{month:02}-{day:02}"),
            (Some(year), Some(month), None) => format!("{year:04}-{month:02}-"),
            (Some(year), None, _) => format!("{year:04}-"),
            _ => String::new(),
        }
    }

    /// Whether this node holds the whole library, so filtering is pointless.
    pub fn is_everything(&self) -> bool {
        self.account.is_none() && self.year.is_none() && !self.unknown
    }
}

/// Items with a copy in an account, by capture date. No account counts every
/// item once; no date counts items without a capture date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateCount {
    pub account: Option<String>,
    pub date: Option<String>,
    pub count: u64,
}

/// One row of the capture date tree, in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateRow {
    pub node: DateNode,
    pub depth: u8,
    pub count: u64,
    pub leaf: bool,
}

type Days = BTreeMap<u8, u64>;
type Years = BTreeMap<u16, BTreeMap<u8, Days>>;

/// Build the tree in display order: all accounts, then each account in the
/// given order. Inside each, years, months and days newest first, then
/// unknown capture time.
pub fn date_rows(counts: &[DateCount], accounts: &[String]) -> Vec<DateRow> {
    let mut trees: BTreeMap<Option<&str>, (Years, u64)> = BTreeMap::new();
    for entry in counts {
        let (dates, unknown) = trees.entry(entry.account.as_deref()).or_default();
        let parsed = entry.date.as_deref().and_then(|date| {
            let mut parts = date.splitn(3, '-');
            Some((
                parts.next()?.parse::<u16>().ok()?,
                parts.next()?.parse::<u8>().ok()?,
                parts.next()?.get(..2)?.parse::<u8>().ok()?,
            ))
        });
        match parsed {
            Some((year, month, day)) => {
                *dates
                    .entry(year)
                    .or_default()
                    .entry(month)
                    .or_default()
                    .entry(day)
                    .or_default() += entry.count;
            }
            None => *unknown += entry.count,
        }
    }
    let sum = |days: &Days| days.values().sum::<u64>();
    let mut rows = vec![];
    let mut push = |node: &DateNode, depth, count, leaf| {
        rows.push(DateRow {
            node: node.clone(),
            depth,
            count,
            leaf,
        });
    };
    let order = std::iter::once(None).chain(accounts.iter().map(|id| Some(id.as_str())));
    for account in order {
        let Some((years, unknown)) = trees.get(&account) else {
            continue;
        };
        let base = DateNode {
            account: account.map(str::to_owned),
            ..DateNode::default()
        };
        let total = years
            .values()
            .flat_map(BTreeMap::values)
            .map(sum)
            .sum::<u64>()
            + unknown;
        push(&base, 0, total, false);
        for (&year, months) in years.iter().rev() {
            let year = DateNode {
                year: Some(year),
                ..base.clone()
            };
            push(&year, 1, months.values().map(sum).sum(), false);
            for (&month, days) in months.iter().rev() {
                let month = DateNode {
                    month: Some(month),
                    ..year.clone()
                };
                push(&month, 2, sum(days), false);
                for (&day, &count) in days.iter().rev() {
                    let day = DateNode {
                        day: Some(day),
                        ..month.clone()
                    };
                    push(&day, 3, count, true);
                }
            }
        }
        if *unknown > 0 {
            let node = DateNode {
                unknown: true,
                ..base
            };
            push(&node, 1, *unknown, true);
        }
    }
    rows
}

#[cfg(test)]
mod date_tests {
    use super::*;

    fn count(account: Option<&str>, date: Option<&str>, count: u64) -> DateCount {
        DateCount {
            account: account.map(str::to_owned),
            date: date.map(str::to_owned),
            count,
        }
    }

    #[test]
    fn date_rows_order_newest_first_with_unknown_last() {
        let counts = [
            count(None, Some("2019-03-14"), 2),
            count(None, Some("2021-03-01"), 1),
            count(None, Some("2019-03-02"), 1),
            count(None, None, 4),
            count(Some("b"), Some("2019-03-14"), 2),
            count(Some("a"), None, 4),
        ];
        let rows = date_rows(&counts, &["a".into(), "b".into()]);
        let shape: Vec<_> = rows
            .iter()
            .map(|row| {
                let node = &row.node;
                (
                    node.account.as_deref(),
                    node.prefix(),
                    node.unknown,
                    row.depth,
                    row.count,
                )
            })
            .collect();
        let none = String::new;
        assert_eq!(
            shape,
            [
                (None, none(), false, 0, 8),
                (None, "2021-".into(), false, 1, 1),
                (None, "2021-03-".into(), false, 2, 1),
                (None, "2021-03-01".into(), false, 3, 1),
                (None, "2019-".into(), false, 1, 3),
                (None, "2019-03-".into(), false, 2, 3),
                (None, "2019-03-14".into(), false, 3, 2),
                (None, "2019-03-02".into(), false, 3, 1),
                (None, none(), true, 1, 4),
                (Some("a"), none(), false, 0, 4),
                (Some("a"), none(), true, 1, 4),
                (Some("b"), none(), false, 0, 2),
                (Some("b"), "2019-".into(), false, 1, 2),
                (Some("b"), "2019-03-".into(), false, 2, 2),
                (Some("b"), "2019-03-14".into(), false, 3, 2),
            ]
        );
        assert!(rows[0].node.is_everything());
        assert!(!rows[8].node.is_everything());
        assert!(
            rows.iter()
                .all(|row| row.leaf == (row.node.day.is_some() || row.node.unknown))
        );
    }
}

#[cfg(test)]
mod finding_tests {
    use super::Finding;
    use crate::media::Offset;

    #[test]
    fn sorts_offsets_by_elapsed_time_without_repeats() {
        let at = |value, timescale| Offset::new(value, timescale).unwrap();
        let finding = Finding::new(
            "depicts".into(),
            "kayak".into(),
            vec![at(7, 1), at(2340, 1000), at(600, 600), at(1, 1), at(30, 10)],
        );
        let labels: Vec<_> = finding.offsets.iter().map(|o| o.label()).collect();
        assert_eq!(labels, ["0:01", "0:02.340", "0:03", "0:07"]);
    }
}
