//! Validate model claims against immutable, revision-bound source text.

use crate::import::Digest;
use serde_json::{Value, json};
use std::collections::HashSet;

pub mod web;

pub const MAX_REPLY_BYTES: usize = 48 * 1024;
pub const MAX_CLAIMS: usize = 24;
pub const MAX_EVIDENCE: usize = 3;

pub const PREDICATES: &[(&str, &str)] = &[
    ("depicts", "thing"),
    ("depicts", "people"),
    ("shows_activity", "activity"),
    ("taken_during", "event"),
    ("taken_at", "place"),
    ("took_place_at", "place"),
    ("captured_on", "date"),
    ("has_theme", "theme"),
    ("located_in", "place"),
    ("made_by", "thing"),
];
/// The pairs that saved text alone can support. The last two of
/// [`PREDICATES`] need the web or the owner.
pub const EXTRACTED: &[(&str, &str)] = PREDICATES.split_at(8).0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub media: String,
    pub version: String,
    pub field: &'static str,
    pub text: String,
    /// Where `text` starts in its saved version, in UTF-8 bytes. A video
    /// observation is one span of its description.
    pub offset: usize,
}

/// A reply that passed the envelope checks. Repairable claims are left out and
/// described in `mismatches`, so the model can repair them.
#[derive(Debug, PartialEq)]
pub struct Checked {
    pub findings: Vec<Value>,
    pub mismatches: Vec<String>,
    pub repair_rejections: Vec<Rejection>,
}

/// A validation rejection containing only application-authored diagnostic metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejection {
    pub rule: &'static str,
    pub claim: Option<usize>,
    pub citation: Option<usize>,
    /// Application-authored codes and counters only.
    pub details: String,
}

impl From<&'static str> for Rejection {
    fn from(rule: &'static str) -> Self {
        Self {
            rule,
            claim: None,
            citation: None,
            details: String::new(),
        }
    }
}

/// `None` rejects the whole reply.
pub fn validated(reply: &str, inputs: &[Evidence]) -> Option<Checked> {
    validate(reply, inputs).ok()
}

pub fn validate(reply: &str, inputs: &[Evidence]) -> Result<Checked, Rejection> {
    validate_with(reply, inputs, false)
}

/// With `web`, the reply may also list lookups. See [`web::lookups_in`].
pub fn validate_with(reply: &str, inputs: &[Evidence], web: bool) -> Result<Checked, Rejection> {
    let rejected = Rejection::from;
    if reply.is_empty() {
        return Err(rejected("empty_reply"));
    }
    if reply.len() > MAX_REPLY_BYTES {
        return Err(Rejection {
            details: format!("reply_bytes={} limit={MAX_REPLY_BYTES}", reply.len()),
            ..rejected("reply_too_large")
        });
    }
    let value: Value = serde_json::from_str(reply).map_err(|error| Rejection {
        details: format!(
            "json_category={:?} json_line={} json_column={}",
            error.classify(),
            error.line(),
            error.column()
        ),
        ..rejected("invalid_json")
    })?;
    let lookups: &[&str] = if web { &["lookups"] } else { &[] };
    keys(&value, &["claims"], lookups, "reply_keys")?;
    let claims = value["claims"]
        .as_array()
        .ok_or_else(|| wrong_type("claims_type", "claims", &value["claims"]))?;
    if claims.len() > MAX_CLAIMS {
        return Err(Rejection {
            details: format!("claims={} limit={MAX_CLAIMS}", claims.len()),
            ..rejected("too_many_claims")
        });
    }
    let primary = &inputs
        .first()
        .ok_or_else(|| rejected("missing_inputs"))?
        .media;
    let mut distinct = HashSet::new();
    let mut findings = Vec::new();
    let mut finding_indices = Vec::new();
    let mut mismatches = Vec::new();
    let mut repair_rejections = Vec::new();
    for (number, claim) in claims.iter().enumerate() {
        let label = |problem: String| {
            format!(
                "claim {number} ({} \"{}\"): {problem}",
                claim["predicate"].as_str().unwrap_or_default(),
                claim["value"].as_str().unwrap_or_default()
            )
        };
        let result = finding(claim, inputs, primary).map_err(|mut rejection| {
            rejection.claim = Some(number);
            rejection
                .details
                .push_str(&format!(" claims={}", claims.len()));
            rejection
                .details
                .push_str(&claim_diagnostics(claim, inputs, rejection.citation));
            rejection
        });
        let result = match result {
            Ok(result) => result,
            Err(rejection) => {
                let problem = match rejection.rule {
                    "unsupported_predicate_type" => {
                        "choose an allowed predicate and type pair or drop the claim"
                    }
                    "capture_date_input_mismatch" => {
                        "captured_on must cite the primary capture_date field; all other claims must cite non-date evidence. Drop the date claim if no capture_date is supplied"
                    }
                    "missing_primary_citation" => {
                        "cite at least one primary-item input that supports the value, or drop the claim"
                    }
                    "missing_event_subject" | "subject_type" | "invalid_event_subject" => {
                        "supply a subject string equal to an evidenced taken_during claim, use taken_at for a supported item location, or drop the claim"
                    }
                    "unexpected_subject" => "omit subject for predicates other than took_place_at",
                    _ => return Err(rejection),
                };
                mismatches.push(label(problem.into()));
                repair_rejections.push(rejection);
                continue;
            }
        };
        match result {
            Ok((identity, finding)) => {
                if distinct.insert(identity) {
                    findings.push(finding);
                    finding_indices.push(number);
                }
            }
            Err(problem) => mismatches.push(label(problem)),
        }
    }
    let events = |subject: &str, list: &[Value]| {
        list.iter()
            .filter(|other| other["predicate"] == "taken_during" && other["value"] == subject)
            .count()
    };
    let mut kept = Vec::with_capacity(findings.len());
    for (finding, &number) in findings.iter().zip(&finding_indices) {
        if let Some(subject) = finding["subject"].as_str()
            && events(subject, &findings) != 1
        {
            let matching_events = events(subject, claims);
            let verified_events = events(subject, &findings);
            let value = finding["value"].as_str().unwrap_or_default();
            let (rule, problem) = if matching_events == 0 {
                (
                    "missing_event_claim",
                    "supply a matching, evidenced taken_during claim or drop this place link",
                )
            } else if verified_events > 1 {
                (
                    "ambiguous_event_claim",
                    "supply an unambiguous matching, evidenced taken_during claim or drop this place link",
                )
            } else {
                (
                    "rejected_event_claim",
                    "repair the rejected taken_during claim or drop this place link",
                )
            };
            mismatches.push(format!(
                "claim {number} (took_place_at \"{value}\"): {problem}; subject is \"{subject}\""
            ));
            repair_rejections.push(Rejection {
                claim: Some(number),
                details: format!(
                    "matching_events_in_reply={matching_events} verified_events={verified_events}{}",
                    claim_diagnostics(&claims[number], inputs, None)
                ),
                ..rejected(rule)
            });
            continue;
        }
        kept.push(finding.clone());
    }
    Ok(Checked {
        findings: kept,
        mismatches,
        repair_rejections,
    })
}

