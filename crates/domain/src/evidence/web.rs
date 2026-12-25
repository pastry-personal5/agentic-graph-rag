//! What the web may add to an item. The item's own text must name the subject,
//! and one excerpt must name both the subject and the new value.

use super::{
    Evidence, MAX_CLAIMS, MAX_REPLY_BYTES, Rejection, ascii_word_boundaries, keys, occurrences_by,
};
use crate::{
    import::Digest,
    web::{Page, Question, Search},
};
use serde_json::{Value, json};

pub use crate::prompts::WEB_CLAIMS as PROMPT;
pub const SCHEMA_VERSION: u64 = 1;
/// Subjects looked up for one item in one analysis.
pub const MAX_LOOKUPS: usize = 2;

/// A reading reply after validation.
#[derive(Debug, PartialEq)]
pub struct Read {
    /// The item's findings, then the new ones. A new finding has `web`, its
    /// span in an excerpt, and a subject has its background passage in `note`.
    pub findings: Vec<Value>,
    pub rejected: Vec<&'static str>,
}

/// The lookups that an extraction reply asks for. Invalid ones are dropped.
/// `private` holds the item's file name and the account names.
pub fn lookups_in(reply: &str, inputs: &[Evidence], private: &[String]) -> Vec<Search> {
    let reply: Value = serde_json::from_str(reply).unwrap_or_default();
    let mut searches: Vec<Search> = Vec::new();
    for entry in reply["lookups"].as_array().into_iter().flatten() {
        if let Some(search) = lookup(entry, inputs, private)
            && searches.len() < MAX_LOOKUPS
            && searches
                .iter()
                .all(|other| fold(&other.term) != fold(&search.term))
        {
            searches.push(search);
        }
    }
    searches
}

fn lookup(entry: &Value, inputs: &[Evidence], private: &[String]) -> Option<Search> {
    let input = inputs.get(usize::try_from(entry["input"].as_u64()?).ok()?)?;
    let term = entry["term"].as_str().filter(|term| name(term))?;
    let context = match &entry["context"] {
        Value::Null => None,
        context => Some(context.as_str().filter(|context| name(context))?),
    };
    let copied = |text: &str, copy: &str| {
        text.match_indices(copy)
            .any(|(at, _)| ascii_word_boundaries(text, at, at + copy.len()))
    };
    (own(input, inputs)
        && copied(&input.text, term)
        && context.is_none_or(|context| inputs.iter().any(|input| copied(&input.text, context)))
        && !is_private(&format!("{term} {}", context.unwrap_or_default()), private))
    .then(|| {
        Some(Search {
            term: term.into(),
            context: context.map(Into::into),
            question: Question::parse(entry["question"].as_str()?)?,
        })
    })?
}

/// Whether text names an account, a file or an address, or holds coordinates.
fn is_private(text: &str, private: &[String]) -> bool {
    let precise = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|number| {
            number
                .split_once('.')
                .is_some_and(|(_, part)| part.len() >= 3)
        })
        .count();
    private
        .iter()
        .any(|value| !value.is_empty() && !mentions(text, value).is_empty())
        || text.split_whitespace().any(|word| {
            let word =
                word.trim_start_matches(|c: char| c.is_ascii_punctuation() && !"/~".contains(c));
            word.contains('@')
                || word.contains("://")
                || word.starts_with("www.")
                || word.starts_with('/')
                || word.starts_with("~/")
        })
        || precise > 1
        || text.matches('°').count() > 1
}

/// The item's own saved words. A date, a video's title and other photos are
/// context.
fn own(input: &Evidence, inputs: &[Evidence]) -> bool {
    input.media == inputs[0].media && matches!(input.field, "description" | "title" | "observation")
}

/// A short name on one line, without markup that a label could render.
fn name(text: &str) -> bool {
    !text.is_empty()
        && text.trim() == text
        && text.len() <= 120
        && !text.chars().any(|c| c.is_control() || c == '<')
}

/// "Game Boy" and "iPhone", but not "museum in Paris". Scripts without letter
/// case give no hint, so their names pass.
fn proper(name: &str) -> bool {
    let first = name.split_whitespace().next().unwrap_or_default();
    first.chars().any(|c| c.is_uppercase() || c.is_numeric())
        || !first.chars().any(char::is_lowercase)
}

/// Whole-word mentions, ignoring case and the style of apostrophes.
fn mentions(text: &str, value: &str) -> Vec<(usize, usize)> {
    occurrences_by(text, value, fold)
}

/// Text for comparing names, without case or the style of apostrophes.
pub fn fold(text: &str) -> String {
    text.replace(['\u{2018}', '\u{2019}'], "'").to_lowercase()
}

