//! Resolve transient extraction slots against durable owner decisions, and
//! against review fixes while the item they checked is unchanged.

use crate::{Failure, analysis::REVISION, neo4j::Transaction};
use agr_domain::import::Digest;
use serde_json::{Value, json};

pub(crate) fn reconcile(
    tx: &Transaction<'_>,
    media: &Value,
    findings: &mut [Value],
) -> Result<(), Failure> {
    let rows = tx.run(
        &format!(
            "MATCH (m:AGRMedia {{id:$media}})<-[:AGR_CLAIM_OF]-(c:AGRClaim {{effective:true}})
             WHERE c.origin = 'owner' OR (c.origin = 'review' AND c.source_revision = {REVISION}
                 AND c.description = m.current_description_id)
             OPTIONAL MATCH (c)-[:AGR_CLAIM_VALUE]->(v:AGRClaimValue)
             OPTIONAL MATCH (c)-[:AGR_CLAIM_SUBJECT]->(s:AGRClaimValue)
             RETURN {{slot:c.slot, predicate:c.predicate, kind:v.kind, value:coalesce(v.owner_name,v.text), text:v.text,
                     subject:s.key, key:v.key, review:c.origin = 'review', rejected:coalesce(c.rejected,false),
                     web:EXISTS {{ (c)-[:AGR_SUPERSEDES*1..]->(:AGRClaim)-[:AGR_CITES_WEB]->() }},
                     anchors:COLLECT {{
                         MATCH (c)-[:AGR_SUPERSEDES*1..]->(prior:AGRClaim {{origin:'ai'}})
                               -[cite:AGR_CITES]->(m)
                         RETURN DISTINCT cite {{.version, .field, .start, .end, .quote}}
                     }}}}"
        ),
        json!({"media":media}),
    )?;
    if rows.is_empty() {
        return Ok(());
    }
    let controls: Vec<_> = rows.iter().map(|row| &row[0]).collect();
    let removed = follow_events(&controls, media, findings);
    follow_subjects(&controls, media, findings);
    let mut matches: Vec<_> = findings
        .iter()
        .map(|finding| classify(&controls, media, finding))
        .collect();
    // Across source versions, one owner slot must not absorb multiple candidate occurrences.
    for id in matches
        .iter()
        .filter_map(|entry| entry.matched.as_ref())
        .cloned()
        .collect::<Vec<_>>()
    {
        if matches
            .iter()
            .filter(|entry| entry.matched.as_ref() == Some(&id))
            .count()
            > 1
        {
            for entry in &mut matches {
                if entry.matched.as_ref() == Some(&id) && !entry.exact {
                    entry.matched = None;
                    entry.unresolved.push(id.clone());
                }
            }
        }
    }
    let resolved: Vec<_> = matches
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| entry.matched.clone().map(|slot| (index, slot)))
        .collect();
    for (index, entry) in matches.iter_mut().enumerate() {
        entry.unresolved.retain(|slot| {
            !resolved.iter().any(|(other, known)| {
                known == slot && separate_evidence(media, &findings[index], &findings[*other])
            })
        });
    }
    for (finding, result) in findings.iter_mut().zip(matches) {
        if let Some(slot) = result.matched {
            finding["slot"] = slot;
        } else if controls
            .iter()
            .any(|control| control["slot"] == finding["slot"])
        {
            // A coincidentally reused extraction key must not claim an owner slot.
            let input = json!([finding["slot"], finding["evidence"]]);
            finding["slot"] = json!(Digest::of(input.to_string().as_bytes()).to_string());
        }
        finding["unresolved"] = json!(result.unresolved);
    }
    for (index, slot) in removed {
        let unresolved = findings[index]["unresolved"].as_array_mut();
        unresolved.ok_or(Failure::Protocol)?.push(slot);
    }
    Ok(())
}

/// Point new locations at the event that a review corrected or merged. Returns
/// those of a removed event, with its slot: they cannot be effective.
fn follow_events(
    controls: &[&Value],
    media: &Value,
    findings: &mut [Value],
) -> Vec<(usize, Value)> {
    let events: Vec<_> = findings
        .iter()
        .filter(|finding| finding["predicate"] == "taken_during")
        .filter_map(|finding| {
            let slot = classify(controls, media, finding).matched?;
            let fix = controls
                .iter()
                .find(|control| control["slot"] == slot && control["review"] == true)?;
            Some((finding["value_key"].clone(), *fix))
        })
        .collect();
    let mut removed = Vec::new();
    for (index, finding) in findings.iter_mut().enumerate() {
        let Some((_, fix)) = events
            .iter()
            .find(|(key, _)| !key.is_null() && finding["subject_key"] == *key)
        else {
            continue;
        };
        if fix["rejected"] == true {
            removed.push((index, fix["slot"].clone()));
        } else {
            finding["subject_key"] = fix["key"].clone();
        }
    }
    removed
}

/// Point new place and maker links at the claim that the item keeps showing for
/// their subject. One that a decision changed or removed takes its links with it.
fn follow_subjects(controls: &[&Value], media: &Value, findings: &mut [Value]) {
    let held: Vec<_> = findings
        .iter()
        .filter(|finding| finding["predicate"] == "depicts" || finding["predicate"] == "taken_at")
        .filter_map(|finding| {
            let Match {
                matched,
                unresolved,
                ..
            } = classify(controls, media, finding);
            let control = controls.iter().find(|control| {
                (matched.as_ref() == Some(&control["slot"])
                    || unresolved.contains(&control["slot"]))
                    && control["rejected"] != true
                    && (same_text(&control["value"], &finding["value"])
                        || same_text(&control["text"], &finding["value"]))
            })?;
            Some((finding["value_key"].clone(), control["key"].clone()))
        })
        .collect();
    for finding in findings
        .iter_mut()
        .filter(|finding| finding["predicate"] == "located_in" || finding["predicate"] == "made_by")
    {
        if let Some((_, key)) = held.iter().find(|(key, _)| *key == finding["subject_key"]) {
            finding["subject_key"] = key.clone();
        }
    }
}