/// An outer error identifies a validation rule. An inner error describes a text mismatch.
pub(crate) fn finding(
    claim: &Value,
    inputs: &[Evidence],
    primary: &str,
) -> Result<Result<(String, Value), String>, Rejection> {
    keys(
        claim,
        &["predicate", "type", "value", "evidence"],
        &["subject", "identity_context"],
        "claim_keys",
    )?;
    let predicate = claim["predicate"].as_str().ok_or("predicate_type")?;
    let kind = claim["type"].as_str().ok_or("claim_type")?;
    let value = claim["value"].as_str().ok_or("claim_value_type")?;
    if !EXTRACTED.contains(&(predicate, kind)) {
        return Err("unsupported_predicate_type".into());
    }
    if value.is_empty() || value.trim() != value || value.chars().any(char::is_control) {
        return Err(Rejection {
            details: format!(
                "value_empty={} value_trimmed={} value_has_control={}",
                value.is_empty(),
                value.trim() != value,
                value.chars().any(char::is_control)
            ),
            .."invalid_claim_value".into()
        });
    }
    if value.len() > 120 {
        return Err("claim_value_too_long".into());
    }
    let generic_people = kind == "people" && value == "people";
    let identity_context = if kind == "people" && !generic_people {
        claim["identity_context"].as_str().filter(|context| {
            !context.is_empty()
                && context.trim() == *context
                && context.len() <= 120
                && !context.chars().any(char::is_control)
                && context.to_lowercase() != value.to_lowercase()
        })
    } else {
        None
    };
    let subject = match (predicate, claim.get("subject")) {
        ("took_place_at", Some(subject)) => Some(subject.as_str().ok_or("subject_type")?),
        ("took_place_at", None) => return Err("missing_event_subject".into()),
        (_, Some(_)) => return Err("unexpected_subject".into()),
        (_, None) => None,
    };
    if subject.is_some_and(|subject| {
        subject.is_empty()
            || subject.trim() != subject
            || subject.len() > 120
            || subject.chars().any(char::is_control)
    }) {
        return Err("invalid_event_subject".into());
    }
    let cites = claim["evidence"].as_array().ok_or("evidence_type")?;
    if cites.is_empty() || cites.len() > MAX_EVIDENCE {
        return Err("evidence_count".into());
    }
    let mut evidence = Vec::new();
    let mut primary_support = Vec::new();
    let mut cites_primary = false;
    let mut corroborated = false;
    let mut identity_media = Vec::new();
    let mut mismatch = None;
    for (index, cite) in cites.iter().enumerate() {
        let rejected = |rule| Rejection {
            citation: Some(index),
            ..Rejection::from(rule)
        };
        keys(
            cite,
            &["input", "quote"],
            &["start", "value_prefix"],
            "citation_keys",
        )
        .map_err(|mut rejection| {
            rejection.citation = Some(index);
            rejection
        })?;
        let number = cite["input"]
            .as_u64()
            .ok_or_else(|| rejected("citation_input_type"))?;
        let input = inputs
            .get(usize::try_from(number).map_err(|_| rejected("unknown_input"))?)
            .ok_or_else(|| rejected("unknown_input"))?;
        let quote = cite["quote"]
            .as_str()
            .ok_or_else(|| rejected("quote_type"))?;
        if quote.trim().is_empty() {
            return Err(rejected("empty_quote"));
        }
        if quote.len() > 400 {
            return Err(rejected("quote_too_long"));
        }
        // Candidates and a video's title are context only.
        if matches!(input.field, "candidate" | "video_title") {
            return Err(rejected("context_only_input"));
        }
        if (kind == "date") != (input.field == "capture_date") {
            return Err(rejected("capture_date_input_mismatch"));
        }
        // Dates and generic people use the entire quote as their value span.
        let value_prefix = if kind == "date" || generic_people {
            None
        } else {
            match cite.get("value_prefix") {
                Some(prefix) => Some(
                    prefix
                        .as_str()
                        .ok_or_else(|| rejected("value_prefix_type"))?,
                ),
                None => None,
            }
        };
        cites_primary |= input.media == primary;
        let supplied_start = if let Some(start) = cite.get("start") {
            if !start.is_number() {
                return Err(rejected("citation_start_type"));
            }
            // A number that is not a representable unsigned integer cannot select a span.
            // Resolve it in the same way as any other incorrect numeric offset.
            start.as_u64().and_then(|start| usize::try_from(start).ok())
        } else {
            None
        };
        let start = if let Some(start) = supplied_start.filter(|&start| {
            input
                .text
                .get(start..)
                .is_some_and(|tail| tail.starts_with(quote))
        }) {
            start
        } else {
            let Some(start) = input.text.find(quote) else {
                mismatch.get_or_insert_with(|| {
                    format!("quote \"{quote}\" is not copied word for word from input {number}")
                });
                continue;
            };
            // Advance a single code point so overlapping quotes are ambiguous too.
            if input.text[start
                + quote
                    .chars()
                    .next()
                    .ok_or_else(|| rejected("empty_quote"))?
                    .len_utf8()..]
                .contains(quote)
            {
                mismatch.get_or_insert_with(|| {
                    format!(
                        "quote \"{quote}\" occurs more than once in input {number}; copy more context or specify its UTF-8 byte start"
                    )
                });
                continue;
            }
            start
        };
        // Both paths above locate an exact quote within the source text.
        let end = start + quote.len();
        if kind == "people"
            && matches!(input.field, "observation" | crate::review::OBSERVATION)
            && denies_people(&input.text, start, end)
        {
            mismatch.get_or_insert_with(|| {
                format!("input {number} explicitly says people are absent in the cited passage; use a passage describing a visible person or drop the claim")
            });
            continue;
        }
        let mut spans = if kind == "date" {
            if quote != input.text || value != input.text {
                mismatch
                    .get_or_insert_with(|| format!("use the full capture date \"{}\"", input.text));
                continue;
            }
            vec![(0, quote.len())]
        } else if generic_people {
            vec![(0, quote.len())]
        } else if let Some(prefix) = value_prefix {
            // The supplied text selects one literal occurrence without a script-specific
            // word break or a model-generated byte offset.
            if quote
                .strip_prefix(prefix)
                .is_none_or(|rest| !rest.starts_with(value))
            {
                mismatch.get_or_insert_with(|| {
                    format!(
                        "the value does not immediately follow value_prefix in quote \"{quote}\""
                    )
                });
                continue;
            }
            let value_end = prefix.len() + value.len();
            if !ascii_word_boundaries(&input.text, start + prefix.len(), start + value_end) {
                mismatch.get_or_insert_with(|| {
                    format!("the value is part of a longer word in input {number}")
                });
                continue;
            }
            if let Some(subject) = subject {
                // A localized event–place citation needs a distinct mention of the event.
                // Anchor its slot to the span containing both mentions.
                prefix
                    .match_indices(subject)
                    .filter(|(from, _)| {
                        ascii_word_boundaries(
                            &input.text,
                            start + from,
                            start + from + subject.len(),
                        ) && prefix[from + subject.len()..].contains(char::is_alphabetic)
                    })
                    .map(|(from, _)| (from, value_end))
                    .chain(
                        quote[value_end..]
                            .match_indices(subject)
                            .filter(|(from, _)| {
                                let subject_start = start + value_end + from;
                                ascii_word_boundaries(
                                    &input.text,
                                    subject_start,
                                    subject_start + subject.len(),
                                ) && quote[value_end..value_end + from]
                                    .contains(char::is_alphabetic)
                            })
                            .map(|(from, _)| (prefix.len(), value_end + from + subject.len())),
                    )
                    .collect()
            } else {
                vec![(prefix.len(), value_end)]
            }
        } else if let Some(subject) = subject {
            [" at ", " in ", " took place at "]
                .into_iter()
                .flat_map(|join| occurrences(quote, &format!("{subject}{join}{value}")))
                .collect()
        } else {
            occurrences(quote, value)
        };
        if kind != "date" && !generic_people {
            spans
                .retain(|&(from, to)| ascii_word_boundaries(&input.text, start + from, start + to));
        }
        if spans.is_empty() {
            mismatch.get_or_insert_with(|| match subject {
                Some(subject) if value_prefix.is_some() => {
                    format!("quote \"{quote}\" does not link the event \"{subject}\" to the place with explicit wording")
                }
                Some(subject) => format!(
                    "quote \"{quote}\" does not contain \"{subject} at {value}\" or \"{subject} in {value}\""
                ),
                None => format!("the value is not in quote \"{quote}\""),
            });
            continue;
        }
        if let Some(context) = identity_context {
            // Each quote must contain the identifying detail separately from the claimed value.
            if !quote.match_indices(context).any(|(from, _)| {
                let to = from + context.len();
                ascii_word_boundaries(&input.text, start + from, start + to)
                    && spans.iter().all(|&(start, end)| to <= start || from >= end)
            }) {
                mismatch.get_or_insert_with(|| {
                    format!("cite a passage in input {number} with the identifying value and a separate identity_context")
                });
                continue;
            }
            identity_media.push(input.media.as_str());
        }
        if input.media == primary {
            primary_support.extend(spans.into_iter().map(|(from, to)| {
                (
                    input.field,
                    input.offset + start + from,
                    input.offset + start + to,
                )
            }));
        } else {
            corroborated = true;
        }
        let citation = json!({"media": input.media, "version": input.version,
            "field": input.field, "start": input.offset + start, "end": input.offset + end, "quote": quote});
        if !evidence.contains(&citation) {
            evidence.push(citation);
        }
    }
    if !cites_primary {
        if kind == "people" && !generic_people {
            return Ok(Err(
                "a person identity needs a primary photo citation".into()
            ));
        }
        return Err("missing_primary_citation".into());
    }
    if let Some(problem) = mismatch {
        return Ok(Err(problem));
    }
    if kind == "people" && !generic_people && (identity_context.is_none() || !corroborated) {
        return Ok(Err(
            "use generic people or cite the identifying value and a distinguishing identity_context in the primary photo and a nearby photo".into(),
        ));
    }
    primary_support.sort_unstable();
    primary_support.dedup();
    evidence.sort_by_key(Value::to_string);
    identity_media.sort_unstable();
    identity_media.dedup();
    let shared = identity_context.is_some()
        || (corroborated && matches!(kind, "activity" | "thing" | "theme"));
    let slot = if kind == "date" {
        json!([predicate, kind])
    } else {
        json!([predicate, kind, subject, primary_support])
    };
    let identity =
        json!([slot, value.to_lowercase(), identity_context, identity_media]).to_string();
    Ok(Ok((
        identity,
        json!({"predicate": predicate, "kind": kind, "value": value,
        "subject": subject, "slot": Digest::of(slot.to_string().as_bytes()).to_string(),
            "shared": shared, "provisional": identity_context.is_some() || matches!(kind, "event" | "place"),
            "identity_context": identity_context, "identity_media": identity_media, "evidence": evidence}),
    )))
}

