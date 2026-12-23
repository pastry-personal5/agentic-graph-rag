//! Which copies in different accounts could be one photo or video that the
//! owner moved or copied, and which of those pairs are safe to confirm together.

use crate::{
    import::Digest,
    update::{MatchKeys, match_keys},
    viewer::Kind,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The most matches that one item lists.
pub const MAX_MATCHES: usize = 8;
/// The most pairs or decisions that one command changes.
pub const CHUNK: usize = 200;

const MINUTE: i64 = 60_000;

/// What one Takeout file or viewer page says about a copy. A comparison takes
/// every value from a single source on each side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Facts {
    pub filename: Option<String>,
    pub size: Option<(u64, u64)>,
    pub instant_ms: Option<i64>,
    /// The viewer reports whole minutes.
    pub viewer: bool,
    #[serde(skip)]
    pub keys: MatchKeys,
}

impl Facts {
    pub fn new(
        kind: Kind,
        filename: Option<String>,
        size: Option<(u64, u64)>,
        instant_ms: Option<i64>,
        local_time: Option<&str>,
        viewer: bool,
    ) -> Self {
        let keys = match_keys(
            filename.as_deref().unwrap_or_default(),
            kind,
            size.unwrap_or_default(),
            instant_ms,
            local_time,
        );
        Self {
            filename: filename.filter(|name| !name.is_empty()),
            size,
            instant_ms,
            viewer,
            keys,
        }
    }

    fn same_time(&self, other: &Self) -> bool {
        let unit = if self.viewer || other.viewer {
            MINUTE
        } else {
            1000
        };
        self.instant_ms
            .zip(other.instant_ms)
            .is_some_and(|(a, b)| a.div_euclid(unit) == b.div_euclid(unit))
    }

    fn evidence(&self, other: &Self) -> Option<Evidence> {
        let same = |a, b| a == b && Option::is_some(&a);
        if same(self.keys.utc, other.keys.utc) || same(self.keys.local, other.keys.local) {
            return Some(Evidence::Details);
        }
        if !self.same_time(other) {
            return None;
        }
        let shape = self
            .size
            .zip(other.size)
            .is_some_and(|(a, b)| same_shape(a, b));
        let name = self.filename.is_some() && self.filename == other.filename;
        match (name, shape) {
            (true, true) => Some(Evidence::Resized),
            (true, false) => Some(Evidence::Reshaped),
            (false, true) => Some(Evidence::Time),
            (false, false) => None,
        }
    }
}

/// Whether two sizes have one aspect ratio. Resizing rounds to whole pixels,
/// so the smaller size may be one pixel off.
fn same_shape(a: (u64, u64), b: (u64, u64)) -> bool {
    let ((w, h), (small_w, small_h)) = if a.0 >= b.0 { (a, b) } else { (b, a) };
    if w == 0 || h == 0 || small_w == 0 || small_h == 0 {
        return false;
    }
    let (w, h, small_w, small_h) = (w as f64, h as f64, small_w as f64, small_h as f64);
    (small_h - small_w * h / w).abs() <= 1.0 || (small_w - small_h * w / h).abs() <= 1.0
}

/// Why a pair is listed, strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Both accounts hold the same record.
    Identical,
    /// A listed pair whose stored bytes are equal.
    Bytes,
    /// The same filename, dimensions and capture minute.
    Details,
    /// The same filename, time and shape, at another size.
    Resized,
    /// The same filename and time, with another or unknown shape.
    Reshaped,
    /// The same time and shape, with different or unknown filenames.
    Time,
}

impl Evidence {
    /// Whether this evidence is enough when neither side has another match.
    pub fn conclusive(self) -> bool {
        self <= Self::Resized
    }
}

/// What the owner decided about a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// The item left the source account.
    Move,
    /// Both accounts keep the item.
    Copy,
    /// **Not a match.**
    Distinct,
}

/// One account's copy, by name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct Side {
    pub media: String,
    pub account: String,
}

/// A recorded decision. It is active until an undo or a later decision ends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub key: String,
    pub decision: Decision,
    pub source: Side,
    pub destination: Side,
    pub decided_ms: u64,
    pub ended_ms: Option<u64>,
    /// A later update found the item in its old account.
    pub seen_again: bool,
}

impl Transfer {
    fn joins(&self, a: &Side, b: &Side) -> bool {
        (&self.source, &self.destination) == (a, b) || (&self.source, &self.destination) == (b, a)
    }