/// The shortest passage in one sentence that mentions the subject and, apart from it, the value.
fn passage(text: &str, subject: &str, value: &str) -> Result<(usize, usize), &'static str> {
    let subjects = mentions(text, subject);
    if subjects.is_empty() {
        return Err("web_subject");
    }
    let values = mentions(text, value);
    let passages: Vec<_> = subjects
        .iter()
        .flat_map(|subject| values.iter().map(move |value| (subject, value)))
        .filter(|(subject, value)| subject.1 <= value.0 || value.1 <= subject.0)
        .map(|(subject, value)| (subject.0.min(value.0), subject.1.max(value.1)))
        .collect();
    if passages.is_empty() {
        return Err("web_value");
    }
    passages
        .into_iter()
        .filter(|&(start, end)| one_sentence(&text[start..end]))
        .min_by_key(|(start, end)| end - start)
        .ok_or("web_sentence")
}

/// Names in separate sentences are often about different things. A full stop
/// after a short capitalized word, as in "St. Paul" or "U.S. state", ends nothing.
fn one_sentence(text: &str) -> bool {
    !text.char_indices().any(|(at, mark)| {
        // Wikipedia puts "[3]" between a full stop and the next sentence.
        let space =
            text[at + mark.len_utf8()..].starts_with(|c: char| c.is_whitespace() || c == '[');
        match mark {
            '。' | '！' | '？' | '\n' => true,
            '!' | '?' => space,
            '.' if space => {
                let word = text[..at]
                    .split_whitespace()
                    .next_back()
                    .unwrap_or_default();
                let short =
                    word.len() <= 3 && word.starts_with(char::is_uppercase) || word.contains('.');
                !(short && word.chars().all(|c| c.is_ascii_alphabetic() || c == '.'))
            }
            _ => false,
        }
    })
}

/// Combine a reading reply with the verified `findings` of the same item. An
/// invalid entry is dropped, because this step has no repair. `asked` holds the term
/// and question of each lookup.
pub fn read(
    reply: &str,
    inputs: &[Evidence],
    findings: Vec<Value>,
    pages: &[Page],
    asked: &[(&str, Question)],
) -> Result<Read, Rejection> {
    if reply.len() > MAX_REPLY_BYTES {
        return Err("reply_too_large".into());
    }
    let reply: Value = serde_json::from_str(reply).map_err(|_| Rejection::from("invalid_json"))?;
    keys(&reply, &["claims", "notes"], &[], "reply_keys")?;
    let list = |key: &str| {
        reply[key]
            .as_array()
            .filter(|entries| entries.len() <= MAX_CLAIMS)
            .ok_or(Rejection::from("claims_type"))
    };
    let (claims, notes) = (list("claims")?, list("notes")?);
    let mut read = Read {
        findings,
        rejected: Vec::new(),
    };
    // A maker can belong to a name that this reply confirms, so names go first.
    let named = |claim: &&Value| claim["predicate"] == "depicts";
    let ordered = claims
        .iter()
        .filter(named)
        .chain(claims.iter().filter(|c| !named(c)));
    for claim in ordered {
        match link(claim, inputs, &read.findings, pages, asked) {
            Ok(finding) => {
                if let Some(subject) = finding["subject_finding"].as_u64() {
                    let subject = &mut read.findings[subject as usize];
                    if subject["kind"] == "thing" {
                        subject["shared"] = json!(true);
                    }
                }
                read.findings.push(finding);
            }
            Err(rule) => read.rejected.push(rule),
        }
    }
    for entry in notes {
        match note(entry, &read.findings, pages) {
            Ok((subject, note)) => read.findings[subject]["note"] = note,
            Err(rule) => read.rejected.push(rule),
        }
    }
    Ok(read)
}

fn page<'a>(entry: &Value, pages: &'a [Page]) -> Result<(usize, &'a str), &'static str> {
    let number = entry["excerpt"]
        .as_u64()
        .and_then(|number| usize::try_from(number).ok())
        .ok_or("web_entry")?;
    let page = pages.get(number).ok_or("web_entry")?;
    Ok((number, &page.excerpt))
}

/// A finding about a thing, or the place where the item was captured.
fn subject(name: &str, findings: &[Value]) -> Result<usize, &'static str> {
    let person = |finding: &Value| {
        finding["kind"] == "people"
            && finding["value"] != "people"
            && ["value", "identity_context"].iter().any(|key| {
                finding[key].as_str().is_some_and(|known| {
                    !mentions(known, name).is_empty() || !mentions(name, known).is_empty()
                })
            })
    };
    if findings.iter().any(person) {
        return Err("web_person");
    }
    findings
        .iter()
        .position(|finding| {
            (finding["kind"] == "thing" && finding["predicate"] == "depicts"
                || finding["predicate"] == "taken_at")
                && finding["value"].as_str().map(fold) == Some(fold(name))
        })
        .ok_or("web_unsupported_subject")
}

