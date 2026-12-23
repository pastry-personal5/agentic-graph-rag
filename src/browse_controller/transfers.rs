//! **Confirm moves and copies.** The review keeps the job's items in memory and
//! asks the Browse worker for one step at a time, so other reads run between
//! steps. Each step chooses the next one.

use super::{Action, ffi::BrowseController, json, new_id, row_json};
use crate::{
    browse_images,
    browse_worker::{TransferAction, TransferData},
};
use agr_domain::{
    browse::{AccountOption, Position, Row},
    transfers::{CHUNK, Change, Command, Decision, Held, Pair, Side, Transfer, View},
};
use agr_library::{
    corrections::Problem,
    transfers::{Between, Job, Listed},
};
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use serde_json::Value;
use std::{collections::HashMap, path::PathBuf, pin::Pin};

/// Items matched in one step while the total is counted.
const SLICE: usize = 500;
/// Items shown at a time.
const PAGE: usize = 48;

/// An item with undecided matches.
struct Entry {
    media: String,
    /// The pair to confirm, and whether its source has owner corrections.
    clear: Option<(Pair, bool)>,
    shown: Option<Listed>,
}

impl Entry {
    fn new(listed: Listed, view: &View) -> Self {
        let clear = listed.matches.first().filter(|found| found.clear);
        let clear = clear.map(|found| {
            let (source, _) = view.order(&listed.item, &found.other);
            (found.pair.clone(), source.corrected)
        });
        Self {
            media: listed.item.media.clone(),
            clear,
            shown: None,
        }
    }
}

/// What the owner is asked to confirm, frozen when the sheet opened.
enum Frozen {
    Pairs { pairs: Vec<Pair>, corrected: usize },
    Keys(Vec<String>),
}

impl Frozen {
    fn len(&self) -> usize {
        match self {
            Self::Pairs { pairs, .. } => pairs.len(),
            Self::Keys(keys) => keys.len(),
        }
    }
}

/// Confirmed changes on their way to the library.
struct Batch {
    key: String,
    job: String,
    frozen: Frozen,
    decision: Decision,
    together: bool,
    done: usize,
    recorded: u64,
    skipped: u64,
    stopping: bool,
}

impl Batch {
    fn is_undo(&self) -> bool {
        matches!(self.frozen, Frozen::Keys(_))
    }
}

#[derive(Default)]
pub(super) struct Review {
    /// Distinguishes this list from earlier ones whose replies are on the way.
    generation: u64,
    id: String,
    job: Option<Job>,
    missing: bool,
    accounts: Vec<AccountOption>,
    view: View,
    /// The library revision that the list was read at.
    revision: u64,
    items: Vec<String>,
    next: Option<Position>,
    matched: usize,
    entries: Vec<Entry>,
    /// How many entries the owner asked to see.
    wanted: usize,
    similar: HashMap<(String, String), f64>,
    rows: HashMap<String, Row>,
    root: Option<PathBuf>,
    image_epoch: u64,

    decided: bool,
    decisions: Vec<Transfer>,
    decisions_total: Option<u64>,
    decisions_wanted: bool,
    /// Decisions changed since the pairs were listed.
    stale: bool,

    /// Items to read again after a single decision.
    again: Vec<String>,
    freezing: bool,
    frozen: Option<Frozen>,
    batch: Option<Batch>,
    result: Value,
    busy: bool,
    failed: bool,
}

impl Review {
    fn counted(&self) -> bool {
        self.job.is_some() && self.next.is_none() && self.matched == self.items.len()
    }

    /// Read the pairs again and keep the owner's place.
    fn restart(&mut self) {
        self.generation += 1;
        self.items.clear();
        self.next = None;
        self.job = None;
        self.matched = 0;
        self.entries.clear();
        self.again.clear();
        self.stale = false;
        self.failed = false;
    }

    fn between(&self) -> Between {
        let account = self.job.as_ref().map(|job| job.account.clone());
        let (source, destination) = self.view.order(account, self.view.other.clone());
        Between {
            source,
            destination,
        }
    }