    /// Whether a new decision about a pair ends this active one. A pair has
    /// one active decision. A copy has one active move out of it, and none
    /// once something moves into it.
    pub fn ends_with(&self, decision: Decision, source: &Side, destination: &Side) -> bool {
        self.joins(source, destination)
            || decision == Decision::Move
                && self.decision == Decision::Move
                && (self.source == *source || self.source == *destination)
    }
}

/// A pair as the owner saw it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pair {
    pub source: Side,
    pub destination: Side,
    pub stamp: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Change {
    Decide {
        decision: Decision,
        job: String,
        /// The pairs were clear and are confirmed as a batch.
        together: bool,
        pairs: Vec<Pair>,
    },
    /// End active decisions, by key.
    Undo(Vec<String>),
}

impl Change {
    pub fn len(&self) -> usize {
        match self {
            Self::Decide { pairs, .. } => pairs.len(),
            Self::Undo(keys) => keys.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// At most [`CHUNK`] changes that commit together. A repeated key changes
/// nothing and returns the first outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Command {
    pub library: String,
    pub key: String,
    pub change: Change,
}

/// Which changes a command made. A skipped pair changed after the owner saw it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub recorded: u64,
    pub skipped: u64,
}

/// One account's copy of an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub media: String,
    pub account: String,
    pub kind: Kind,
    /// The effective capture time, which the capture index holds.
    pub capture_ms: Option<i64>,
    /// Digests of the stored original and rendition. Equal values prove the
    /// same bytes, and different ones prove nothing.
    pub bytes: Vec<String>,
    pub facts: Vec<Facts>,
    pub duration_ms: Option<u64>,
    /// An active move left this copy behind.
    pub historical: bool,
    /// The owner corrected the record.
    pub corrected: bool,
}

impl Held {
    pub fn side(&self) -> Side {
        Side {
            media: self.media.clone(),
            account: self.account.clone(),
        }
    }

    /// Transcoding can change a duration a little. A known, larger difference
    /// means that the owner should look.
    fn same_duration(&self, other: &Self) -> bool {
        self.duration_ms
            .zip(other.duration_ms)
            .is_none_or(|(a, b)| a.abs_diff(b) <= 1000)
    }

    /// The compared values, in an order that doesn't depend on the read.
    fn compared(&self) -> String {
        let mut facts: Vec<_> = self
            .facts
            .iter()
            .map(|facts| format!("{facts:?}"))
            .collect();
        facts.sort_unstable();
        let mut bytes = self.bytes.clone();
        bytes.sort_unstable();
        format!(
            "{:?}",
            (self.side(), self.kind, self.duration_ms, facts, bytes)
        )
    }

    /// The minutes that a match could be indexed under.
    pub fn minutes(&self) -> impl Iterator<Item = i64> + '_ {
        self.facts
            .iter()
            .filter_map(|facts| facts.instant_ms)
            .chain(self.capture_ms)
            .map(|ms| ms.div_euclid(MINUTE) * MINUTE)
    }

    pub fn evidence(&self, other: &Self) -> Option<Evidence> {
        if self.account == other.account {
            return None;
        }
        if self.media == other.media {
            return Some(Evidence::Identical);
        }
        if self.kind != other.kind {
            return None;
        }
        let found = self
            .facts
            .iter()
            .flat_map(|a| other.facts.iter().filter_map(|b| a.evidence(b)))
            .min()?;
        let bytes = self.bytes.iter().any(|digest| other.bytes.contains(digest));
        Some(if bytes { Evidence::Bytes } else { found })
    }
}

/// A match for one item, as its place in the pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub at: usize,
    pub evidence: Evidence,
    /// Each side is the other's only match in any account, and no decision
    /// names either.
    pub clear: bool,
}

/// How a review looks at the items of a job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// The items arrived from other accounts, rather than left for them.
    pub incoming: bool,
    /// Only matches in this account. Others still count against a clear pair.
    pub other: Option<String>,
    /// When the job first read its items. A return to an earlier account is
    /// listed only if the job saw it after the move.
    pub since_ms: Option<u64>,
}

impl View {
    /// The source and destination of an item and its match.
    pub fn order<T>(&self, item: T, other: T) -> (T, T) {
        if self.incoming {
            (other, item)
        } else {
            (item, other)
        }
    }
}