pub(crate) const SENTENCE_END: [char; 6] = ['.', '!', '?', ';', '\n', '\r'];

// Frame Describe produces English prose. Check the surrounding sentence so
// trimming a negation from the quote cannot turn it into positive evidence.
fn denies_people(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start]
        .rsplit(SENTENCE_END)
        .next()
        .unwrap_or_default();
    let after = if text[..end].ends_with(SENTENCE_END) {
        ""
    } else {
        text[end..].split(SENTENCE_END).next().unwrap_or_default()
    };
    let passage = format!("{before}{}{after}", &text[start..end]);
    let person = |word: &str| matches!(word, "people" | "person" | "humans");
    passage.split(SENTENCE_END).any(|sentence| {
        let sentence = sentence.to_ascii_lowercase();
        let words: Vec<_> = sentence
            .split_whitespace()
            .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
            .collect();
        let absence = |word: &str| matches!(word, "no" | "without");
        let presence = |word: &str| matches!(word, "visible" | "present" | "shown" | "seen");
        // "No text, animals, or people" denies each noun before the "or" and the
        // one it introduces. Later words belong to another phrase, as in "No cars
        // or trucks, only two people".
        let denied_list = |(start, _): (usize, &&str)| {
            let list: Vec<&str> = words[start + 1..]
                .iter()
                .copied()
                .take_while(|word| {
                    !matches!(
                        *word,
                        "a" | "an" | "the" | "and" | "but" | "is" | "are" | "with" | "while"
                    )
                })
                .collect();
            let or = |word: &str| matches!(word, "or" | "nor");
            list.iter()
                .position(|word| or(word))
                .is_some_and(|first| list[..first].iter().any(|word| person(word)))
                || list.windows(2).any(|w| or(w[0]) && person(w[1]))
                || list.windows(3).any(|w| {
                    or(w[0]) && matches!(w[1], "any" | "other" | "visible") && person(w[2])
                })
        };
        words
            .iter()
            .enumerate()
            .filter(|(_, word)| absence(word))
            .any(denied_list)
            || words.windows(2).any(|w| absence(w[0]) && person(w[1]))
            || words.windows(3).any(|w| {
                (absence(w[0]) && matches!(w[1], "visible" | "any") && person(w[2]))
                    || (person(w[0]) && matches!(w[1], "are" | "is") && w[2] == "absent")
                    || (person(w[0])
                        && matches!(w[1], "aren't" | "aren’t" | "isn't" | "isn’t")
                        && presence(w[2]))
                    || (w[0] == "nobody" && w[1] == "is" && presence(w[2]))
                    || (absence(w[0])
                        && w[1] == "human"
                        && matches!(w[2], "figure" | "figures" | "subjects"))
            })
            || words.windows(4).any(|w| {
                (person(w[0]) && matches!(w[1], "are" | "is") && w[2] == "not" && presence(w[3]))
                    || (w[..3] == ["no", "one", "is"] && presence(w[3]))
            })
    })
}

// A quote or value_prefix can select part of a word. Verify ASCII word edges
// in the original text while allowing localized prefixes in other scripts.
fn ascii_word_boundaries(text: &str, start: usize, end: usize) -> bool {
    let is_word = |index: usize| {
        text.as_bytes()
            .get(index)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    };
    !(is_word(start) && start.checked_sub(1).is_some_and(is_word)
        || is_word(end - 1) && is_word(end))
}

// Compare case-insensitively without moving offsets into a lowercased copy.
pub(crate) fn occurrences(quote: &str, value: &str) -> Vec<(usize, usize)> {
    occurrences_by(quote, value, str::to_lowercase)
}

/// `fold` keeps the number of characters, apart from changes of case.
fn occurrences_by(quote: &str, value: &str, fold: fn(&str) -> String) -> Vec<(usize, usize)> {
    let folded = fold(value);
    let characters = value.chars().count();
    quote
        .char_indices()
        .filter_map(|(start, first)| {
            if same_word(quote[..start].chars().next_back(), Some(first)) {
                return None;
            }
            let end = quote[start..]
                .char_indices()
                .nth(characters)
                .map_or(quote.len(), |(len, _)| start + len);
            let last = quote[..end].chars().next_back()?;
            let tail = &quote[end..];
            ((!same_word(Some(last), tail.chars().next()) || korean_particle(last, tail))
                && fold(&quote[start..end]) == folded)
                .then_some((start, end))
        })
        .collect()
}

fn korean_particle(last: char, tail: &str) -> bool {
    if !('가'..='힣').contains(&last) {
        return false;
    }
    // Each precomposed Hangul syllable has one of 28 final-consonant values.
    let final_consonant = (last as u32 - '가' as u32) % 28;
    let suffix = tail.split(|c: char| !c.is_alphanumeric()).next();
    match suffix {
        Some("가" | "는" | "를" | "와") => final_consonant == 0,
        Some("이" | "은" | "을" | "과") => final_consonant != 0,
        Some("로") => matches!(final_consonant, 0 | 8), // No final consonant or ㄹ.
        Some("으로") => !matches!(final_consonant, 0 | 8),
        Some(
            "에" | "에서" | "에는" | "에서는" | "에게" | "께" | "의" | "도" | "만" | "부터"
            | "까지",
        ) => true,
        _ => false,
    }
}

fn same_word(left: Option<char>, right: Option<char>) -> bool {
    // Han and kana commonly appear without spaces. Allow literal matches in
    // those runs while retaining the boundary check within alphabetic words.
    let word_char = |c: char| {
        c.is_alphanumeric()
            && !matches!(c, '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}'
                | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
                | '\u{ff66}'..='\u{ff9f}' | '\u{20000}'..='\u{2ee5f}' | '\u{30000}'..='\u{3347f}')
    };
    left.is_some_and(word_char) && right.is_some_and(word_char)
}