fn same_text(left: &Value, right: &Value) -> bool {
    left.as_str().map(str::to_lowercase) == right.as_str().map(str::to_lowercase)
}

/// A name confirmed on the web cites the label that it names, so the two share
/// a citation without being one occurrence.
fn label_and_name(control: &Value, finding: &Value) -> bool {
    finding["predicate"] == "depicts"
        && match (control["web"] == true, !finding["web"].is_null()) {
            (true, false) => !same_text(&control["value"], &finding["value"]),
            // A label that a decision changed or removed gains no name.
            (false, true) => {
                control["rejected"] != true
                    && same_text(&control["value"], &finding["evidence"][0]["quote"])
            }
            _ => false,
        }
}

/// Two citations can distinguish occurrences once the corrected one is found
/// in the same saved version.
fn separate_evidence(media: &Value, candidate: &Value, matched: &Value) -> bool {
    let mut comparable = false;
    for left in primary_citations(media, candidate) {
        for right in primary_citations(media, matched) {
            if left["version"] == right["version"] && left["field"] == right["field"] {
                comparable = true;
                if left["start"].as_u64() < right["end"].as_u64()
                    && right["start"].as_u64() < left["end"].as_u64()
                {
                    return false;
                }
            }
        }
    }
    comparable
}

fn primary_citations<'a>(media: &'a Value, finding: &'a Value) -> impl Iterator<Item = &'a Value> {
    finding["evidence"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|citation| citation["media"] == *media)
}

#[derive(Default)]
struct Match {
    matched: Option<Value>,
    unresolved: Vec<Value>,
    exact: bool,
}

fn classify(controls: &[&Value], media: &Value, finding: &Value) -> Match {
    let evidence: Vec<_> = primary_citations(media, finding).collect();
    if let Some(control) = controls.iter().find(|control| {
        control["slot"] == finding["slot"]
            && (finding["kind"] == "date"
                || control["anchors"].as_array().is_none_or(Vec::is_empty)
                || control["anchors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|old| {
                        evidence.iter().any(|new| {
                            old["version"] == new["version"]
                                && old["field"] == new["field"]
                                && old["start"] == new["start"]
                                && old["end"] == new["end"]
                        })
                    }))
    }) {
        return Match {
            matched: Some(control["slot"].clone()),
            exact: true,
            ..Match::default()
        };
    }
    let mut matched = vec![];
    let mut unresolved = vec![];
    for control in controls.iter().filter(|control| {
        control["predicate"] == finding["predicate"]
            && control["kind"] == finding["kind"]
            && (control["subject"].is_null() == finding["subject"].is_null())
            && !label_and_name(control, finding)
    }) {
        let citations: Vec<_> = control["anchors"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let same_subject = control["subject"] == finding["subject_key"];
        let same_occurrence = same_subject
            && citations.iter().any(|old| {
                evidence.iter().any(|new| {
                    old["field"] == new["field"]
                        && if old["version"] == new["version"] {
                            old["start"] == new["start"] && old["end"] == new["end"]
                        } else {
                            old["quote"] == new["quote"]
                                && old["quote"].as_str().is_some_and(|quote| !quote.is_empty())
                        }
                })
            });
        if same_occurrence
            || same_subject
                && citations.is_empty()
                && same_text(&control["value"], &finding["value"])
        {
            matched.push(control["slot"].clone());
        } else if citations.iter().any(|old| {
            evidence.iter().any(|new| {
                old["field"] == new["field"]
                    && (old["version"] != new["version"]
                        || (old["start"].as_u64() < new["end"].as_u64()
                            && new["start"].as_u64() < old["end"].as_u64()))
            })
        }) {
            unresolved.push(control["slot"].clone());
        }
    }
    if matched.len() == 1 {
        Match {
            matched: matched.pop(),
            ..Match::default()
        }
    } else {
        unresolved.extend(matched);
        Match {
            unresolved,
            ..Match::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrected_occurrence_survives_shift_and_ambiguity() {
        let citation = |version: &str, start: u64, quote: &str| {
            json!({
                "media":"photo", "field":"description", "version":version, "start":start,
                "end":start + quote.len() as u64, "quote":quote,
            })
        };
        let owner = json!({"slot":"boat-one", "predicate":"depicts", "kind":"thing",
            "value":"Canoe", "anchors":[citation("old", 10, "red kayak")]});
        let finding = |evidence| {
            json!({"slot":"generated", "predicate":"depicts", "kind":"thing",
            "value":"Kayak", "evidence":[evidence]})
        };
        let media = json!("photo");
        let restored = classify(
            &[&owner],
            &media,
            &finding(citation("new", 30, "red kayak")),
        );
        assert_eq!(restored.matched, Some(json!("boat-one")));
        let other = classify(
            &[&owner],
            &media,
            &finding(citation("old", 80, "blue kayak")),
        );
        assert!(other.matched.is_none() && other.unresolved.is_empty());
        let uncertain = classify(
            &[&owner],
            &media,
            &finding(citation("new", 80, "blue kayak")),
        );
        assert_eq!(uncertain.unresolved, [json!("boat-one")]);
        assert!(separate_evidence(
            &media,
            &finding(citation("new", 80, "blue kayak")),
            &finding(citation("new", 30, "red kayak"))
        ));
    }
}