/// Copies that could match each other, from every account. An item's matches
/// are exact once the pool holds all copies that share one of its minutes,
/// keys or its record.
pub struct Pool {
    held: Vec<Held>,
    by_media: HashMap<String, Vec<usize>>,
    by_name: HashMap<String, Vec<usize>>,
    by_minute: HashMap<i64, Vec<usize>>,
    decided: HashMap<Side, Vec<Transfer>>,
}

impl Pool {
    pub fn new(held: Vec<Held>) -> Self {
        let mut pool = Self {
            decided: HashMap::new(),
            by_media: HashMap::new(),
            by_name: HashMap::new(),
            by_minute: HashMap::new(),
            held,
        };
        fn put<K: std::hash::Hash + Eq>(map: &mut HashMap<K, Vec<usize>>, key: K, at: usize) {
            let places = map.entry(key).or_default();
            if places.last() != Some(&at) {
                places.push(at);
            }
        }
        for (at, held) in pool.held.iter().enumerate() {
            put(&mut pool.by_media, held.media.clone(), at);
            for facts in &held.facts {
                if let Some(name) = &facts.filename {
                    put(&mut pool.by_name, name.clone(), at);
                }
                if let Some(ms) = facts.instant_ms {
                    put(&mut pool.by_minute, ms.div_euclid(MINUTE), at);
                }
            }
        }
        pool
    }

    pub fn held(&self) -> &[Held] {
        &self.held
    }

    pub fn into_held(self) -> Vec<Held> {
        self.held
    }

    /// Take the active decisions that name any of these copies into account.
    pub fn decide(&mut self, active: Vec<Transfer>) {
        self.decided.clear();
        for transfer in active {
            for side in [&transfer.source, &transfer.destination] {
                let known = self.decided.entry(side.clone()).or_default();
                known.push(transfer.clone());
            }
        }
    }

    /// The active decisions that name one copy.
    pub fn decisions(&self, at: usize) -> &[Transfer] {
        self.decided
            .get(&self.held[at].side())
            .map_or(&[], Vec::as_slice)
    }

    /// Where an active move took this copy.
    pub fn moved_to(&self, at: usize) -> Option<&Side> {
        let side = self.held[at].side();
        self.decisions(at)
            .iter()
            .find(|known| known.decision == Decision::Move && known.source == side)
            .map(|known| &known.destination)
    }

    /// Identifies what the owner saw of a pair: the compared values and the
    /// pair's own decision.
    pub fn stamp(&self, source: usize, destination: usize) -> String {
        let (a, b) = (self.held[source].side(), self.held[destination].side());
        let known = self.decisions(source).iter();
        let mut known: Vec<_> = known
            .filter(|known| known.joins(&a, &b))
            .map(|known| known.key.as_str())
            .collect();
        known.sort_unstable();
        let values = [source, destination].map(|at| self.held[at].compared());
        Digest::of(format!("{:?}", (values, known)).as_bytes()).to_string()
    }

    /// Whether the owner already decided about a pair. A move in the other
    /// direction leaves a later return open.
    fn is_decided(&self, source: usize, destination: usize, since_ms: Option<u64>) -> bool {
        let (a, b) = (self.held[source].side(), self.held[destination].side());
        self.decisions(source).iter().any(|known| {
            known.joins(&a, &b)
                && (known.decision != Decision::Move
                    || known.source == a
                    || since_ms.is_none_or(|since| since <= known.decided_ms))
        })
    }

    /// Matches by record or filename. They rule out matches by time alone.
    fn named(&self, at: usize) -> Vec<(usize, Evidence)> {
        let item = &self.held[at];
        let names = item
            .facts
            .iter()
            .filter_map(|facts| facts.filename.as_ref());
        let mut places: Vec<_> = self.by_media[&item.media]
            .iter()
            .chain(names.filter_map(|name| self.by_name.get(name)).flatten())
            .copied()
            .collect();
        places.sort_unstable();
        places.dedup();
        places
            .into_iter()
            .filter_map(|other| Some((other, item.evidence(&self.held[other])?)))
            .collect()
    }

    /// Everything that could match one copy before the filename rule.
    pub fn candidates(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        let named = self.named(at).into_iter();
        named.chain(self.timed(at)).map(|(other, _)| other)
    }

