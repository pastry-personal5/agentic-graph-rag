//! Question plans and evidence-bound answers. The provider only selects registered
//! operations and local handles; it never constructs queries or citation URLs.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const PAGE_SIZE: usize = 12;
pub const MAX_FACTS: usize = 24;
pub const MAX_INPUT_BYTES: usize = 32 * 1024;
pub const MAX_REPLY_BYTES: usize = 16 * 1024;
pub const MAX_QUESTION_BYTES: usize = 4096;
pub const MAX_INVESTIGATION_TURNS: usize = 2;
pub const SCHEMA_VERSION: u64 = 5;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    List,
    Count,
    Earliest,
    Latest,
    Describe,
    Similar,
    Clarify,
    Unsupported,
}

impl Operation {
    pub fn exact(self) -> bool {
        matches!(
            self,
            Self::List | Self::Count | Self::Earliest | Self::Latest
        )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ClaimFilter {
    pub predicate: String,
    pub kind: String,
    pub value: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextField {
    Title,
    Description,
    Caption,
    AnyText,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TextFilter {
    pub field: TextField,
    pub term: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub operation: Operation,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub media_kind: Option<String>,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub until_date: Option<String>,
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub claims: Vec<ClaimFilter>,
    #[serde(default)]
    pub text: Option<TextFilter>,
    #[serde(default)]
    pub use_anchor: bool,
    /// A requested relation to describe (for example event location).
    #[serde(default)]
    pub answer_predicate: Option<String>,
    #[serde(default)]
    pub unresolved: Vec<String>,
}

fn bounded(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}

fn valid_date(s: &str) -> bool {
    let mut parts = s.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    if y.len() != 4
        || m.len() != 2
        || d.len() != 2
        || ![y, m, d]
            .into_iter()
            .all(|part| part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (y.parse::<u32>(), m.parse::<u32>(), d.parse::<u32>()) else {
        return false;
    };
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) => 29,
        2 => 28,
        _ => 0,
    };
    y > 0 && d > 0 && d <= days
}

impl Plan {
    pub fn parse(reply: &str) -> Option<Self> {
        let plan: Self = parse(reply)?;
        (plan.claims.len() <= 4
            && plan.claims.iter().all(|c| {
                crate::evidence::PREDICATES.contains(&(c.predicate.as_str(), c.kind.as_str()))
                    && bounded(&c.value, 120)
            })
            && plan
                .media_kind
                .as_deref()
                .is_none_or(|v| matches!(v, "photo" | "video"))
            && plan.from_date.as_deref().is_none_or(valid_date)
            && plan.until_date.as_deref().is_none_or(valid_date)
            && match (&plan.from_date, &plan.until_date) {
                (Some(from), Some(until)) => from < until,
                _ => true,
            }
            && plan.account.as_deref().is_none_or(|s| bounded(s, 254))
            && plan.place.as_deref().is_none_or(|s| bounded(s, 120))
            && plan.text.as_ref().is_none_or(|t| bounded(&t.term, 160))
            && plan.answer_predicate.as_deref().is_none_or(|p| {
                plan.operation == Operation::Describe
                    && (matches!(p, "title" | "description" | "caption" | "capture_place")
                        || crate::evidence::PREDICATES
                            .iter()
                            .any(|(predicate, _)| *predicate == p))
            })
            && (plan.operation != Operation::Similar
                || plan.use_anchor
                    && plan.media_kind.as_deref() != Some("video")
                    && plan.from_date.is_none()
                    && plan.until_date.is_none()
                    && plan.place.is_none()
                    && plan.claims.is_empty()
                    && plan.text.is_none())
            && plan.unresolved.len() <= 6
            && plan.unresolved.iter().all(|s| bounded(s, 200)))
        .then_some(plan)
    }
}

pub fn decode<T: serde::de::DeserializeOwned>(value: &serde_json::Value) -> serde_json::Result<T> {
    serde_json::from_value(value.clone())
}

pub fn encode<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

pub fn parse<T: serde::de::DeserializeOwned>(reply: &str) -> Option<T> {
    if reply.len() > MAX_REPLY_BYTES {
        return None;
    }
    let text = reply.trim();
    let text = text
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(text)
        .trim();
    serde_json::from_str(text).ok()
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Scope {
    pub account: Option<String>,
    pub anchor: Option<String>,
    pub zone: String,
    pub reference_date: String,
    /// Whether the question also covers historical records. Leaving out false
    /// keeps the cache keys of saved answers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub historical: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Media {
    pub id: String,
    pub title: Option<String>,
    pub kind: String,
    pub date: Option<String>,
    pub capture_ms: Option<i64>,
    pub thumbnail: Option<String>,
    pub recipe: Option<u64>,
    pub bytes: Option<u64>,
    #[serde(default)]
    pub score_millionths: Option<i64>,
    /// Confirmed moves left every copy behind.
    #[serde(default)]
    pub historical: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Citation {
    pub media: Media,
    pub version: String,
    pub field: String,
    pub quote: String,
    pub start: Option<u64>,
    pub end: Option<u64>,
    pub frame_ms: Option<u64>,
    #[serde(default)]
    pub frame_key: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Fact {
    pub id: String,
    pub owner: String,
    pub predicate: String,
    pub subject: Option<String>,
    pub entity: Option<String>,
    pub value: String,
    pub origin: String,
    pub provisional: bool,
    pub citations: Vec<Citation>,
    /// A second-hop relationship also requires the membership claim.
    pub required: Option<String>,
    #[serde(default)]
    pub subject_media: Option<String>,
    #[serde(default)]
    pub supporting_membership: Option<String>,
    #[serde(default)]
    pub conflicting: bool,
    /// The web passages behind a place or maker link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub web: Vec<crate::web::Cited>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Coverage {
    pub total: u64,
    pub tentative: u64,
    pub undated: u64,
    #[serde(default)]
    pub excluded_undated: u64,
    pub missing_description: u64,
    pub waiting_analysis: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Evidence {
    pub revision: u64,
    pub coverage: Coverage,
    pub rows: Vec<Media>,
    pub facts: Vec<Fact>,
    pub more: bool,
    pub incomplete: bool,
    #[serde(default)]
    pub ambiguous_event: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Find { claim: ClaimFilter },
    Expand { fact: usize },
    Inspect { fact: usize },
    ContinuePage,
    Finish { selections: Vec<usize> },
    Abstain,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Block {
    pub text: String,
    pub citations: Vec<Citation>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Answer {
    pub revision: u64,
    pub status: String,
    pub text: String,
    pub reasoning: Vec<String>,
    pub blocks: Vec<Block>,
    pub evidence: Evidence,
    pub plan: Option<Plan>,
    pub scope: Option<Scope>,
    #[serde(default)]
    pub account_choices: Vec<String>,
}

/// Resolve a model selection against the actual packet. A selected path always
/// carries both relationships' citations and the least authoritative status.
pub fn block(facts: &[Fact], index: usize, predicate: Option<&str>) -> Option<Block> {
    let fact = facts.get(index)?;
    if predicate.is_some_and(|p| fact.predicate != p) || fact.citations.is_empty() {
        return None;
    }
    if fact.conflicting {
        return None;
    }
    let mut citations = fact.citations.clone();
    let mut tentative = fact.provisional;
    let mut subject = None;
    if let Some(required) = &fact.required {
        let member = facts.iter().find(|other| &other.id == required)?;
        if !crate::corrections::subjects(&fact.predicate)
            .iter()
            .any(|(predicate, _)| *predicate == member.predicate)
            || fact.subject.is_none()
            || member.entity != fact.subject
            || Some(&member.owner) != fact.subject_media.as_ref()
            || member.conflicting
            || member.citations.is_empty()
        {
            return None;
        }
        tentative |= member.provisional;
        subject = Some(member);
        for cite in &member.citations {
            if !citations.contains(cite) {
                citations.push(cite.clone());
            }
        }
    }
    if let Some(required) = &fact.supporting_membership {
        let member = facts.iter().find(|other| &other.id == required)?;
        if member.predicate != "taken_during"
            || member.entity != fact.subject
            || member.owner != fact.owner
            || member.conflicting
            || member.citations.is_empty()
        {
            return None;
        }
        tentative |= member.provisional;
        for cite in &member.citations {
            if !citations.contains(cite) {
                citations.push(cite.clone());
            }
        }
    }
    let verb = match fact.predicate.as_str() {
        "depicts" => "depicts",
        "shows_activity" => "shows the activity",
        "taken_during" => "was taken during",
        "taken_at" => "was taken at",
        "took_place_at" if subject.is_some() => "took place at",
        "located_in" if subject.is_some() => "is in",
        "made_by" if subject.is_some() => "was made by",
        "captured_on" => "was captured on",
        "has_theme" => "has the theme",
        "description" => "is described as",
        "title" => "has the title",
        "caption" => "has the caption",
        "capture_place" => "has the recorded capture place",
        _ => return None,
    };
    let label = fact
        .citations
        .iter()
        .find(|c| c.media.id == fact.owner)
        .and_then(|c| c.media.title.as_deref())
        .unwrap_or("Library item");
    let media_subject = format!("“{label}”");
    // A photo of something isn't a photo from there, so say what it shows first.
    let subject = match subject {
        Some(member) if is_link(&fact.predicate) => {
            let shows = if member.predicate == "taken_at" {
                "was taken at"
            } else {
                "shows"
            };
            format!("{media_subject} {shows} {}, which", member.value)
        }
        Some(member) => member.value.clone(),
        None => media_subject,
    };
    let source = fact.web.first().map_or(String::new(), |page| {
        let host = page.address.split('/').nth(2).unwrap_or(&page.address);
        format!(", according to “{}” on {host}", page.title)
    });
    let prefix = if tentative { "Tentative finding: " } else { "" };
    let value = if matches!(fact.predicate.as_str(), "title" | "description" | "caption") {
        format!("“{}”", fact.value)
    } else {
        fact.value.clone()
    };
    Some(Block {
        text: format!("{prefix}{subject} {verb} {value}{source}."),
        citations,
    })
}

/// Whether a predicate describes something that an item shows, not the item.
pub fn is_link(predicate: &str) -> bool {
    matches!(predicate, "located_in" | "made_by")
}

/// Why an exact answer matched, when it did so through what the items show.
pub fn why(plan: &Plan, facts: &[Fact]) -> String {
    let mut text = String::new();
    for filter in plan.claims.iter().filter(|f| is_link(&f.predicate)) {
        let wanted = filter.value.to_lowercase();
        // The place filter also finds "Paris, France" for "Paris".
        let matches = |value: &str| {
            let value = value.to_lowercase();
            let rest = value.strip_prefix(&wanted);
            rest.is_some_and(|rest| {
                rest.is_empty() || filter.predicate == "located_in" && rest.starts_with(',')
            })
        };
        let mut found = BTreeMap::<&str, BTreeSet<&str>>::new();
        for fact in facts {
            if fact.predicate == filter.predicate
                && matches(&fact.value)
                && let Some(member) = facts.iter().find(|f| Some(&f.id) == fact.required.as_ref())
            {
                found.entry(&fact.value).or_default().insert(&member.value);
            }
        }
        if found.is_empty() {
            continue;
        }
        let found: Vec<_> = found
            .iter()
            .take(3)
            .map(|(value, names)| {
                let names: Vec<_> = names.iter().take(3).copied().collect();
                format!("{value}: {}", names.join(", "))
            })
            .collect();
        let found = found.join("; ");
        text += &if filter.predicate == "located_in" {
            format!(
                " These items show something in {found}. They may have been taken somewhere else."
            )
        } else {
            format!(" These items show something made by {found}.")
        };
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_validate_dates_predicates_and_unknown_fields() {
        assert!(Plan::parse(r#"{"operation":"count","from_date":"2024-02-29","until_date":"2024-03-01","claims":[{"predicate":"depicts","kind":"thing","value":"kayak"}]}"#).is_some());
        assert!(Plan::parse(r#"{"operation":"count","from_date":"2023-02-29"}"#).is_none());
        assert!(Plan::parse(r#"{"operation":"count","cypher":"MATCH (n)"}"#).is_none());
        assert!(Plan::parse(r#"{"operation":"count","claims":[{"predicate":"delete","kind":"thing","value":"kayak"}]}"#).is_none());
    }

    #[test]
    fn exact_plans_reject_omitted_operation_media_and_date_cues() {
        let plan = Plan::parse(r#"{"operation":"count","media_kind":"photo"}"#).unwrap();
        assert!(explicit_cues_match("How many photos?", &plan));
        assert!(!explicit_cues_match("How many photos and videos?", &plan));
        assert!(!explicit_cues_match("How many photos before 2019?", &plan));
        assert!(!explicit_cues_match(
            "How many photos excluding selfies?",
            &plan
        ));
        assert!(!explicit_cues_match(
            "How many photos of kayaks or canoes?",
            &plan
        ));
        assert!(!explicit_cues_match("How many confirmed photos?", &plan));
        let dated = Plan::parse(r#"{"operation":"count","media_kind":"photo","from_date":"2024-01-01","until_date":"2025-01-01"}"#).unwrap();
        assert!(explicit_cues_match("How many photos in 2024?", &dated));
        let open_year =
            Plan::parse(r#"{"operation":"count","media_kind":"photo","from_date":"2024-01-01"}"#)
                .unwrap();
        assert!(!explicit_cues_match("How many photos in 2024?", &open_year));
        assert!(explicit_cues_match(
            "How many photos since 2024?",
            &open_year
        ));
        assert!(!explicit_cues_match(
            "How many photos after 2024?",
            &open_year
        ));
        let day = Plan::parse(r#"{"operation":"count","media_kind":"photo","from_date":"2024-02-29","until_date":"2024-03-01"}"#).unwrap();
        assert!(explicit_cues_match("How many photos on 2024-02-29?", &day));
        assert!(!explicit_cues_match("How many photos on 2024-03-01?", &day));
        assert!(!explicit_cues_match(
            "How many photos before 2024-02-29?",
            &day
        ));
        assert!(!explicit_cues_match("How many photos in 2020?", &dated));
        assert!(!explicit_cues_match(
            "How many photos since 2024-06-01?",
            &dated
        ));
        assert!(
            Plan::parse(r#"{"operation":"similar","use_anchor":true,"from_date":"2020-01-01"}"#)
                .is_none()
        );
    }

    /// oMLX writes the keys in the order of the schema, which is sorted. After
    /// "operation" it can't go back to add claims or media_kind.
    #[test]
    fn plan_examples_write_their_keys_in_schema_order() {
        let template = &crate::prompts::ASK_PLAN.template;
        let mut examples = 0;
        for (start, _) in template.match_indices("{\"") {
            let rest = &template[start..];
            let mut values = serde_json::Deserializer::from_str(rest).into_iter();
            let example: serde_json::Value = values.next().unwrap().unwrap();
            assert_eq!(rest[..values.byte_offset()], example.to_string());
            examples += 1;
        }
        assert!(examples > 5);
    }

    #[test]
    fn a_link_says_what_is_shown_and_where_that_is() {
        let media = |id: &str| Media {
            id: id.into(),
            title: Some("Poster wall".into()),
            kind: "photo".into(),
            date: None,
            capture_ms: None,
            thumbnail: None,
            recipe: None,
            bytes: None,
            score_millionths: None,
            historical: false,
        };
        let fact = |id: &str, predicate: &str, value: &str| Fact {
            id: id.into(),
            owner: "m".into(),
            predicate: predicate.into(),
            subject: None,
            entity: Some(id.into()),
            value: value.into(),
            origin: "ai".into(),
            provisional: false,
            citations: vec![Citation {
                media: media("m"),
                version: "text".into(),
                field: "description".into(),
                quote: value.into(),
                start: Some(0),
                end: Some(1),
                frame_ms: None,
                frame_key: None,
            }],
            required: None,
            subject_media: None,
            supporting_membership: None,
            conflicting: false,
            web: vec![],
        };
        let link = |predicate: &str, value: &str| Fact {
            subject: Some("orsay".into()),
            subject_media: Some("m".into()),
            required: Some("orsay".into()),
            provisional: true,
            web: vec![crate::web::Cited {
                service: "wikipedia".into(),
                title: "Musée d'Orsay".into(),
                address: "https://en.wikipedia.org/wiki/Mus%C3%A9e_d%27Orsay".into(),
                quote: "The Musée d'Orsay is a museum in Paris".into(),
                excerpt: String::new(),
                retrieved_ms: 0,
                note: false,
            }],
            ..fact("link", predicate, value)
        };
        let shown = fact("orsay", "depicts", "Musée d’Orsay");
        let facts = [link("located_in", "Paris"), shown.clone()];
        let answer = block(&facts, 0, Some("located_in")).unwrap();
        assert_eq!(
            answer.text,
            "Tentative finding: “Poster wall” shows Musée d’Orsay, which is in Paris, \
             according to “Musée d'Orsay” on en.wikipedia.org."
        );
        assert_eq!(answer.citations.len(), 2);
        // The model sees the passage too.
        assert!(packet(&facts, &[], |_| true).0.contains("museum in Paris"));

        let mut owner = link("made_by", "Gae Aulenti");
        (owner.web, owner.provisional) = (vec![], false);
        let cafe = Fact {
            predicate: "taken_at".into(),
            ..shown.clone()
        };
        assert_eq!(
            block(&[owner.clone(), shown.clone()], 0, None)
                .unwrap()
                .text,
            "“Poster wall” shows Musée d’Orsay, which was made by Gae Aulenti."
        );
        assert_eq!(
            block(&[link("located_in", "Paris"), cafe.clone()], 0, None).map(|block| block
                .text
                .contains("was taken at Musée d’Orsay, which is in Paris")),
            Some(true)
        );
        // An exact answer names what it matched, without a claim about the photo.
        let plan = |predicate: &str, kind: &str, value: &str| {
            Plan::parse(&format!(r#"{{"operation":"list","claims":[{{"predicate":"{predicate}","kind":"{kind}","value":"{value}"}}]}}"#)).unwrap()
        };
        let reason = |plan: &Plan| {
            why(
                plan,
                &[link("located_in", "Paris"), shown.clone(), owner.clone()],
            )
        };
        assert_eq!(
            reason(&plan("located_in", "place", "paris")),
            " These items show something in Paris: Musée d’Orsay. They may have been taken somewhere else."
        );
        assert_eq!(
            reason(&plan("made_by", "thing", "Gae Aulenti")),
            " These items show something made by Gae Aulenti: Musée d’Orsay."
        );
        // The filter also finds a place saved with its country, and says so.
        let places = [
            link("located_in", "Paris, France"),
            link("located_in", "Paris, Texas"),
            shown.clone(),
        ];
        assert_eq!(
            why(&plan("located_in", "place", "paris"), &places),
            " These items show something in Paris, France: Musée d’Orsay; Paris, Texas: Musée d’Orsay. They may have been taken somewhere else."
        );
        assert_eq!(reason(&plan("located_in", "place", "Berlin")), "");
        assert_eq!(reason(&plan("depicts", "thing", "Musée d’Orsay")), "");

        // A link needs what it is about, and a maker is never of a place.
        assert!(block(&[link("located_in", "Paris")], 0, None).is_none());
        assert!(block(&[owner, cafe], 0, None).is_none());
        let event = Fact {
            predicate: "taken_during".into(),
            ..shown
        };
        assert!(block(&[link("located_in", "Paris"), event], 0, None).is_none());
    }

    #[test]
    fn a_shown_place_is_never_where_a_photo_was_taken() {
        let things = Plan::parse(r#"{"operation":"list","media_kind":"photo","claims":[{"predicate":"located_in","kind":"place","value":"Paris"}]}"#).unwrap();
        assert!(explicit_cues_match("Photos of things in Paris", &things));
        for question in [
            "Photos taken in Paris",
            "photos I've taken  near paris",
            "Which photos were taken at Paris?",
        ] {
            assert!(!explicit_cues_match(question, &things), "{question}");
        }
        assert!(explicit_cues_match(
            "Photos taken in May of things in Paris",
            &things
        ));
        let st_ives = Plan::parse(r#"{"operation":"list","media_kind":"photo","claims":[{"predicate":"located_in","kind":"place","value":"St. Ives"}]}"#).unwrap();
        assert!(!explicit_cues_match("Photos taken in St Ives", &st_ives));
        let taken =
            Plan::parse(r#"{"operation":"list","media_kind":"photo","place":"Paris"}"#).unwrap();
        assert!(explicit_cues_match("Photos taken in Paris", &taken));
    }

    #[test]
    fn streams_validate_frames_and_reconcile_terminal_reply() {
        let mut stream = AnswerStream::default();
        let mut visible = Vec::new();
        assert!(stream.push("{\"sel", |_| panic!("incomplete frame")));
        assert!(stream.push("ect\":2}\n{\"done\":true}\n", |index| {
            visible.push(index);
            true
        }));
        assert_eq!(visible, vec![2]);
        assert!(stream.matches(&[2]));
        assert!(!stream.matches(&[2, 3]));
        assert!(!stream.push("{\"select\":3}\n", |_| panic!("trailing frame")));
        assert!(!stream.matches(&[2]));

        let mut invalid = AnswerStream::default();
        assert!(!invalid.push("{\"select\":8}\n", |_| false));
        assert!(!invalid.matches(&[8]));
        let mut overflow = AnswerStream::default();
        assert!(overflow.push(&" ".repeat(MAX_REPLY_BYTES), |_| false));
        assert!(!overflow.push("\n", |_| false));
        assert!(
            selections(&format!(
                "{}\n{{\"done\":true}}",
                " ".repeat(MAX_REPLY_BYTES)
            ))
            .is_none()
        );
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, untagged)]
pub enum Frame {
    Selection { select: usize },
    Done { done: bool },
}

/// The terminal reply must contain precisely the independently framed
/// selections and the final marker. No trailing text or duplicate handles.
pub fn selections(reply: &str) -> Option<Vec<usize>> {
    if reply.len() > MAX_REPLY_BYTES {
        return None;
    }
    if let Some(Action::Finish { selections }) = parse::<Action>(reply) {
        return (selections.len() <= MAX_FACTS
            && selections
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == selections.len())
        .then_some(selections);
    }
    let reply = reply.trim();
    let reply = reply
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(reply)
        .trim();
    let mut result = Vec::new();
    let mut done = false;
    for line in reply.lines().filter(|line| !line.trim().is_empty()) {
        if done {
            return None;
        }
        match parse::<Frame>(line)? {
            Frame::Selection { select }
                if !result.contains(&select) && result.len() < MAX_FACTS =>
            {
                result.push(select)
            }
            Frame::Done { done: true } => done = true,
            _ => return None,
        }
    }
    done.then_some(result)
}

/// Validate complete frames in order before the terminal response is available.
#[derive(Default)]
pub struct AnswerStream {
    pending: String,
    bytes: usize,
    done: bool,
    invalid: bool,
    selections: Vec<usize>,
}

impl AnswerStream {
    pub fn push(&mut self, delta: &str, mut accept: impl FnMut(usize) -> bool) -> bool {
        if self.invalid {
            return false;
        }
        self.bytes = self.bytes.saturating_add(delta.len());
        if self.bytes > MAX_REPLY_BYTES {
            self.invalid = true;
            return false;
        }
        self.pending.push_str(delta);
        while let Some(end) = self.pending.find('\n') {
            let line = self.pending[..end].trim();
            if !line.is_empty() {
                match parse::<Frame>(line) {
                    Some(Frame::Selection { select })
                        if !self.done
                            && self.selections.len() < MAX_FACTS
                            && !self.selections.contains(&select)
                            && accept(select) =>
                    {
                        self.selections.push(select);
                    }
                    Some(Frame::Done { done: true }) if !self.done => self.done = true,
                    _ => {
                        self.invalid = true;
                        return false;
                    }
                }
            }
            self.pending.drain(..=end);
        }
        true
    }

    pub fn matches(&self, terminal: &[usize]) -> bool {
        !self.invalid
            && if self.done {
                terminal == self.selections && self.pending.trim().is_empty()
            } else {
                terminal.starts_with(&self.selections)
            }
    }
}

fn redact(text: &str, private: &[String]) -> String {
    let mut text = text.to_owned();
    for value in private {
        if !value.is_empty() {
            text = text.replace(value, "[private]");
        }
    }
    // Raw URLs, paths and email-like tokens can appear in saved prose.
    text.split_whitespace()
        .map(|word| {
            if word.contains('@') || word.contains("://") || word.starts_with('/') {
                "[private]"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn source_packet(fact: &Fact, private: &[String]) -> String {
    encode(
        &fact
            .citations
            .iter()
            .take(3)
            .map(|cite| {
                serde_json::json!({"field": cite.field, "frame_ms": cite.frame_ms,
                "excerpt": redact(&cite.quote, private).chars().take(512).collect::<String>() })
            })
            .collect::<Vec<_>>(),
    )
}

pub fn packet(
    facts: &[Fact],
    private: &[String],
    eligible: impl Fn(usize) -> bool,
) -> (String, Vec<usize>) {
    let redact = |text: &str| redact(text, private);
    let mut records = Vec::new();
    let mut handles = Vec::new();
    let mut media_handles = std::collections::BTreeMap::new();
    let mut bytes = 0usize;
    for (index, fact) in facts
        .iter()
        .enumerate()
        .filter(|(index, _)| eligible(*index))
        .take(MAX_FACTS)
    {
        let value = redact(&fact.value);
        let support: Vec<_> = fact
            .citations
            .iter()
            .take(3)
            .map(|c| &c.quote)
            .chain(fact.web.iter().take(1).map(|page| &page.quote))
            .map(|quote| redact(quote).chars().take(320).collect::<String>())
            .collect();
        let member = fact
            .required
            .as_ref()
            .and_then(|id| facts.iter().find(|f| &f.id == id));
        let membership = member.map(|f| serde_json::json!({"predicate":f.predicate,"value":redact(&f.value),
            "tentative":f.provisional,"evidence":f.citations.iter().take(2)
                .map(|c|redact(&c.quote).chars().take(320).collect::<String>()).collect::<Vec<_>>() }));
        let next_handle = media_handles.len();
        let item = *media_handles
            .entry(fact.subject_media.as_ref().unwrap_or(&fact.owner))
            .or_insert(next_handle);
        let record = serde_json::json!({"handle":handles.len(),"item":item,"predicate":fact.predicate,"value":value,
            "tentative":fact.provisional,"membership":membership,"conflicting":fact.conflicting,"source":fact.origin,"evidence":support});
        bytes += record.to_string().len();
        if bytes > 12 * 1024 {
            break;
        }
        handles.push(index);
        records.push(record);
    }
    (encode(&records), handles)
}

/// Catch unambiguous operation and media-kind cues that a planner omitted.
/// Other languages and complex intent still use the model and corpus qualification.
pub fn explicit_cues_match(question: &str, plan: &Plan) -> bool {
    let split = |text: &str| -> Vec<String> {
        text.split(|ch: char| !ch.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let words = split(question);
    let has = |word: &str| words.iter().any(|w| w == word);
    let exact_count = words.windows(2).any(|w| w == ["how", "many"]);
    if exact_count && plan.operation != Operation::Count {
        return false;
    }
    let photos = has("photo") || has("photos");
    let videos = has("video") || has("videos");
    if plan.operation.exact() {
        if photos != videos {
            let expected = if photos { "photo" } else { "video" };
            if plan.media_kind.as_deref() != Some(expected) {
                return false;
            }
        } else if photos && plan.media_kind.is_some() {
            return false;
        }
    }
    // Where a photo was taken is never answered with where a shown thing is.
    let phrase = format!(" {} ", words.join(" "));
    if plan.claims.iter().any(|filter| {
        let place = split(&filter.value).join(" ");
        filter.predicate == "located_in"
            && ["in", "at", "near"]
                .iter()
                .any(|at| phrase.contains(&format!(" taken {at} {place} ")))
    }) {
        return false;
    }
    if has("earliest") && plan.operation != Operation::Earliest {
        return false;
    }
    if has("latest") && plan.operation != Operation::Latest {
        return false;
    }
    if plan.operation.exact() {
        if [
            "except",
            "excluding",
            "without",
            "not",
            "neither",
            "nor",
            "or",
            "only",
            "both",
        ]
        .into_iter()
        .any(has)
            || words.windows(2).any(|w| {
                matches!(
                    (w[0].as_str(), w[1].as_str()),
                    ("at", "least" | "most") | ("more" | "fewer" | "less", "than")
                )
            })
            || [
                "confirmed",
                "tentative",
                "provisional",
                "rejected",
                "historical",
            ]
            .into_iter()
            .any(has)
        {
            return false;
        }
        let has_subject = words.windows(2).any(|w| {
            matches!(
                w[0].as_str(),
                "photo" | "photos" | "video" | "videos" | "items"
            ) && matches!(
                w[1].as_str(),
                "of" | "with" | "showing" | "depicting" | "about" | "containing"
            )
        });
        if has_subject && plan.claims.is_empty() && plan.text.is_none() && plan.place.is_none() {
            return false;
        }
        let date_cue = ["yesterday", "today", "since", "before", "after", "between"]
            .into_iter()
            .any(has)
            || words
                .windows(2)
                .any(|w| w[0] == "last" && matches!(w[1].as_str(), "year" | "month" | "week"))
            || words.iter().any(|w| {
                w.len() == 4
                    && w.parse::<u32>()
                        .is_ok_and(|year| (1800..=2200).contains(&year))
            });
        if date_cue && plan.from_date.is_none() && plan.until_date.is_none() {
            return false;
        }
        if has("between") && (plan.from_date.is_none() || plan.until_date.is_none()) {
            return false;
        }
        if has("before") && plan.until_date.is_none()
            || (has("after") || has("since")) && plan.from_date.is_none()
        {
            return false;
        }
        // A recognizable calendar period must keep its actual boundaries.
        // Merely mentioning the year in either bound can turn a one-year
        // question into an open-ended count, or reverse a before/after query.
        let terms: Vec<_> = question
            .split_whitespace()
            .map(|term| term.trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '-'))
            .collect();
        for pair in terms.windows(2) {
            let cue = pair[0].to_ascii_lowercase();
            let term = pair[1];
            let period = if valid_date(term) {
                next_date(term).map(|end| (term.to_owned(), end))
            } else if term.len() == 4
                && let Ok(year) = term.parse::<u32>()
                && (1800..=2200).contains(&year)
            {
                Some((format!("{year}-01-01"), format!("{}-01-01", year + 1)))
            } else {
                None
            };
            if let Some((start, end)) = period {
                let from = plan.from_date.as_deref();
                let until = plan.until_date.as_deref();
                let matches = match cue.as_str() {
                    "in" | "during" | "on" => from == Some(&start) && until == Some(&end),
                    "since" => from == Some(&start),
                    "after" => from == Some(&end),
                    "before" => until == Some(&start),
                    "through" => until == Some(&end),
                    _ => true,
                };
                if !matches {
                    return false;
                }
            }
        }
        // Explicit ISO dates must survive planning. An inclusive end may
        // legitimately be normalized to the following calendar day.
        for term in question.split(|ch: char| !ch.is_ascii_digit() && ch != '-') {
            if valid_date(term) {
                let bounds = [plan.from_date.as_deref(), plan.until_date.as_deref()];
                if !bounds
                    .into_iter()
                    .flatten()
                    .any(|bound| bound == term || next_date(term).as_deref() == Some(bound))
                {
                    return false;
                }
            }
        }
        for word in &words {
            if word.len() == 4
                && let Ok(year) = word.parse::<u32>()
                && (1800..=2200).contains(&year)
            {
                let following = (year + 1).to_string();
                if ![plan.from_date.as_deref(), plan.until_date.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|bound| bound.starts_with(word) || bound.starts_with(&following))
                {
                    return false;
                }
            }
        }
    }
    true
}

fn next_date(date: &str) -> Option<String> {
    let (year, rest) = date.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let (mut year, mut month, day) = (
        year.parse::<u32>().ok()?,
        month.parse::<u32>().ok()?,
        day.parse::<u32>().ok()?,
    );
    let next = format!("{year:04}-{month:02}-{:02}", day + 1);
    if valid_date(&next) {
        return Some(next);
    }
    month += 1;
    if month > 12 {
        month = 1;
        year += 1;
    }
    Some(format!("{year:04}-{month:02}-01"))
}

/// Structured planning on profiles with qualified JSON Schema support.
pub fn plan_schema() -> serde_json::Value {
    use serde_json::json;
    json!({
        "type":"object","additionalProperties":false,"required":["operation"],
        "properties":{
            "operation":{"type":"string","enum":["list","count","earliest","latest","describe","similar","clarify","unsupported"],
                "description":"Choose count for how many and describe for a requested fact, saved description or event location."},
            "account":{"type":"string","description":"Set only for an explicitly named account. The app already knows the selected account."},
            "media_kind":{"type":"string","enum":["photo","video"],"description":"Include when the question specifies photos or videos."},
            "from_date":{"type":"string"},
            "until_date":{"type":"string"},
            "place":{"type":"string"},
            "claims":{"type":"array","items":{"type":"object","additionalProperties":false,
                "required":["predicate","kind","value"],"properties":{
                    "predicate":{"type":"string"},"kind":{"type":"string"},"value":{"type":"string"}}}},
            "text":{"type":"object","additionalProperties":false,"required":["field","term"],"properties":{
                "field":{"type":"string","enum":["title","description","caption","any_text"]},"term":{"type":"string"}}},
            "use_anchor":{"type":"boolean"},
            "answer_predicate":{"type":"string","description":"For describe, a supported fact to return, such as description or took_place_at."},
            "unresolved":{"type":"array","items":{"type":"string"},
                "description":"Only clauses the app cannot represent. A literal subject term and the selected account are resolvable."}
        }
    })
}
