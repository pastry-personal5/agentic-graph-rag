//! The saved steps of an item whose analysis searches the web: extract, search,
//! read, publish. The state is kept where a repair keeps its feedback and under
//! the same input signature, so whatever discards one discards the other.

use super::*;
use agr_domain::{
    evidence::web as excerpts,
    web::{Page, Problem, Question, Search, Source},
};

/// What an item needs next.
pub enum Step {
    Extract(Input),
    Search {
        source: Source,
        search: Search,
        signature: String,
    },
    Read {
        input: Input,
        prompt: String,
    },
    /// The item moved on without a call.
    Moved,
}

impl Jobs {
    /// Save whether this job may search the web, when it first runs.
    pub fn analysis_web(&self, claim: &Claim, on: bool) -> Result<bool, StoreError> {
        self.write(|tx| {
            crate::tasks::running(tx, &claim.job_id, claim.generation)?;
            let rows = tx.run(
                "MATCH (j:AGRJob {id: $job}) SET j.analysis_web = coalesce(j.analysis_web, $on)
                 RETURN j.analysis_web",
                json!({"job": claim.job_id, "on": on}),
            )?;
            Ok(rows.first().is_some_and(|row| row[0] == true))
        })
    }

    /// The next step of a leased item, or `None` when its input is gone. `on` is
    /// the switch as it is now, and `away` is why Tavily can't be asked.
    pub fn analysis_step(
        &self,
        lease: &Lease,
        on: bool,
        away: Option<Problem>,
    ) -> Result<Option<Step>, StoreError> {
        self.write(|tx| Ok(step(tx, lease, on, away)?))
    }
}

fn step(
    tx: &Transaction<'_>,
    lease: &Lease,
    on: bool,
    away: Option<Problem>,
) -> Result<Option<Step>, Failure> {
    let Some(input) = input(tx, lease)? else {
        return Ok(None);
    };
    if input.stale {
        restart(tx, lease)?;
        return Ok(Some(Step::Moved));
    }
    let Some(mut state) = saved(&input) else {
        return Ok(Some(Step::Extract(input)));
    };
    let asked = lease.task.attempts > 0 && last_was_sent(tx, lease)?;
    if state["step"] == "read" {
        let pages = pages(tx, &state)?;
        // This request is sent once, even if the app quit before its answer.
        if asked || pages.is_empty() {
            publish_saved(tx, lease, &input)?;
            return Ok(Some(Step::Moved));
        }
        let (_, _, checked) = verified_fallback(&input).ok_or(Failure::Protocol)?;
        let texts: Vec<_> = pages.into_iter().map(|(_, page)| page).collect();
        let prompt = excerpts::prompt(&input.fields, &checked.findings, &texts);
        return Ok(Some(Step::Read { input, prompt }));
    }
    if asked && state["moved"] != true {
        // Its outcome is unknown, so it may have been charged.
        let search = next(&state).ok_or(Failure::Protocol)?;
        web::doubt(tx, &lease.task.job_id, &search)?;
        state["moved"] = json!(true);
        advance(tx, lease, &state)?;
        return Ok(Some(Step::Moved));
    }
    let search = next(&state).filter(|_| on);
    let Some(search) = search else {
        // Every lookup has an answer or is skipped.
        if state["findings"].as_array().is_none_or(Vec::is_empty) {
            publish_saved(tx, lease, &input)?;
        } else {
            state["step"] = json!("read");
            advance(tx, lease, &state)?;
        }
        return Ok(Some(Step::Moved));
    };
    let moved = state["moved"] == true
        || state["moved"] == lease.generation
        || web::doubtful(tx, &lease.task.job_id, &search)?;
    let tavily = away.is_none() && !moved;
    if let Some(found) = web::reuse(tx, &lease.task.item, &search, tavily, jobs::now_ms())? {
        answered(&mut state, found);
        advance(tx, lease, &state)?;
        return Ok(Some(Step::Moved));
    }
    if !moved {
        tx.run(
            "MATCH (j:AGRJob {id: $job}) SET j.analysis_web_reason = $reason",
            json!({"job": lease.task.job_id, "reason": away.map(Problem::code)}),
        )?;
    }
    Ok(Some(Step::Search {
        source: if tavily {
            Source::Tavily
        } else {
            Source::Wikipedia
        },
        search,
        signature: input.signature,
    }))
}