    /// Copies that agree on the capture minute, before the filename rule.
    fn timed(&self, at: usize) -> impl Iterator<Item = (usize, Evidence)> + '_ {
        let item = &self.held[at];
        let mut minutes: Vec<_> = item
            .facts
            .iter()
            .filter_map(|facts| facts.instant_ms.map(|ms| ms.div_euclid(MINUTE)))
            .collect();
        minutes.sort_unstable();
        minutes.dedup();
        minutes
            .into_iter()
            .filter_map(|minute| self.by_minute.get(&minute))
            .flatten()
            .filter_map(move |&other| Some((other, item.evidence(&self.held[other])?)))
    }

    /// Up to `limit` listed matches of one copy that pass `keep`.
    fn listed(
        &self,
        at: usize,
        limit: usize,
        keep: impl Fn(usize) -> bool,
    ) -> Vec<(usize, Evidence)> {
        let mut found = self.named(at);
        if found.is_empty() {
            for (other, evidence) in self.timed(at) {
                if found.len() == limit {
                    break;
                }
                if keep(other)
                    && !found.iter().any(|(seen, _)| *seen == other)
                    && self.named(other).is_empty()
                {
                    found.push((other, evidence));
                }
            }
        }
        found.retain(|(other, _)| keep(*other));
        found.sort_by(|(a, x), (b, y)| {
            let key = |at: usize| (&self.held[at].account, &self.held[at].media);
            x.cmp(y).then_with(|| key(*a).cmp(&key(*b)))
        });
        found.truncate(limit);
        found
    }

    /// Whether a copy has one match in any account, decided or not, and no
    /// decision names it.
    fn is_free(&self, at: usize) -> bool {
        self.decisions(at).is_empty() && self.listed(at, 2, |_| true).len() == 1
    }

    /// The matches of one copy that the owner hasn't decided about, and
    /// whether it has more than are listed.
    pub fn matches(&self, at: usize, view: &View) -> (Vec<Match>, bool) {
        let mut found = self.listed(at, MAX_MATCHES + 1, |other| {
            let (source, destination) = view.order(at, other);
            view.other
                .as_ref()
                .is_none_or(|account| self.held[other].account == *account)
                && !self.is_decided(source, destination, view.since_ms)
        });
        let more = found.len() > MAX_MATCHES;
        found.truncate(MAX_MATCHES);
        let free = found.len() == 1 && self.is_free(at);
        let matches = found
            .into_iter()
            .map(|(other, evidence)| Match {
                at: other,
                evidence,
                clear: free
                    && evidence.conclusive()
                    && self.held[at].same_duration(&self.held[other])
                    && self.is_free(other),
            })
            .collect();
        (matches, more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: i64 = 1_800_000_015_000;

    fn facts(name: &str, size: (u64, u64), ms: i64) -> Facts {
        Facts::new(
            Kind::Photo,
            Some(name.into()),
            Some(size),
            Some(ms),
            None,
            false,
        )
    }

    fn held(media: &str, account: &str, facts: Facts) -> Held {
        Held {
            media: media.into(),
            account: account.into(),
            kind: Kind::Photo,
            capture_ms: facts.instant_ms,
            bytes: vec![],
            facts: vec![facts],
            duration_ms: None,
            historical: false,
            corrected: false,
        }
    }

    /// The matches of the first copy as (media, evidence, clear).
    fn first(pool: Vec<Held>) -> Vec<(String, Evidence, bool)> {
        let pool = Pool::new(pool);
        let (found, more) = pool.matches(0, &View::default());
        assert!(!more);
        found
            .into_iter()
            .map(|found| {
                (
                    pool.held()[found.at].media.clone(),
                    found.evidence,
                    found.clear,
                )
            })
            .collect()
    }

    fn pair(a: Facts, b: Facts) -> Option<(Evidence, bool)> {
        let found = first(vec![held("m", "a", a), held("n", "b", b)]);
        assert!(found.len() < 2);
        found
            .first()
            .map(|(_, evidence, clear)| (*evidence, *clear))
    }

    #[test]
    fn evidence_decides_the_group() {
        let full = || facts("one.jpg", (4000, 3000), TIME);
        for (other, expected) in [
            // The keys compare minutes.
            (
                facts("one.jpg", (4000, 3000), TIME + 20_000),
                Some((Evidence::Details, true)),
            ),
            (
                facts("one.jpg", (1333, 1000), TIME + 900),
                Some((Evidence::Resized, true)),
            ),
            (
                facts("one.jpg", (3000, 3000), TIME),
                Some((Evidence::Reshaped, false)),
            ),
            (
                facts("one.jpg", (0, 0), TIME),
                Some((Evidence::Reshaped, false)),
            ),
            (
                facts("two.jpg", (4000, 3000), TIME),
                Some((Evidence::Time, false)),
            ),
            // Time, or filename and shape, alone.
            (facts("two.jpg", (3000, 3000), TIME), None),
            (facts("one.jpg", (1333, 1000), TIME + 1000), None),
            (facts("one.jpg", (4000, 3000), TIME + 60_000), None),
        ] {
            assert_eq!(pair(full(), other.clone()), expected, "{other:?}");
            assert_eq!(pair(other, full()), expected);
        }
        // The viewer's whole minute agrees with any second in it.
        let mut viewer = facts("one.jpg", (1333, 1000), TIME - 15_000);
        viewer.viewer = true;
        assert_eq!(pair(full(), viewer), Some((Evidence::Resized, true)));
        // Without an instant, only the local minute can agree.
        let local = |time| {
            let size = Some((4000, 3000));
            Facts::new(
                Kind::Photo,
                Some("one.jpg".into()),
                size,
                None,
                Some(time),
                false,
            )
        };
        assert_eq!(
            pair(local("2026-12-20T10:00:05"), local("2026-12-20T10:00:40")),
            Some((Evidence::Details, true))
        );
        assert_eq!(
            pair(local("2026-12-20T10:00:05"), local("2026-12-20T10:01:05")),
            None
        );
    }

    #[test]
    fn values_come_from_one_source_and_bytes_prove_a_listed_pair() {
        // The name matches in one source and the time in another.
        let mut mixed = held("n", "b", facts("one.jpg", (400, 300), TIME + 9_000_000));
        mixed.facts.push(facts("two.jpg", (300, 300), TIME));
        let item = || held("m", "a", facts("one.jpg", (4000, 3000), TIME));
        assert_eq!(first(vec![item(), mixed]), []);

        let bytes = |mut held: Held| {
            held.bytes = vec!["same".into()];
            held
        };
        let timed = held("n", "b", facts("two.jpg", (400, 300), TIME));
        assert_eq!(
            first(vec![bytes(item()), bytes(timed)]),
            [("n".into(), Evidence::Bytes, true)]
        );
        let unlisted = held("n", "b", facts("two.jpg", (300, 300), TIME));
        assert_eq!(first(vec![bytes(item()), bytes(unlisted)]), []);

        let mut video = held("n", "b", facts("one.jpg", (4000, 3000), TIME));
        video.kind = Kind::Video;
        assert_eq!(first(vec![item(), video]), []);
    }

    #[test]
    fn a_clear_pair_has_no_other_match_in_any_account() {
        let copy =
            |media: &str, account: &str| held(media, account, facts("one.jpg", (40, 30), TIME));
        // Another copy in the seed's own account competes for the match.
        assert_eq!(
            first(vec![copy("m", "a"), copy("n", "b"), copy("rival", "a")]),
            [("n".into(), Evidence::Details, false)]
        );
        // So does a third account, whichever side it matches.
        let three = first(vec![copy("m", "a"), copy("n", "b"), copy("o", "c")]);
        assert_eq!(three.len(), 2);
        assert!(three.iter().all(|(.., clear)| !clear));
        // One record in two accounts, and a third account that has its twin.
        assert_eq!(
            first(vec![copy("m", "a"), copy("m", "b")]),
            [("m".into(), Evidence::Identical, true)]
        );
        let shared = first(vec![copy("n", "c"), copy("m", "a"), copy("m", "b")]);
        assert_eq!(shared.len(), 2);
        assert!(shared.iter().all(|(.., clear)| !clear));
    }

    #[test]
    fn a_burst_pairs_by_filename_and_caps_matches_by_time() {
        let shot = |account: &str, i: usize| {
            held(
                &format!("{account}{i}"),
                account,
                facts(&format!("{i}.jpg"), (40, 30), TIME),
            )
        };
        let burst = |renamed: bool| {
            let mut held: Vec<_> = (0..20).map(|i| shot("a", i)).collect();
            held.extend((0..20).map(|i| shot("b", if renamed { i + 100 } else { i })));
            Pool::new(held)
        };
        let pool = burst(false);
        for at in 0..40 {
            let (found, more) = pool.matches(at, &View::default());
            assert_eq!((found.len(), found[0].clear, more), (1, true, false));
            assert_eq!(found[0].at, (at + 20) % 40);
        }
        let (found, more) = burst(true).matches(0, &View::default());
        assert_eq!((found.len(), more), (MAX_MATCHES, true));
        assert!(
            found
                .iter()
                .all(|found| !found.clear && found.evidence == Evidence::Time)
        );
        // A renamed photo doesn't list burst neighbors that have their own match.
        let mut held: Vec<_> = (0..3).flat_map(|i| [shot("a", i), shot("b", i)]).collect();
        held.insert(0, shot("a", 50));
        assert_eq!(Pool::new(held).matches(0, &View::default()).0, []);
    }

    #[test]
    fn decisions_settle_a_pair_and_keep_its_copies_out_of_batches() {
        let copy =
            |media: &str, account: &str| held(media, account, facts("one.jpg", (40, 30), TIME));
        let side = |media: &str, account: &str| Side {
            media: media.into(),
            account: account.into(),
        };
        let decide = |decision, source: (&str, &str), destination: (&str, &str)| Transfer {
            key: format!("{source:?}{destination:?}"),
            decision,
            source: side(source.0, source.1),
            destination: side(destination.0, destination.1),
            decided_ms: 10,
            ended_ms: None,
            seen_again: false,
        };
        let mut pool = Pool::new(vec![copy("m", "a"), copy("n", "b")]);
        let left = |since_ms| View {
            since_ms,
            ..View::default()
        };
        let arrived = |since_ms| View {
            incoming: true,
            ..left(since_ms)
        };
        let before = pool.stamp(0, 1);
        assert_ne!(before, pool.stamp(1, 0));
        for decision in [Decision::Move, Decision::Copy, Decision::Distinct] {
            pool.decide(vec![decide(decision, ("m", "a"), ("n", "b"))]);
            assert_eq!(pool.matches(0, &left(Some(20))).0, []);
            assert_eq!(pool.matches(1, &arrived(Some(20))).0, []);
            // Only a job that saw the copy after its move can return it.
            let (back, _) = pool.matches(0, &arrived(Some(20)));
            assert_eq!(back.len(), usize::from(decision == Decision::Move));
            assert!(back.iter().all(|found| !found.clear));
            assert_eq!(pool.matches(0, &arrived(Some(10))).0, []);
            let moved = (decision == Decision::Move).then(|| side("n", "b"));
            assert_eq!(pool.moved_to(0), moved.as_ref());
            assert_eq!(pool.moved_to(1), None);
            assert_ne!(pool.stamp(0, 1), before);
        }

        // A settled rival leaves the list and still keeps the rest out of a batch.
        let mut pool = Pool::new(vec![copy("m", "a"), copy("n", "b"), copy("o", "c")]);
        pool.decide(vec![decide(Decision::Distinct, ("m", "a"), ("o", "c"))]);
        let (found, _) = pool.matches(0, &left(None));
        assert_eq!((found.len(), found[0].at, found[0].clear), (1, 1, false));
        // So does the account filter.
        pool.decide(vec![]);
        let only = View {
            other: Some("c".into()),
            ..left(None)
        };
        let (found, _) = pool.matches(0, &only);
        assert_eq!((found.len(), found[0].at, found[0].clear), (1, 2, false));

        let moved = decide(Decision::Move, ("m", "a"), ("n", "b"));
        let ends = |decision, source: (&str, &str), destination: (&str, &str)| {
            let (source, destination) =
                (side(source.0, source.1), side(destination.0, destination.1));
            moved.ends_with(decision, &source, &destination)
        };
        // Back again, away to a third account, and into the copy that left.
        assert!(ends(Decision::Move, ("n", "b"), ("m", "a")));
        assert!(ends(Decision::Move, ("m", "a"), ("o", "c")));
        assert!(ends(Decision::Move, ("o", "c"), ("m", "a")));
        assert!(ends(Decision::Copy, ("n", "b"), ("m", "a")));
        // The next step of a chain, and a decision that moves nothing.
        assert!(!ends(Decision::Move, ("n", "b"), ("o", "c")));
        assert!(!ends(Decision::Copy, ("m", "a"), ("o", "c")));
    }

    #[test]
    fn videos_of_different_lengths_need_a_look() {
        let video = |media: &str, account: &str, duration_ms| Held {
            kind: Kind::Video,
            duration_ms,
            ..held(media, account, facts("one.mp4", (40, 30), TIME))
        };
        for (length, clear) in [(None, true), (Some(60_900), true), (Some(75_000), false)] {
            let found = first(vec![video("m", "a", Some(60_000)), video("n", "b", length)]);
            assert_eq!(found, [("n".into(), Evidence::Details, clear)]);
        }
    }
}