    /// What to ask the worker for next.
    fn step(&mut self, library: &str) -> Option<TransferAction> {
        if self.failed {
            return None;
        }
        if let Some(batch) = &self.batch {
            let end = (batch.done + CHUNK).min(batch.frozen.len());
            let change = match &batch.frozen {
                Frozen::Pairs { pairs, .. } => Change::Decide {
                    decision: batch.decision,
                    job: batch.job.clone(),
                    together: batch.together,
                    pairs: pairs[batch.done..end].to_vec(),
                },
                Frozen::Keys(keys) => Change::Undo(keys[batch.done..end].to_vec()),
            };
            return Some(TransferAction::Commit(Command {
                library: library.to_owned(),
                // A retry repeats the key, so a chunk is recorded once.
                key: format!("{}:{}", batch.key, batch.done),
                change,
            }));
        }
        if self.missing || self.id.is_empty() {
            return None;
        }
        let Some(job) = &self.job else {
            return Some(TransferAction::Open(self.id.clone()));
        };
        if self.freezing {
            return Some(TransferAction::Keys(self.between()));
        }
        if self.decided && (self.decisions_wanted || self.decisions_total.is_none()) {
            // Without a total, the list starts again.
            let after = self.decisions.last();
            let after = after.filter(|_| self.decisions_total.is_some());
            return Some(TransferAction::Decided(self.between(), after.cloned()));
        }
        let read = |ids| (job.account.clone(), ids, self.view.clone());
        let missing = self.entries.iter().take(self.wanted);
        let missing = missing.filter(|entry| entry.shown.is_none());
        let mut ids: Vec<_> = missing
            .map(|entry| entry.media.clone())
            .take(PAGE)
            .collect();
        if ids.is_empty() {
            ids = self.again.drain(..self.again.len().min(PAGE)).collect();
        }
        if !ids.is_empty() {
            let (account, ids, view) = read(ids);
            return Some(TransferAction::Show { account, ids, view });
        }
        if self.matched < self.items.len() {
            let end = (self.matched + SLICE).min(self.items.len());
            let (account, ids, view) = read(self.items[self.matched..end].to_vec());
            return Some(TransferAction::Scan { account, ids, view });
        }
        let next = self.next.clone()?;
        Some(TransferAction::Items(job.clone(), next))
    }

    /// Take a reply. Returns whether the shown pairs or decisions changed.
    fn accept(&mut self, action: TransferAction, data: TransferData) -> bool {
        match data {
            TransferData::Opened {
                job,
                accounts,
                items,
                next,
            } => {
                self.missing = job.is_none();
                self.view.since_ms = job.as_ref().and_then(|job| job.since_ms);
                self.job = job;
                self.accounts = accounts;
                self.items = items;
                self.next = next;
                false
            }
            TransferData::Items(items, next) => {
                self.items.extend(items);
                self.next = next;
                false
            }
            TransferData::Scanned(listed) => {
                if let TransferAction::Scan { ids, .. } = action {
                    self.matched += ids.len();
                }
                let view = &self.view;
                let new = listed.into_iter().map(|listed| Entry::new(listed, view));
                self.entries.extend(new);
                false
            }
            TransferData::Shown {
                listed,
                rows,
                similar,
            } => {
                let TransferAction::Show { ids, .. } = action else {
                    return false;
                };
                self.rows.extend(rows);
                self.similar.extend(similar);
                let mut listed: HashMap<_, _> = listed
                    .into_iter()
                    .map(|listed| (listed.item.media.clone(), listed))
                    .collect();
                let (view, scores) = (&self.view, &self.similar);
                self.entries.retain_mut(|entry| {
                    if !ids.contains(&entry.media) {
                        return true;
                    }
                    // A pair that changed or was decided since then is gone.
                    let Some(mut found) = listed.remove(&entry.media) else {
                        return false;
                    };
                    let score = |media: &String| {
                        let key = (found.item.media.clone(), media.clone());
                        scores.get(&key).copied().unwrap_or(-1.0)
                    };
                    let mut matches = std::mem::take(&mut found.matches);
                    matches.sort_by(|a, b| {
                        let by_score = score(&b.other.media).total_cmp(&score(&a.other.media));
                        a.evidence.cmp(&b.evidence).then(by_score)
                    });
                    found.matches = matches;
                    *entry = Entry {
                        shown: Some(found.clone()),
                        ..Entry::new(found, view)
                    };
                    true
                });
                true
            }
            TransferData::Decided {
                decisions,
                rows,
                total,
            } => {
                if matches!(action, TransferAction::Decided(_, None)) {
                    self.decisions.clear();
                }
                self.decisions_wanted = false;
                self.decisions_total = Some(total);
                self.decisions.extend(decisions);
                self.rows.extend(rows);
                true
            }
            TransferData::Keys(keys) => {
                self.freezing = false;
                self.frozen = (!keys.is_empty()).then_some(Frozen::Keys(keys));
                false
            }
            TransferData::Committed(result) => self.settle(result),
        }
    }