fn link(
    claim: &Value,
    inputs: &[Evidence],
    findings: &[Value],
    pages: &[Page],
    asked: &[(&str, Question)],
) -> Result<Value, &'static str> {
    keys(
        claim,
        &["predicate", "type", "subject", "value", "excerpt"],
        &[],
        "web_entry",
    )
    .map_err(|_| "web_entry")?;
    let predicate = claim["predicate"].as_str().ok_or("web_entry")?;
    let kind = claim["type"].as_str().ok_or("web_entry")?;
    if !matches!(
        (predicate, kind),
        ("depicts", "thing") | ("located_in", "place") | ("made_by", "thing")
    ) {
        return Err("web_predicate");
    }
    let text = |key: &str| {
        claim[key]
            .as_str()
            .filter(|text| name(text))
            .ok_or("web_entry")
    };
    let (about, value) = (text("subject")?, text("value")?);
    if fold(about) == fold(value) {
        return Err("web_same_value");
    }
    let was_asked = |question| {
        let mut terms = asked.iter().filter(|(_, asked)| *asked == question);
        terms.any(|(term, _)| fold(term) == fold(about))
    };
    let known = subject(about, findings).and_then(|known| {
        // Only things have a maker.
        let made = predicate != "made_by" || findings[known]["predicate"] == "depicts";
        made.then_some(known).ok_or("web_unsupported_subject")
    });
    let naming = predicate == "depicts";
    let (evidence, known) = match known {
        Err("web_person") => return Err("web_person"),
        Ok(known) if !naming => {
            // Only a maker may follow a name that the web confirmed.
            if !findings[known]["web"].is_null() && predicate != "made_by" {
                return Err("web_unsupported_subject");
            }
            // A page about a building names many things that didn't make it.
            if predicate == "made_by"
                && findings[known]["web"].is_null()
                && !was_asked(Question::Identify)
                && !was_asked(Question::Maker)
            {
                return Err("web_no_maker_asked");
            }
            (findings[known]["evidence"][0].clone(), Some(known))
        }
        _ if naming && !was_asked(Question::Identify) => return Err("web_not_a_label"),
        _ if naming && !proper(value) => return Err("web_not_a_name"),
        _ if naming => (Value::Null, None),
        _ => return Err("web_unsupported_subject"),
    };
    // Cite the words in the item's own text that name the subject or label.
    let written = if evidence.is_null() || findings[known.unwrap_or_default()]["web"].is_null() {
        inputs
            .iter()
            .filter(|input| own(input, inputs))
            .find_map(|input| {
                let &(start, end) = mentions(&input.text, about).first()?;
                Some(
                    json!({"media": input.media, "version": input.version, "field": input.field,
                    "start": input.offset + start, "end": input.offset + end,
                    "quote": &input.text[start..end]}),
                )
            })
            .ok_or("web_unsupported_subject")?
    } else {
        evidence
    };
    // Saved text can name a person whom no finding identifies. A model number has a
    // digit, and isn't part of what the item says about people.
    if naming
        && (!about.contains(char::is_numeric)
            || findings.iter().any(|finding| {
                finding["kind"] == "people"
                    && finding["evidence"].as_array().is_some_and(|cited| {
                        let mut quotes = cited.iter().filter_map(|one| one["quote"].as_str());
                        quotes.any(|quote| !mentions(quote, about).is_empty())
                    })
            }))
    {
        return Err("web_person");
    }
    let (number, excerpt) = page(claim, pages)?;
    let (start, end) = passage(excerpt, about, value)?;
    let about = match known {
        Some(known) => findings[known]["value"].clone(),
        None => json!(about),
    };
    let slot = Digest::of(
        json!([
            predicate,
            kind,
            fold(about.as_str().unwrap_or_default()),
            [written["field"], written["start"], written["end"]]
        ])
        .to_string()
        .as_bytes(),
    )
    .to_string();
    if findings.iter().any(|finding| {
        finding["slot"] == slot
            || naming
                && finding["predicate"] == "depicts"
                && finding["value"].as_str().map(fold) == Some(fold(value))
    }) {
        return Err("web_repeated");
    }
    Ok(json!({"predicate": predicate, "kind": kind, "value": value,
        "subject": if naming { Value::Null } else { about }, "subject_finding": known,
        "slot": slot, "shared": kind == "thing", "provisional": true,
        "identity_context": null, "identity_media": [], "evidence": [written],
        "web": {"page": number, "start": start, "end": end}}))
}

fn note(entry: &Value, findings: &[Value], pages: &[Page]) -> Result<(usize, Value), &'static str> {
    keys(entry, &["subject", "excerpt", "quote"], &[], "web_entry").map_err(|_| "web_entry")?;
    let about = entry["subject"].as_str().ok_or("web_entry")?;
    let quote = entry["quote"]
        .as_str()
        .filter(|quote| !quote.trim().is_empty() && quote.len() <= 400)
        .ok_or("web_entry")?;
    let known = subject(about, findings)?;
    let (number, excerpt) = page(entry, pages)?;
    if mentions(excerpt, about).is_empty() {
        return Err("web_subject");
    }
    let start = excerpt.find(quote).ok_or("web_quote")?;
    if !findings[known]["note"].is_null() {
        return Err("web_repeated");
    }
    Ok((
        known,
        json!({"page": number, "start": start, "end": start + quote.len()}),
    ))
}

