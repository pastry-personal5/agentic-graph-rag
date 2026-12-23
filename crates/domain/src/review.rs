//! The Review contract: one image and an item's saved claims in, one checked
//! verdict per claim out. The model proposes and this module decides what a
//! verdict may become.

use crate::{
    evidence::{self, Evidence, MAX_EVIDENCE, PREDICATES},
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
}

/// One image to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub dimensions: [usize; 2],
    pub offset: Option<Offset>,
    pub claims: Vec<Claim>,
    /// Saved texts, the reviewed item's first. Numbered from 1 in the request,
    /// because 0 is the model's own observation.
    pub inputs: Vec<Evidence>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Keep,
    /// A video frame that says nothing about the claim.
    NotShown,
    /// The checked replacement, in the form that Analyze publishes.
    Correct(Value),
    Remove,
    Uncertain,
    ConfirmIdentity,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub observation: String,
    /// In claim order, with the model's reason.
    pub verdicts: Vec<(Verdict, String)>,
    pub additions: Vec<(Value, String)>,
    /// Claim positions to retire and to keep, with the reason.
    pub merges: Vec<(usize, usize, String)>,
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
}

fn handle(position: usize) -> String {
    format!("c{}", position + 1)
}

pub fn prompt(request: &Request, feedback: Option<(&str, &[String])>) -> String {
    let claims: Vec<_> = request
        .claims
        .iter()
        .enumerate()
        .map(|(i, claim)| {
            json!({"claim": handle(i), "predicate": claim.predicate, "type": claim.kind,
                   "value": claim.value, "subject": claim.subject,
                   "provisional": claim.provisional, "evidence": claim.evidence})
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
        .collect();
    let mut text = prompts::render(
        &PROMPT.template,
        &[
            ("width", &request.dimensions[0].to_string()),
            ("height", &request.dimensions[1].to_string()),
            ("claims", &json!(claims).to_string()),
            ("inputs", &json!(inputs).to_string()),
            ("pairs", &json!(PREDICATES).to_string()),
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
            problems.push(format!("{}: {problem}", answer.claim));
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

    let mut merges: Vec<(usize, usize, String)> = Vec::new();
    for merge in &reply.merges {
        let label = format!("merge {} into {}", merge.from, merge.into);
        let (Some(&from), Some(&into)) = (handles.get(&merge.from), handles.get(&merge.into))
        else {
            problems.push(format!("{label}: unknown claim handle"));
            continue;
        };
        let (a, b) = (&request.claims[from], &request.claims[into]);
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
            .any(|(other, kept, _)| *other == from || *other == into || *kept == from)
        {
            problems.push(format!("{label}: a finding is merged twice"));
        } else {
            merges.push((from, into, merge.reason.trim().to_owned()));
        }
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
    match answer.verdict.as_str() {
        "keep" => Ok(Verdict::Keep),
        "uncertain" => Ok(Verdict::Uncertain),
        "not_shown" if request.offset.is_some() => Ok(Verdict::NotShown),
        // A preview cannot show that a small detail is absent.
        "correct" | "remove" if answer.clear != Some(true) => Ok(Verdict::Uncertain),
        "correct" => {
            let value = answer.value.as_deref().ok_or("give the corrected value")?;
            if value.to_lowercase() == claim.value.to_lowercase() {
                return Err("the corrected value is unchanged; use keep".into());
            }
            finding(
                &claim.predicate,
                &claim.kind,
                value,
                claim.subject.as_deref(),
                cites,
                inputs,
                media,
            )
            .map(Verdict::Correct)
        }
        "remove" => cited(cites, inputs).map(|()| Verdict::Remove),
        "confirm_identity"
            if claim.kind == "people" && claim.value != "people" && claim.provisional =>
        {
            cited(cites, inputs).map(|()| Verdict::ConfirmIdentity)
        }
        "confirm_identity" => Err("only a provisional named person can be confirmed".into()),
        _ => Err("use one of the listed verdicts".into()),
    }
}

/// At least one exact quote from the model's own observation of the image.
fn cited(cites: &[Value], inputs: &[Evidence]) -> Result<(), String> {
    let exact = |cite: &Value| {
        let input = cite["input"]
            .as_u64()
            .and_then(|i| inputs.get(usize::try_from(i).ok()?));
        let quote = cite["quote"].as_str().unwrap_or_default().trim();
        input.is_some_and(|input| !quote.is_empty() && input.text.contains(quote))
    };
    if cites.len() > MAX_EVIDENCE || !cites.iter().all(exact) {
        return Err("copy each quote word for word from its input".into());
    }
    if !cites.iter().any(|cite| cite["input"] == 0) {
        return Err("quote your observation, input 0".into());
    }
    Ok(())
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
                &["from", "into", "reason"],
                json!({"from": text, "into": text, "reason": text}),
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
        };
        Request {
            dimensions: [512, 384],
            offset: None,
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
        assert_eq!(checked.verdicts[2].0, Verdict::Remove);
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
    fn rejects_incomplete_contradictory_and_unsupported_replies() {
        let all = || json!([keep("c1"), keep("c2"), keep("c3")]);
        let merge =
            |from: &str, into: &str| json!([{"from": from, "into": into, "reason": "same"}]);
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
        assert_eq!(
            validate(&reply(all(), json!([]), merge("c2", "c1")), &request())
                .unwrap()
                .merges,
            [(1, 0, "same".to_owned())]
        );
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
    fn prompts_carry_the_size_and_the_frame_rule_only_for_frames() {
        let mut request = request();
        let text = prompt(&request, None);
        assert!(text.contains("512 by 384") && text.contains("\"claim\":\"c3\""));
        assert!(!text.contains("not_shown"));
        request.offset = Offset::new(2, 1);
        assert!(
            prompt(&request, Some(("{}", &["c1 has no verdict".into()]))).contains("not_shown")
        );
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