fn json_type(value: Option<&Value>) -> &'static str {
    match value {
        None => "missing",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn wrong_type(rule: &'static str, field: &str, value: &Value) -> Rejection {
    Rejection {
        details: format!("field={field} actual_type={}", json_type(Some(value))),
        ..rule.into()
    }
}

fn keys(
    value: &Value,
    required: &[&'static str],
    optional: &[&str],
    rule: &'static str,
) -> Result<(), Rejection> {
    let map = value
        .as_object()
        .ok_or_else(|| wrong_type(rule, "object", value))?;
    let missing: Vec<_> = required
        .iter()
        .copied()
        .filter(|key| !map.contains_key(*key))
        .collect();
    let unexpected = map
        .keys()
        .filter(|key| !required.contains(&key.as_str()) && !optional.contains(&key.as_str()))
        .count();
    if !missing.is_empty() || unexpected > 0 {
        return Err(Rejection {
            details: format!(
                "missing_keys={} unexpected_keys={unexpected}",
                if missing.is_empty() {
                    "none".into()
                } else {
                    missing.join(",")
                }
            ),
            ..rule.into()
        });
    }
    Ok(())
}

/// Only controlled vocabulary, JSON types, lengths and relative input indices
/// are included. Unknown keys and model-generated strings are never formatted.
fn claim_diagnostics(claim: &Value, inputs: &[Evidence], citation: Option<usize>) -> String {
    let predicate = PREDICATES
        .iter()
        .map(|(predicate, _)| *predicate)
        .find(|predicate| claim["predicate"].as_str() == Some(*predicate))
        .unwrap_or("unrecognized");
    let kind = PREDICATES
        .iter()
        .map(|(_, kind)| *kind)
        .find(|kind| claim["type"].as_str() == Some(*kind))
        .unwrap_or("unrecognized");
    let mut details = format!(
        " predicate={predicate} predicate_type={} kind={kind} kind_type={} value_type={} value_bytes={} value_limit=120 evidence_type={} evidence_count={} evidence_limit={MAX_EVIDENCE} subject_type={} subject_bytes={} identity_context_type={} identity_context_bytes={}",
        json_type(claim.get("predicate")),
        json_type(claim.get("type")),
        json_type(claim.get("value")),
        claim["value"].as_str().map_or(0, str::len),
        json_type(claim.get("evidence")),
        claim["evidence"].as_array().map_or(0, Vec::len),
        json_type(claim.get("subject")),
        claim["subject"].as_str().map_or(0, str::len),
        json_type(claim.get("identity_context")),
        claim["identity_context"].as_str().map_or(0, str::len)
    );
    if citation.is_none()
        && let Some(cites) = claim["evidence"].as_array()
    {
        let primary_count = cites
            .iter()
            .filter(|cite| {
                cite["input"]
                    .as_u64()
                    .and_then(|index| usize::try_from(index).ok())
                    .and_then(|index| inputs.get(index))
                    .is_some_and(|input| {
                        inputs
                            .first()
                            .is_some_and(|primary| primary.media == input.media)
                    })
            })
            .count();
        details.push_str(&format!(" primary_citations={primary_count}"));
    }
    if let Some(cite) = citation.and_then(|index| claim["evidence"].get(index)) {
        details.push_str(&format!(
            " input_type={} quote_type={} quote_bytes={} quote_limit=400 start_type={} value_prefix_type={} value_prefix_bytes={}",
            json_type(cite.get("input")),
            json_type(cite.get("quote")),
            cite["quote"].as_str().map_or(0, str::len),
            json_type(cite.get("start")),
            json_type(cite.get("value_prefix")),
            cite["value_prefix"].as_str().map_or(0, str::len),
        ));
        if let Some(number) = cite["input"].as_u64() {
            details.push_str(&format!(" input={number}"));
            if let Some(input) = usize::try_from(number)
                .ok()
                .and_then(|index| inputs.get(index))
            {
                details.push_str(&format!(
                    " input_field={} input_bytes={} input_primary={}",
                    input.field,
                    input.text.len(),
                    inputs
                        .first()
                        .is_some_and(|primary| primary.media == input.media)
                ));
            }
        }
        if let Some(start) = cite["start"].as_u64() {
            details.push_str(&format!(" start={start}"));
        }
    }
    details
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> Evidence {
        Evidence {
            media: "fixture".into(),
            version: "text-1".into(),
            field: "description",
            text: text.into(),
            offset: 0,
        }
    }

    #[test]
    fn resolves_video_observations_to_their_description_spans() {
        let description = "A red kayak.\n\nA red kayak.";
        let observation = |offset: usize| Evidence {
            field: "observation",
            offset,
            ..field("A red kayak.")
        };
        let mut title = field("Kayak day");
        title.field = "video_title";
        let fields = [observation(0), observation(14), title];
        let cite = |input: u64, quote: &str| {
            json!({"claims": [{"predicate": "depicts", "type": "thing", "value": "kayak",
                "evidence": [{"input": input, "quote": quote}]}]})
            .to_string()
        };
        // The same wording in a later frame resolves to that frame's span.
        let checked = validated(&cite(1, "red kayak"), &fields).unwrap();
        let evidence = &checked.findings[0]["evidence"][0];
        assert_eq!(
            (&evidence["start"], &evidence["end"]),
            (&json!(16), &json!(25))
        );
        assert_eq!(&description[16..25], "red kayak");
        // The same value at the same relative position in different frames
        // must keep each occurrence's own evidence slot.
        let mut claims = serde_json::from_str::<Value>(&cite(0, "red kayak")).unwrap();
        claims["claims"].as_array_mut().unwrap().push(
            serde_json::from_str::<Value>(&cite(1, "red kayak")).unwrap()["claims"][0].clone(),
        );
        let checked = validated(&claims.to_string(), &fields).unwrap();
        assert_eq!(checked.findings.len(), 2);
        assert_ne!(checked.findings[0]["slot"], checked.findings[1]["slot"]);
        // A quote cannot cross into the next observation.
        let crossing = validated(&cite(0, "kayak.\n\nA red"), &fields).unwrap();
        assert!(crossing.findings.is_empty() && crossing.mismatches.len() == 1);
        // The title is context, never evidence.
        assert!(validated(&cite(2, "Kayak"), &fields).is_none());

        // A multibyte quote in a later observation keeps UTF-8 byte offsets.
        let korean = "물가의 카약.";
        let later = Evidence {
            field: "observation",
            offset: 14,
            ..field(korean)
        };
        let reply = json!({"claims": [{"predicate": "depicts", "type": "thing", "value": "카약",
            "evidence": [{"input": 0, "quote": "카약"}]}]})
        .to_string();
        let checked = validated(&reply, &[later]).unwrap();
        let evidence = &checked.findings[0]["evidence"][0];
        let start = 14 + korean.find("카약").unwrap();
        assert_eq!(
            (&evidence["start"], &evidence["end"]),
            (&json!(start), &json!(start + "카약".len()))
        );
    }

    #[test]
    fn negative_video_observations_do_not_support_people() {
        for (text, quote, expected) in [
            (
                "A white box. No people are visible.",
                "No people are visible",
                false,
            ),
            (
                "A white box. No people are visible.",
                "people are visible",
                false,
            ),
            ("People are not visible behind the box.", "People", false),
            ("People aren’t visible behind the box.", "People", false),
            (
                "No one is visible behind the box.",
                "No one is visible",
                false,
            ),
            ("No human figures appear.", "human figures appear", false),
            (
                "People are absent from the foreground. A person opens a door.",
                "A person opens a door",
                true,
            ),
            ("A person is not wearing a jacket.", "A person", true),
            (
                "Three people stand by the door.",
                "Three people stand by the door",
                true,
            ),
            (
                "No text or people are visible.",
                "people are visible",
                false,
            ),
            ("No text, people, or animals appear.", "people", false),
            (
                "A box without labels, animals, or people nearby.",
                "people nearby",
                false,
            ),
            (
                "There is no text or logo, but two people stand by the box.",
                "two people stand by the box",
                true,
            ),
            (
                "No text or logo is visible near the person.",
                "the person",
                true,
            ),
            (
                "There are no other objects, people, or text visible in the image.",
                "people, or text visible",
                false,
            ),
            (
                "There are no other objects, people, or textures visible in the frame.",
                "people, or textures visible",
                false,
            ),
            (
                "No cars or trucks, only two people crossing.",
                "two people crossing",
                true,
            ),
            (
                "Without hats or gloves, two people walk by.",
                "two people walk by",
                true,
            ),
            (
                "No text or logos visible near two people.",
                "two people",
                true,
            ),
        ] {
            let input = Evidence {
                field: "observation",
                ..field(text)
            };
            let reply = json!({"claims": [{"predicate": "depicts", "type": "people", "value": "people",
                "evidence": [{"input": 0, "quote": quote}]}]});
            let checked = validated(&reply.to_string(), &[input]).unwrap();
            assert_eq!(checked.findings.len(), usize::from(expected), "{text}");
            assert_eq!(checked.mismatches.len(), usize::from(!expected), "{text}");
        }
    }

    #[test]
    fn accepts_up_to_24_claims() {
        let input = [field(&"kayak ".repeat(25))];
        let claim = |index: usize| {
            json!({"predicate": "depicts", "type": "thing", "value": "kayak",
                "evidence": [{"input": 0, "quote": "kayak", "start": index * 6}]})
        };
        let mut claims: Vec<_> = (0..24).map(claim).collect();
        let reply = json!({"claims": claims}).to_string();
        assert_eq!(validated(&reply, &input).unwrap().findings.len(), 24);
        claims.push(claim(24));
        let rejection = validate(&json!({"claims": claims}).to_string(), &input).unwrap_err();
        assert_eq!(rejection.rule, "too_many_claims");
        assert_eq!(rejection.claim, None);
        assert_eq!(rejection.details, "claims=25 limit=24");
    }

    #[test]
    fn accepts_at_most_48_kib_of_reply() {
        let input = [field("kayak")];
        let mut reply = String::from("{\"claims\":[]}");
        reply.push_str(&" ".repeat(48 * 1024 - reply.len()));
        assert!(validated(&reply, &input).is_some());
        reply.push(' ');
        assert!(validated(&reply, &input).is_none());
    }

    #[test]
    fn validates_byte_spans_and_preserves_occurrences() {
        let input = [field("물가의 kayak beside kayak")];
        let claim = |start: usize| {
            json!({"predicate": "depicts", "type": "thing", "value": "kayak",
            "evidence": [{"input": 0, "quote": "kayak", "start": start}]})
        };
        let reply = json!({"claims": [claim(10), claim(10), claim(23)]});
        let result = validated(&reply.to_string(), &input).unwrap().findings;
        assert_eq!(result.len(), 2);
        assert_eq!(result[0]["evidence"][0]["end"], 15);
        assert_ne!(result[0]["slot"], result[1]["slot"]);
        let moved = validated(&json!({"claims": [claim(1)]}).to_string(), &input).unwrap();
        assert!(moved.findings.is_empty());
        assert_eq!(moved.mismatches.len(), 1);
        let ambiguous = json!({"claims": [{"predicate": "depicts", "type": "thing",
            "value": "kayak", "evidence": [{"input": 0, "quote": "kayak"}]}, claim(23)]});
        let checked = validated(&ambiguous.to_string(), &input).unwrap();
        assert_eq!(checked.findings.len(), 1);
        assert_eq!(checked.mismatches.len(), 1);
        assert!(checked.mismatches[0].contains("occurs more than once"));
        assert!(validated("{\"claims\":[", &input).is_none());
        assert_eq!(
            validated("{\"claims\":[]}", &input),
            Some(Checked {
                findings: vec![],
                mismatches: vec![],
                repair_rejections: vec![],
            })
        );
    }

    #[test]
    fn requires_an_evidenced_event_subject_for_provisional_place_links() {
        let fields = [field("a kayak trip at Lake Blue")];
        let event = json!({"predicate": "taken_during", "type": "event", "value": "kayak trip",
            "evidence": [{"input": 0, "quote": "kayak trip"}]});
        let place = json!({"predicate": "took_place_at", "type": "place", "subject": "kayak trip", "value": "Lake Blue",
            "evidence": [{"input": 0, "quote": "kayak trip at Lake Blue"}]});
        let checked = validate(&json!({"claims": [place]}).to_string(), &fields).unwrap();
        assert!(checked.findings.is_empty());
        assert_eq!(checked.repair_rejections[0].rule, "missing_event_claim");
        let claims = validated(&json!({"claims": [event, place]}).to_string(), &fields)
            .unwrap()
            .findings;
        assert_eq!(claims[1]["subject"], "kayak trip");
        assert_eq!(claims[1]["provisional"], true);
        assert_eq!(claims[1]["shared"], false);
    }

    #[test]
    fn repairs_ambiguous_event_links_but_preserves_distinct_event_occurrences() {
        let fields = [field("A trip at Lake Blue. Another trip at Lake Red.")];
        let event = |quote| {
            json!({"predicate": "taken_during", "type": "event", "value": "trip",
            "evidence": [{"input": 0, "quote": quote}]})
        };
        let place = json!({"predicate": "took_place_at", "type": "place", "subject": "trip", "value": "Lake Blue",
            "evidence": [{"input": 0, "quote": "trip at Lake Blue"}]});
        let first = event("A trip at Lake Blue");
        let second = event("Another trip at Lake Red");
        let checked = validate(
            &json!({"claims": [place, first, second]}).to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.findings.len(), 2);
        assert_ne!(checked.findings[0]["slot"], checked.findings[1]["slot"]);
        assert_eq!(checked.mismatches.len(), 1);
        assert_eq!(checked.repair_rejections[0].rule, "ambiguous_event_claim");
        assert_eq!(checked.repair_rejections[0].claim, Some(0));

        let checked = validate(
            &json!({"claims": [place, first, first]}).to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.findings.len(), 2);
        assert!(checked.mismatches.is_empty());
    }

    #[test]
    fn repairs_missing_or_invalid_event_subjects_without_discarding_independent_claims() {
        let fields = [field("A panda at the zoo. A kayak trip at Lake Blue.")];
        let panda = json!({"predicate": "depicts", "type": "thing", "value": "panda",
            "evidence": [{"input": 0, "quote": "A panda"}]});
        let missing = json!({"predicate": "took_place_at", "type": "place", "value": "zoo",
            "evidence": [{"input": 0, "quote": "at the zoo"}]});
        let mut malformed = missing.clone();
        malformed["subject"] = json!(42);
        let mut empty = missing.clone();
        empty["subject"] = json!("");
        let mut unexpected = panda.clone();
        unexpected["subject"] = json!("kayak trip");
        let checked = validate(
            &json!({"claims": [panda, missing, malformed, unexpected, empty]}).to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.findings.len(), 1);
        assert_eq!(checked.findings[0]["value"], "panda");
        assert_eq!(checked.mismatches.len(), 4);
        assert_eq!(
            checked
                .repair_rejections
                .iter()
                .map(|r| (r.claim, r.rule))
                .collect::<Vec<_>>(),
            [
                (Some(1), "missing_event_subject"),
                (Some(2), "subject_type"),
                (Some(3), "unexpected_subject"),
                (Some(4), "invalid_event_subject"),
            ]
        );
    }

    #[test]
    fn recovers_unique_quote_offsets_and_preserves_repeated_quote_disambiguation() {
        let fields = [field("카약 옆 panda at the zoo. kayak and kayak. boat.")];
        let claim = |value, quote, start: Value| {
            json!({"predicate":"depicts", "type":"thing", "value":value,
            "evidence":[{"input":0,"quote":quote,"start":start}]})
        };
        let checked = validate(
            &json!({"claims":[
                claim("panda", "panda", json!(5)),
                claim("kayak", "kayak", json!(1)),
                claim("kayak", "kayak", json!(fields[0].text.rfind("kayak").unwrap())),
                claim("zoo", "at the zoo", json!(-1)),
                claim("kayak", "kayak", json!(-1)),
                claim("boat", "boat", json!(3.5)),
                claim("kayak", "kayak", json!(3.5)),
                claim("zoo", "at a zoo", json!(1))
            ]})
            .to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.findings.len(), 4);
        assert_eq!(
            checked.findings[0]["evidence"][0]["start"],
            fields[0].text.find("panda").unwrap()
        );
        assert_eq!(
            checked.findings[1]["evidence"][0]["start"],
            fields[0].text.rfind("kayak").unwrap()
        );
        assert_eq!(
            checked.findings[2]["evidence"][0]["start"],
            fields[0].text.find("at the zoo").unwrap()
        );
        assert_eq!(
            checked.findings[3]["evidence"][0]["start"],
            fields[0].text.find("boat").unwrap()
        );
        assert_eq!(checked.mismatches.len(), 4);
        assert!(checked.mismatches[0].contains("occurs more than once"));
        assert!(checked.mismatches[1].contains("occurs more than once"));
        assert!(checked.mismatches[2].contains("occurs more than once"));
        assert!(checked.mismatches[3].contains("not copied word for word"));
    }

    #[test]
    fn leaves_out_mismatched_claims_for_repair() {
        let fields = [field(
            "tea leaf stems beside a kayak trip at Lake Blue; two pedestrians walk",
        )];
        let claim = |predicate, kind, value: &str, quote: &str| {
            json!({"predicate": predicate, "type": kind, "value": value,
                "evidence": [{"input": 0, "quote": quote}]})
        };
        let place = json!({"predicate": "took_place_at", "type": "place", "subject": "kayak trip",
            "value": "Lake Blue", "evidence": [{"input": 0, "quote": "kayak trip at Lake Blue"}]});
        let reply = json!({"claims": [
            claim("depicts", "thing", "tea leaves", "tea leaf stems"),
            claim("depicts", "thing", "kayak", "a red kayak"),
            claim("taken_during", "event", "kayak trip", "the kayak trip"),
            place,
            claim("depicts", "people", "people", "two pedestrians walk"),
            claim("depicts", "thing", "tea leaf", "tea leaf stems"),
        ]});
        let checked = validated(&reply.to_string(), &fields).unwrap();
        let values: Vec<_> = checked
            .findings
            .iter()
            .map(|f| f["value"].as_str().unwrap())
            .collect();
        // Generic people may cite any exact passage; the event's place leaves with its event.
        assert_eq!(values, ["people", "tea leaf"]);
        assert_eq!(checked.mismatches.len(), 4);
        assert!(checked.mismatches[0].contains("\"tea leaves\""));
        assert!(checked.mismatches[0].contains("not in quote"));
        assert!(checked.mismatches[1].contains("not copied word for word"));
        assert!(checked.mismatches[3].starts_with("claim 3 (took_place_at \"Lake Blue\")"));
        assert_eq!(checked.repair_rejections[0].rule, "rejected_event_claim");
    }

    #[test]
    fn repairs_claim_contract_violations_without_losing_verified_claims() {
        let fields = [
            field("A kayak at Lake Blue on 2026-12-18."),
            Evidence {
                field: "capture_date",
                ..field("2026-12-18")
            },
            Evidence {
                media: "nearby-photo".into(),
                field: "nearby_description",
                ..field("A bicycle")
            },
        ];
        let reply = json!({"claims": [
            {"predicate": "depicts", "type": "thing", "value": "bicycle",
                "evidence": [{"input": 2, "quote": "A bicycle"}]},
            {"predicate": "captured_on", "type": "date", "value": "2026-12-18",
                "evidence": [{"input": 0, "quote": "2026-12-18"}]},
            {"predicate": "depicts", "type": "place", "value": "Lake Blue",
                "evidence": [{"input": 0, "quote": "Lake Blue"}]},
            {"predicate": "depicts", "type": "theme", "value": "kayak",
                "evidence": [{"input": 0, "quote": "kayak"}]},
            {"predicate": "depicts", "type": "thing", "value": "kayak",
                "evidence": [{"input": 0, "quote": "A kayak"}]},
            {"predicate": "captured_on", "type": "date", "value": "2026-12-18",
                "evidence": [{"input": 1, "quote": "2026-12-18"}]},
        ]});
        let checked = validate(&reply.to_string(), &fields).unwrap();
        assert_eq!(checked.findings.len(), 2);
        assert_eq!(checked.findings[0]["value"], "kayak");
        assert_eq!(checked.findings[1]["evidence"][0]["field"], "capture_date");
        assert_eq!(checked.mismatches.len(), 4);
        assert!(checked.mismatches[0].contains("primary-item input"));
        assert!(checked.mismatches[1].contains("primary capture_date"));
        assert!(checked.mismatches[2].contains("allowed predicate and type"));
        let rules: Vec<_> = checked
            .repair_rejections
            .iter()
            .map(|r| (r.rule, r.claim, r.citation))
            .collect();
        assert_eq!(
            rules,
            [
                ("missing_primary_citation", Some(0), None),
                ("capture_date_input_mismatch", Some(1), Some(0)),
                ("unsupported_predicate_type", Some(2), None),
                ("unsupported_predicate_type", Some(3), None),
            ]
        );
        let only_invalid = json!({"claims": &reply["claims"].as_array().unwrap()[..4]});
        let checked = validate(&only_invalid.to_string(), &fields).unwrap();
        assert!(checked.findings.is_empty());
        assert_eq!(checked.mismatches.len(), 4);
    }

    #[test]
    fn ignores_extra_value_prefixes_on_people_and_capture_dates() {
        let mut date = field("2026-12-18");
        date.field = "capture_date";
        let fields = [field("Two pedestrians pass a billboard."), date];
        let reply = json!({"claims": [
            {"predicate": "depicts", "type": "people", "value": "people",
                "evidence": [{"input": 0, "quote": "Two pedestrians", "value_prefix": "Two "}]},
            {"predicate": "captured_on", "type": "date", "value": "2026-12-18",
                "evidence": [{"input": 1, "quote": "2026-12-18", "value_prefix": ""}]},
            {"predicate": "depicts", "type": "thing", "value": "billboard",
                "evidence": [{"input": 0, "quote": "a billboard"}]},
        ]});
        let checked = validated(&reply.to_string(), &fields).unwrap();
        assert!(checked.mismatches.is_empty());
        assert_eq!(checked.findings.len(), 3);
        assert_eq!(checked.findings[0]["evidence"][0]["end"], 15);
        assert_eq!(checked.findings[1]["evidence"][0]["end"], 10);

        let mut wrong_date = reply;
        wrong_date["claims"][1]["value"] = json!("2026-12-17");
        let checked = validated(&wrong_date.to_string(), &fields).unwrap();
        assert_eq!(checked.mismatches.len(), 1);
        assert_eq!(checked.findings.len(), 2);
    }

    #[test]
    fn corroborates_person_identity_across_photos() {
        let first = field("Alex Lee wears Harbor Run bib 1274 by the finish line.");
        let mut second = field("The runner with Harbor Run bib 1274 is labeled Alex Lee.");
        second.media = "nearby-photo".into();
        second.field = "nearby_description";
        let claim = |cites| {
            json!({"claims": [
                {"predicate": "depicts", "type": "people", "value": "Alex Lee",
                    "identity_context": "Harbor Run bib 1274", "evidence": cites},
                {"predicate": "depicts", "type": "people", "value": "people",
                    "evidence": [{"input": 0, "quote": "Alex Lee"}]},
            ]})
            .to_string()
        };
        let first_cite = json!({"input": 0, "quote": "Alex Lee wears Harbor Run bib 1274"});
        let both = claim(json!([
            first_cite,
            {"input": 1, "quote": "Harbor Run bib 1274 is labeled Alex Lee"},
        ]));
        let fields = [first, second];
        let checked = validated(&both, &fields).unwrap();
        assert!(checked.mismatches.is_empty());
        assert_eq!(checked.findings[0]["shared"], true);
        assert_eq!(checked.findings[0]["provisional"], true);
        assert_eq!(
            checked.findings[0]["identity_media"],
            json!(["fixture", "nearby-photo"])
        );
        assert_eq!(checked.findings[1]["shared"], false);

        for cites in [
            json!([first_cite]),
            json!([first_cite, {"input": 1, "quote": "Alex Lee"}]),
        ] {
            let checked = validated(&claim(cites), &fields).unwrap();
            assert_eq!(checked.mismatches.len(), 1);
            assert_eq!(checked.findings.len(), 1);
            assert_eq!(checked.findings[0]["value"], "people");
        }
    }

    #[test]
    fn matches_literal_korean_chinese_and_japanese_terms() {
        let fields = [field(
            "물가에서 카약을 탄다. 자전거는 세워져 있다. 카약용 노가 놓여 있다. 一辆自行车停着。赤いカヤックが浮かぶ。照片里有starfish和kayak。",
        )];
        let claim = |value, quote| {
            json!({"predicate": "depicts", "type": "thing", "value": value,
                "evidence": [{"input": 0, "quote": quote}]})
        };
        let checked = validated(
            &json!({"claims": [
                claim("카약", "물가에서 카약을 탄다"),
                claim("자전거", "자전거는 세워져 있다"),
                claim("카약", "카약용 노가 놓여 있다"),
                claim("自行车", "一辆自行车停着"),
                claim("カヤック", "赤いカヤックが浮かぶ"),
                claim("kayak", "照片里有starfish和kayak"),
                claim("fish", "照片里有starfish和kayak"),
                claim("bicycle", "一辆自行车停着"),
            ]})
            .to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.findings.len(), 5);
        assert_eq!(checked.mismatches.len(), 3);
        assert_eq!(occurrences("물가에서 카약을 탄다", "카약"), [(13, 19)]);
        assert_eq!(occurrences("카약에서", "카약"), [(0, 6)]);
        assert!(occurrences("카약를", "카약").is_empty());
        assert_eq!(occurrences("一辆自行车停着", "自行车"), [(6, 15)]);
    }

    #[test]
    fn a_text_mismatch_cannot_hide_an_invalid_citation() {
        let mut candidate = field("kayak");
        candidate.field = "candidate";
        let reply = json!({"claims": [{"predicate": "depicts", "type": "thing", "value": "kayak",
            "evidence": [{"input": 0, "quote": "red kayak"}, {"input": 1, "quote": "kayak"}]}]});
        let rejection = validate(&reply.to_string(), &[field("kayak"), candidate]).unwrap_err();
        assert_eq!(rejection.rule, "context_only_input");
        assert_eq!(rejection.claim, Some(0));
        assert_eq!(rejection.citation, Some(1));
        assert!(rejection.details.contains("input_field=candidate"));
        assert!(rejection.details.contains("input=1"));
        assert!(!rejection.details.contains("kayak"));
    }

    #[test]
    fn rejection_diagnostics_report_types_and_unknown_keys_without_payloads() {
        let claim = json!({"predicate": "depicts", "type": "thing", "value": "private-model-value",
            "evidence": [{"input": 0, "quote": "private-quote", "private-key": "private-extra"}]});
        let rejection = validate(
            &json!({"claims": [claim]}).to_string(),
            &[field("private-source")],
        )
        .unwrap_err();
        assert_eq!(rejection.rule, "citation_keys");
        assert_eq!(rejection.claim, Some(0));
        assert_eq!(rejection.citation, Some(0));
        assert!(
            rejection
                .details
                .contains("missing_keys=none unexpected_keys=1")
        );
        assert!(
            rejection
                .details
                .contains("quote_type=string quote_bytes=13")
        );
        assert!(rejection.details.contains("input_field=description"));
        assert!(!rejection.details.contains("private"));
    }

    #[test]
    fn validates_literal_value_prefixes_without_a_language_allowlist() {
        let fields = [field("เห็นเรือในแม่น้ำ. القارب على الماء. นกในสวน")];
        let claim = |value, quote, prefix| {
            json!({"predicate": "depicts", "type": "thing", "value": value,
                "evidence": [{"input": 0, "quote": quote, "value_prefix": prefix}]})
        };
        let reply = json!({"claims": [
            claim("เรือ", "เห็นเรือในแม่น้ำ", "เห็น"),
            claim("قارب", "القارب على الماء", "ال"),
            claim("นก", "นกในสวน", ""),
            claim("قارب", "القارب على الماء", "ا"),
            claim("boat", "เห็นเรือในแม่น้ำ", "เห็น"),
        ]});
        let checked = validated(&reply.to_string(), &fields).unwrap();
        assert_eq!(checked.mismatches.len(), 2);
        assert_eq!(checked.findings.len(), 3);
        assert_eq!(checked.findings[0]["evidence"][0]["quote"], "เห็นเรือในแม่น้ำ");
        assert_eq!(
            checked.findings[1]["evidence"][0]["start"],
            "เห็นเรือในแม่น้ำ. ".len()
        );
    }

    #[test]
    fn a_short_quote_or_prefix_cannot_hide_ascii_word_edges() {
        let fields = [field("A starfish and two kayaks sit by the water.")];
        let claim = |value, quote, prefix| {
            let mut evidence = json!({"input": 0, "quote": quote});
            if let Some(prefix) = prefix {
                evidence["value_prefix"] = json!(prefix);
            }
            json!({"predicate": "depicts", "type": "thing", "value": value,
                "evidence": [evidence]})
        };
        let reply = json!({"claims": [
            claim("fish", "fish", None),
            claim("fish", "starfish", Some("star")),
            claim("kayak", "two kayaks", Some("two ")),
            claim("kayak", "two kayak", None),
            claim("kayaks", "two kayaks", Some("two ")),
        ]});
        let checked = validated(&reply.to_string(), &fields).unwrap();
        assert_eq!(checked.mismatches.len(), 4);
        assert_eq!(checked.findings.len(), 1);
        assert_eq!(checked.findings[0]["value"], "kayaks");
    }

    #[test]
    fn validates_localized_event_place_citations() {
        let fields = [field("งานเทศกาลจัดขึ้นที่กรุงเทพฯ. งานเทศกาล, กรุงเทพฯ")];
        let event = json!({"predicate": "taken_during", "type": "event", "value": "งานเทศกาล",
            "evidence": [{"input": 0, "quote": "งานเทศกาลจัดขึ้นที่กรุงเทพฯ", "value_prefix": ""}]});
        let place = |quote, prefix| {
            json!({"predicate": "took_place_at", "type": "place", "subject": "งานเทศกาล",
                "value": "กรุงเทพฯ", "evidence": [{"input": 0, "quote": quote, "value_prefix": prefix}]})
        };
        let checked = validated(
            &json!({"claims": [
                event,
                place("งานเทศกาลจัดขึ้นที่กรุงเทพฯ", "งานเทศกาลจัดขึ้นที่"),
                place("งานเทศกาล, กรุงเทพฯ", "งานเทศกาล, "),
            ]})
            .to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.findings.len(), 2);
        assert_eq!(checked.mismatches.len(), 1);
        assert_eq!(checked.findings[1]["provisional"], true);
    }

    #[test]
    fn event_place_prefix_cannot_select_part_of_an_event_word() {
        let fields = [field(
            "A trip. A triplet happens at Lake Blue. Lake Blue hosts a roadtrip. Lake Red hosts a trip.",
        )];
        let event = json!({"predicate": "taken_during", "type": "event", "value": "trip",
            "evidence": [{"input": 0, "quote": "A trip."}]});
        let place = |value, quote, prefix| {
            json!({"predicate": "took_place_at", "type": "place", "subject": "trip",
            "value": value, "evidence": [{"input": 0, "quote": quote, "value_prefix": prefix}]})
        };
        let checked = validate(
            &json!({"claims": [
                event,
                place("Lake Blue", "A triplet happens at Lake Blue", "A triplet happens at "),
                place("Lake Blue", "Lake Blue hosts a roadtrip", ""),
                place("Lake Red", "Lake Red hosts a trip", ""),
            ]})
            .to_string(),
            &fields,
        )
        .unwrap();
        assert_eq!(checked.mismatches.len(), 2);
        assert_eq!(checked.findings.len(), 2);
        assert_eq!(checked.findings[1]["value"], "Lake Red");
    }
}

/// The graph extraction prompt that every Analyze request sends.
pub use crate::prompts::GRAPH_CLAIMS as PROMPT;
pub const SCHEMA_VERSION: u64 = 5;

/// What one Analyze request asks for. `web` also asks for lookups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Extract {
        web: bool,
    },
    Repair {
        web: bool,
    },
    /// Read the excerpts that a web search found.
    Read,
}

