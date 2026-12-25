//! The Review contract: one image and an item's saved claims in, one checked
//! verdict per claim out. The model proposes and this module decides what a
//! verdict may become.

use crate::{
    evidence::{self, EXTRACTED, Evidence, MAX_EVIDENCE},
    media::Offset,
    photo_text::{limited, reply_json},
    prompts,
    video_text::OBSERVATION_LIMIT,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

pub use crate::prompts::REVIEW_CLAIMS as PROMPT;
pub const SCHEMA_VERSION: u64 = 1;
/// The evidence field that holds what the model saw in the reviewed image.
pub const OBSERVATION: &str = "review_observation";

/// Additions kept from one reply.
const MAX_ADDITIONS: usize = 3;

/// One effective claim, addressed in a request by `c<position + 1>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub predicate: String,
    pub kind: String,
    pub value: String,
    pub subject: Option<String>,
    pub provisional: bool,
    /// The passages it cites.
    pub evidence: Vec<String>,
    /// Rests only on saved metadata or the web, which an image cannot contradict.
    pub saved_only: bool,
    /// The distinguishing detail of a named person.
    pub identity_context: Option<String>,
    /// The requested images whose observations it cites.
    pub frames: Vec<usize>,
    /// The web pages it cites. Only these can speak against it.
    pub web: Vec<Passage>,
}

/// The saved excerpt of a cited web page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    pub key: String,
    pub title: String,
    pub excerpt: String,
}

/// One image to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub dimensions: [usize; 2],
    pub offset: Option<Offset>,
    /// Where the image is among the requested images.
    pub position: usize,
    pub claims: Vec<Claim>,
    /// Saved texts, the reviewed item's first. Numbered from 1 in the request,
    /// because 0 is the model's own observation.
    pub inputs: Vec<Evidence>,
}

