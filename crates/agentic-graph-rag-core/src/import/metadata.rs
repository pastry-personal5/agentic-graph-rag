use super::{Digest, Issue};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Sidecar,
    Embedded,
    Viewer,
}

impl Origin {
    pub fn code(self) -> &'static str {
        match self {
            Self::Sidecar => "sidecar",
            Self::Embedded => "embedded",
            Self::Viewer => "viewer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: Option<f64>,
}

impl Place {
    pub fn new(latitude: f64, longitude: f64, altitude: Option<f64>) -> Option<Self> {
        (latitude.abs() <= 90.0 && longitude.abs() <= 180.0).then(|| Self {
            latitude,
            longitude,
            altitude: altitude.filter(|value| value.is_finite()),
        })
    }
}

/// What one sidecar or one media file states, kept unchanged as provenance.
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    pub origin: Origin,
    /// Unix milliseconds from a source that fixes the UTC instant.
    pub instant_ms: Option<i64>,
    /// Wall-clock time without an offset, at its original precision.
    pub local_time: Option<String>,
    /// Takeout's own location for the item.
    pub place: Option<Place>,
    /// The camera's location, from EXIF or Takeout's copy of it.
    pub camera_place: Option<Place>,
    pub caption: Option<String>,
}

impl Observation {
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            instant_ms: None,
            local_time: None,
            place: None,
            camera_place: None,
            caption: None,
        }
    }
}

/// Lower ranks win. Equal ranks fall back to the lower source key.
type Winner = Option<(u64, String)>;

/// Normalized evidence retained with a media record for compatibility checks.
/// Copies that disagree add their values here. Captions are stored as digests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    instants: BTreeSet<i64>,
    local_times: BTreeSet<String>,
    places: Vec<(f64, f64)>,
    captions: BTreeSet<String>,
    winners: [Winner; 4],
}

/// Effective values that changed. `None` leaves the recorded value alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effective {
    pub instant_ms: Option<i64>,
    pub local_time: Option<String>,
    pub place: Option<Place>,
    pub caption: Option<String>,
}

impl Effective {
    fn update(&mut self, won: Self) {
        self.instant_ms = won.instant_ms.or(self.instant_ms);
        self.local_time = won.local_time.or(self.local_time.take());
        self.place = won.place.or(self.place);
        self.caption = won.caption.or(self.caption.take());
    }
}

/// What one account recorded for an item that several accounts hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountValues {
    pub address: String,
    pub instant_ms: Option<i64>,
    pub local_time: Option<String>,
    pub caption: Option<String>,
}

/// One entry per account, sorted by address, or nothing when they agree. Each
/// item is an address, a source key and that source's observations.
pub fn account_values(sources: &[(String, String, Vec<Observation>)]) -> Vec<AccountValues> {
    let mut accounts: BTreeMap<&str, (Summary, Effective, Effective)> = BTreeMap::new();
    for (address, key, observations) in sources {
        let (summary, effective, viewer) = accounts.entry(address).or_default();
        effective.update(summary.absorb(key, observations));
        for seen in observations
            .iter()
            .filter(|seen| seen.origin == Origin::Viewer)
        {
            viewer.update(Effective {
                instant_ms: seen.instant_ms,
                local_time: seen.local_time.clone(),
                caption: seen.caption.clone(),
                ..Effective::default()
            });
        }
    }
    for (_, effective, viewer) in accounts.values_mut() {
        viewer.update(std::mem::take(effective));
        *effective = std::mem::take(viewer);
    }
    let differs = |value: fn(&Effective) -> Option<String>| {
        accounts
            .values()
            .filter_map(|(_, effective, _)| value(effective))
            .collect::<BTreeSet<_>>()
            .len()
            > 1
    };
    let differ = differs(|seen| seen.instant_ms.map(|ms| ms.div_euclid(1000).to_string()))
        || differs(|seen| seen.local_time.clone())
        || differs(|seen| seen.caption.as_deref().map(newlines));
    if !differ {
        return vec![];
    }
    accounts
        .into_iter()
        .map(|(address, (_, seen, _))| AccountValues {
            address: address.to_owned(),
            instant_ms: seen.instant_ms,
            local_time: seen.local_time,
            caption: seen.caption,
        })
        .collect()
}