    fn settle(&mut self, result: Result<agr_domain::transfers::Outcome, Problem>) -> bool {
        let Some(mut batch) = self.batch.take() else {
            return false;
        };
        let end = (batch.done + CHUNK).min(batch.frozen.len());
        match result {
            Ok(outcome) => {
                batch.recorded += outcome.recorded;
                batch.skipped += outcome.skipped;
            }
            // The library no longer accepts what the owner saw.
            Err(_) => batch.skipped += (end - batch.done) as u64,
        }
        batch.done = end;
        if batch.done < batch.frozen.len() && !batch.stopping {
            self.batch = Some(batch);
            return false;
        }
        self.result = json!({
            "undo": batch.is_undo(), "recorded": batch.recorded, "skipped": batch.skipped,
            "left": batch.frozen.len() - batch.done,
        });
        self.decisions_total = None;
        self.decisions_wanted = false;
        match batch.frozen {
            // A single decision changes only the pairs that share a copy with it.
            Frozen::Pairs { pairs, .. } if !batch.together => {
                let touches = |held: &Held| {
                    pairs
                        .iter()
                        .any(|pair| [&pair.source, &pair.destination].contains(&&held.side()))
                };
                let related = self.entries.iter().filter(|entry| {
                    entry.shown.as_ref().is_some_and(|listed| {
                        touches(&listed.item)
                            || listed.matches.iter().any(|found| touches(&found.other))
                    })
                });
                self.again = related.map(|entry| entry.media.clone()).collect();
            }
            Frozen::Pairs { .. } => self.restart(),
            Frozen::Keys(_) => self.stale = true,
        }
        true
    }

    fn address(&self, account: &str) -> &str {
        let known = self.accounts.iter().find(|known| known.id == account);
        known.map_or("", |known| known.address.as_str())
    }

    fn side(&self, side: &Side, held: Option<(&Held, &Option<String>)>) -> Value {
        let mut value = self.rows.get(&side.media).map_or_else(
            || json!({"id": side.media}),
            |row| row_json(row, self.image_epoch),
        );
        value["account"] = json!(self.address(&side.account));
        value["accountId"] = json!(side.account);
        // A shared item can be historical in this account and current in another.
        if self.rows.get(&side.media).is_some_and(|row| {
            let mut accounts = row.accounts.iter();
            accounts.any(|known| known.id == side.account && known.historical)
        }) {
            value["historical"] = json!(true);
        }
        if let Some((held, moved_to)) = held {
            value["size"] = json!(held.facts.iter().find_map(|facts| facts.size));
            value["duration"] = json!(held.duration_ms);
            value["historical"] = json!(held.historical);
            value["movedTo"] = json!(moved_to.as_ref().map(|account| self.address(account)));
        }
        value
    }