impl Request {
    /// Each cited web excerpt once, numbered after the saved texts.
    pub fn excerpts(&self) -> Vec<(usize, &Passage)> {
        let mut pages: Vec<&Passage> = Vec::new();
        for page in self.claims.iter().flat_map(|claim| &claim.web) {
            if !pages.iter().any(|known| known.key == page.key) {
                pages.push(page);
            }
        }
        (self.inputs.len() + 1..).zip(pages).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Keep,
    /// A video frame that says nothing about the claim.
    NotShown,
    /// The checked replacement, in the form that Analyze publishes.
    Correct(Value),
    /// The checked citations against it.
    Remove(Vec<Value>),
    Uncertain,
    /// The checked citations for it.
    ConfirmIdentity(Vec<Value>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub observation: String,
    /// In claim order, with the model's reason.
    pub verdicts: Vec<(Verdict, String)>,
    pub additions: Vec<(Value, String)>,
    /// Claim positions to retire and to keep, with the reason.
    pub merges: Vec<Merged>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    observation: String,
    verdicts: Vec<Answer>,
    #[serde(default)]
    additions: Vec<Addition>,
    #[serde(default)]
    merges: Vec<Merge>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    claim: String,
    verdict: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    clear: Option<bool>,
    reason: String,
    #[serde(default)]
    evidence: Option<Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Addition {
    predicate: String,
    #[serde(rename = "type")]
    kind: String,
    value: String,
    reason: String,
    evidence: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Merge {
    from: String,
    into: String,
    reason: String,
    #[serde(default)]
    evidence: Vec<Value>,
}

/// Two findings of one thing: retired, kept, reason and evidence.
pub type Merged = (usize, usize, String, Vec<Value>);

fn handle(position: usize) -> String {
    format!("c{}", position + 1)
}

pub fn prompt(request: &Request, feedback: Option<(&str, &[String])>) -> String {
    let excerpts = request.excerpts();
    let claims: Vec<_> = request
        .claims
        .iter()
        .enumerate()
        .map(|(i, claim)| {
            let mut row = json!({"claim": handle(i), "predicate": claim.predicate, "type": claim.kind,
                   "value": claim.value, "subject": claim.subject,
                   "provisional": claim.provisional, "evidence": claim.evidence});
            if request.offset.is_some() && !claim.frames.is_empty() {
                let this = claim.frames.contains(&request.position);
                row["frame"] = json!(if this { "this" } else { "other" });
            }
            if let Some(context) = &claim.identity_context {
                row["identity_context"] = json!(context);
            }
            if !claim.web.is_empty() {
                let cited = excerpts.iter().filter(|(_, page)| claim.web.contains(page));
                row["web"] = json!(cited.map(|(input, _)| input).collect::<Vec<_>>());
            }
            row
        })
        .collect();
    let primary = request.inputs.first().map(|input| &input.media);
    let inputs: Vec<_> = request
        .inputs
        .iter()
        .enumerate()
        .map(|(i, input)| {
            json!({"input": i + 1, "field": input.field,
                   "primary": Some(&input.media) == primary, "text": input.text})
        })
        .chain(excerpts.iter().map(|(input, page)| {
            json!({"input": input, "field": "web", "title": page.title, "text": page.excerpt})
        }))
        .collect();
    let mut text = prompts::render(
        &PROMPT.template,
        &[
            ("width", &request.dimensions[0].to_string()),
            ("height", &request.dimensions[1].to_string()),
            ("claims", &json!(claims).to_string()),
            ("inputs", &json!(inputs).to_string()),
            ("pairs", &json!(EXTRACTED).to_string()),
            ("max_evidence", &MAX_EVIDENCE.to_string()),
        ],
    );
    let mut section = |name: &str, values: &[(&str, &str)]| {
        text.push('\n');
        text.push_str(&prompts::render(&PROMPT.sections[name].template, values));
    };
    if let Some(offset) = request.offset {
        section("frame", &[("offset", &offset.label())]);
    }
    if let Some((reply, problems)) = feedback {
        section(
            "repair",
            &[
                ("reply", &json!(reply).to_string()),
                ("problems", &json!(problems).to_string()),
            ],
        );
    }
    text
}

/// The checked reply, or every problem the model has to repair.
pub fn validate(reply: &str, request: &Request) -> Result<Checked, Vec<String>> {
    check(reply, request, false)
}

/// The checked reply when no attempt is left. A verdict with bad evidence
/// becomes uncertain, so it does not cost the item its other verdicts.
pub fn settle(reply: &str, request: &Request) -> Result<Checked, Vec<String>> {
    check(reply, request, true)
}

fn check(reply: &str, request: &Request, last: bool) -> Result<Checked, Vec<String>> {
    let reply: Reply = reply_json(reply)
        .ok_or_else(|| "the reply is too long or wrapped in other text".to_owned())
        .and_then(|json| serde_json::from_str(json).map_err(|error| error.to_string()))
        .map_err(|error| {
            vec![format!(
                "return one JSON object with only the listed keys: {error}"
            )]
        })?;
    let observation = limited(&reply.observation, OBSERVATION_LIMIT, false)
        .ok_or_else(|| vec!["observation is empty or too long".to_owned()])?
        .to_owned();
    let media = request
        .inputs
        .first()
        .map(|input| input.media.clone())
        .unwrap_or_default();
    let mut inputs = vec![Evidence {
        media: media.clone(),
        version: String::new(),
        field: OBSERVATION,
        text: observation.clone(),
        offset: 0,
    }];
    inputs.extend(request.inputs.iter().cloned());

    let mut problems = Vec::new();
    let handles: HashMap<_, _> = (0..request.claims.len()).map(|i| (handle(i), i)).collect();
    let mut verdicts = vec![None; request.claims.len()];
    for answer in &reply.verdicts {
        let Some(&position) = handles.get(&answer.claim) else {
            problems.push(format!("unknown claim handle \"{}\"", answer.claim));
            continue;
        };
        if verdicts[position].is_some() {
            problems.push(format!("{} has more than one verdict", answer.claim));
            continue;
        }
        let checked = verdict(answer, request, position, &inputs, &media);
        let checked = checked.unwrap_or_else(|problem| {
            if !last {
                problems.push(format!("{}: {problem}", answer.claim));
            }
            Verdict::Uncertain
        });
        verdicts[position] = Some((checked, answer.reason.trim().to_owned()));
    }
    for (position, verdict) in verdicts.iter().enumerate() {
        if verdict.is_none() {
            problems.push(format!("{} has no verdict", handle(position)));
        }
    }

    // Additions are optional, so one that fails a check is left out instead of
    // costing another call.
    let additions = reply
        .additions
        .iter()
        .filter(|addition| {
            matches!(addition.kind.as_str(), "thing" | "activity" | "theme")
                || (addition.kind == "people" && addition.value == "people")
        })
        .filter(|addition| {
            !request.claims.iter().any(|claim| {
                claim.predicate == addition.predicate
                    && claim.value.to_lowercase() == addition.value.to_lowercase()
            })
        })
        .filter_map(|addition| {
            let finding = finding(
                &addition.predicate,
                &addition.kind,
                &addition.value,
                None,
                &addition.evidence,
                &inputs,
                &media,
            )
            .ok()?;
            Some((finding, addition.reason.trim().to_owned()))
        })
        .take(MAX_ADDITIONS)
        .collect();

    // Merges are optional too, so a wrong one costs no verdict at the end.
    let required = problems.len();
    let mut merges: Vec<Merged> = Vec::new();
    for merge in &reply.merges {
        let label = format!("merge {} into {}", merge.from, merge.into);
        let (Some(&from), Some(&into)) = (handles.get(&merge.from), handles.get(&merge.into))
        else {
            problems.push(format!("{label}: unknown claim handle"));
            continue;
        };
        let (a, b) = (&request.claims[from], &request.claims[into]);
        // The web gave this name or link its own meaning, so it stays apart.
        if !a.web.is_empty() || !b.web.is_empty() {
            continue;
        }
        let settled = |i: usize| {
            matches!(
                verdicts[i],
                Some((Verdict::Keep | Verdict::NotShown | Verdict::Uncertain, _))
            )
        };
        if from == into || a.kind != b.kind {
            problems.push(format!("{label}: merge two different findings of one type"));
        } else if !matches!(a.kind.as_str(), "thing" | "activity" | "event" | "place") {
            problems.push(format!("{label}: this type cannot be merged"));
        } else if !settled(from) || !settled(into) {
            problems.push(format!("{label}: contradicts another verdict"));
        } else if merges
            .iter()
            .any(|(other, kept, ..)| *other == from || *other == into || *kept == from)
        {
            problems.push(format!("{label}: a finding is merged twice"));
        } else if let Ok(evidence) = cited(&merge.evidence, &inputs)
            && sourced(a, &merge.evidence, &inputs)
        {
            // Optional like an addition, so one without evidence is left out.
            merges.push((from, into, merge.reason.trim().to_owned(), evidence));
        }
    }
    if last {
        problems.truncate(required);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(Checked {
        observation,
        verdicts: verdicts.into_iter().flatten().collect(),
        additions,
        merges,
    })
}

/// Whether the cited saved texts may settle a claim of this kind. An image
/// cannot settle where, when or at which event it was taken, and the finding
/// itself came from the description.
fn sourced(claim: &Claim, cites: &[Value], inputs: &[Evidence]) -> bool {
    let fields: &[&str] = match claim.kind.as_str() {
        "place" | "event" => &["title", "nearby_description"],
        "date" => &["capture_date"],
        _ => return true,
    };
    cites.iter().any(|cite| {
        let input = cite["input"].as_u64().and_then(|i| usize::try_from(i).ok());
        input
            .and_then(|i| inputs.get(i))
            .is_some_and(|input| fields.contains(&input.field) && input.text != claim.value)
    })
}

fn verdict(
    answer: &Answer,
    request: &Request,
    position: usize,
    inputs: &[Evidence],
    media: &str,
) -> Result<Verdict, String> {
    let claim = &request.claims[position];
    if answer.reason.trim().is_empty() {
        return Err("give a short reason".into());
    }
    let cites = answer.evidence.as_deref().unwrap_or_default();
    if !claim.web.is_empty() && answer.verdict != "confirm_identity" {
        return Ok(match answer.verdict.as_str() {
            "keep" => Verdict::Keep,
            "not_shown" if request.offset.is_some() => Verdict::NotShown,
            "remove" if answer.clear == Some(true) => {
                disproved(claim, cites, request).map_or(Verdict::Uncertain, Verdict::Remove)
            }
            "correct" | "remove" | "uncertain" => Verdict::Uncertain,
            _ => return Err("use one of the listed verdicts".into()),
        });
    }
    match answer.verdict.as_str() {
        "keep" => Ok(Verdict::Keep),
        "uncertain" => Ok(Verdict::Uncertain),
        "not_shown" if request.offset.is_some() => Ok(Verdict::NotShown),
        // A preview cannot show that a small detail is absent.
        "correct" | "remove" if answer.clear != Some(true) || !sourced(claim, cites, inputs) => {
            Ok(Verdict::Uncertain)
        }
        "correct" => {
            let value = answer.value.as_deref().ok_or("give the corrected value")?;
            if value.to_lowercase() == claim.value.to_lowercase() {
                return Err("the corrected value is unchanged; use keep".into());
            }
            // More detail about the same thing does not contradict it.
            if !evidence::occurrences(value, &claim.value).is_empty() {
                return Ok(Verdict::Keep);
            }
            // A name needs more evidence than a correction can carry.
            if claim.kind == "people" && value != "people" {
                return Ok(Verdict::Uncertain);
            }
            // The saved texts settle these, and the image need not name them.
            let saved = matches!(claim.kind.as_str(), "place" | "event" | "date");
            if !saved && !cites.iter().any(|cite| cite["input"] == 0) {
                return Err("quote your observation, input 0".into());
            }
            let texts: Vec<_> = cites
                .iter()
                .filter(|cite| !saved || cite["input"] != 0)
                .cloned()
                .collect();
            let checked = finding(
                &claim.predicate,
                &claim.kind,
                value,
                claim.subject.as_deref(),
                &texts,
                inputs,
                media,
            );
            match checked {
                Err(_) if saved => Ok(Verdict::Uncertain),
                checked => checked.map(Verdict::Correct),
            }
        }
        "remove" => cited(cites, inputs).map(Verdict::Remove),
        "confirm_identity"
            if claim.kind == "people" && claim.value != "people" && claim.provisional =>
        {
            let evidence = cited(cites, inputs)?;
            // One quoted sentence must give the name and the separate detail. Apart,
            // the name can be on a sign beside someone else. Appearance alone never
            // confirms who someone is.
            let together = |detail: &str| {
                evidence
                    .iter()
                    .filter(|cite| cite["field"] == OBSERVATION)
                    .filter_map(|cite| cite["quote"].as_str())
                    .any(|quote| {
                        // A period inside "J. Kim" ends no sentence. One that ends the
                        // first of the two, as in "Kim Jr.", may.
                        let joined = |first: (usize, usize), second: (usize, usize)| {
                            first.1 <= second.0
                                && !quote[first.0..first.1].ends_with(evidence::SENTENCE_END)
                                && !quote[first.1..second.0].contains(evidence::SENTENCE_END)
                        };
                        let names = evidence::occurrences(quote, &claim.value);
                        evidence::occurrences(quote, detail).iter().any(|&detail| {
                            names
                                .iter()
                                .any(|&name| joined(name, detail) || joined(detail, name))
                        })
                    })
            };
            if !claim.identity_context.as_deref().is_some_and(together) {
                return Ok(Verdict::Uncertain);
            }
            Ok(Verdict::ConfirmIdentity(evidence))
        }
        "confirm_identity" => Err("only a provisional named person can be confirmed".into()),
        _ => Err("use one of the listed verdicts".into()),
    }
}

/// The quotes against a web finding, when each is from a page that it cites.
fn disproved(claim: &Claim, cites: &[Value], request: &Request) -> Option<Vec<Value>> {
    let excerpts = request.excerpts();
    let quotes: Option<Vec<_>> = cites
        .iter()
        .map(|cite| {
            let input = usize::try_from(cite["input"].as_u64()?).ok()?;
            let (_, page) = excerpts.iter().find(|(number, _)| *number == input)?;
            let quote = cite["quote"].as_str()?.trim();
            let start = page.excerpt.find(quote).filter(|_| !quote.is_empty())?;
            claim.web.contains(page).then(|| {
                json!({"key": page.key, "field": "web", "start": start,
                       "end": start + quote.len(), "quote": quote})
            })
        })
        .collect();
    quotes.filter(|quotes| (1..=MAX_EVIDENCE).contains(&quotes.len()))
}

/// At least one exact quote from the model's own observation of the image.
fn cited(cites: &[Value], inputs: &[Evidence]) -> Result<Vec<Value>, String> {
    let exact = |cite: &Value| {
        let input = inputs.get(usize::try_from(cite["input"].as_u64()?).ok()?)?;
        let quote = cite["quote"].as_str()?.trim();
        let start = input.text.find(quote).filter(|_| !quote.is_empty())?;
        Some(
            json!({"media": input.media, "version": input.version, "field": input.field,
            "start": input.offset + start, "end": input.offset + start + quote.len(), "quote": quote}),
        )
    };
    let evidence = cites
        .iter()
        .map(exact)
        .collect::<Option<Vec<_>>>()
        .filter(|_| cites.len() <= MAX_EVIDENCE)
        .ok_or("copy each quote word for word from its input")?;
    if !cites.iter().any(|cite| cite["input"] == 0) {
        return Err("quote your observation, input 0".into());
    }
    Ok(evidence)
}

/// What every image of an item says together. `image` is the position of the
/// reply that a change came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub verdict: Verdict,
    pub reason: String,
    pub image: usize,
    /// An image positively supports the claim.
    pub supported: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Combined {
    pub outcomes: Vec<Outcome>,
    pub additions: Vec<(Value, String, usize)>,
    pub merges: Vec<(Merged, usize)>,
}

/// Combine the checked replies, one per image. A photo has one.
pub fn combine(claims: &[Claim], replies: &[Checked]) -> Combined {
    let outcomes: Vec<_> = claims
        .iter()
        .enumerate()
        .map(|(position, claim)| outcome(claim, position, replies))
        .collect();
    let lower = |value: &Value| value.as_str().unwrap_or_default().to_lowercase();
    let mut additions: Vec<(Value, String, usize)> = Vec::new();
    let mut merges: Vec<(Merged, usize)> = Vec::new();
    for (image, reply) in replies.iter().enumerate() {
        for (finding, reason) in &reply.additions {
            let same = |other: &Value| {
                other["predicate"] == finding["predicate"]
                    && lower(&other["value"]) == lower(&finding["value"])
            };
            let corrected = outcomes
                .iter()
                .any(|outcome| matches!(&outcome.verdict, Verdict::Correct(value) if same(value)));
            if !corrected && !additions.iter().any(|(other, ..)| same(other)) {
                additions.push((finding.clone(), reason.clone(), image));
            }
        }
        for merge in &reply.merges {
            let (from, into, ..) = merge;
            let used = |i: &usize| {
                merges
                    .iter()
                    .any(|((other, kept, ..), _)| other == i || kept == i)
            };
            // Both findings must be visible somewhere, and no image may
            // contradict either.
            let agreed = [*from, *into].iter().all(|&i| {
                outcomes[i].supported
                    && replies.iter().all(|reply| {
                        !matches!(
                            reply.verdicts[i].0,
                            Verdict::Correct(_) | Verdict::Remove(_)
                        )
                    })
            });
            if agreed && !used(from) && !used(into) {
                merges.push((merge.clone(), image));
            }
        }
    }
    Combined {
        outcomes,
        additions,
        merges,
    }
}

fn outcome(claim: &Claim, position: usize, replies: &[Checked]) -> Outcome {
    let answer = |image: usize| &replies[image].verdicts[position];
    let all: Vec<_> = (0..replies.len()).collect();
    // A claim that cites no image is judged against all of them.
    let cited = if claim.frames.is_empty() {
        &all
    } else {
        &claim.frames
    };
    let first =
        |matches: &dyn Fn(&Verdict) -> bool| all.iter().copied().find(|&i| matches(&answer(i).0));
    let result = |image: usize, verdict: Verdict| Outcome {
        supported: verdict == Verdict::Keep,
        verdict,
        reason: answer(image).1.clone(),
        image,
    };
    let kept = |supported| Outcome {
        verdict: Verdict::Keep,
        reason: String::new(),
        image: 0,
        supported,
    };
    // An image alone cannot contradict saved metadata.
    let counts = |verdict: &Verdict| {
        let evidence = match verdict {
            Verdict::Correct(finding) => finding["evidence"].as_array(),
            Verdict::Remove(evidence) => Some(evidence),
            _ => return true,
        };
        !claim.saved_only
            || evidence.is_some_and(|cites| cites.iter().any(|cite| cite["field"] != OBSERVATION))
    };
    let corrected = |verdict: &Verdict| matches!(verdict, Verdict::Correct(_)) && counts(verdict);
    let removed = |verdict: &Verdict| matches!(verdict, Verdict::Remove(_)) && counts(verdict);
    if let Some(image) = first(&|verdict| matches!(verdict, Verdict::ConfirmIdentity(_)))
        && first(&|verdict| corrected(verdict) || removed(verdict)).is_none()
    {
        return result(image, answer(image).0.clone());
    }
    if first(&|verdict| matches!(verdict, Verdict::Keep | Verdict::ConfirmIdentity(_))).is_some() {
        return kept(true);
    }
    if all.iter().all(|&i| answer(i).0 == Verdict::NotShown) {
        return kept(false);
    }
    let values: std::collections::BTreeSet<_> = all
        .iter()
        .filter_map(|&i| match &answer(i).0 {
            verdict @ Verdict::Correct(finding) if corrected(verdict) => {
                Some(finding["value"].as_str().unwrap_or_default().to_lowercase())
            }
            _ => None,
        })
        .collect();
    if let Some(&image) = cited.iter().find(|&&i| corrected(&answer(i).0))
        && values.len() == 1
    {
        return result(image, answer(image).0.clone());
    }
    if cited.iter().all(|&i| removed(&answer(i).0)) {
        return result(cited[0], answer(cited[0]).0.clone());
    }
    if claim.saved_only {
        return kept(false);
    }
    let image = first(&|verdict| *verdict != Verdict::NotShown).unwrap_or_default();
    result(image, Verdict::Uncertain)
}

fn finding(
    predicate: &str,
    kind: &str,
    value: &str,
    subject: Option<&str>,
    cites: &[Value],
    inputs: &[Evidence],
    media: &str,
) -> Result<Value, String> {
    let mut claim =
        json!({"predicate": predicate, "type": kind, "value": value, "evidence": cites});
    if let Some(subject) = subject {
        claim["subject"] = json!(subject);
    }
    evidence::finding(&claim, inputs, media)
        .map_err(|rejection| format!("rejected by rule {}", rejection.rule))?
        .map(|(_, finding)| finding)
}

pub fn schema() -> Value {
    let object = |required: &[&str], properties: Value| json!({"type": "object", "additionalProperties": false, "required": required, "properties": properties});
    let text = json!({"type": "string"});
    let evidence = json!({"type": "array", "items": object(
        &["input", "quote"],
        json!({"input": {"type": "integer"}, "quote": text, "value_prefix": text}),
    )});
    object(
        &["observation", "verdicts", "additions", "merges"],
        json!({
            "observation": text,
            "verdicts": {"type": "array", "items": object(
                &["claim", "verdict", "reason"],
                json!({"claim": text, "verdict": {"type": "string", "enum":
                    ["keep", "correct", "remove", "uncertain", "confirm_identity", "not_shown"]},
                    "value": text, "clear": {"type": "boolean"}, "reason": text, "evidence": evidence}),
            )},
            "additions": {"type": "array", "items": object(
                &["predicate", "type", "value", "reason", "evidence"],
                json!({"predicate": text, "type": text, "value": text, "reason": text, "evidence": evidence}),
            )},
            "merges": {"type": "array", "items": object(
                &["from", "into", "reason", "evidence"],
                json!({"from": text, "into": text, "reason": text, "evidence": evidence}),
            )},
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        let claim = |predicate: &str, kind: &str, value: &str| Claim {
            predicate: predicate.into(),
            kind: kind.into(),
            value: value.into(),
            subject: None,
            provisional: false,
            evidence: vec![format!("A {value}.")],
            saved_only: false,
            identity_context: None,
            frames: vec![],
            web: vec![],
        };
        Request {
            dimensions: [512, 384],
            offset: None,
            position: 0,
            claims: vec![
                claim("depicts", "thing", "kayak"),
                claim("depicts", "thing", "canoe"),
                claim("shows_activity", "activity", "swimming"),
            ],
            inputs: vec![Evidence {
                media: "m".into(),
                version: "d1".into(),
                field: "description",
                text: "A kayak. A canoe. Someone swimming.".into(),
                offset: 0,
            }],
        }
    }

    fn reply(verdicts: Value, additions: Value, merges: Value) -> String {
        json!({"observation": "A red bicycle leans on a wall beside a dog.",
               "verdicts": verdicts, "additions": additions, "merges": merges})
        .to_string()
    }

    fn keep(claim: &str) -> Value {
        json!({"claim": claim, "verdict": "keep", "reason": "visible"})
    }

    #[test]
    fn accepts_each_verdict_and_returns_claim_order() {
        let checked = validate(
            &reply(
                json!([
                    {"claim": "c3", "verdict": "remove", "clear": true, "reason": "no water",
                     "evidence": [{"input": 0, "quote": "leans on a wall"}]},
                    {"claim": "c1", "verdict": "correct", "value": "bicycle", "clear": true,
                     "reason": "a bicycle", "evidence": [{"input": 0, "quote": "A red bicycle"}]},
                    keep("c2"),
                ]),
                json!([{"predicate": "depicts", "type": "thing", "value": "dog", "reason": "visible",
                        "evidence": [{"input": 0, "quote": "beside a dog"}]}]),
                json!([]),
            ),
            &request(),
        )
        .unwrap();
        let Verdict::Correct(finding) = &checked.verdicts[0].0 else {
            panic!("expected a correction")
        };
        assert_eq!(finding["value"], "bicycle");
        assert_eq!(finding["evidence"][0]["field"], OBSERVATION);
        assert_eq!(checked.verdicts[1].0, Verdict::Keep);
        let Verdict::Remove(evidence) = &checked.verdicts[2].0 else {
            panic!("expected a removal")
        };
        assert_eq!(evidence[0]["quote"], "leans on a wall");
        assert_eq!(checked.additions[0].0["value"], "dog");
    }

    #[test]
    fn a_detail_the_preview_may_hide_becomes_uncertain() {
        for clear in [json!(false), Value::Null] {
            let checked = validate(
                &reply(
                    json!([{"claim": "c1", "verdict": "remove", "clear": clear, "reason": "not seen"},
                           keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                ),
                &request(),
            )
            .unwrap();
            assert_eq!(checked.verdicts[0].0, Verdict::Uncertain);
        }
    }

    #[test]
    fn places_and_events_change_only_on_a_saved_text() {
        let mut request = request();
        request.claims[0].predicate = "taken_at".into();
        request.claims[0].kind = "place".into();
        request.inputs.push(Evidence {
            field: "title",
            version: "t1".into(),
            text: "Lunch by a wall".into(),
            ..request.inputs[0].clone()
        });
        request.inputs[0].text = "A kayak by a wall.".into();
        let cite = |input: usize| json!({"input": input, "quote": "a wall"});
        for (evidence, settled) in [
            (json!([cite(0)]), false),
            (json!([cite(0), cite(1)]), false),
            (json!([cite(0), cite(2)]), true),
        ] {
            for verdict in ["correct", "remove"] {
                let text = reply(
                    json!([{"claim": "c1", "verdict": verdict, "value": "wall", "clear": true,
                            "reason": "r", "evidence": evidence}, keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                );
                let checked = validate(&text, &request).unwrap().verdicts[0].0.clone();
                assert_eq!(
                    checked != Verdict::Uncertain,
                    settled,
                    "{verdict} {evidence}"
                );
            }
        }
    }

    #[test]
    fn web_findings_answer_to_their_own_excerpts() {
        let mut request = request();
        let page = |key: &str, excerpt: &str| Passage {
            key: key.into(),
            title: "Kayak".into(),
            excerpt: excerpt.into(),
        };
        let printed = page("a", "The kayak poster was printed in Oslo.");
        request.claims[1] = Claim {
            predicate: "located_in".into(),
            kind: "place".into(),
            value: "Oslo".into(),
            subject: Some("kayak".into()),
            provisional: true,
            saved_only: true,
            web: vec![printed.clone()],
            ..request.claims[1].clone()
        };
        request.claims[2] = Claim {
            predicate: "made_by".into(),
            kind: "thing".into(),
            value: "Lund".into(),
            web: vec![printed, page("b", "Lund built the kayak.")],
            ..request.claims[1].clone()
        };
        // Each excerpt is sent once, after the saved texts.
        let text = prompt(&request, None);
        assert_eq!(text.matches("printed in Oslo").count(), 1);
        assert!(text.contains(r#""web":[2]"#) && text.contains(r#""web":[2,3]"#));
        assert!(text.contains(r#""field":"web","input":3"#), "{text}");

        let check = |verdict: Value, merges: Value| {
            let mut verdict = verdict;
            verdict["claim"] = json!("c2");
            verdict["reason"] = json!("r");
            validate(
                &reply(json!([verdict, keep("c1"), keep("c3")]), json!([]), merges),
                &request,
            )
        };
        let against = |verdict: &str, clear: bool, evidence: Value| json!({"verdict": verdict, "value": "Bergen", "clear": clear, "evidence": evidence});
        let own = json!([{"input": 2, "quote": "printed in Oslo"}]);
        let removed = check(against("remove", true, own.clone()), json!([])).unwrap();
        assert_eq!(
            removed.verdicts[1].0,
            Verdict::Remove(vec![
                json!({"key": "a", "field": "web", "start": 21, "end": 36, "quote": "printed in Oslo"})
            ])
        );
        // Neither the image, a saved text nor another finding's page is about it.
        for (verdict, clear, evidence) in [
            ("remove", false, own.clone()),
            ("remove", true, json!([])),
            (
                "remove",
                true,
                json!([{"input": 0, "quote": "A red bicycle"}]),
            ),
            ("remove", true, json!([{"input": 1, "quote": "A canoe"}])),
            (
                "remove",
                true,
                json!([{"input": 3, "quote": "built the kayak"}]),
            ),
            ("remove", true, json!([{"input": 2, "quote": "not there"}])),
            ("correct", true, own),
            ("uncertain", true, json!([])),
        ] {
            let checked = check(against(verdict, clear, evidence.clone()), json!([])).unwrap();
            assert_eq!(
                checked.verdicts[1].0,
                Verdict::Uncertain,
                "{verdict} {evidence}"
            );
            // The doubt changes nothing, because a web finding is provisional.
            let outcome = &combine(&request.claims, &[checked]).outcomes[1];
            assert_eq!(outcome.verdict, Verdict::Keep);
        }
        assert_eq!(
            combine(&request.claims, &[removed]).outcomes[1].verdict,
            Verdict::Remove(vec![
                json!({"key": "a", "field": "web", "start": 21, "end": 36, "quote": "printed in Oslo"})
            ])
        );
        // What the web added is never merged away.
        let merge = json!([{"from": "c1", "into": "c3", "reason": "same",
            "evidence": [{"input": 0, "quote": "A red bicycle"}]}]);
        assert!(
            check(json!({"verdict": "keep"}), merge)
                .unwrap()
                .merges
                .is_empty()
        );
        // A page can't settle an ordinary finding.
        let page_only = reply(
            json!([{"claim": "c1", "verdict": "remove", "clear": true, "reason": "r",
                "evidence": [{"input": 0, "quote": "A red bicycle"}, {"input": 2, "quote": "printed in Oslo"}]},
                keep("c2"), keep("c3")]),
            json!([]),
            json!([]),
        );
        assert!(validate(&page_only, &request).is_err());
    }

    #[test]
    fn weak_changes_are_left_uncertain_instead_of_failing_the_item() {
        let mut request = request();
        for (field, text) in [("video_title", "A wall"), ("capture_date", "2026-06-01")] {
            request.inputs.push(Evidence {
                field,
                text: text.into(),
                ..request.inputs[0].clone()
            });
        }
        let mut check = |kind: &str,
                         value: &str,
                         verdict: &str,
                         new: &str,
                         input: usize,
                         quote: &str| {
            request.claims[0].kind = kind.into();
            request.claims[0].value = value.into();
            let text = reply(
                json!([{"claim": "c1", "verdict": verdict, "value": new, "clear": true, "reason": "r",
                    "evidence": [{"input": 0, "quote": "leans on a wall"}, {"input": input, "quote": quote}]},
                    keep("c2"), keep("c3")]),
                json!([]),
                json!([]),
            );
            validate(&text, &request).unwrap().verdicts[0].0.clone()
        };
        // A capture date or a video's title says nothing about a place.
        for verdict in ["correct", "remove"] {
            assert_eq!(
                check("place", "Harbor", verdict, "wall", 2, "A wall"),
                Verdict::Uncertain
            );
            assert_eq!(
                check("event", "Regatta", verdict, "wall", 3, "2026-06-01"),
                Verdict::Uncertain
            );
        }
        // A date is not contradicted by itself, only by another saved date.
        assert_eq!(
            check("date", "2026-06-01", "remove", "", 3, "2026-06-01"),
            Verdict::Uncertain
        );
        assert_ne!(
            check("date", "2026-06-02", "remove", "", 3, "2026-06-01"),
            Verdict::Uncertain
        );
        assert_eq!(
            check("people", "Alex", "correct", "Sam", 2, "A wall"),
            Verdict::Uncertain
        );
    }

    #[test]
    fn the_last_attempt_keeps_the_verdicts_that_hold() {
        let text = |verdicts: Value| reply(verdicts, json!([]), json!([]));
        let bad = json!({"claim": "c1", "verdict": "remove", "clear": true, "reason": "r",
            "evidence": [{"input": 0, "quote": "not there"}]});
        let whole = text(json!([bad, keep("c2"), keep("c3")]));
        assert!(validate(&whole, &request()).is_err());
        let settled = settle(&whole, &request()).unwrap();
        assert_eq!(settled.verdicts[0].0, Verdict::Uncertain);
        assert_eq!(settled.verdicts[1].0, Verdict::Keep);
        // A missing answer still fails the item.
        assert!(settle(&text(json!([bad, keep("c2")])), &request()).is_err());
    }

    #[test]
    fn more_detail_is_not_a_correction() {
        for (old, kept) in [("bicycle", true), ("cycle", false)] {
            let mut request = request();
            request.claims[0].value = old.into();
            let text = reply(
                json!([{"claim": "c1", "verdict": "correct", "value": "red bicycle", "clear": true,
                    "reason": "r", "evidence": [{"input": 0, "quote": "A red bicycle"}]}, keep("c2"), keep("c3")]),
                json!([]),
                json!([]),
            );
            let checked = validate(&text, &request).unwrap();
            assert_eq!(checked.verdicts[0].0 == Verdict::Keep, kept, "{old}");
        }
    }

    #[test]
    fn merges_need_evidence_and_never_join_people() {
        let mut request = request();
        let merges = |request: &Request, evidence: Value| {
            validate(
                &reply(
                    json!([keep("c1"), keep("c2"), keep("c3")]),
                    json!([]),
                    json!([{"from": "c1", "into": "c2", "reason": "same", "evidence": evidence}]),
                ),
                request,
            )
            .map(|checked| checked.merges.len())
        };
        let seen = json!([{"input": 0, "quote": "A red bicycle"}]);
        assert_eq!(merges(&request, seen.clone()), Ok(1));
        assert_eq!(merges(&request, json!([])), Ok(0));
        for (kind, expected) in [
            ("place", Ok(0)),
            ("event", Ok(0)),
            ("people", Err(())),
            ("date", Err(())),
            ("theme", Err(())),
        ] {
            for claim in &mut request.claims[..2] {
                claim.kind = kind.into();
            }
            assert_eq!(
                merges(&request, seen.clone()).map_err(|_| ()),
                expected,
                "{kind}"
            );
        }
    }

    #[test]
    fn rejects_incomplete_contradictory_and_unsupported_replies() {
        let all = || json!([keep("c1"), keep("c2"), keep("c3")]);
        let merge = |from: &str, into: &str| {
            json!([{"from": from, "into": into, "reason": "same",
                "evidence": [{"input": 0, "quote": "A red bicycle"}]}])
        };
        for (reply, problem) in [
            (
                reply(json!([keep("c1"), keep("c2")]), json!([]), json!([])),
                "c3 has no verdict",
            ),
            (
                reply(
                    json!([keep("c1"), keep("c1"), keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                ),
                "more than one",
            ),
            (
                reply(
                    json!([keep("c1"), keep("c2"), keep("c3"), keep("c9")]),
                    json!([]),
                    json!([]),
                ),
                "unknown claim",
            ),
            (
                reply(
                    json!([{"claim": "c1", "verdict": "not_shown", "reason": "r"}, keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                ),
                "listed verdicts",
            ),
            (
                reply(
                    json!([{"claim": "c1", "verdict": "confirm_identity", "reason": "r"}, keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                ),
                "provisional named person",
            ),
            (
                reply(
                    json!([{"claim": "c1", "verdict": "correct", "value": "boat", "clear": true, "reason": "r",
                "evidence": [{"input": 0, "quote": "A red bicycle"}]}, keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                ),
                "not in quote",
            ),
            // The saved description alone cannot show what the image contains.
            (
                reply(
                    json!([{"claim": "c1", "verdict": "remove", "clear": true, "reason": "r",
                "evidence": [{"input": 1, "quote": "A canoe"}]}, keep("c2"), keep("c3")]),
                    json!([]),
                    json!([]),
                ),
                "input 0",
            ),
            (reply(all(), json!([]), merge("c1", "c3")), "of one type"),
            (
                reply(
                    json!([{"claim": "c1", "verdict": "remove", "clear": true, "reason": "r",
                "evidence": [{"input": 0, "quote": "a wall"}]}, keep("c2"), keep("c3")]),
                    json!([]),
                    merge("c1", "c2"),
                ),
                "contradicts",
            ),
            ("not json".into(), "one JSON object"),
            (
                reply(
                    all(),
                    json!([{"predicate": "depicts", "type": "thing", "value": "dog", "evidence": []}]),
                    json!([]),
                ),
                "missing field `reason`",
            ),
        ] {
            let problems = validate(&reply, &request()).unwrap_err();
            assert!(
                problems.iter().any(|p| p.contains(problem)),
                "{problem}: {problems:?}"
            );
        }
        let merges = validate(&reply(all(), json!([]), merge("c2", "c1")), &request())
            .unwrap()
            .merges;
        let [(1, 0, reason, evidence)] = merges.as_slice() else {
            panic!("{merges:?}")
        };
        assert_eq!(reason, "same");
        assert_eq!(evidence[0]["quote"], "A red bicycle");
        // The last attempt leaves out a wrong merge and keeps the verdicts.
        for (from, into) in [("c1", "c1"), ("c1", "c9")] {
            let wrong = reply(all(), json!([]), merge(from, into));
            assert!(validate(&wrong, &request()).is_err());
            let settled = settle(&wrong, &request()).unwrap();
            assert_eq!((settled.verdicts.len(), settled.merges.len()), (3, 0));
        }
    }

    #[test]
    fn leaves_out_unverified_named_and_repeated_additions() {
        let add = |kind: &str, value: &str, quote: &str| {
            json!({"predicate": "depicts", "type": kind, "value": value, "reason": "r",
                   "evidence": [{"input": 0, "quote": quote}]})
        };
        let checked = validate(
            &reply(
                json!([keep("c1"), keep("c2"), keep("c3")]),
                json!([
                    add("thing", "dog", "beside a dog"),
                    add("thing", "tan dog", "beside a dog"),
                    add("people", "Alex", "beside a dog"),
                    add("thing", "kayak", "A red bicycle")
                ]),
                json!([]),
            ),
            &request(),
        )
        .unwrap();
        assert_eq!(checked.additions.len(), 1);
        assert_eq!(checked.additions[0].0["value"], "dog");
    }

    #[test]
    fn confirming_a_person_needs_the_name_and_the_detail_in_view() {
        let mut request = request();
        request.claims[0] = Claim {
            kind: "people".into(),
            value: "Alex".into(),
            provisional: true,
            identity_context: Some("Harbor Rowing".into()),
            ..request.claims[0].clone()
        };
        let confirm = |quote: &str| {
            let text = json!({"observation": "A person whose badge reads Alex, Harbor Rowing.",
                "verdicts": [{"claim": "c1", "verdict": "confirm_identity", "reason": "badge",
                    "evidence": [{"input": 0, "quote": quote}]}, keep("c2"), keep("c3")]});
            validate(&text.to_string(), &request).unwrap().verdicts[0]
                .0
                .clone()
        };
        assert!(matches!(
            confirm("badge reads Alex, Harbor Rowing"),
            Verdict::ConfirmIdentity(_)
        ));
        assert_eq!(confirm("badge reads Alex"), Verdict::Uncertain);
        assert_eq!(confirm("A person"), Verdict::Uncertain);
        // A name on a sign beside the person says nothing about them, whether the
        // two are quoted apart or as one passage.
        let sign = "A sign reads Alex. A person wears a Harbor Rowing shirt.";
        for quotes in [&["A sign reads Alex", "a Harbor Rowing shirt"][..], &[sign]] {
            let evidence: Vec<_> = quotes
                .iter()
                .map(|quote| json!({"input": 0, "quote": quote}))
                .collect();
            let text = json!({"observation": sign, "verdicts": [{"claim": "c1",
                "verdict": "confirm_identity", "reason": "sign", "evidence": evidence}, keep("c2"), keep("c3")]});
            let checked = validate(&text.to_string(), &request).unwrap();
            assert_eq!(checked.verdicts[0].0, Verdict::Uncertain, "{quotes:?}");
        }
        // Without a saved detail, the name alone is not enough.
        let detail = request.claims[0].identity_context.take();
        let text = json!({"observation": "A person whose badge reads Alex.", "verdicts": [{"claim": "c1",
            "verdict": "confirm_identity", "reason": "badge",
            "evidence": [{"input": 0, "quote": "A person whose badge reads Alex"}]}, keep("c2"), keep("c3")]});
        let checked = validate(&text.to_string(), &request).unwrap();
        assert_eq!(checked.verdicts[0].0, Verdict::Uncertain);
        request.claims[0].identity_context = detail;
        // A period inside the name or the detail does not end the sentence. One that
        // ends the name may, so it is not enough.
        for (name, detail, observation, confirmed) in [
            ("J. Kim", "bib No. 12", "J. Kim runs with bib No. 12.", true),
            (
                "J. Kim",
                "bib No. 12",
                "A sign reads J. Kim. A person wears bib No. 12.",
                false,
            ),
            (
                "Kim Jr.",
                "bib 12",
                "A sign reads Kim Jr. A person wears bib 12.",
                false,
            ),
        ] {
            request.claims[0].value = name.into();
            request.claims[0].identity_context = Some(detail.into());
            let text = json!({"observation": observation, "verdicts": [{"claim": "c1",
                "verdict": "confirm_identity", "reason": "text",
                "evidence": [{"input": 0, "quote": observation}]}, keep("c2"), keep("c3")]});
            let checked = validate(&text.to_string(), &request).unwrap();
            let verdict = &checked.verdicts[0].0;
            assert_eq!(
                matches!(verdict, Verdict::ConfirmIdentity(_)),
                confirmed,
                "{observation}"
            );
        }
        request.claims[0].identity_context = Some("Harbor Rowing".into());
        // Part of a word, or of the detail itself, is not the name.
        for name in ["Lex", "Harbor"] {
            request.claims[0].value = name.into();
            let text = json!({"observation": "A person whose badge reads Alex, Harbor Rowing.",
                "verdicts": [{"claim": "c1", "verdict": "confirm_identity", "reason": "badge",
                    "evidence": [{"input": 0, "quote": "badge reads Alex, Harbor Rowing"}]}, keep("c2"), keep("c3")]});
            let checked = validate(&text.to_string(), &request).unwrap();
            assert_eq!(checked.verdicts[0].0, Verdict::Uncertain, "{name}");
        }
    }

    #[test]
    fn frames_combine_by_the_cited_images() {
        let correct = |value: &str| {
            Verdict::Correct(
                json!({"predicate": "depicts", "value": value, "evidence": [{"field": OBSERVATION}]}),
            )
        };
        let remove = || Verdict::Remove(vec![json!({"field": OBSERVATION})]);
        let run = |cites: &[usize], saved_only: bool, frames: Vec<Verdict>| {
            let claim = Claim {
                frames: cites.to_vec(),
                saved_only,
                ..request().claims[0].clone()
            };
            let replies: Vec<_> = frames
                .into_iter()
                .map(|verdict| Checked {
                    observation: "o".into(),
                    verdicts: vec![(verdict, "r".into())],
                    additions: vec![],
                    merges: vec![],
                })
                .collect();
            combine(&[claim], &replies).outcomes.remove(0)
        };
        use Verdict::{Keep, NotShown, Uncertain};
        for (cites, frames, expected) in [
            (vec![0], vec![remove(), Keep], Keep),
            (vec![0], vec![NotShown, NotShown], Keep),
            (vec![0], vec![correct("dog"), NotShown], correct("dog")),
            (
                vec![0, 1],
                vec![correct("dog"), correct("Dog")],
                correct("dog"),
            ),
            (vec![0, 1], vec![correct("dog"), correct("cat")], Uncertain),
            // Only an image that the claim cites can correct it.
            (vec![1], vec![correct("dog"), NotShown], Uncertain),
            (vec![0], vec![remove(), NotShown], remove()),
            (vec![0, 1], vec![remove(), NotShown], Uncertain),
            (vec![], vec![remove(), remove()], remove()),
            (vec![], vec![Uncertain, NotShown], Uncertain),
        ] {
            assert_eq!(
                run(&cites, false, frames.clone()).verdict,
                expected,
                "{cites:?} {frames:?}"
            );
        }
        assert!(!run(&[0], false, vec![NotShown]).supported);
        // A capture date outlives an image that seems to disagree.
        assert_eq!(run(&[], true, vec![remove(), Uncertain]).verdict, Keep);
        assert_eq!(
            run(
                &[],
                true,
                vec![Verdict::Remove(vec![json!({"field": "capture_date"})])]
            )
            .verdict,
            Verdict::Remove(vec![json!({"field": "capture_date"})])
        );
    }

    #[test]
    fn a_merge_needs_both_findings_in_view_and_no_contradiction() {
        let claims = &request().claims[..2];
        let frame = |a: Verdict, b: Verdict, merges: Vec<Merged>| Checked {
            observation: "o".into(),
            verdicts: vec![(a, "r".into()), (b, "r".into())],
            additions: vec![],
            merges,
        };
        let proposal = || vec![(0, 1, "same".to_owned(), vec![])];
        let merged = |frames: &[Checked]| combine(claims, frames).merges.len();
        use Verdict::{Keep, NotShown};
        assert_eq!(merged(&[frame(Keep, Keep, proposal())]), 1);
        assert_eq!(merged(&[frame(Keep, NotShown, proposal())]), 0);
        assert_eq!(
            merged(&[
                frame(Keep, Keep, proposal()),
                frame(Verdict::Remove(vec![]), Keep, vec![])
            ]),
            0
        );
    }

    #[test]
    fn prompts_carry_the_size_and_the_frame_rule_only_for_frames() {
        let mut request = request();
        let text = prompt(&request, None);
        assert!(text.contains("512 by 384") && text.contains("\"claim\":\"c3\""));
        assert!(!text.contains("not_shown"));
        request.offset = Offset::new(2, 1);
        assert!(
            prompt(&request, Some(("{}", &["c1 has no verdict".into()]))).contains("not_shown")
        );
        // Each finding says whether it was written about this frame.
        (request.position, request.claims[0].frames) = (1, vec![1, 2]);
        request.claims[1].frames = vec![0];
        let text = prompt(&request, None);
        assert_eq!(text.matches("\"frame\":\"this\"").count(), 1);
        assert_eq!(text.matches("\"frame\":\"other\"").count(), 1);
        let frame = reply(
            json!([{"claim": "c1", "verdict": "not_shown", "reason": "r"}, keep("c2"), keep("c3")]),
            json!([]),
            json!([]),
        );
        assert_eq!(
            validate(&frame, &request).unwrap().verdicts[0].0,
            Verdict::NotShown
        );
    }
}