fn newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// A field that only one side supplies is not evidence of a conflict. A value
/// that is already recorded is not a new one either.
fn agree<T: Ord>(recorded: &BTreeSet<T>, new: &BTreeSet<T>) -> bool {
    recorded.is_empty() || new.is_subset(recorded)
}

impl Summary {
    /// The source and observation that supplied the effective capture value.
    pub fn capture_origin(&self, comparable: bool) -> Option<(&str, Origin)> {
        let (rank, key) = self.winners[usize::from(!comparable)].as_ref()?;
        let origin = if *rank == 0 {
            Origin::Sidecar
        } else {
            Origin::Embedded
        };
        Some((key, origin))
    }

    pub fn of(observations: &[Observation]) -> Self {
        let mut summary = Self::default();
        summary.extend(observations);
        summary
    }

    fn extend(&mut self, observations: &[Observation]) {
        for seen in observations
            .iter()
            .filter(|seen| seen.origin != Origin::Viewer)
        {
            // Takeout instants carry whole seconds, so compare at that precision.
            self.instants
                .extend(seen.instant_ms.map(|ms| ms.div_euclid(1000)));
            self.local_times.extend(seen.local_time.clone());
            self.captions.extend(
                seen.caption
                    .as_ref()
                    .map(|text| Digest::of(newlines(text).as_bytes()).to_string()),
            );
            for place in [seen.place, seen.camera_place].into_iter().flatten() {
                let place = (place.latitude, place.longitude);
                if !contains(&self.places, &place) {
                    self.places.push(place);
                }
            }
        }
    }

    /// Whether `new` states nothing that contradicts this record.
    pub fn compatible(&self, new: &Self) -> bool {
        agree(&self.instants, &new.instants)
            && agree(&self.local_times, &new.local_times)
            && agree(&self.captions, &new.captions)
            && (self.places.is_empty() || new.places.iter().all(|p| contains(&self.places, p)))
    }

    /// Union the evidence. Returns whether `other` now supplies the effective
    /// instant, local time, place and caption.
    pub fn merge(&mut self, other: &Self) -> [bool; 4] {
        self.instants.extend(&other.instants);
        self.local_times.extend(other.local_times.iter().cloned());
        self.captions.extend(other.captions.iter().cloned());
        for place in &other.places {
            if !contains(&self.places, place) {
                self.places.push(*place);
            }
        }
        // The result must not depend on which record is merged into the other.
        self.places
            .sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut won = [false; 4];
        for ((winner, theirs), won) in self.winners.iter_mut().zip(&other.winners).zip(&mut won) {
            if let Some((rank, key)) = theirs {
                *won = wins(winner, *rank, key);
            }
        }
        won
    }

    /// Add a source's observations and return the effective values it now wins.
    pub fn absorb(&mut self, source_key: &str, observations: &[Observation]) -> Effective {
        self.extend(observations);
        let mut effective = Effective::default();
        for seen in observations
            .iter()
            .filter(|seen| seen.origin != Origin::Viewer)
        {
            let embedded = u64::from(seen.origin == Origin::Embedded);
            let [instant, local, place, caption] = &mut self.winners;
            if seen.instant_ms.is_some() && wins(instant, embedded, source_key) {
                effective.instant_ms = seen.instant_ms;
            }
            if seen.local_time.is_some() && wins(local, embedded, source_key) {
                effective.local_time.clone_from(&seen.local_time);
            }
            if seen.place.is_some() && wins(place, 0, source_key) {
                effective.place = seen.place;
            }
            if seen.camera_place.is_some() && wins(place, 1 + embedded, source_key) {
                effective.place = seen.camera_place;
            }
            if seen.caption.is_some() && wins(caption, embedded, source_key) {
                effective.caption.clone_from(&seen.caption);
            }
        }
        effective
    }

