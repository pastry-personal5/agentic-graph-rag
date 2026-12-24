//! Typed owner edits and the revision-bound snapshot shown in Correct details.

use crate::{evidence::PREDICATES, import::quicktime_capture};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub library: String,
    pub media: String,
    pub key: String,
    pub revision: u64,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Change {
    Title(String),
    Description(String),
    Capture(String),
    Place(String),
    Add {
        predicate: String,
        kind: String,
        value: String,
        subject: Option<String>,
    },
    Replace {
        claim: String,
        value: String,
    },
    Reject {
        claim: String,
    },
    Rename {
        claim: String,
        entity: String,
        revision: u64,
        name: String,
    },
    Separate {
        claim: String,
        entity: String,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Snapshot {
    pub media: String,
    pub revision: u64,
    pub title: Option<String>,
    pub description: Option<String>,
    pub capture: Option<String>,
    pub place: Option<String>,
    pub claims: Vec<Claim>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Claim {
    pub id: String,
    pub predicate: String,
    pub kind: String,
    pub value: String,
    pub owner: bool,
    pub rejected: bool,
    /// An undo brought this value back.
    pub restored: bool,
    /// What an event, place or maker link is about.
    pub subject: Option<String>,
    pub entity: Option<String>,
    pub entity_revision: u64,
    pub shared: bool,
    pub links: u64,
}

pub fn text(value: &str, limit: usize, multiline: bool) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.len() <= limit
        && value
            .chars()
            .all(|c| !c.is_control() || (multiline && matches!(c, '\n' | '\t')))
}

pub fn claim_value(predicate: &str, kind: &str, value: &str) -> bool {
    PREDICATES.contains(&(predicate, kind))
        && text(value, 120, false)
        && (kind != "date"
            || (value.len() == 10 && quicktime_capture(value).1.as_deref() == Some(value)))
}

/// The findings, as predicate and kind, that a link can be about. Empty when
/// the predicate describes the item itself.
pub fn subjects(predicate: &str) -> &'static [(&'static str, &'static str)] {
    match predicate {
        "took_place_at" => &[("taken_during", "event")],
        "located_in" => &[("depicts", "thing"), ("taken_at", "place")],
        "made_by" => &[("depicts", "thing")],
        _ => &[],
    }
}

/// Returns the indexed instant, if comparable, and the original local precision.
pub fn capture(value: &str) -> Option<(Option<i64>, &str)> {
    if !text(value, 40, false) {
        return None;
    }
    let (instant, local) = quicktime_capture(value);
    let Some((date, time)) = value.split_once('T') else {
        return (local.as_deref() == Some(value)).then_some((None, value));
    };
    if !date.is_ascii() || !time.is_ascii() {
        return None;
    }
    let end = time
        .find(['Z', '+', '-'])
        .map_or(value.len(), |i| date.len() + 1 + i);
    let wall = &value[..end];
    if end == value.len() {
        return (local.as_deref() == Some(wall)).then_some((None, wall));
    }
    let offset = &value[end..];
    if offset != "Z"
        && !(offset.len() == 6
            && offset.as_bytes()[3] == b':'
            && &offset[1..3] <= "14"
            && (!offset.starts_with("+14") && !offset.starts_with("-14")
                || offset.ends_with(":00")))
    {
        return None;
    }
    let (_, normalized) = quicktime_capture(wall);
    instant
        .filter(|_| normalized.as_deref() == Some(wall))
        .map(|ms| (Some(ms), wall))
}

#[cfg(test)]
mod tests {
    use super::capture;

    #[test]
    fn capture_retains_local_precision_and_checks_offsets() {
        assert_eq!(capture("2024-02-29"), Some((None, "2024-02-29")));
        assert_eq!(
            capture("2024-02-29T01:02:03.123456"),
            Some((None, "2024-02-29T01:02:03.123456"))
        );
        assert_eq!(
            capture("1970-01-01T09:00:12+09:00"),
            Some((Some(12000), "1970-01-01T09:00:12"))
        );
        for invalid in [
            "2026-02-29",
            "2024-02-29T12:00:00+14:30",
            "2024-02-29T12:00:00?zz",
            "2024-02-29T12:00:00+99:00",
        ] {
            assert!(capture(invalid).is_none(), "{invalid}");
        }
    }
}