    fn rows(&self) -> Value {
        let pairs = self.entries.iter().take(self.wanted);
        let pairs = pairs.filter_map(|entry| entry.shown.as_ref()).map(|listed| {
            let item = &listed.item;
            json!({
                "id": item.media,
                "item": self.side(&item.side(), Some((item, &listed.moved_to))),
                "more": listed.more,
                "matches": listed.matches.iter().map(|found| json!({
                    "other": self.side(&found.other.side(), Some((&found.other, &found.moved_to))),
                    "evidence": found.evidence, "clear": found.clear,
                    "similarity": self.similar.get(&(item.media.clone(), found.other.media.clone())),
                })).collect::<Vec<_>>(),
            })
        });
        json!({
            "pairs": pairs.collect::<Vec<_>>(),
            "decisions": self.decisions.iter().map(|known| json!({
                "key": known.key, "decision": known.decision, "time": known.decided_ms,
                "seenAgain": known.seen_again,
                "source": self.side(&known.source, None),
                "destination": self.side(&known.destination, None),
            })).collect::<Vec<_>>(),
        })
    }

    fn state(&self) -> Value {
        let account = self.job.as_ref().map_or("", |job| job.account.as_str());
        let others = self.accounts.iter().filter(|known| known.id != account);
        json!({
            "job": self.id,
            "status": if self.failed { "error" } else if self.id.is_empty() { "closed" }
                else if self.missing { "missing" } else if self.job.is_none() { "loading" } else { "ready" },
            "account": self.address(account),
            "accounts": others.map(|known| json!({"id": known.id, "address": known.address})).collect::<Vec<_>>(),
            "others": self.job.as_ref().map(|job| job.others),
            "other": self.view.other, "incoming": self.view.incoming,
            "counted": self.counted(),
            "total": self.entries.len(),
            "clear": self.entries.iter().filter(|entry| entry.clear.is_some()).count(),
            "more": self.entries.len() > self.wanted,
            "decided": self.decided,
            "decidedTotal": self.decisions_total,
            "decidedMore": self.decisions_total.is_some_and(|total| total > self.decisions.len() as u64),
            "freezing": self.freezing,
            "sheet": self.frozen.as_ref().map(|frozen| json!({
                "undo": matches!(frozen, Frozen::Keys(_)), "count": frozen.len(),
                "corrected": match frozen { Frozen::Pairs { corrected, .. } => *corrected, Frozen::Keys(_) => 0 },
            })),
            "progress": self.batch.as_ref().map(|batch| json!({
                "undo": batch.is_undo(), "done": batch.done, "total": batch.frozen.len(),
                "single": !batch.together, "stopping": batch.stopping,
            })),
            "result": self.result,
        })
    }
}

impl BrowseController {
    pub(super) fn transfers(&self) -> QString {
        QString::from(&self.review.state().to_string())
    }

    pub(super) fn transfer_rows(&self) -> QString {
        QString::from(&self.review.rows().to_string())
    }

    /// Open the review of a finished import or update, or return to it.
    pub(super) fn open_transfers(mut self: Pin<&mut Self>, job: &QString) {
        let id = job.to_string();
        let revision = self.known_revision;
        let mut state = self.as_mut().rust_mut();
        let review = &mut state.review;
        if review.id != id {
            browse_images::release(review.image_epoch);
            // Changes that are being recorded continue.
            let batch = review.batch.take();
            *review = Review {
                batch,
                busy: review.busy,
                generation: review.generation + 1,
                id,
                view: View {
                    incoming: true,
                    ..View::default()
                },
                wanted: PAGE,
                image_epoch: browse_images::next_epoch(),
                ..Review::default()
            };
        } else if review.batch.is_none() && (review.revision != revision || review.missing) {
            review.restart();
            review.missing = false;
            review.decisions_total = None;
        }
        state.review.revision = revision;
        self.as_mut().transfer_rows_changed();
        self.advance_transfers();
    }