    pub fn to_json(&self) -> String {
        json!({
            "instants": self.instants,
            "local_times": self.local_times,
            "places": self.places,
            "captions": self.captions,
            "winners": self.winners,
        })
        .to_string()
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let list = |name: &str| value.get(name)?.as_array();
        let texts = |name: &str| {
            list(name)?
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<BTreeSet<_>>>()
        };
        let mut winners = <[Winner; 4]>::default();
        for (winner, item) in winners.iter_mut().zip(list("winners")?) {
            if !item.is_null() {
                *winner = Some((item.get(0)?.as_u64()?, item.get(1)?.as_str()?.to_owned()));
            }
        }
        Some(Self {
            instants: list("instants")?
                .iter()
                .map(Value::as_i64)
                .collect::<Option<_>>()?,
            local_times: texts("local_times")?,
            places: list("places")?
                .iter()
                .map(|item| Some((item.get(0)?.as_f64()?, item.get(1)?.as_f64()?)))
                .collect::<Option<_>>()?,
            captions: texts("captions")?,
            winners,
        })
    }
}

/// Five decimal places is about one meter, which absorbs the rounding between
/// EXIF degrees and Takeout decimals.
fn contains(places: &[(f64, f64)], place: &(f64, f64)) -> bool {
    places
        .iter()
        .any(|known| (known.0 - place.0).abs() < 1e-5 && (known.1 - place.1).abs() < 1e-5)
}

fn wins(winner: &mut Winner, rank: u64, key: &str) -> bool {
    let won = winner
        .as_ref()
        .is_none_or(|(current, holder)| (rank, key) < (*current, holder.as_str()));
    if won {
        *winner = Some((rank, key.to_owned()));
    }
    won
}

/// An existing or newly created media record with the same bytes.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub media_id: String,
    pub summary: Summary,
    /// Set once this batch adds observations to the record.
    pub changes: Option<Effective>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    pub media_id: String,
    pub created: bool,
    pub issue: Option<Issue>,
}

/// Keeps one record for each digest, in work order. Records created earlier in the batch
/// count as candidates, so grouping does not depend on batch size.
#[derive(Default)]
pub struct Resolver {
    candidates: HashMap<Digest, Vec<Candidate>>,
}

impl Resolver {
    pub fn existing(&self, digest: Digest) -> Option<&Candidate> {
        self.candidates.get(&digest)?.first()
    }

    /// Add a stored record.
    pub fn add(&mut self, digest: Digest, media_id: String, summary: Summary) {
        self.candidates.entry(digest).or_default().push(Candidate {
            media_id,
            summary,
            changes: None,
        });
    }

    pub fn resolve(
        &mut self,
        digest: Digest,
        source_key: &str,
        observations: &[Observation],
        new_id: String,
    ) -> Resolution {
        let candidates = self.candidates.entry(digest).or_default();
        if let Some(only) = candidates.first_mut() {
            let agrees = only.summary.compatible(&Summary::of(observations));
            let won = only.summary.absorb(source_key, observations);
            only.changes.get_or_insert_default().update(won);
            return Resolution {
                media_id: only.media_id.clone(),
                created: false,
                issue: (!agrees).then_some(Issue::ObservationConflict),
            };
        }
        let mut summary = Summary::default();
        let changes = summary.absorb(source_key, observations);
        candidates.push(Candidate {
            media_id: new_id.clone(),
            summary,
            changes: Some(changes),
        });
        Resolution {
            media_id: new_id,
            created: true,
            issue: None,
        }
    }

    /// Records this batch created or changed.
    pub fn changed(&self) -> impl Iterator<Item = &Candidate> {
        self.candidates
            .values()
            .flatten()
            .filter(|candidate| candidate.changes.is_some())
    }
}

/// Days from 1970-01-01 in the proleptic Gregorian calendar.
fn days(year: i64, month: i64, day: i64) -> Option<i64> {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !(1..=9999).contains(&year) || !(1..=length).contains(&day) {
        return None;
    }
    // Count from March so the leap day falls at the end of the year.
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let whole = y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
    Some(whole + (153 * m + 2) / 5 + day - 1 - 719_468)
}