/// The state of an item that is past its extraction.
pub(super) fn saved(input: &Input) -> Option<Value> {
    input
        .feedback
        .clone()
        .filter(|state| state["step"].is_string())
}

/// The lookup that has no answer yet.
fn next(state: &Value) -> Option<Search> {
    let index = usize::try_from(state["next"].as_u64()?).ok()?;
    let lookup = state["lookups"].get(index)?;
    Some(Search {
        term: lookup["term"].as_str()?.into(),
        context: lookup["context"].as_str().map(Into::into),
        question: Question::parse(lookup["question"].as_str()?)?,
    })
}

fn answered(state: &mut Value, found: Vec<String>) {
    if let Some(findings) = state["findings"].as_array_mut() {
        findings.extend(found.into_iter().map(Value::from));
    }
    state["next"] = json!(state["next"].as_u64().unwrap_or_default() + 1);
    state["moved"] = Value::Null;
}

fn pages(tx: &Transaction<'_>, state: &Value) -> Result<Vec<(String, Page)>, Failure> {
    let keys = state["findings"].as_array().into_iter().flatten();
    let keys: Vec<_> = keys.filter_map(Value::as_str).map(Into::into).collect();
    web::pages(tx, &keys)
}

/// Save the state and lease the item again. Each step, and each service that a
/// lookup tries, has its own attempts.
fn advance(tx: &Transaction<'_>, lease: &Lease, state: &Value) -> Result<(), Failure> {
    request_repair(tx, lease, &state.to_string())?;
    tx.run(
        "MATCH (t:AGRTask {key: $key}) SET t.attempts = 0",
        params(lease),
    )
    .map(drop)
}

/// Begin again from the first step, because a text that it used has changed.
pub(super) fn restart(tx: &Transaction<'_>, lease: &Lease) -> Result<(), Failure> {
    tx.run(
        "MATCH (t:AGRTask {key: $key})
         SET t.state = 'ready', t.attempts = 0 REMOVE t.lease, t.wait, t.analysis_feedback
         WITH t MATCH (a:AGRAttempt {task: t.key}) REMOVE a.result",
        params(lease),
    )
    .map(drop)
}

/// Whether the last attempt reached its provider, or may have.
fn last_was_sent(tx: &Transaction<'_>, lease: &Lease) -> Result<bool, Failure> {
    let rows = tx.run(
        "MATCH (t:AGRTask {key: $key})
         MATCH (a:AGRAttempt {id: t.key + '#' + toString(t.attempt_serial)}) RETURN a.settled",
        params(lease),
    )?;
    Ok(rows.first().is_some_and(|row| row[0] != "released"))
}

/// Keep the verified findings and look up the names that the reply asks for.
/// Returns whether it asks for any.
pub(super) fn begin(
    tx: &Transaction<'_>,
    lease: &Lease,
    input: &Input,
    producing_attempt: &str,
    answer: &Value,
) -> Result<bool, Failure> {
    if !input.web {
        return Ok(false);
    }
    let rows = tx.run(
        "RETURN COLLECT { MATCH (m:AGRMedia) WHERE m.id IN $media AND m.filename IS NOT NULL RETURN m.filename }
             + COLLECT { MATCH (a:AGRAccount) RETURN a.address }",
        json!({"media": input.fields.iter().map(|field| &field.media).collect::<Vec<_>>()}),
    )?;
    let names = rows.first().and_then(|row| row[0].as_array());
    let private: Vec<_> = names
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let reply = answer["reply"].as_str().unwrap_or_default();
    let lookups: Vec<_> = excerpts::lookups_in(reply, &input.fields, &private)
        .into_iter()
        .map(|search| {
            json!({"term": search.term, "context": search.context, "question": search.question.id()})
        })
        .collect();
    if lookups.is_empty() {
        return Ok(false);
    }
    let state = json!({"signature": input.signature, "step": "search", "lookups": lookups, "next": 0,
        "moved": null, "findings": [], "fallback": {"attempt": producing_attempt, "answer": answer}});
    advance(tx, lease, &state)?;
    Ok(true)
}