    /// Choose which account the items came from or went to.
    pub(super) fn set_transfer_view(mut self: Pin<&mut Self>, other: &QString, incoming: bool) {
        let other = Some(other.to_string()).filter(|other| !other.is_empty());
        let mut state = self.as_mut().rust_mut();
        let review = &mut state.review;
        if review.batch.is_some()
            || (review.view.other == other && review.view.incoming == incoming)
        {
            return;
        }
        review.view.other = other;
        review.view.incoming = incoming;
        review.wanted = PAGE;
        review.result = Value::Null;
        review.decisions.clear();
        review.decisions_total = None;
        review.restart();
        self.as_mut().transfer_rows_changed();
        self.advance_transfers();
    }

    pub(super) fn show_decided(mut self: Pin<&mut Self>, decided: bool) {
        let mut state = self.as_mut().rust_mut();
        let review = &mut state.review;
        review.decided = decided;
        review.result = Value::Null;
        if !decided && review.stale && review.batch.is_none() {
            review.restart();
            self.as_mut().transfer_rows_changed();
        }
        self.advance_transfers();
    }

    pub(super) fn more_transfers(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        let review = &mut state.review;
        if review.decided {
            review.decisions_wanted = true;
        } else {
            review.wanted += PAGE;
        }
        self.advance_transfers();
    }

    /// Record one pair at once.
    pub(super) fn decide_transfer(
        self: Pin<&mut Self>,
        item: &QString,
        other: &QString,
        account: &QString,
        decision: &QString,
    ) {
        let (item, other, account) = (item.to_string(), other.to_string(), account.to_string());
        let decision = serde_json::from_value(json!(decision.to_string()));
        let pair = self.review.entries.iter().find(|entry| entry.media == item);
        let pair = pair
            .and_then(|entry| entry.shown.as_ref())
            .and_then(|listed| {
                let mut matches = listed.matches.iter();
                matches.find(|found| found.other.media == other && found.other.account == account)
            });
        let (Ok(decision), Some(pair)) = (decision, pair) else {
            return;
        };
        let frozen = Frozen::Pairs {
            pairs: vec![pair.pair.clone()],
            corrected: 0,
        };
        self.commit_transfers(frozen, decision, false);
    }

    /// Freeze the clear pairs of some items, or of all of them.
    pub(super) fn prepare_transfers(mut self: Pin<&mut Self>, items: &QString) {
        let Ok(items) = serde_json::from_str::<Option<Vec<String>>>(&items.to_string()) else {
            return;
        };
        let mut state = self.as_mut().rust_mut();
        let review = &mut state.review;
        if review.batch.is_some() || (items.is_none() && !review.counted()) {
            return;
        }
        let clear = review.entries.iter().filter(|entry| {
            items
                .as_ref()
                .is_none_or(|items| items.contains(&entry.media))
        });
        let clear: Vec<_> = clear.filter_map(|entry| entry.clear.as_ref()).collect();
        review.frozen = (!clear.is_empty()).then(|| Frozen::Pairs {
            corrected: clear.iter().filter(|(_, corrected)| *corrected).count(),
            pairs: clear.into_iter().map(|(pair, _)| pair.clone()).collect(),
        });
        self.transfers_changed();
    }

    /// Freeze some decisions, or every one in the account filter, for an undo.
    pub(super) fn prepare_undo(mut self: Pin<&mut Self>, keys: &QString) {
        let Ok(keys) = serde_json::from_str::<Option<Vec<String>>>(&keys.to_string()) else {
            return;
        };
        if self.review.batch.is_some() {
            return;
        }
        let mut state = self.as_mut().rust_mut();
        match keys {
            Some(keys) if keys.is_empty() => return,
            Some(keys) => state.review.frozen = Some(Frozen::Keys(keys)),
            None => state.review.freezing = true,
        }
        self.advance_transfers();
    }

    /// Undo one decision at once, from the review or from item details.
    pub(super) fn undo_transfer(self: Pin<&mut Self>, key: &QString) {
        let frozen = Frozen::Keys(vec![key.to_string()]);
        self.commit_transfers(frozen, Decision::Move, false);
    }