/// The one request that reads the excerpts of an item.
pub fn prompt(inputs: &[Evidence], findings: &[Value], pages: &[Page]) -> String {
    let text: Vec<_> = inputs
        .iter()
        .filter(|input| own(input, inputs))
        .map(|input| &input.text)
        .collect();
    let findings: Vec<_> = findings
        .iter()
        .map(|finding| {
            json!({"predicate": finding["predicate"], "type": finding["kind"], "value": finding["value"]})
        })
        .collect();
    let excerpts: Vec<_> = pages
        .iter()
        .enumerate()
        .map(|(i, page)| json!({"excerpt": i, "title": page.title, "text": page.excerpt}))
        .collect();
    crate::prompts::render(
        &PROMPT.template,
        &[
            ("text", &json!(text).to_string()),
            ("findings", &json!(findings).to_string()),
            ("excerpts", &json!(excerpts).to_string()),
        ],
    )
}

pub fn schema() -> Value {
    let object = |required: &[&str], properties: Value| {
        json!({"type": "object", "additionalProperties": false, "required": required,
            "properties": properties})
    };
    let text = json!({"type": "string"});
    let claims: Vec<_> = [
        ("depicts", "thing"),
        ("located_in", "place"),
        ("made_by", "thing"),
    ]
    .into_iter()
    .map(|(predicate, kind)| {
        object(
            &["predicate", "type", "subject", "value", "excerpt"],
            json!({"predicate": {"type": "string", "enum": [predicate]},
                    "type": {"type": "string", "enum": [kind]}, "subject": text, "value": text,
                    "excerpt": {"type": "integer"}}),
        )
    })
    .collect();
    let note = object(
        &["subject", "excerpt", "quote"],
        json!({"subject": text, "excerpt": {"type": "integer"}, "quote": text}),
    );
    object(
        &["claims", "notes"],
        json!({"claims": {"type": "array", "items": {"anyOf": claims}},
            "notes": {"type": "array", "items": note}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evidence::validate;

    const POSTER: &str = "A poster for the Musée d’Orsay beside a grey DMG-01 handheld. Alex Lee stands at Harbor Cafe.";

    fn field(media: &str, field: &'static str, text: &str) -> Evidence {
        Evidence {
            media: media.into(),
            version: format!("{media}-{field}"),
            field,
            text: text.into(),
            offset: 0,
        }
    }

    fn inputs() -> Vec<Evidence> {
        vec![
            field("own", "description", POSTER),
            field("own", "capture_date", "2024-05-01"),
            field(
                "near",
                "nearby_description",
                "Alex Lee at the Kodak booth in Lyon.",
            ),
        ]
    }

    fn page(excerpt: &str) -> Page {
        Page {
            title: "Source".into(),
            address: "https://example.org/".into(),
            excerpt: excerpt.into(),
        }
    }

    fn local(claims: Value) -> Vec<Value> {
        let checked = validate(&json!({ "claims": claims }).to_string(), &inputs()).unwrap();
        assert!(checked.mismatches.is_empty(), "{:?}", checked.mismatches);
        checked.findings
    }

    fn supported() -> Vec<Value> {
        local(json!([
            {"predicate": "depicts", "type": "thing", "value": "Musée d’Orsay",
             "evidence": [{"input": 0, "quote": "poster for the Musée d’Orsay"}]},
            {"predicate": "depicts", "type": "thing", "value": "DMG-01",
             "evidence": [{"input": 0, "quote": "a grey DMG-01 handheld"}]},
            {"predicate": "taken_at", "type": "place", "value": "Harbor Cafe",
             "evidence": [{"input": 0, "quote": "stands at Harbor Cafe"}]},
            {"predicate": "depicts", "type": "people", "value": "people",
             "evidence": [{"input": 0, "quote": "Alex Lee stands"}]},
        ]))
    }

    const ASKED: &[(&str, Question)] = &[
        ("DMG-01", Question::Identify),
        ("Kodak", Question::Identify),
        ("Kodak", Question::Maker),
        ("Musée d’Orsay", Question::Place),
    ];

    fn read_one(claim: Value, excerpt: &str) -> Read {
        let reply = json!({"claims": [claim], "notes": []}).to_string();
        read(&reply, &inputs(), supported(), &[page(excerpt)], ASKED).unwrap()
    }

    #[test]
    fn a_place_link_needs_the_subject_in_the_photo_and_both_names_in_one_excerpt() {
        let claim = json!({"predicate": "located_in", "type": "place", "subject": "Musée d'Orsay",
            "value": "Paris", "excerpt": 0});
        // The photo has a curly apostrophe and the source a straight one.
        let text = "The musée d'orsay is a museum in Paris, France.";
        let result = read_one(claim.clone(), text);
        assert!(result.rejected.is_empty(), "{:?}", result.rejected);
        let found = result.findings.last().unwrap();
        assert_eq!(result.findings.len(), 5);
        assert_eq!(found["predicate"], "located_in");
        assert_eq!(found["value"], "Paris");
        assert_eq!(found["subject"], "Musée d’Orsay");
        assert_eq!(found["subject_finding"], 0);
        assert_eq!(
            (&found["provisional"], &found["shared"]),
            (&json!(true), &json!(false))
        );
        let web = &found["web"];
        let span = |key: &str| web[key].as_u64().unwrap() as usize;
        assert_eq!(
            &text[span("start")..span("end")],
            "musée d'orsay is a museum in Paris"
        );
        assert_eq!(found["evidence"][0]["quote"], "Musée d’Orsay");
        assert_eq!(found["evidence"][0]["media"], "own");
        // The subject now connects every photo of the same thing.
        assert_eq!(result.findings[0]["shared"], true);

        for (excerpt, rule) in [
            ("The museum is in Paris.", "web_subject"),
            ("The Musée d'Orsay is a museum.", "web_value"),
            ("The Musée d'Orsayville is in Paris.", "web_subject"),
            ("The Musée d'Orsay is in Parisian style.", "web_value"),
        ] {
            let result = read_one(claim.clone(), excerpt);
            assert_eq!(result.rejected, [rule], "{excerpt}");
            assert_eq!(result.findings, supported());
        }
        // A supported capture place can also be a subject.
        let cafe = json!({"predicate": "located_in", "type": "place", "subject": "Harbor Cafe",
            "value": "Busan", "excerpt": 0});
        let result = read_one(cafe, "Harbor Cafe opened in Busan.");
        assert_eq!(result.findings[4]["subject_finding"], 2);
        assert_eq!(result.findings[2]["shared"], false);
    }

    #[test]
    fn a_confirmed_name_needs_its_label_and_can_carry_a_maker() {
        let name = json!({"predicate": "depicts", "type": "thing", "subject": "DMG-01",
            "value": "Game Boy", "excerpt": 0});
        let maker = json!({"predicate": "made_by", "type": "thing", "subject": "Game Boy",
            "value": "Nintendo", "excerpt": 1});
        let pages = [
            page("The Game Boy (model DMG-01) is a handheld console."),
            page("Nintendo released the Game Boy in 1989."),
        ];
        // The order of the reply doesn't matter.
        let reply = json!({"claims": [maker, name], "notes": []}).to_string();
        let result = read(&reply, &inputs(), supported(), &pages, ASKED).unwrap();
        assert!(result.rejected.is_empty(), "{:?}", result.rejected);
        let (name, maker) = (&result.findings[4], &result.findings[5]);
        assert_eq!(
            (&name["value"], &name["shared"]),
            (&json!("Game Boy"), &json!(true))
        );
        assert_eq!(name["subject"], Value::Null);
        assert_eq!(name["evidence"][0]["quote"], "DMG-01");
        assert_eq!(
            (&maker["value"], &maker["shared"]),
            (&json!("Nintendo"), &json!(true))
        );
        assert_eq!(maker["subject_finding"], 4);
        assert_eq!(maker["evidence"][0]["quote"], "DMG-01");
        assert_eq!(maker["web"]["page"], 1);
        // The label and the confirmed name keep separate slots for corrections.
        assert_ne!(name["slot"], result.findings[1]["slot"]);

        // Without its name, the maker has no subject.
        let reply = json!({"claims": [{"predicate": "made_by", "type": "thing",
            "subject": "Game Boy", "value": "Nintendo", "excerpt": 1}], "notes": []});
        let result = read(&reply.to_string(), &inputs(), supported(), &pages, ASKED).unwrap();
        assert_eq!(result.rejected, ["web_unsupported_subject"]);
    }

    #[test]
    fn only_a_looked_up_label_gains_a_confirmed_name() {
        for (subject, value, excerpt, rule) in [
            ("DMG-01", "iPhone", "The DMG-01 is not an iPhone.", None),
            ("DMG-01", "3DS", "The DMG-01 is older than the 3DS.", None),
            ("DMG-01", "게임보이", "게임보이 (DMG-01)", None),
            (
                "DMG-01",
                "handheld console",
                "The DMG-01 is a handheld console.",
                Some("web_not_a_name"),
            ),
            // This name was looked up for its place.
            (
                "Musée d’Orsay",
                "Orsay Museum",
                "Musée d'Orsay (Orsay Museum)",
                Some("web_not_a_label"),
            ),
        ] {
            let claim = json!({"predicate": "depicts", "type": "thing", "subject": subject,
                "value": value, "excerpt": 0});
            let result = read_one(claim, excerpt);
            assert_eq!(result.rejected.first().copied(), rule, "{excerpt}");
            assert_eq!(result.findings.len(), 4 + usize::from(rule.is_none()));
        }
    }

    #[test]
    fn a_maker_is_saved_only_when_a_lookup_asked_what_the_thing_is_or_who_makes_it() {
        for (subject, value, excerpt, rule) in [
            ("DMG-01", "Nintendo", "The DMG-01 by Nintendo.", None),
            (
                "Musée d'Orsay",
                "France",
                "Musée d'Orsay is a museum in Paris, France.",
                Some("web_no_maker_asked"),
            ),
        ] {
            let claim = json!({"predicate": "made_by", "type": "thing", "subject": subject,
                "value": value, "excerpt": 0});
            let result = read_one(claim, excerpt);
            assert_eq!(result.rejected.first().copied(), rule, "{excerpt}");
        }
    }

    #[test]
    fn the_subject_and_the_value_share_a_sentence() {
        for (excerpt, accepted) in [
            (
                "The Musée d'Orsay is in St. Paul in the U.S. state of Ohio, near Paris.",
                true,
            ),
            ("The Musée d'Orsay is a museum. Paris has others.", false),
            ("The Musée d'Orsay opened in 1986. It is in Paris.", false),
            ("Is it the Musée d'Orsay? Paris has others.", false),
            ("Musée d'Orsay 미술관이 있다. Paris 근처이다.", false),
            ("Musée d'Orsay是美术馆。Paris很大。", false),
            ("The Musée d'Orsay\nParis", false),
            ("The Musée d'Orsay is a hit. Paris has others.", false),
            (
                "The Musée d'Orsay opened in 1986.[3] Paris has others.",
                false,
            ),
            // A later mention can still support it.
            (
                "The Musée d'Orsay is old. Paris loves the Musée d'Orsay.",
                true,
            ),
        ] {
            let claim = json!({"predicate": "located_in", "type": "place", "subject": "Musée d'Orsay",
                "value": "Paris", "excerpt": 0});
            let rejected: &[&str] = if accepted { &[] } else { &["web_sentence"] };
            assert_eq!(read_one(claim, excerpt).rejected, rejected, "{excerpt}");
        }
    }

    #[test]
    fn the_web_never_names_an_unidentified_person() {
        let text = "Alex Lee smiles. A player in a LEE 23 shirt holds a TPS-L2.";
        let inputs = [field("own", "description", text)];
        let people = |quote: &str| {
            let claims = json!({"claims": [{"predicate": "depicts", "type": "people",
                "value": "people", "evidence": [{"input": 0, "quote": quote}]}]});
            validate(&claims.to_string(), &inputs).unwrap().findings
        };
        let asked = ["Alex Lee", "LEE 23", "TPS-L2"].map(|term| (term, Question::Identify));
        for (subject, value, findings, accepted) in [
            (
                "Alex Lee",
                "Alexander Lee",
                people("Alex Lee smiles"),
                false,
            ),
            ("Alex Lee", "Alexander Lee", vec![], false),
            (
                "LEE 23",
                "Alexander Lee",
                people("A player in a LEE 23 shirt"),
                false,
            ),
            ("TPS-L2", "Walkman", people("A player"), true),
        ] {
            let reply = json!({"claims": [{"predicate": "depicts", "type": "thing",
                "subject": subject, "value": value, "excerpt": 0}], "notes": []});
            let page = page(&format!("{subject}, also known as {value}, is famous."));
            let read = read(&reply.to_string(), &inputs, findings, &[page], &asked).unwrap();
            let rejected: &[&str] = if accepted { &[] } else { &["web_person"] };
            assert_eq!(read.rejected, rejected, "{subject}");
        }
    }

    #[test]
    fn a_capture_place_has_no_maker() {
        let claim = json!({"predicate": "made_by", "type": "thing", "subject": "Harbor Cafe",
            "value": "Blue Group", "excerpt": 0});
        let reply = json!({"claims": [claim], "notes": []}).to_string();
        let asked = [("Harbor Cafe", Question::Maker)];
        let pages = [page("Harbor Cafe by Blue Group.")];
        let result = read(&reply, &inputs(), supported(), &pages, &asked).unwrap();
        assert_eq!(result.rejected, ["web_unsupported_subject"]);
    }

    #[test]
    fn a_nearby_photo_alone_supports_nothing() {
        for (predicate, kind, value) in [
            ("depicts", "thing", "Eastman"),
            ("made_by", "thing", "Eastman"),
            ("located_in", "place", "Rochester"),
        ] {
            let claim = json!({"predicate": predicate, "type": kind, "subject": "Kodak",
                "value": value, "excerpt": 0});
            let result = read_one(claim, "Eastman founded Kodak in Rochester.");
            assert_eq!(result.rejected, ["web_unsupported_subject"], "{predicate}");
        }
    }

    #[test]
    fn the_web_never_supports_people_events_capture_places_or_dates() {
        let text = "Alex Lee, a runner, visited the Musée d'Orsay in Paris on 2024-05-01.";
        for (predicate, kind) in [
            ("depicts", "people"),
            ("shows_activity", "activity"),
            ("taken_during", "event"),
            ("taken_at", "place"),
            ("took_place_at", "place"),
            ("captured_on", "date"),
            ("has_theme", "theme"),
            ("located_in", "thing"),
            ("made_by", "people"),
        ] {
            let claim = json!({"predicate": predicate, "type": kind, "subject": "Musée d'Orsay",
                "value": "Paris", "excerpt": 0});
            assert_eq!(
                read_one(claim, text).rejected,
                ["web_predicate"],
                "{predicate}"
            );
        }
        // A person's name can be searched, but nothing is attached to it.
        let mut findings = supported();
        findings.push(
            json!({"predicate": "depicts", "kind": "people", "value": "Alex Lee",
            "identity_context": "Harbor Run bib 1274", "evidence": []}),
        );
        let reply = json!({"claims": [{"predicate": "depicts", "type": "thing", "subject": "Alex Lee",
            "value": "runner", "excerpt": 0}],
            "notes": [{"subject": "Alex Lee", "excerpt": 0, "quote": "a runner"}]});
        let result = read(
            &reply.to_string(),
            &inputs(),
            findings.clone(),
            &[page(text)],
            &[("Alex Lee", Question::Identify)],
        )
        .unwrap();
        assert_eq!(result.rejected, ["web_person", "web_person"]);
        assert_eq!(result.findings, findings);
    }

    #[test]
    fn matches_whole_names_in_korean_chinese_and_french() {
        for (own, subject, value, excerpt, accepted) in [
            (
                "수원 화성의 성벽",
                "수원 화성",
                "수원시",
                "수원 화성은 경기도 수원시에 있는 성곽이다.",
                true,
            ),
            // The value must stand apart from the subject.
            (
                "수원 화성의 성벽",
                "수원 화성",
                "수원",
                "수원 화성은 성곽이다.",
                false,
            ),
            (
                "五粮液酒瓶",
                "五粮液",
                "宜宾市",
                "五粮液产自四川省宜宾市。",
                true,
            ),
            (
                "Une affiche du Musée d'Orsay",
                "Musée d'Orsay",
                "Paris",
                "Le Musée d’Orsay se trouve à Paris.",
                true,
            ),
            (
                "A Paris map",
                "Paris",
                "France",
                "Parisian cafes are in France.",
                false,
            ),
        ] {
            let inputs = [field("own", "description", own)];
            let base = validate(
                &json!({"claims": [{"predicate": "depicts", "type": "thing", "value": subject,
                    "evidence": [{"input": 0, "quote": own, "value_prefix": &own[..own.find(subject).unwrap()]}]}]})
                .to_string(),
                &inputs).unwrap()
            .findings;
            assert_eq!(base.len(), 1, "{own}");
            let reply = json!({"claims": [{"predicate": "located_in", "type": "place",
                "subject": subject, "value": value, "excerpt": 0}], "notes": []});
            let result = read(&reply.to_string(), &inputs, base, &[page(excerpt)], &[]).unwrap();
            assert_eq!(
                result.rejected.is_empty(),
                accepted,
                "{excerpt} {:?}",
                result.rejected
            );
        }
    }

    #[test]
    fn keeps_one_value_per_link_and_one_note_per_subject() {
        let text = "The Musée d'Orsay is in Paris, France. It opened in 1986.";
        let place = |value: &str| {
            json!({"predicate": "located_in", "type": "place", "subject": "Musée d'Orsay",
                "value": value, "excerpt": 0})
        };
        let note = |quote: &str| json!({"subject": "Musée d'Orsay", "excerpt": 0, "quote": quote});
        let reply = json!({"claims": [place("Paris"), place("France"), place("Musée d’Orsay")],
            "notes": [note("It opened in 1987."), note("It opened in 1986."), note("in Paris")]});
        let result = read(
            &reply.to_string(),
            &inputs(),
            supported(),
            &[page(text)],
            &[],
        )
        .unwrap();
        assert_eq!(result.findings.len(), 5);
        assert_eq!(
            result.rejected,
            [
                "web_repeated",
                "web_same_value",
                "web_quote",
                "web_repeated"
            ]
        );
        let start = text.find("It opened").unwrap();
        assert_eq!(
            result.findings[0]["note"],
            json!({"page": 0, "start": start, "end": text.len()})
        );
        // An excerpt about something else can't become a note.
        let reply = json!({"claims": [], "notes": [note("It opened in 1986.")]});
        let result = read(
            &reply.to_string(),
            &inputs(),
            supported(),
            &[page("It opened in 1986.")],
            &[],
        );
        assert_eq!(result.unwrap().rejected, ["web_subject"]);
    }

    #[test]
    fn malformed_entries_are_dropped_and_a_malformed_reply_is_refused() {
        let good = json!({"predicate": "located_in", "type": "place", "subject": "Musée d'Orsay",
            "value": "Paris", "excerpt": 0});
        let mut bad = vec![];
        for (key, value) in [
            ("excerpt", json!(9)),
            ("excerpt", json!("0")),
            ("value", json!(" Paris")),
            ("value", json!("")),
            ("value", json!("P\naris")),
            ("value", json!("<img src=x>Paris")),
            ("subject", json!(null)),
            ("extra", json!(1)),
        ] {
            let mut claim = good.clone();
            claim[key] = value;
            bad.push(claim);
        }
        let mut claims = bad.clone();
        claims.push(good);
        let reply = json!({"claims": claims, "notes": [3]}).to_string();
        let pages = [page("The Musée d'Orsay is in Paris.")];
        let result = read(&reply, &inputs(), supported(), &pages, ASKED).unwrap();
        assert_eq!(result.findings.len(), 5);
        assert_eq!(result.rejected.len(), bad.len() + 1);
        for reply in [
            "",
            "[]",
            "{}",
            r#"{"claims":[]}"#,
            r#"{"claims":[],"notes":[],"x":1}"#,
        ] {
            assert!(
                read(reply, &inputs(), supported(), &pages, &[]).is_err(),
                "{reply}"
            );
        }
        let many = json!({"claims": vec![1; MAX_CLAIMS + 1], "notes": []}).to_string();
        assert!(read(&many, &inputs(), supported(), &pages, &[]).is_err());
    }

    fn lookup(input: usize, term: &str, context: Option<&str>) -> Value {
        json!({"input": input, "term": term, "context": context, "question": "place"})
    }

    fn accepted(lookups: Value, inputs: &[Evidence], private: &[&str]) -> Vec<String> {
        let reply = json!({"claims": [], "lookups": lookups}).to_string();
        let private: Vec<_> = private.iter().map(|text| text.to_string()).collect();
        lookups_in(&reply, inputs, &private)
            .into_iter()
            .map(|search| search.term)
            .collect()
    }

    #[test]
    fn a_lookup_copies_its_term_from_the_photo_and_its_context_from_any_text() {
        let inputs = inputs();
        assert_eq!(
            accepted(
                json!([lookup(0, "Musée d’Orsay", Some("Lyon"))]),
                &inputs,
                &[]
            ),
            ["Musée d’Orsay"]
        );
        for refused in [
            lookup(0, "Musée d'Orsay", None), // The apostrophe differs, so it isn't a copy.
            lookup(0, "Orsay Museum", None),
            lookup(0, "DMG-0", None),
            lookup(0, " DMG-01", None),
            lookup(0, "", None),
            lookup(0, "DMG-01", Some("console")),
            lookup(1, "2024-05-01", None),
            lookup(2, "Kodak", None),
            lookup(9, "DMG-01", None),
            json!({"input": 0, "term": "DMG-01", "question": "price"}),
            json!("DMG-01"),
        ] {
            assert!(
                accepted(json!([refused]), &inputs, &[]).is_empty(),
                "{refused}"
            );
        }
        // At most two subjects, and each only once.
        assert_eq!(
            accepted(
                json!([
                    lookup(0, "nothing", None),
                    lookup(0, "DMG-01", None),
                    lookup(0, "DMG-01", None),
                    lookup(0, "Alex Lee", None),
                    lookup(0, "Harbor Cafe", None)
                ]),
                &inputs,
                &[]
            ),
            ["DMG-01", "Alex Lee"]
        );
        // Another spelling of a name is the same subject.
        let mut spelled = inputs.clone();
        spelled[0].text.push_str(" MUSÉE D'ORSAY");
        assert_eq!(
            accepted(
                json!([
                    lookup(0, "Musée d’Orsay", None),
                    lookup(0, "MUSÉE D'ORSAY", None)
                ]),
                &spelled,
                &[]
            ),
            ["Musée d’Orsay"]
        );
        for reply in ["", "{", r#"{"claims":[]}"#, r#"{"claims":[],"lookups":{}}"#] {
            assert!(lookups_in(reply, &inputs, &[]).is_empty());
        }
    }

    #[test]
    fn private_text_never_leaves_in_a_lookup() {
        for text in [
            "me@example.org",
            "https://example.org/a",
            "www.example.org",
            "/Users/someone/photo",
            "~/Pictures",
            "37.5665, 126.9780",
            "37°33′59″N 126°58′41″E",
            "IMG_2041.jpg",
            "Family Archive",
        ] {
            let own = format!("Kiosk {text} sign");
            let inputs = [field("own", "description", &own)];
            let private = ["Family Archive", "IMG_2041.JPG"];
            for (term, context) in [(text, None), ("Kiosk", Some(text)), (own.as_str(), None)] {
                let sent = accepted(json!([lookup(0, term, context)]), &inputs, &private);
                assert!(sent.is_empty(), "{term} {context:?}");
            }
            assert_eq!(
                accepted(json!([lookup(0, "Kiosk", None)]), &inputs, &private),
                ["Kiosk"]
            );
        }
        // Ordinary numbers and short words are not coordinates or labels.
        for text in [
            "Boeing 747-8",
            "Nikon 50mm 1.8",
            "20°C",
            "AC/DC",
            "Familyhood",
        ] {
            let inputs = [field("own", "description", text)];
            assert_eq!(
                accepted(json!([lookup(0, text, None)]), &inputs, &["Family"]),
                [text]
            );
        }
    }
}