/// Save what a service answered. After a refusal the lookup goes to Wikipedia
/// until the job runs again.
pub(super) fn searched(
    tx: &Transaction<'_>,
    lease: &Lease,
    mut state: Value,
    answer: &Value,
) -> Result<(), Failure> {
    let search = next(&state).ok_or(Failure::Protocol)?;
    if let Some((source, pages)) = agr_domain::web::answered(answer) {
        let item = &lease.task.item;
        let found = web::save(tx, item, source, &search, &pages, jobs::now_ms())?;
        answered(&mut state, found);
    } else {
        state["moved"] = json!(lease.generation);
    }
    advance(tx, lease, &state)
}

/// A search without an answer moves its lookup to Wikipedia. Only one that
/// surely wasn't sent may return to Tavily when the job runs again.
pub(super) fn refused(
    tx: &Transaction<'_>,
    lease: &Lease,
    mut state: Value,
) -> Result<(), Failure> {
    state["moved"] = if last_was_sent(tx, lease)? {
        let search = next(&state).ok_or(Failure::Protocol)?;
        web::doubt(tx, &lease.task.job_id, &search)?;
        json!(true)
    } else {
        json!(lease.generation)
    };
    advance(tx, lease, &state)
}

/// Add what the excerpts support to the saved findings. A reply that can't be
/// read adds nothing, because this step has no repair.
pub(super) fn read(
    tx: &Transaction<'_>,
    lease: &Lease,
    input: &Input,
    state: &Value,
    attempt: &str,
    answer: &Value,
    args: Value,
) -> Result<ResponseTrace, Failure> {
    let (producing_attempt, base, checked) = verified_fallback(input).ok_or(Failure::Protocol)?;
    let (keys, texts): (Vec<_>, Vec<_>) = pages(tx, state)?.into_iter().unzip();
    let reply = answer["reply"].as_str().unwrap_or_default();
    let asked: Vec<_> = state["lookups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|lookup| {
            let question = Question::parse(lookup["question"].as_str()?)?;
            Some((lookup["term"].as_str()?, question))
        })
        .collect();
    let base_findings = checked.findings.clone();
    let read = excerpts::read(reply, &input.fields, base_findings, &texts, &asked).map(|read| {
        analysis::Checked {
            findings: read.findings,
            mismatches: vec![],
            repair_rejections: read.rejected.into_iter().map(Into::into).collect(),
        }
    });
    let mut trace = ResponseTrace::new(answer, reply, input, &read);
    let mut checked = read.unwrap_or_else(|_| {
        trace.action = "fallback";
        checked
    });
    for finding in &mut checked.findings {
        if finding["web"].is_object() {
            finding["attempt"] = json!(attempt);
            finding["prompt_version"] = json!(excerpts::PROMPT.version);
            finding["schema_version"] = json!(excerpts::SCHEMA_VERSION);
        }
        for mark in ["web", "note"] {
            let page = finding[mark]["page"]
                .as_u64()
                .and_then(|page| usize::try_from(page).ok());
            if let Some(page) = page {
                let bound = |key: &str| finding[mark][key].as_u64().unwrap_or_default() as usize;
                let quote = texts[page].excerpt.get(bound("start")..bound("end"));
                finding[mark]["quote"] = json!(quote.ok_or(Failure::Protocol)?);
                finding[mark]["key"] = json!(keys[page]);
            }
        }
    }
    trace.captured["published_findings"] = json!(checked.findings);
    publish_findings(tx, lease, input, producing_attempt, base, checked, args)?;
    Ok(trace)
}

/// Connect the published claims to the excerpts that support or explain them.
pub(super) fn cite(tx: &Transaction<'_>, args: &Value) -> Result<(), Failure> {
    for (mark, link) in [("web", "AGR_CITES_WEB"), ("note", "AGR_WEB_NOTE")] {
        tx.run(
            &format!(
                "UNWIND $findings AS f WITH f WHERE f.{mark} IS NOT NULL
                 MATCH (c:AGRClaim {{id: f.id}}), (w:AGRWebFinding {{key: f.{mark}.key}})
                 CREATE (c)-[:{link} {{start: f.{mark}.start, end: f.{mark}.end, quote: f.{mark}.quote}}]->(w)"
            ),
            args.clone(),
        )?;
    }
    Ok(())
}
