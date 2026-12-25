//! Live image checks for Review on a labeled synthetic set. The set comes from
//! `tests/fixtures/review/generate.py` and the production thumbnail recipe.
use super::*;
use agr_domain::{
    evidence::Evidence,
    jobs::tasks::ATTEMPTS,
    media::Offset,
    review::{Claim, Passage, Request as Item, Verdict},
};
use agr_platform::testing::TempDirectory;
use std::{
    collections::BTreeMap,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

fn item(case: &Value, dimensions: [usize; 2]) -> Item {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let mut inputs = vec![("description", text(&case["description"]))];
    if let Some(date) = case["capture_date"].as_str() {
        inputs.push(("capture_date", date.into()));
    }
    Item {
        dimensions,
        offset: case["offset"]
            .as_i64()
            .map(|seconds| Offset::new(seconds, 1).unwrap()),
        position: 0,
        claims: case["claims"]
            .as_array()
            .unwrap()
            .iter()
            .map(|claim| Claim {
                predicate: text(&claim["predicate"]),
                kind: text(&claim["type"]),
                value: text(&claim["value"]),
                subject: claim["subject"].as_str().map(str::to_owned),
                provisional: matches!(claim["type"].as_str(), Some("place" | "event"))
                    || claim["excerpt"].is_string()
                    || claim["identity_context"].is_string(),
                evidence: vec![text(&claim["evidence"])],
                saved_only: claim["excerpt"].is_string(),
                web: claim["excerpt"]
                    .as_str()
                    .map(|excerpt| Passage {
                        key: excerpt.into(),
                        title: text(&claim["title"]),
                        excerpt: excerpt.into(),
                    })
                    .into_iter()
                    .collect(),
                identity_context: claim["identity_context"].as_str().map(str::to_owned),
                // The image is the first of two frames.
                frames: if case["offset"].is_null() {
                    vec![]
                } else {
                    vec![usize::from(claim["class"] == "elsewhere")]
                },
            })
            .collect(),
        inputs: inputs
            .into_iter()
            .map(|(field, text)| Evidence {
                media: "fixture".into(),
                version: "1".into(),
                field,
                text,
                offset: 0,
            })
            .collect(),
    }
}

/// Prints one JSON line per case and a summary by claim class. The owner sets
/// the acceptable error rates, so only the request path itself is asserted.
#[test]
#[ignore = "requires oMLX and a generated Review set in AGR_FIXTURE_REVIEW"]
fn omlx_measures_review_image_checks() {
    let root = PathBuf::from(std::env::var("AGR_FIXTURE_REVIEW").unwrap());
    let cases: Value = serde_json::from_slice(&fs::read(root.join("cases.json")).unwrap()).unwrap();
    let directory = TempDirectory::new();
    let mut saved = Preferences::default();
    let mut backend = Backend::new("fixture-review".into(), Kind::Omlx);
    backend.alias = "fixture-review".into();
    backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
    saved.put_backend(backend.clone());
    saved.assign(Task::ReviewTriples, &backend.id);
    saved.set_model(
        Task::ReviewTriples,
        &std::env::var("AGR_FIXTURE_OMLX_MODEL")
            .unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp".into()),
        None,
    );
    if let Ok(effort) = std::env::var("AGR_FIXTURE_OMLX_EFFORT") {
        saved.set_effort(Task::ReviewTriples, Effort::parse(&effort).unwrap());
    }
    preferences::save(&directory.0, &saved, preferences::FileState::Ready).unwrap();
    let service = Service::new(
        directory.0.clone(),
        directory.0.join("global_config.yaml"),
        Weak::new(),
    )
    .unwrap();
    let profile = ai::dispatch_profile(
        None,
        &saved,
        Task::ReviewTriples,
        |profile| service.support(profile).support,
        &Task::ALL,
    )
    .unwrap();
    let cancel = Cancel::default();
    // class -> verdict -> count
    let mut classes: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    let (mut answered, mut first, mut found, mut missing) = (0, 0, 0, 0);
    let check = |case: &Value| {
        let name = case["name"].as_str().unwrap();
        let jpeg = fs::read(root.join("previews").join(format!("{name}.png"))).unwrap();
        let size = |i: usize| case["preview"][i].as_u64().unwrap() as usize;
        let item = item(case, [size(0), size(1)]);
        let mut feedback = None;
        let mut checked = None;
        let mut attempts = 0;
        let started = std::time::Instant::now();
        while attempts < ATTEMPTS && checked.is_none() {
            attempts += 1;
            let context = Context {
                library: "fixture".into(),
                run: name.into(),
                attempt: Some(format!("{name}#{attempts}")),
                stage: "task".into(),
                job: None,
                item: None,
                media: Vec::new(),
                binding: Value::Null,
            };
            let call = Call::Review {
                profile: profile.clone(),
                jpeg: jpeg.clone(),
                request: Box::new(item.clone()),
                feedback: feedback.take(),
                signature: name.into(),
                provider_version: None,
            };
            let Reply::Answer(answer) = service.send(&context, &call, &cancel).0 else {
                println!(
                    "{}",
                    json!({"case": name, "attempt": attempts, "error": "no answer"})
                );
                continue;
            };
            let answer: Value = serde_json::from_str(&answer).unwrap();
            let reply = answer["reply"].as_str().unwrap().to_owned();
            match review::validate(&reply, &item) {
                Ok(result) => checked = Some((result, reply)),
                Err(problems) => {
                    println!(
                        "{}",
                        json!({"case": name, "attempt": attempts, "problems": problems, "reply": reply})
                    );
                    feedback = Some((reply, problems));
                }
            }
        }
        checked.map(|(checked, reply)| (checked, reply, attempts, started.elapsed().as_secs()))
    };
    // Two at once, as in the recorded M24 results.
    let list = cases.as_array().unwrap();
    let next = AtomicUsize::new(0);
    let results: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some(case) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                        done.push((case, check(case)));
                    }
                    done
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    for (case, checked) in results {
        let name = case["name"].as_str().unwrap();
        let Some((checked, reply, attempts, seconds)) = checked else {
            continue;
        };
        answered += 1;
        first += usize::from(attempts == 1);
        let mut rows = Vec::new();
        for ((verdict, reason), claim) in checked
            .verdicts
            .iter()
            .zip(case["claims"].as_array().unwrap())
        {
            let (code, value) = match verdict {
                Verdict::Keep => ("keep", None),
                Verdict::NotShown => ("not_shown", None),
                Verdict::Correct(finding) => ("correct", finding["value"].as_str()),
                Verdict::Remove(_) => ("remove", None),
                Verdict::Uncertain => ("uncertain", None),
                Verdict::ConfirmIdentity(_) => ("confirm_identity", None),
            };
            *classes
                .entry(claim["class"].as_str().unwrap().into())
                .or_default()
                .entry(code)
                .or_default() += 1;
            rows.push(json!({"class": claim["class"], "claim": claim["value"], "verdict": code, "value": value, "reason": reason}));
        }
        let added: Vec<_> = checked
            .additions
            .iter()
            .map(|(finding, _)| finding["value"].as_str().unwrap().to_lowercase())
            .collect();
        for words in case["missing"].as_array().unwrap() {
            missing += 1;
            found += usize::from(words.as_array().unwrap().iter().any(|word| {
                added
                    .iter()
                    .any(|value| value.contains(word.as_str().unwrap()))
            }));
        }
        println!(
            "{}",
            json!({"case": name, "attempts": attempts, "seconds": seconds,
            "verdicts": rows, "added": added, "merges": checked.merges.len(),
            "observation": checked.observation, "raw": serde_json::from_str::<Value>(&reply).ok()})
        );
    }
    println!(
        "{}",
        json!({"model": profile.model, "effort": profile.effort.as_ref().map(Effort::code),
        "prompt": review::PROMPT.version, "cases": list.len(), "answered": answered,
        "first_attempt": first, "classes": classes, "missing": missing, "missing_found": found})
    );
    assert!(answered > 0, "no case got a valid reply");
}