impl Pass {
    pub fn schema(self) -> Value {
        match self {
            Self::Extract { web } | Self::Repair { web } => schema(web),
            Self::Read => web::schema(),
        }
    }

    /// The versions of the prompt and of the reply.
    pub fn versions(self) -> (u64, u64) {
        match self {
            Self::Extract { .. } | Self::Repair { .. } => (PROMPT.version, SCHEMA_VERSION),
            Self::Read => (web::PROMPT.version, web::SCHEMA_VERSION),
        }
    }

    pub fn stage(self) -> &'static str {
        match self {
            Self::Extract { .. } => "analyze_extract",
            Self::Repair { .. } => "analyze_repair",
            Self::Read => "analyze_read",
        }
    }
}

/// `feedback` is the rejected reply and its problems, when the model is asked to repair it.
/// `web` also asks for lookups.
pub fn prompt(inputs: &[Evidence], feedback: Option<&Value>, web: bool) -> String {
    let data: Vec<_> = inputs.iter().enumerate().map(|(i, evidence)| {
        json!({"input": i, "field": evidence.field, "primary": evidence.media == inputs[0].media,
               "text": evidence.text})
    }).collect();
    let base = crate::prompts::render(
        &PROMPT.template,
        &[
            ("max_claims", &MAX_CLAIMS.to_string()),
            ("max_evidence", &MAX_EVIDENCE.to_string()),
            ("pairs", &json!(EXTRACTED).to_string()),
            ("data", &json!(data).to_string()),
        ],
    );
    let lookups = web.then(|| {
        crate::prompts::render(
            &PROMPT.sections["lookups"].template,
            &[("max_lookups", &web::MAX_LOOKUPS.to_string())],
        )
    });
    let repair = feedback.map(|feedback| {
        crate::prompts::render(
            &PROMPT.sections["repair"].template,
            &[
                ("reply", &feedback["reply"].to_string()),
                ("problems", &feedback["problems"].to_string()),
            ],
        )
    });
    [Some(base), repair, lookups]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn schema(web: bool) -> Value {
    let claims: Vec<Value> = EXTRACTED.iter().map(|&(predicate, kind)| {
        let mut claim = json!({
            "type": "object", "additionalProperties": false,
            "required": ["predicate", "type", "value", "evidence"],
            "properties": {
                "predicate": {"type": "string", "enum": [predicate]},
                "type": {"type": "string", "enum": [kind]},
                "value": {"type": "string"},
                "identity_context": {"type": "string"},
                "evidence": {"type": "array", "items": {
                    "type": "object", "additionalProperties": false, "required": ["input", "quote"],
                    "properties": {"input": {"type": "integer"}, "quote": {"type": "string"},
                        "start": {"type": "integer"}, "value_prefix": {"type": "string"}}
                }}
            }
        });
        if predicate == "took_place_at" {
            claim["required"].as_array_mut().expect("claim required keys").push(json!("subject"));
            claim["properties"]["subject"] = json!({"type": "string"});
        }
        claim
    }).collect();
    let mut schema = json!({
        "type": "object", "additionalProperties": false, "required": ["claims"],
        "properties": {"claims": {"type": "array", "items": {"anyOf": claims}}}
    });
    if web {
        schema["required"] = json!(["claims", "lookups"]);
        schema["properties"]["lookups"] = json!({"type": "array", "items": {
            "type": "object", "additionalProperties": false, "required": ["input", "term", "question"],
            "properties": {"input": {"type": "integer"}, "term": {"type": "string"},
                "context": {"type": "string"},
                "question": {"type": "string", "enum": ["identify", "place", "maker", "background"]}}
        }});
    }
    schema
}

#[cfg(test)]
mod prompt_tests {
    use super::*;

    /// oMLX writes the keys in the order of the schema, which is sorted. After
    /// "input" it can't go back to add the optional context.
    #[test]
    fn a_lookup_example_writes_its_keys_in_schema_order() {
        let prompt = prompt(&[], None, true);
        let example = &prompt[prompt.rfind(r#""lookups":["#).unwrap() + 10..];
        let mut values = serde_json::Deserializer::from_str(example).into_iter();
        let lookups: Value = values.next().unwrap().unwrap();
        assert!(lookups[1]["context"].is_string());
        assert_eq!(example[..values.byte_offset()], lookups.to_string());
    }

    #[test]
    fn asks_for_up_to_24_claims() {
        let evidence = Evidence {
            media: "fixture".into(),
            version: "text-1".into(),
            field: "description",
            text: "kayak".into(),
            offset: 0,
        };
        assert!(prompt(&[evidence], None, false).contains("Extract up to 24 media item claims"));
    }

    #[test]
    fn web_search_adds_lookups_and_changes_nothing_when_off() {
        let evidence = [Evidence {
            media: "fixture".into(),
            version: "text-1".into(),
            field: "description",
            text: "kayak".into(),
            offset: 0,
        }];
        // The digest of the prompt and schema that Analyze sent before web search.
        let sent = format!("{}{}", prompt(&evidence, None, false), schema(false));
        assert_eq!(
            Digest::of(sent.as_bytes()).to_string(),
            "ea4027f2d28322f1a926a5009e7aa87c209908665ae6f76b81aa24f04fa7f6af"
        );
        assert!(!sent.contains("lookups") && !sent.contains("located_in"));
        let feedback = json!({"reply": {"claims": []}, "problems": ["one"]});
        for feedback in [None, Some(&feedback)] {
            let base = prompt(&evidence, feedback, false);
            let web = prompt(&evidence, feedback, true);
            assert!(web.starts_with(&base) && web.contains("lookups"));
        }
        assert_eq!(schema(true)["required"], json!(["claims", "lookups"]));
        let reply = r#"{"claims":[],"lookups":[]}"#;
        assert_eq!(validate(reply, &evidence).unwrap_err().rule, "reply_keys");
        assert!(validate_with(reply, &evidence, true).is_ok());
        assert!(validate_with(r#"{"claims":[]}"#, &evidence, true).is_ok());
        // Extraction can't make a web link, with or without web search.
        for web in [false, true] {
            let reply = json!({"claims": [{"predicate": "made_by", "type": "thing", "value": "kayak",
                "evidence": [{"input": 0, "quote": "kayak"}]}]});
            let checked = validate_with(&reply.to_string(), &evidence, web).unwrap();
            assert_eq!(
                checked.repair_rejections[0].rule,
                "unsupported_predicate_type"
            );
        }
    }

    #[test]
    fn schema_requires_subject_only_for_event_place_claims() {
        let schema = schema(false);
        let alternatives = schema["properties"]["claims"]["items"]["anyOf"]
            .as_array()
            .unwrap();
        assert_eq!(alternatives.len(), EXTRACTED.len());
        for (alternative, &(predicate, kind)) in alternatives.iter().zip(PREDICATES) {
            let properties = &alternative["properties"];
            assert_eq!(properties["predicate"]["enum"], json!([predicate]));
            assert_eq!(properties["type"]["enum"], json!([kind]));
            assert_eq!(alternative["additionalProperties"], false);
            assert_eq!(
                properties.get("subject").is_some(),
                predicate == "took_place_at"
            );
            assert_eq!(
                alternative["required"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("subject")),
                predicate == "took_place_at"
            );
        }
    }
}