    /// Record what the sheet froze.
    pub(super) fn confirm_transfers(mut self: Pin<&mut Self>, decision: &QString) {
        let decision = serde_json::from_value(json!(decision.to_string()));
        let Some(frozen) = self.as_mut().rust_mut().review.frozen.take() else {
            return;
        };
        match (&frozen, decision) {
            (Frozen::Keys(_), _) => self.commit_transfers(frozen, Decision::Move, true),
            (Frozen::Pairs { .. }, Ok(decision @ (Decision::Move | Decision::Copy))) => {
                self.commit_transfers(frozen, decision, true);
            }
            _ => self.transfers_changed(),
        }
    }

    pub(super) fn cancel_transfers(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.review.frozen = None;
        state.review.freezing = false;
        self.transfers_changed();
    }

    /// Stop after the pairs that are being recorded.
    pub(super) fn stop_transfers(mut self: Pin<&mut Self>) {
        if let Some(batch) = &mut self.as_mut().rust_mut().review.batch {
            batch.stopping = true;
        }
        self.transfers_changed();
    }

    /// Repeat the step that failed.
    pub(super) fn retry_transfers(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().review.failed = false;
        self.advance_transfers();
    }

    fn commit_transfers(
        mut self: Pin<&mut Self>,
        frozen: Frozen,
        decision: Decision,
        together: bool,
    ) {
        if self.library.is_empty() || self.review.batch.is_some() {
            return;
        }
        let Ok(key) = new_id() else {
            return;
        };
        let mut state = self.as_mut().rust_mut();
        let review = &mut state.review;
        review.failed = false;
        review.result = Value::Null;
        review.batch = Some(Batch {
            key,
            job: review.id.clone(),
            frozen,
            decision,
            together,
            done: 0,
            recorded: 0,
            skipped: 0,
            stopping: false,
        });
        self.advance_transfers();
    }

    fn advance_transfers(mut self: Pin<&mut Self>) {
        if !self.library.is_empty() && !self.review.busy {
            let mut state = self.as_mut().rust_mut();
            let library = state.library.clone();
            if let Some(action) = state.review.step(&library) {
                state.review.busy = true;
                let generation = state.review.generation;
                self.as_mut().enqueue(Action::Transfer(generation, action));
            }
        }
        self.transfers_changed();
    }

    pub(super) fn accept_transfers(mut self: Pin<&mut Self>, action: Action, data: TransferData) {
        let Action::Transfer(generation, action) = action else {
            return;
        };
        let committed = matches!(data, TransferData::Committed(_));
        let mut state = self.as_mut().rust_mut();
        let root = state.root.clone();
        let revision = state.known_revision;
        let review = &mut state.review;
        review.busy = false;
        // A commit always counts. Other replies can belong to an earlier list.
        if !committed && generation != review.generation {
            return self.advance_transfers();
        }
        let changed = review.accept(action, data);
        let finished = committed && review.batch.is_none();
        if finished {
            review.revision = revision;
        }
        if changed {
            review.root = root;
            let images = review
                .rows
                .values()
                .filter_map(|row| row.thumbnail.as_ref());
            browse_images::register(review.image_epoch, review.root.as_deref(), images);
            self.as_mut().transfer_rows_changed();
        }
        if finished {
            self.as_mut().refresh();
            self.as_mut().transfers_committed();
        }
        self.advance_transfers();
    }

    pub(super) fn transfers_failed(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.review.busy = false;
        state.review.failed = true;
        self.transfers_changed();
    }

    pub(super) fn clear_transfers(mut self: Pin<&mut Self>) {
        browse_images::release(self.review.image_epoch);
        let generation = self.review.generation + 1;
        self.as_mut().rust_mut().review = Review {
            generation,
            ..Review::default()
        };
        self.as_mut().transfer_rows_changed();
        self.transfers_changed();
    }
}

#[cfg(test)]
mod tests;