fn number(text: &str, length: usize) -> Option<i64> {
    (text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// `+09:00`, `+0900` or `Z` in seconds.
fn offset_seconds(text: &str) -> Option<i64> {
    if text == "Z" {
        return Some(0);
    }
    let (sign, digits) = if let Some(digits) = text.strip_prefix('+') {
        (1, digits)
    } else {
        (-1, text.strip_prefix('-')?)
    };
    let value = number(&digits.replacen(':', "", 1), 4)?;
    let (hours, minutes) = (value / 100, value % 100);
    (hours <= 14 && minutes < 60).then_some(sign * (hours * 3600 + minutes * 60))
}

/// Read EXIF capture fields as `(instant, local time)`. Only one is set.
pub fn exif_time(
    time: &str,
    fraction: Option<&str>,
    offset: Option<&str>,
) -> (Option<i64>, Option<String>) {
    let time = time.trim();
    let Some((seconds, text)) = civil(time) else {
        let date = time.replace(':', "-");
        return (None, iso_date(&date).then_some(date));
    };
    let fraction = fraction.map(str::trim).filter(|text| {
        (1..=9).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
    });
    if let Some(offset) = offset.and_then(|text| offset_seconds(text.trim())) {
        let millis = fraction.map_or(0, |text| {
            format!("{text:0<3}")[..3].parse::<i64>().unwrap_or(0)
        });
        (Some((seconds - offset) * 1000 + millis), None)
    } else {
        let text = match fraction {
            Some(fraction) => format!("{text}.{fraction}"),
            None => text,
        };
        (None, Some(text))
    }
}

/// `YYYY:MM:DD HH:MM:SS` as seconds without an offset, and as ISO 8601.
fn civil(text: &str) -> Option<(i64, String)> {
    let (date, time) = text.split_once(' ')?;
    let fields = |text: &str, lengths: [usize; 3]| -> Option<[i64; 3]> {
        let mut parts = text.split(':');
        let mut values = [0; 3];
        for (value, length) in values.iter_mut().zip(lengths) {
            *value = number(parts.next()?, length)?;
        }
        parts.next().is_none().then_some(values)
    };
    let [year, month, day] = fields(date, [4, 2, 2])?;
    let [hour, minute, second] = fields(time, [2, 2, 2])?;
    (hour < 24 && minute < 60 && second < 60).then_some(())?;
    Some((
        days(year, month, day)? * 86_400 + hour * 3600 + minute * 60 + second,
        format!("{year:04}-{month:02}-{day:02}T{time}"),
    ))
}

/// Read a QuickTime creation date. It counts only with an explicit offset.
pub fn quicktime_time(text: &str) -> Option<i64> {
    quicktime_capture(text).0
}

/// Keep a valid date or wall time when QuickTime supplies no UTC offset.
pub fn quicktime_capture(text: &str) -> (Option<i64>, Option<String>) {
    let text = text.trim();
    let Some((date, rest)) = text.split_once('T') else {
        return (None, iso_date(text).then(|| text.to_owned()));
    };
    let (time, offset) = rest.split_at(rest.find(['Z', '+', '-']).unwrap_or(rest.len()));
    let (time, fraction) = match time.split_once('.') {
        Some((time, fraction)) => (time, Some(fraction)),
        None => (time, None),
    };
    let exif = format!("{} {time}", date.replace('-', ":"));
    exif_time(&exif, fraction, Some(offset))
}

fn iso_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    number(year, 4)
        .zip(number(month, 2))
        .zip(number(day, 2))
        .is_some_and(|((year, month), day)| days(year, month, day).is_some())
}

/// Read an ISO 6709 decimal-degree location such as `+37.5665+126.9780+045/`.
pub fn iso6709(text: &str) -> Option<Place> {
    let text = text.split("CRS").next()?.trim_end_matches('/');
    let starts: Vec<_> = text
        .match_indices(['+', '-'])
        .map(|(index, _)| index)
        .collect();
    if starts.first() != Some(&0) || !(2..=3).contains(&starts.len()) {
        return None;
    }
    let value = |index: usize, whole: usize| {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        let part = &text[starts[index]..end];
        // A longer whole part holds degrees and minutes, which is not supported.
        (part[1..].split('.').next()?.len() <= whole)
            .then(|| part.parse::<f64>().ok())
            .flatten()
    };
    let altitude = (starts.len() == 3).then(|| value(2, 8)).flatten();
    Place::new(value(0, 2)?, value(1, 3)?, altitude)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: Digest = Digest([7; 32]);

    fn sidecar(seconds: i64) -> Observation {
        Observation {
            instant_ms: Some(seconds * 1000),
            ..Observation::new(Origin::Sidecar)
        }
    }

    fn embedded(ms: i64) -> Observation {
        Observation {
            instant_ms: Some(ms),
            ..Observation::new(Origin::Embedded)
        }
    }

    fn captioned(seconds: i64, caption: &str) -> Observation {
        Observation {
            caption: Some(caption.into()),
            ..sidecar(seconds)
        }
    }

    /// Resolve in batches, carrying state between them the way storage does.
    fn group(items: &[Vec<Observation>], batch: usize) -> Vec<(String, Option<Issue>)> {
        let mut stored: Vec<(String, String)> = vec![];
        let mut results = vec![];
        for items in items.chunks(batch) {
            let mut resolver = Resolver::default();
            for (id, summary) in stored.iter().take(2) {
                resolver.add(DIGEST, id.clone(), Summary::from_json(summary).unwrap());
            }
            for item in items {
                let name = format!("m{}", results.len());
                let done = resolver.resolve(DIGEST, &name, item, name.clone());
                results.push((done.media_id, done.issue));
            }
            for changed in resolver.changed() {
                let summary = changed.summary.to_json();
                match stored.iter_mut().find(|(id, _)| *id == changed.media_id) {
                    Some(known) => known.1 = summary,
                    None => stored.push((changed.media_id.clone(), summary)),
                }
            }
        }
        results
    }

    #[test]
    fn reuses_one_record_and_reports_new_conflicts_at_any_batch_size() {
        let items = [
            vec![embedded(100_530)],
            // The sidecar's whole second agrees with the embedded fraction.
            vec![embedded(100_530), captioned(100, "a\r\nb")],
            vec![embedded(100_530), captioned(100, "a\nb")],
            // This conflicts only with the caption that reuse added.
            vec![captioned(100, "other")],
            // Its values are already recorded.
            vec![embedded(100_530)],
        ];
        let expected = [
            ("m0".into(), None),
            ("m0".into(), None),
            ("m0".into(), None),
            ("m0".into(), Some(Issue::ObservationConflict)),
            ("m0".into(), None),
        ];
        for batch in 1..=items.len() {
            assert_eq!(group(&items, batch), expected, "batch size {batch}");
        }
    }

    #[test]
    fn embedded_and_sidecar_values_conflict_across_copies() {
        let items = [
            vec![embedded(100_000)],
            vec![embedded(100_000), sidecar(200)],
        ];
        assert_eq!(group(&items, 1)[1].1, Some(Issue::ObservationConflict));
        let local = |text: &str| Observation {
            local_time: Some(text.into()),
            ..Observation::new(Origin::Embedded)
        };
        // An offset-free time is not comparable with an instant.
        let items = [vec![local("2026-01-02T03:04:05")], vec![sidecar(200)]];
        assert_eq!(group(&items, 2)[1], ("m0".into(), None));
        let items = [
            vec![local("2026-01-02T03:04:05")],
            vec![local("2026-01-02T03:04:05.10")],
        ];
        assert_eq!(group(&items, 2)[1].1, Some(Issue::ObservationConflict));
        let at = |latitude| Observation {
            place: Place::new(latitude, 0.0, None),
            ..Observation::new(Origin::Sidecar)
        };
        assert_eq!(
            group(&[vec![at(0.0)], vec![at(0.000_004)], vec![at(0.1)]], 1)
                .iter()
                .map(|(_, issue)| *issue)
                .collect::<Vec<_>>(),
            [None, None, Some(Issue::ObservationConflict)]
        );
    }

    #[test]
    fn effective_values_follow_precedence_then_source_key() {
        let mut summary = Summary::default();
        let camera = Place::new(1.0, 2.0, None);
        let takeout = Place::new(3.0, 4.0, None);
        let first = summary.absorb(
            "k5",
            &[Observation {
                camera_place: camera,
                caption: Some("embedded".into()),
                ..embedded(9_000)
            }],
        );
        assert_eq!(first.instant_ms, Some(9_000));
        assert_eq!(first.place, camera);
        let second = summary.absorb(
            "k9",
            &[Observation {
                place: takeout,
                ..captioned(8, "sidecar")
            }],
        );
        assert_eq!(second.instant_ms, Some(8_000));
        assert_eq!(second.place, takeout);
        assert_eq!(second.caption.as_deref(), Some("sidecar"));
        assert_eq!(
            summary.absorb("k1", &[embedded(7_000)]),
            Effective::default()
        );
        assert_eq!(summary.absorb("k7", &[sidecar(6)]).instant_ms, Some(6_000));
        assert_eq!(summary.absorb("k8", &[sidecar(5)]).instant_ms, None);
        assert_eq!(Summary::from_json(&summary.to_json()), Some(summary));
    }

    #[test]
    fn merged_summaries_do_not_depend_on_order() {
        let (mut a, mut b) = (Summary::default(), Summary::default());
        let at = |latitude| Observation {
            place: Place::new(latitude, 0.0, None),
            ..Observation::new(Origin::Sidecar)
        };
        a.absorb("k2", &[embedded(9_000), at(2.0)]);
        b.absorb("k1", &[captioned(8, "b"), at(1.0)]);
        let (mut ab, mut ba) = (a.clone(), b.clone());
        assert_eq!(ab.merge(&b), [true, false, true, true]);
        assert_eq!(ba.merge(&a), [false; 4]);
        assert_eq!(ab, ba);
    }

    #[test]
    fn account_values_appear_only_when_accounts_differ() {
        let source =
            |address: &str, key: &str, seen| (address.to_owned(), key.to_owned(), vec![seen]);
        // An embedded fraction agrees with a sidecar's whole second.
        assert!(
            account_values(&[
                source("a", "1", sidecar(5)),
                source("b", "2", embedded(5_250))
            ])
            .is_empty()
        );
        // A missing caption is not a difference.
        assert!(
            account_values(&[
                source("a", "1", captioned(5, "x")),
                source("b", "2", sidecar(5))
            ])
            .is_empty()
        );
        let found = account_values(&[source("b", "2", sidecar(6)), source("a", "1", sidecar(5))]);
        assert_eq!(
            found
                .iter()
                .map(|values| (values.address.as_str(), values.instant_ms))
                .collect::<Vec<_>>(),
            [("a", Some(5_000)), ("b", Some(6_000))]
        );
    }

    #[test]
    fn capture_times_need_an_offset_to_become_instants() {
        assert_eq!(
            exif_time("2026:12:12 09:00:01", Some("5"), Some("+09:00")),
            (Some(1_797_033_601_500), None)
        );
        assert_eq!(
            exif_time("2026:12:12 09:00:01", Some("50"), None),
            (None, Some("2026-12-12T09:00:01.50".into()))
        );
        assert_eq!(exif_time("1970:01:01 00:00:00", None, Some("Z")).0, Some(0));
        for invalid in [
            "0000:00:00 00:00:00",
            "2025:02:29 00:00:00",
            "2025:01:01 24:00:00",
            "    :  :     :  :  ",
        ] {
            assert_eq!(exif_time(invalid, None, None), (None, None));
        }
        for valid in [
            "2026-12-12T09:00:01+0900",
            "2026-12-12T09:00:01+09:00",
            "2026-12-12T00:00:01Z",
        ] {
            assert_eq!(quicktime_time(valid), Some(1_797_033_601_000));
        }
        assert_eq!(quicktime_time("2026-12-12T09:00:01"), None);
        assert_eq!(quicktime_time("2026-12-12"), None);
        assert_eq!(
            quicktime_capture("2026-12-12"),
            (None, Some("2026-12-12".into()))
        );
        assert_eq!(
            quicktime_capture("2026-12-12T09:00:01.20"),
            (None, Some("2026-12-12T09:00:01.20".into()))
        );
        assert_eq!(
            exif_time("2026:12:12", None, None),
            (None, Some("2026-12-12".into()))
        );
    }

    #[test]
    fn locations_reject_invalid_coordinates_and_keep_zero() {
        assert_eq!(
            iso6709("+37.5665-126.9780+045.000/"),
            Place::new(37.5665, -126.978, Some(45.0))
        );
        assert_eq!(iso6709("+00.0000+000.0000/"), Place::new(0.0, 0.0, None));
        for invalid in ["", "+91+000/", "+3712.5+12658.1/", "37.1+12.1/", "é+1+2/"] {
            assert_eq!(iso6709(invalid), None);
        }
        assert_eq!(Place::new(f64::NAN, 0.0, None), None);
    }
}
