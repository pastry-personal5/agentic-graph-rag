//! Interactive question investigation, independent of the job queue.

use agr_domain::{
    ask::{self, Action, Answer, Block, Evidence, Media, Operation, Plan, Scope},
    import::Digest,
    jobs::{Cancel, tasks::Reply},
    prompts::{ASK_ANSWER, ASK_INVESTIGATE, ASK_PLAN, render},
    similarity::{Cutoff, DISPLAY_CUTOFF},
};
use agr_library::{Failure, browse::Browse, similarity::SimilarResult};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

pub enum Update {
    Reasoning(String),
    Block { block: Block, revision: u64 },
    Withdraw,
}

pub struct Question {
    pub id: String,
    pub text: String,
    pub scope: Scope,
    pub context: Option<Plan>,
}

#[derive(Default)]
struct Calls<'a> {
    closed: bool,
    capture_failed: bool,
    media: BTreeSet<String>,
    trace: Option<&'a agr_ai::exchanges::Store>,
    sequence: usize,
    revision: Option<u64>,
    scope: Option<Scope>,
    plan_calls: u32,
}

pub fn evidence_media(evidence: &Evidence) -> Vec<String> {
    let mut ids: BTreeSet<String> = evidence.rows.iter().map(|row| row.id.clone()).collect();
    for fact in &evidence.facts {
        ids.insert(fact.owner.clone());
        ids.extend(fact.subject_media.iter().cloned());
        ids.extend(fact.citations.iter().map(|cite| cite.media.id.clone()));
    }
    ids.into_iter().collect()
}

impl Calls<'_> {
    fn context(&self, db: &Browse, question: &Question) -> agr_domain::exchanges::Context {
        let mut context = agr_domain::exchanges::Context::question(db.library_id(), &question.id);
        context.media = self.media.iter().cloned().collect();
        context.media.extend(question.scope.anchor.iter().cloned());
        context.binding = agr_domain::exchanges::json!({"scope":self.scope.as_ref().unwrap_or(&question.scope),"revision":self.revision});
        context
    }
    fn record(
        &mut self,
        db: &Browse,
        question: &Question,
        kind: &str,
        value: agr_domain::exchanges::Value,
    ) {
        if let Some(trace) = self.trace {
            let context = self.context(db, question);
            let key = format!("step:{:010}", self.sequence);
            self.sequence += 1;
            if trace.record(&context, &key, kind, &value).is_err() {
                trace.gap();
            }
        }
    }
    fn evidence(
        &mut self,
        db: &Browse,
        question: &Question,
        kind: &str,
        plan: &Plan,
        scope: &Scope,
        evidence: &Evidence,
    ) {
        self.media.extend(evidence_media(evidence));
        self.revision = Some(evidence.revision);
        self.scope = Some(scope.clone());
        self.record(
            db,
            question,
            kind,
            agr_domain::exchanges::json!({"plan":plan,"scope":scope,"result":evidence}),
        );
    }
}

fn status(status: &str, text: &str) -> Answer {
    Answer {
        status: status.into(),
        text: text.into(),
        ..Answer::default()
    }
}

fn progress(answer: &mut Answer, detail: &str, update: &mut impl FnMut(Update)) {
    answer.reasoning.push(detail.to_owned());
    update(Update::Reasoning(detail.to_owned()));
}

fn account_mentions(
    question: &str,
    accounts: &[agr_domain::browse::AccountOption],
) -> (String, Vec<String>) {
    let folded = question.to_ascii_lowercase();
    let mut matches = BTreeMap::<(usize, usize), Vec<usize>>::new();
    for (index, account) in accounts.iter().enumerate() {
        let address = account.address.to_ascii_lowercase();
        let alias = address.split_once('@').map(|(alias, _)| alias);
        for term in std::iter::once(address.as_str()).chain(alias) {
            for (start, text) in folded.match_indices(term) {
                let end = start + text.len();
                let address_char =
                    |c: char| c.is_alphanumeric() || matches!(c, '_' | '+' | '@' | '-');
                // A dot joins a longer address, unless it only ends the sentence.
                let boundary = !folded[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c == '.' || address_char(c))
                    && !folded[end..]
                        .trim_start_matches('.')
                        .starts_with(address_char);
                let explicit_alias =
                    folded[..start].split_whitespace().next_back() == Some("account");
                if boundary && (term == address || explicit_alias) {
                    matches.entry((start, end)).or_default().push(index);
                }
            }
        }
    }
    // Replacing one of two overlapping matches would move the other.
    let mut covered = 0;
    matches.retain(|&(start, end), _| {
        let apart = start >= covered;
        if apart {
            covered = end;
        }
        apart
    });
    let mut prompt = question.to_owned();
    let mut mentions = BTreeSet::new();
    for ((start, end), indices) in matches.into_iter().rev() {
        for &index in &indices {
            mentions.insert(accounts[index].id.clone());
        }
        let replacement = if let [index] = indices.as_slice() {
            format!("account_{}", index + 1)
        } else {
            "ambiguous account".into()
        };
        prompt.replace_range(start..end, &replacement);
    }
    (prompt, mentions.into_iter().collect())
}

fn account_clarification(choices: Vec<String>) -> Answer {
    Answer {
        account_choices: choices,
        ..status(
            "clarify",
            "The requested account is ambiguous or outside the selected scope. Choose an account and send again.",
        )
    }
}

fn names_unknown_account(question: &str) -> bool {
    let mut words = question.split_whitespace();
    let mut prefix = words.next().unwrap_or_default();
    for word in words {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '@');
        if ["account", "in", "from", "under"]
            .into_iter()
            .any(|cue| prefix.eq_ignore_ascii_case(cue))
            && word
                .split_once('@')
                .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
        {
            return true;
        }
        prefix = word;
    }
    false
}

fn requested_relation(question: &str) -> Option<&'static str> {
    let question = question.to_lowercase();
    if question.starts_with("where did ") && question.contains(" take place")
        || question.contains("what place")
            && (question.contains("outing") || question.contains("event"))
    {
        Some("took_place_at")
    } else if question.contains("saved description") && question.starts_with("what") {
        Some("description")
    } else {
        None
    }
}

fn bind_explicit_relation(plan: &mut Plan, question: &str, has_reference: bool, relation: &str) {
    if plan.operation != Operation::Describe {
        return;
    }
    plan.answer_predicate.get_or_insert_with(|| relation.into());
    let question = question.to_lowercase();
    let refers_to_item = [
        "this photo",
        "this video",
        "this item",
        "this outing",
        "this event",
        "that outing",
        "that event",
    ]
    .into_iter()
    .any(|phrase| question.contains(phrase));
    if refers_to_item {
        plan.use_anchor = true;
    } else if !has_reference
        && plan
            .text
            .as_ref()
            .is_some_and(|text| question.contains(&text.term.to_lowercase()))
    {
        plan.use_anchor = false;
    }
}

fn ambiguous_event(plan: &Plan, evidence: &Evidence) -> bool {
    if plan.use_anchor || plan.answer_predicate.as_deref() != Some("took_place_at") {
        return false;
    }
    let mut events = BTreeMap::new();
    evidence.ambiguous_event
        || evidence
            .facts
            .iter()
            .filter(|fact| fact.predicate == "taken_during")
            .filter_map(|fact| Some((fact.value.to_lowercase(), fact.entity.as_ref()?)))
            .any(|(label, entity)| {
                events
                    .insert(label, entity)
                    .is_some_and(|prior| prior != entity)
            })
}

fn dispatch(
    db: &Browse,
    question: &Question,
    stage: &str,
    prompt: &str,
    limits: (&Cancel, Instant, &mut Calls<'_>),
    model: &mut impl FnMut(
        &agr_domain::exchanges::Context,
        &str,
        &str,
        u64,
        &mut dyn FnMut(&str),
    ) -> Reply,
    stream: &mut dyn FnMut(&str),
) -> Result<Option<String>, Failure> {
    let (cancel, deadline, calls) = limits;
    let blocked = if calls.closed {
        Some("closed")
    } else if cancel.is_set() {
        Some("cancelled")
    } else if Instant::now() >= deadline {
        Some("deadline")
    } else if prompt.len() > ask::MAX_INPUT_BYTES {
        Some("input_limit")
    } else {
        None
    };
    if let Some(reason) = blocked {
        calls.record(
            db,
            question,
            "dispatch_skipped",
            agr_domain::exchanges::json!({"stage":stage,"reason":reason,"bytes":prompt.len()}),
        );
        return Ok(None);
    }
    let id = db.begin_question_attempt(&question.id, stage)?;
    if cancel.is_set() || Instant::now() >= deadline {
        db.settle_question_attempt(&id, "released")?;
        calls.record(db,question,"dispatch_skipped",agr_domain::exchanges::json!({"stage":stage,"attempt":id,"reason":"cancelled_or_deadline"}));
        return Ok(None);
    }
    let seconds = deadline
        .saturating_duration_since(Instant::now())
        .as_secs()
        .clamp(1, 120);
    let mut context = calls.context(db, question);
    context.attempt = Some(id.clone());
    context.stage = if stage == "plan" && calls.plan_calls > 0 {
        "plan_repair"
    } else {
        stage
    }
    .into();
    if stage == "plan" {
        calls.plan_calls += 1;
    }
    let result = model(&context, stage, prompt, seconds, stream);
    let settlement = match result {
        Reply::Answer(_) => "answered",
        Reply::Unsent | Reply::UnsentPermanent | Reply::CaptureUnavailable => "released",
        Reply::Failed { .. } => "failed",
        // Only a web search asks to wait.
        Reply::Unknown | Reply::Later { .. } => "unknown",
    };
    db.settle_question_attempt(&id, settlement)?;
    if let Some(trace) = calls.trace
        && trace
            .record(
                &context,
                &format!("settlement:{id}"),
                "settlement",
                &agr_domain::exchanges::json!({"state":settlement}),
            )
            .is_err()
    {
        trace.gap();
    }
    calls.capture_failed = matches!(result, Reply::CaptureUnavailable);
    calls.closed = matches!(
        result,
        Reply::Unknown | Reply::UnsentPermanent | Reply::CaptureUnavailable
    );
    Ok(match result {
        Reply::Answer(text) if !cancel.is_set() => Some(text),
        _ => None,
    })
}

pub fn run(
    db: &Browse,
    ai: &agr_ai::Service,
    question: &Question,
    cancel: &Cancel,
    update: impl FnMut(Update),
) -> Result<Answer, Failure> {
    let mut context = agr_domain::exchanges::Context::question(db.library_id(), &question.id);
    context.media.extend(question.scope.anchor.iter().cloned());
    let trace = &ai.exchanges;
    if db.with_exchange_removals(|| ()).is_err() {
        trace.gap();
    }
    if trace.record(&context, "submitted", "question", &agr_domain::exchanges::json!({
       "question":question.text,"scope":question.scope,"context":question.context,
       "prompt_versions":{"plan":ASK_PLAN.version,"investigate":ASK_INVESTIGATE.version,"answer":ASK_ANSWER.version},
       "schema_version":ask::SCHEMA_VERSION
    })).is_err() { trace.gap(); }
    let result = run_inner(db, ai, question, cancel, update);
    let value = match &result {
        Ok(answer) => {
            context.media.extend(evidence_media(&answer.evidence));
            context.media.extend(
                answer
                    .blocks
                    .iter()
                    .flat_map(|block| block.citations.iter().map(|cite| cite.media.id.clone())),
            );
            agr_domain::exchanges::json!({"answer":answer})
        }
        Err(error) => agr_domain::exchanges::json!({"error":format!("{error:?}")}),
    };
    if trace
        .record(&context, "workflow_result", "workflow_result", &value)
        .is_err()
    {
        trace.gap();
    }
    result
}

fn run_inner(
    db: &Browse,
    ai: &agr_ai::Service,
    question: &Question,
    cancel: &Cancel,
    update: impl FnMut(Update),
) -> Result<Answer, Failure> {
    if cancel.is_set() {
        return Ok(status("stopped", "The question was stopped."));
    }
    if question.text.trim().is_empty() || question.text.len() > ask::MAX_QUESTION_BYTES {
        return Ok(status("clarify", "Enter a question of up to 4,096 bytes."));
    }
    let profile = ai.question_profile();
    let Some(profile) = profile else {
        return local_suggestions(
            db,
            question,
            cancel,
            "Choose a supported backend for Answer questions about the library in AI Task Settings.",
        );
    };
    let identity = agr_ai::encode(&profile);
    investigate(
        db,
        question,
        cancel,
        &identity,
        Some(&ai.exchanges),
        |context, stage, prompt, seconds, stream| {
            ai.question_traced(
                Some(context),
                &profile,
                prompt,
                stage,
                cancel,
                seconds,
                stream,
            )
        },
        update,
    )
}

fn investigate(
    db: &Browse,
    question: &Question,
    cancel: &Cancel,
    identity: &str,
    trace: Option<&agr_ai::exchanges::Store>,
    mut model: impl FnMut(
        &agr_domain::exchanges::Context,
        &str,
        &str,
        u64,
        &mut dyn FnMut(&str),
    ) -> Reply,
    mut update: impl FnMut(Update),
) -> Result<Answer, Failure> {
    let deadline = Instant::now() + Duration::from_secs(360);
    let investigate_until = deadline - Duration::from_secs(120);
    let mut calls = Calls {
        trace,
        ..Calls::default()
    };
    if question.text.trim().is_empty() || question.text.len() > ask::MAX_QUESTION_BYTES {
        return Ok(status("clarify", "Enter a question of up to 4,096 bytes."));
    }
    let mut answer = Answer::default();
    let accounts = db.accounts()?;
    if question
        .scope
        .account
        .as_ref()
        .is_some_and(|id| !accounts.iter().any(|a| &a.id == id))
    {
        return Ok(status(
            "clarify",
            "The selected account is no longer available.",
        ));
    }
    let (prompt_question, mut explicit_accounts) = account_mentions(&question.text, &accounts);
    if prompt_question.contains("ambiguous account")
        && let Some(selected) = &question.scope.account
        && explicit_accounts.contains(selected)
    {
        explicit_accounts.retain(|id| id == selected);
    }
    if names_unknown_account(&prompt_question) {
        return Ok(status(
            "clarify",
            "That account is not in the open library. Choose an available account and send again.",
        ));
    }
    if explicit_accounts.len() > 1 {
        return Ok(account_clarification(explicit_accounts));
    }
    let mut scope = question.scope.clone();
    if let Some(id) = explicit_accounts.first() {
        if scope
            .account
            .as_ref()
            .is_some_and(|selected| selected != id)
        {
            return Ok(account_clarification(explicit_accounts));
        }
        scope.account = Some(id.clone());
    }
    calls.scope = Some(scope.clone());
    let private: Vec<_> = accounts
        .iter()
        .map(|account| account.address.clone())
        .collect();
    let mut context = question.context.clone();
    if let Some(plan) = &mut context {
        plan.account = None;
    }
    let key = Digest::of(
        ask::encode(&(
            question.text.as_str(),
            &scope,
            &context,
            identity,
            ASK_PLAN.version,
            ASK_INVESTIGATE.version,
            ASK_ANSWER.version,
            ask::SCHEMA_VERSION,
        ))
        .as_bytes(),
    )
    .to_string();
    let revision = db.revision()?;
    calls.revision = Some(revision);
    if let Ok(Some(mut cached)) = db.cached_answer(&key, revision)
        && cached.scope.as_ref() == Some(&scope)
        && verify_cached(db, &cached).unwrap_or(false)
        && !cancel.is_set()
    {
        progress(
            &mut cached,
            "Reused the verified answer at the current library revision.",
            &mut update,
        );
        calls.media.extend(evidence_media(&cached.evidence));
        calls.record(
            db,
            question,
            "cache_hit",
            agr_domain::exchanges::json!({"cache_key":key,"answer":cached}),
        );
        return Ok(cached);
    }
    progress(&mut answer, "Interpreting the question…", &mut update);
    let context = ask::encode(&context);
    let prompt = render(
        &ASK_PLAN.template,
        &[
            ("question", &prompt_question),
            ("context", &context),
            ("reference_date", &question.scope.reference_date),
            (
                "anchor",
                if question.scope.anchor.is_some() {
                    "yes"
                } else {
                    "no"
                },
            ),
        ],
    );
    let Some(reply) = dispatch(
        db,
        question,
        "plan",
        &prompt,
        (cancel, deadline, &mut calls),
        &mut model,
        &mut |_| {},
    )?
    else {
        if calls.capture_failed {
            return Ok(status(
                "error",
                "AI request storage is unavailable. Check local storage and try again.",
            ));
        }
        return local_suggestions(
            db,
            question,
            cancel,
            "The assigned backend did not return a question plan. Retry or check AI Task Settings.",
        );
    };
    let mut plan = Plan::parse(&reply);
    let relation = requested_relation(&prompt_question);
    if let (Some(plan), Some(relation)) = (&mut plan, relation) {
        bind_explicit_relation(plan, &prompt_question, scope.anchor.is_some(), relation);
    }
    let mut local_count = false;
    if question.context.is_none()
        && let Some(count) = plain_count_plan(&question.text)
        && plan.as_ref().is_none_or(|candidate| candidate != &count)
    {
        plan = Some(count);
        local_count = true;
    }
    let repaired = plan.as_ref().is_none_or(|plan| {
        relation.is_some_and(|predicate| {
            plan.operation != Operation::Describe
                || plan.answer_predicate.as_deref() != Some(predicate)
                || !plan.unresolved.is_empty()
        })
    });
    if repaired {
        progress(
            &mut answer,
            "Checking the question plan again…",
            &mut update,
        );
        let error = match relation {
            Some(predicate) => format!("This question requests a fact. Use describe and answer_predicate {predicate}. Resolve a named phrase as a literal term. Use the available reference for this item or outing."),
            None => "The previous reply did not conform to the plan schema. Return one valid plan or clarify.".into(),
        };
        let repair = format!("{prompt}\nPlan validation feedback: {error}");
        plan = dispatch(
            db,
            question,
            "plan",
            &repair,
            (cancel, investigate_until, &mut calls),
            &mut model,
            &mut |_| {},
        )?
        .as_deref()
        .and_then(Plan::parse);
    }
    if cancel.is_set() {
        return Ok(status("stopped", "The question was stopped."));
    }
    let Some(mut plan) = plan else {
        return Ok(status(
            "clarify",
            "Ask could not interpret the question. Try a more specific question.",
        ));
    };
    if repaired && let Some(relation) = relation {
        bind_explicit_relation(
            &mut plan,
            &prompt_question,
            scope.anchor.is_some(),
            relation,
        );
    }
    let partial_question = plan.operation == Operation::Describe
        && plan.use_anchor
        && plan.answer_predicate.is_some()
        && !plan.unresolved.is_empty()
        && !plan.unresolved.iter().any(|span| {
            let span = span.to_lowercase();
            ["account", "scope", "which item", "which event"]
                .into_iter()
                .any(|boundary| span.contains(boundary))
        });
    if !plan.unresolved.is_empty() && !partial_question
        || relation.is_some_and(|expected| plan.answer_predicate.as_deref() != Some(expected))
        || !ask::explicit_cues_match(&question.text, &plan)
        || matches!(plan.operation, Operation::Clarify | Operation::Unsupported)
    {
        #[cfg(test)]
        if question.id.starts_with("live-") {
            eprintln!("Ask synthetic qualification rejected plan: {plan:?}");
        }
        // Preserve the proposed intent for a clarification. The unresolved
        // text is display/context data and cannot initiate a graph operation.
        plan.account = None;
        answer.revision = db.revision()?;
        answer.status = "clarify".into();
        answer.text = "Some parts of the question could not be resolved. Specify the subject, date, account, or requested result.".into();
        answer
            .reasoning
            .push(format!("Proposed query: {}", interpretation(&plan)));
        if !plan.unresolved.is_empty() {
            answer
                .reasoning
                .push(format!("Unresolved: {}", plan.unresolved.join(", ")));
        }
        answer.scope = Some(scope);
        answer.plan = Some(plan);
        return Ok(answer);
    }
    if let Some(account) = plan.account.take() {
        let mut resolved: Vec<_> = accounts
            .iter()
            .enumerate()
            .filter(|(i, a)| {
                account.eq_ignore_ascii_case(&format!("account_{}", i + 1))
                    || account.eq_ignore_ascii_case(&a.address)
                    || a.address
                        .split('@')
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case(&account))
            })
            .map(|(_, a)| a.id.clone())
            .collect();
        if resolved.len() > 1
            && let Some(selected) = &scope.account
            && resolved.contains(selected)
        {
            resolved.retain(|id| id == selected);
        }
        if resolved.len() != 1 || scope.account.as_ref().is_some_and(|a| a != &resolved[0]) {
            return Ok(account_clarification(resolved));
        }
        scope.account = Some(resolved[0].clone());
    }
    if (plan.use_anchor || plan.operation == Operation::Similar) && !db.ask_anchor(&scope)? {
        return Ok(status(
            "clarify",
            "Select a photo or video in Basic Search with Ask about this item, or name the subject.",
        ));
    }
    calls.record(
        db,
        question,
        "accepted_plan",
        agr_domain::exchanges::json!({"plan":plan,"scope":scope}),
    );
    answer.plan = Some(plan.clone());
    if local_count {
        progress(
            &mut answer,
            "Verified the count and media kind directly from the wording of the question.",
            &mut update,
        );
    }
    let interpretation = interpretation(&plan);
    progress(
        &mut answer,
        &format!("Interpreted query: {interpretation}"),
        &mut update,
    );
    answer.scope = Some(scope.clone());
    progress(
        &mut answer,
        "Finding matching items in the selected scope…",
        &mut update,
    );

    if plan.operation == Operation::Similar {
        return similarity(db, &scope, answer);
    }
    let mut regenerated = false;
    loop {
        if cancel.is_set() {
            return Ok(status("stopped", "The question was stopped."));
        }
        let mut seeded = plan.clone();
        if !regenerated
            && plan.operation == Operation::Describe
            && plan.answer_predicate.as_deref() == Some("took_place_at")
            && !plan.use_anchor
            && plan.text.is_some()
        {
            seeded.answer_predicate = Some("taken_during".into());
        }
        let read = db.ask_page(&seeded, &scope, None)?;
        calls.evidence(db, question, "retrieval", &seeded, &scope, &read.value);
        if read.started != read.observed || read.value.revision != read.observed {
            if !regenerated {
                regenerated = true;
                update(Update::Withdraw);
                progress(
                    &mut answer,
                    "The library changed. Refreshing the evidence…",
                    &mut update,
                );
                continue;
            }
            answer.blocks.clear();
            answer.evidence = Evidence::default();
            answer.revision = read.observed;
            answer.status = "refresh".into();
            answer.text = "The library is changing. Retry once it settles.".into();
            return Ok(answer);
        }
        answer.evidence = read.value;
        answer.revision = read.observed;
        if plan.operation.exact() {
            progress(
                &mut answer,
                "Checked all matching library records in scope.",
                &mut update,
            );
            answer.text = exact_text(&plan, &answer.evidence);
            answer.status = "complete".into();
        } else {
            let max_reads = if regenerated {
                0
            } else {
                ask::MAX_INVESTIGATION_TURNS - usize::from(repaired)
            };
            let mut used = BTreeSet::new();
            let mut selected = None;
            let mut inspected = None;
            let mut lookup_media = Vec::new();
            for _ in 0..max_reads {
                if cancel.is_set()
                    || db.revision()? != answer.revision
                    || answer.evidence.rows.is_empty()
                {
                    break;
                }
                if ambiguous_event(&plan, &answer.evidence) {
                    break;
                }
                // Known complete paths can go directly to synthesis. Broad
                // discoveries can request additional graph neighborhoods.
                if plan
                    .answer_predicate
                    .as_ref()
                    .is_some_and(|p| answer.evidence.facts.iter().any(|f| &f.predicate == p))
                    && plan.use_anchor
                {
                    break;
                }
                let (packet, handles) = ask::packet(&answer.evidence.facts, &private, |_| true);
                let source = inspected.take().unwrap_or_else(|| "[]".to_owned());
                let plan_text = ask::encode(&plan);
                let prompt = render(
                    &ASK_INVESTIGATE.template,
                    &[
                        ("question", &prompt_question),
                        ("plan", &plan_text),
                        ("packet", &packet),
                        ("source", &source),
                        ("can_read", "true"),
                    ],
                );
                progress(
                    &mut answer,
                    "Investigating saved graph relationships…",
                    &mut update,
                );
                let Some(reply) = dispatch(
                    db,
                    question,
                    "investigate",
                    &prompt,
                    (cancel, investigate_until, &mut calls),
                    &mut model,
                    &mut |_| {},
                )?
                else {
                    break;
                };
                let Some(action) = ask::parse::<Action>(&reply) else {
                    progress(
                        &mut answer,
                        "The requested graph operation could not be read. Checking another way…",
                        &mut update,
                    );
                    continue;
                };
                if !used.insert(ask::encode(&action)) {
                    progress(
                        &mut answer,
                        "Skipped a graph operation that was already checked.",
                        &mut update,
                    );
                    continue;
                }
                match action {
                    Action::Find { claim } => {
                        let mentioned = prompt_question
                            .to_lowercase()
                            .contains(&claim.value.to_lowercase());
                        if !mentioned || plan.claims.len() >= 4 || plan.claims.contains(&claim) {
                            continue;
                        }
                        let mut narrowed = plan.clone();
                        narrowed.claims.push(claim);
                        let Some(narrowed) = Plan::parse(&ask::encode(&narrowed)) else {
                            continue;
                        };
                        let found = db.ask_page(&narrowed, &scope, None)?;
                        calls.evidence(
                            db,
                            question,
                            "narrowed_retrieval",
                            &narrowed,
                            &scope,
                            &found.value,
                        );
                        if found.started != answer.revision || found.observed != answer.revision {
                            break;
                        }
                        progress(
                            &mut answer,
                            if found.value.rows.is_empty() {
                                "No scoped items matched the requested graph term."
                            } else {
                                "Resolved a graph term within the question’s scope."
                            },
                            &mut update,
                        );
                        lookup_media.extend(found.value.rows);
                        merge_facts(&mut answer.evidence, found.value.facts);
                    }
                    Action::Finish { selections }
                        if selections.len() <= ask::MAX_FACTS
                            && selections.iter().all(|&i| {
                                handles.get(i).is_some_and(|&index| {
                                    ask::block(
                                        &answer.evidence.facts,
                                        index,
                                        plan.answer_predicate.as_deref(),
                                    )
                                    .is_some()
                                })
                            }) =>
                    {
                        selected =
                            Some(selections.into_iter().map(|index| handles[index]).collect());
                        break;
                    }
                    Action::Finish { .. } => {}
                    Action::Abstain => {
                        selected = Some(vec![]);
                        break;
                    }
                    Action::Expand { fact } => {
                        let Some(&index) = handles.get(fact) else {
                            progress(
                                &mut answer,
                                "The requested relationship is unavailable in this investigation.",
                                &mut update,
                            );
                            continue;
                        };
                        let fact = &answer.evidence.facts[index];
                        let owner = fact.subject_media.as_ref().unwrap_or(&fact.owner);
                        let rows: Vec<_> = answer
                            .evidence
                            .rows
                            .iter()
                            .chain(&lookup_media)
                            .filter(|m| &m.id == owner)
                            .cloned()
                            .collect();
                        let mut new = db.ask_facts(
                            &rows,
                            &scope,
                            if fact.predicate == "taken_during" {
                                Some("took_place_at")
                            } else {
                                None
                            },
                        )?;
                        let snapshot = Evidence {
                            facts: new.clone(),
                            rows: rows.clone(),
                            revision: answer.revision,
                            ..Evidence::default()
                        };
                        calls.evidence(
                            db,
                            question,
                            "expanded_retrieval",
                            &plan,
                            &scope,
                            &snapshot,
                        );
                        if fact.predicate == "taken_during" {
                            new.retain(|item| {
                                item.predicate != "took_place_at" || item.subject == fact.entity
                            });
                        }
                        progress(
                            &mut answer,
                            if new.is_empty() {
                                "The graph read found no additional evidence."
                            } else {
                                "Checked the saved relationships and their supporting sources."
                            },
                            &mut update,
                        );
                        merge_facts(&mut answer.evidence, new);
                    }
                    Action::Inspect { fact } if fact < handles.len() => {
                        let sources =
                            ask::source_packet(&answer.evidence.facts[handles[fact]], &private);
                        calls.record(
                            db,
                            question,
                            "source_inspection",
                            agr_domain::exchanges::json!({"sources":sources,"fact":fact}),
                        );
                        inspected = Some(sources);
                        progress(
                            &mut answer,
                            "Read the saved source excerpts for the selected relationship.",
                            &mut update,
                        );
                    }
                    Action::Inspect { .. } => {}
                    Action::ContinuePage if answer.evidence.more => {
                        let after = answer.evidence.rows.last().map(|m| m.id.as_str());
                        let next = db.ask_page(&plan, &scope, after)?;
                        calls.evidence(
                            db,
                            question,
                            "continued_retrieval",
                            &plan,
                            &scope,
                            &next.value,
                        );
                        if next.observed != answer.revision || next.started != next.observed {
                            break;
                        }
                        answer.evidence.more = next.value.more;
                        answer.evidence.rows.extend(next.value.rows);
                        merge_facts(&mut answer.evidence, next.value.facts);
                    }
                    Action::ContinuePage => {}
                }
            }
            answer.blocks.clear();
            if db.revision()? == answer.revision && !cancel.is_set() {
                if ambiguous_event(&plan, &answer.evidence) {
                    answer.status = "clarify".into();
                    answer.text = "Several recorded events share the same name. Select a photo or video from the event and choose Ask about this item.".into();
                    return Ok(answer);
                }
                if selected.as_ref().is_some_and(Vec::is_empty) && db.revision()? == answer.revision
                {
                    answer.status = "insufficient".into();
                    answer.text = "The saved evidence does not establish an answer.".into();
                    return Ok(answer);
                }
                if !answer.evidence.facts.is_empty() {
                    progress(
                        &mut answer,
                        "Writing and checking cited answer blocks…",
                        &mut update,
                    );
                    let predicate = plan.answer_predicate.as_deref();
                    let facts = &answer.evidence.facts;
                    let (packet, handles) = ask::packet(facts, &private, |index| {
                        ask::block(facts, index, predicate).is_some()
                    });
                    let source = inspected.as_deref().unwrap_or("[]");
                    let plan_text = ask::encode(&plan);
                    let fact_count = handles.len().to_string();
                    let prompt = render(
                        &ASK_ANSWER.template,
                        &[
                            ("question", &prompt_question),
                            ("plan", &plan_text),
                            ("packet", &packet),
                            ("source", source),
                            ("fact_count", &fact_count),
                        ],
                    );
                    calls.evidence(
                        db,
                        question,
                        "synthesis_evidence",
                        &plan,
                        &scope,
                        &answer.evidence,
                    );
                    let mut stream = ask::AnswerStream::default();
                    let revision = answer.revision;
                    let result = dispatch(
                        db,
                        question,
                        "answer",
                        &prompt,
                        (cancel, deadline, &mut calls),
                        &mut model,
                        &mut |delta| {
                            if !stream.push(delta, |select| {
                                if cancel.is_set() || db.revision() != Ok(revision) {
                                    return false;
                                }
                                let Some(block) = handles
                                    .get(select)
                                    .and_then(|&index| ask::block(facts, index, predicate))
                                else {
                                    return false;
                                };
                                update(Update::Block { block, revision });
                                true
                            }) {
                                update(Update::Withdraw);
                            }
                        },
                    )?;
                    let indices = result.as_deref().and_then(ask::selections);
                    let blocks = indices.as_ref().map(|indices| {
                        indices
                            .iter()
                            .filter_map(|&i| {
                                handles
                                    .get(i)
                                    .and_then(|&index| ask::block(facts, index, predicate))
                            })
                            .collect::<Vec<_>>()
                    });
                    let verified_terminal = indices
                        .as_ref()
                        .zip(blocks.as_ref())
                        .is_some_and(|(indices, blocks)| indices.len() == blocks.len());
                    calls.record(db,question,"citation_validation",agr_domain::exchanges::json!({"indices":indices,"verified_terminal":verified_terminal,"eligible_handles":handles,"blocks":blocks}));
                    if !verified_terminal || indices.as_ref().is_none_or(|i| !stream.matches(i)) {
                        update(Update::Withdraw);
                    }
                    #[cfg(test)]
                    if question.id.starts_with("live-")
                        && (!verified_terminal || blocks.as_ref().is_none_or(Vec::is_empty))
                    {
                        eprintln!(
                            "Ask synthetic synthesis {} selected {:?} from {} eligible facts. Terminal reply: {:?}",
                            question.id,
                            indices,
                            handles.len(),
                            result
                        );
                    }
                    answer.blocks = blocks.unwrap_or_default();
                    if !verified_terminal && answer.blocks.is_empty() {
                        if let Some(selected) = &selected {
                            let mut seen = BTreeSet::new();
                            answer.blocks = selected
                                .iter()
                                .copied()
                                .filter(|i| seen.insert(*i))
                                .filter_map(|i| ask::block(facts, i, predicate))
                                .collect();
                        } else if predicate.is_some()
                            && (plan.use_anchor
                                || !answer.evidence.more && answer.evidence.rows.len() == 1)
                            && let [index] = handles.as_slice()
                            && let Some(block) = ask::block(facts, *index, predicate)
                        {
                            answer.blocks.push(block);
                        }
                    }
                    if !verified_terminal && !answer.blocks.is_empty() {
                        answer.evidence.incomplete = true;
                    }
                }
                if answer.blocks.is_empty() {
                    answer.status = "insufficient".into();
                    answer.text = if answer.evidence.more {
                        "Ask found no supported answer in the items checked. More matching items are available."
                    } else if answer.evidence.rows.is_empty() {
                        "No saved library evidence supports an answer to this question."
                    } else {
                        "The saved evidence does not establish a written answer. Matching items are shown below."
                    }.into();
                } else {
                    let partial = answer.evidence.incomplete || partial_question;
                    answer.status = if partial { "partial" } else { "complete" }.into();
                    answer.text = if partial {
                        "Showing the verified portion of the answer."
                    } else {
                        ""
                    }
                    .into();
                }
            }
        }
        if cancel.is_set() {
            update(Update::Withdraw);
            answer.blocks.clear();
            answer.status = "stopped".into();
            answer.text = "The question was stopped.".into();
            return Ok(answer);
        }
        if db.revision()? == answer.revision {
            if answer.status == "complete" && !answer.evidence.incomplete {
                let _ = db.cache_answer(&key, &answer);
            }
            if db.revision()? == answer.revision {
                return Ok(answer);
            }
        }
        update(Update::Withdraw);
        if regenerated {
            let page = db.ask_page(&plan, &scope, None)?;
            answer.blocks.clear();
            answer.evidence =
                if page.started == page.observed && page.value.revision == page.observed {
                    page.value
                } else {
                    Evidence::default()
                };
            answer.revision = page.observed;
            answer.status = "changed".into();
            answer.text = "The library changed again. Showing the current matching items.".into();
            return Ok(answer);
        }
        regenerated = true;
        progress(
            &mut answer,
            "The library changed. Refreshing the evidence…",
            &mut update,
        );
    }
}

fn verify_cached(db: &Browse, answer: &Answer) -> Result<bool, Failure> {
    let (Some(plan), Some(scope)) = (&answer.plan, &answer.scope) else {
        return Ok(false);
    };
    let page = db.ask_page(plan, scope, None)?;
    if page.started != answer.revision
        || page.observed != answer.revision
        || page.value.coverage != answer.evidence.coverage
        || !answer.evidence.rows.starts_with(&page.value.rows)
    {
        return Ok(false);
    }
    if !answer.blocks.is_empty() {
        let predicate = plan.answer_predicate.as_deref();
        let mut media = answer.evidence.rows.clone();
        for source in answer.blocks.iter().flat_map(|b| &b.citations) {
            if !media.iter().any(|item| item.id == source.media.id) {
                media.push(source.media.clone());
            }
        }
        let facts = db.ask_facts(&media, scope, predicate)?;
        if answer.blocks.iter().any(|block| {
            !(0..facts.len())
                .any(|index| ask::block(&facts, index, predicate).as_ref() == Some(block))
        }) {
            return Ok(false);
        }
    }
    Ok(db.revision()? == answer.revision)
}

fn merge_facts(evidence: &mut Evidence, facts: Vec<ask::Fact>) {
    // Each graph read and the number of reads are bounded independently.
    // Retain their dependencies here; the provider packet enforces its own
    // selectable-fact and byte limits. A full seed packet must not prevent a
    // later expansion from supplying the requested answer and its membership.
    for fact in facts {
        if !evidence.facts.iter().any(|f| {
            f.id == fact.id
                && f.subject_media == fact.subject_media
                && f.predicate == fact.predicate
        }) {
            evidence.facts.push(fact);
        }
    }
}

fn exact_text(plan: &Plan, evidence: &Evidence) -> String {
    let count = evidence.coverage.total;
    let tentative = evidence.coverage.tentative;
    let mut text = match plan.operation {
        Operation::Count | Operation::List => format!("{count} recorded matching items."),
        Operation::Earliest | Operation::Latest => {
            if count == 0 {
                "No recorded matches.".into()
            } else if let Some(date) = evidence
                .rows
                .first()
                .filter(|m| m.capture_ms.is_some())
                .and_then(|m| m.date.as_ref())
            {
                format!(
                    "The {} dated match was captured on {date}.",
                    if plan.operation == Operation::Earliest {
                        "earliest"
                    } else {
                        "latest"
                    }
                )
            } else {
                "No matching item has a comparable capture instant.".into()
            }
        }
        _ => String::new(),
    };
    text.push_str(&ask::why(plan, &evidence.facts));
    if tentative > 0 {
        text.push_str(&format!(
            " {} matches have recorded support without tentative findings. {tentative} rely on tentative Analyze findings.",
            count.saturating_sub(tentative)
        ));
    }
    if evidence.coverage.undated > 0
        && matches!(plan.operation, Operation::Earliest | Operation::Latest)
    {
        text.push_str(&format!(
            " {} matching items have no comparable capture instant.",
            evidence.coverage.undated
        ));
    }
    if count == 0 {
        text.push_str(" This leaves unrecorded or unanalyzed evidence open.");
    }
    if evidence.coverage.excluded_undated > 0 {
        text.push_str(&format!(
            " {} otherwise matching items have no usable calendar date.",
            evidence.coverage.excluded_undated
        ));
    }
    if !plan.claims.is_empty() && evidence.coverage.waiting_analysis > 0 {
        text.push_str(&format!(
            " {} items in scope have incomplete analysis.",
            evidence.coverage.waiting_analysis
        ));
    }
    if plan.text.as_ref().is_some_and(|filter| {
        matches!(
            filter.field,
            ask::TextField::Description | ask::TextField::AnyText
        )
    }) && evidence.coverage.missing_description > 0
    {
        text.push_str(&format!(
            " {} items in scope have no saved description.",
            evidence.coverage.missing_description
        ));
    }
    text
}

fn similarity(db: &Browse, scope: &Scope, mut answer: Answer) -> Result<Answer, Failure> {
    let Some(anchor) = scope.anchor.as_deref() else {
        return Ok(status("clarify", "Select a reference photo."));
    };
    let revision = db.revision()?;
    let coverage = db.similarity_coverage(scope.account.as_deref())?;
    match db.similar_photos(
        anchor,
        scope.account.as_deref(),
        Cutoff::new(DISPLAY_CUTOFF).unwrap(),
        ask::PAGE_SIZE,
        None,
    )? {
        SimilarResult::Page(page) if page.revision == revision => {
            answer.revision = page.revision;
            answer.evidence.revision = page.revision;
            let more = page.next.is_some() || page.has_more_matches;
            answer.evidence.rows = page
                .rows
                .into_iter()
                .map(|item| {
                    let mut media = row_media(item.row);
                    media.score_millionths = Some((item.score * 1_000_000.0).round() as i64);
                    media
                })
                .collect();
            answer.status = "complete".into();
            answer.text = format!(
                "Visually similar photo candidates. {} of {} photos are indexed.",
                coverage.indexed, coverage.total
            );
            if more {
                answer.text.push_str(&format!(
                    " Showing the first {} ranked candidates. Find similar photos in Basic Search to explore further matches.",
                    answer.evidence.rows.len()
                ));
            }
        }
        SimilarResult::Page(_) | SimilarResult::Restart => {
            answer.status = "refresh".into();
            answer.text =
                "The library changed while checking similarity. Retry once it settles.".into();
        }
        SimilarResult::Unavailable(_) => {
            answer.status = "insufficient".into();
            answer.text = "Similarity is unavailable for this reference. Check Index.".into();
        }
    }
    Ok(answer)
}

fn interpretation(plan: &Plan) -> String {
    let mut parts = vec![format!("{:?}", plan.operation)];
    if let Some(kind) = &plan.media_kind {
        parts.push(kind.clone());
    }
    if let Some(from) = &plan.from_date {
        parts.push(format!("from {from}"));
    }
    if let Some(until) = &plan.until_date {
        parts.push(format!("before {until}"));
    }
    if let Some(place) = &plan.place {
        parts.push(format!("capture place {place}"));
    }
    if plan.use_anchor {
        parts.push("selected reference".into());
    }
    for filter in &plan.claims {
        parts.push(format!(
            "{} {}",
            filter.predicate.replace('_', " "),
            filter.value
        ));
    }
    if let Some(text) = &plan.text {
        parts.push(format!("{:?} contains “{}”", text.field, text.term));
    }
    if let Some(predicate) = &plan.answer_predicate {
        parts.push(format!("answer {}", predicate.replace('_', " ")));
    }
    parts.join(" · ")
}

fn plain_count_plan(question: &str) -> Option<Plan> {
    let normalized = question.trim().trim_end_matches('?').to_lowercase();
    let kind = match normalized.as_str() {
        "how many photos"
        | "how many photos are in the library"
        | "how many photos are in the selected account" => Some(Some("photo")),
        "how many videos"
        | "how many videos are in the library"
        | "how many videos are in the selected account" => Some(Some("video")),
        "how many items"
        | "how many items are in the library"
        | "how many items are in the selected account" => Some(None),
        _ => None,
    }?;
    let mut plan = Plan::parse(r#"{"operation":"count"}"#).expect("built-in count plan");
    plan.media_kind = kind.map(str::to_owned);
    Some(plan)
}

fn local_suggestions(
    db: &Browse,
    question: &Question,
    cancel: &Cancel,
    message: &str,
) -> Result<Answer, Failure> {
    use agr_domain::search::live::Query;
    if cancel.is_set() {
        return Ok(status("stopped", "The question was stopped."));
    }
    let accounts = db.accounts()?;
    if question
        .scope
        .account
        .as_ref()
        .is_some_and(|id| !accounts.iter().any(|account| &account.id == id))
    {
        return Ok(status(
            "clarify",
            "The selected account is no longer available.",
        ));
    }
    let (prompt, mut mentions) = account_mentions(&question.text, &accounts);
    if prompt.contains("ambiguous account")
        && let Some(selected) = &question.scope.account
        && mentions.contains(selected)
    {
        mentions.retain(|id| id == selected);
    }
    if names_unknown_account(&prompt) {
        return Ok(status(
            "clarify",
            "That account is not in the open library.",
        ));
    }
    let mut scope = question.scope.clone();
    if !mentions.is_empty() {
        if mentions.len() != 1 || scope.account.as_ref().is_some_and(|id| id != &mentions[0]) {
            return Ok(account_clarification(mentions));
        }
        scope.account = Some(mentions[0].clone());
    }
    if question.context.is_none()
        && let Some(plan) = plain_count_plan(&question.text)
        && let Ok(page) = db.ask_page(&plan, &scope, None)
        && page.started == page.observed
    {
        if cancel.is_set() {
            return Ok(status("stopped", "The question was stopped."));
        }
        return Ok(Answer {
            revision: page.observed,
            status: "complete".into(),
            text: exact_text(&plan, &page.value),
            reasoning: vec!["Counted the selected scope locally.".into()],
            evidence: page.value,
            plan: Some(plan),
            scope: Some(scope),
            ..Answer::default()
        });
    }
    let mut answer = status("unavailable", message);
    let terms = prompt
        .split_whitespace()
        .filter(|word| {
            !matches!(
                word.trim_matches(|ch: char| !ch.is_alphanumeric())
                    .to_lowercase()
                    .as_str(),
                "how"
                    | "many"
                    | "what"
                    | "where"
                    | "when"
                    | "which"
                    | "are"
                    | "is"
                    | "the"
                    | "a"
                    | "an"
                    | "of"
                    | "my"
                    | "in"
                    | "photos"
                    | "photo"
                    | "videos"
                    | "video"
                    | "show"
                    | "me"
                    | "find"
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    if let Ok(query) = Query::parse(&terms)
        && !query.is_empty()
        && let Ok(read) = db.search(&query, scope.account.as_deref(), None)
        && read.started == read.observed
        && let Some(page) = read.value
    {
        answer.revision = page.revision;
        answer.evidence.revision = page.revision;
        answer.evidence.rows = page
            .rows
            .into_iter()
            .take(ask::PAGE_SIZE)
            .map(row_media)
            .collect();
        answer
            .text
            .push_str(" Local text matches are shown as suggestions.");
    }
    answer.scope = Some(scope);
    if cancel.is_set() {
        Ok(status("stopped", "The question was stopped."))
    } else {
        Ok(answer)
    }
}

fn row_media(row: agr_domain::browse::Row) -> Media {
    Media {
        id: row.position.id,
        title: row.title,
        kind: row.kind,
        date: row.local_time,
        capture_ms: row.position.instant_ms,
        thumbnail: row.thumbnail.as_ref().map(|t| t.digest.clone()),
        recipe: row.thumbnail.as_ref().map(|t| t.recipe),
        bytes: row.thumbnail.as_ref().map(|t| t.bytes),
        score_millionths: None,
        historical: row.historical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agr_library::import_fixture::FixtureLibrary;
    use std::collections::VecDeque;

    fn seed() -> FixtureLibrary {
        let fixture = FixtureLibrary::new();
        fixture.initialize();
        fixture.query("CREATE (a:AGRAccount {id:'a',key:'a',address:'a@example.invalid'}),
            (m:AGRMedia {id:'m',kind:'photo',filename:'fixture.jpg',current_description_id:'text',analyzed_description_id:'text',capture_ms:1000}),
            (g:AGRGeneratedText {id:'text',kind:'photo_description',text:'kayak outing at Lake Blue'}),
            (event:AGRClaimValue {key:'event',kind:'event',text:'kayak outing'}),
            (place:AGRClaimValue {key:'place',kind:'place',text:'Lake Blue'}),
            (c:AGRClaim {id:'c',predicate:'taken_during',origin:'ai',effective:true,provisional:true}),
            (p:AGRClaim {id:'p',predicate:'took_place_at',origin:'ai',effective:true,provisional:true})
            CREATE (:AGRCopy {key:'m:a',account_id:a.id,media_id:m.id})-[:AGR_COPY_OF]->(m),
                (g)-[:AGR_TEXT_OF]->(m),(c)-[:AGR_CLAIM_OF]->(m),(c)-[:AGR_CLAIM_VALUE]->(event),
                (p)-[:AGR_CLAIM_OF]->(m),(p)-[:AGR_CLAIM_SUBJECT]->(event),(p)-[:AGR_CLAIM_VALUE]->(place),
                (c)-[:AGR_CITES {version:'text',field:'description',start:0,end:12,quote:'kayak outing'}]->(m),
                (p)-[:AGR_CITES {version:'text',field:'description',start:16,end:25,quote:'Lake Blue'}]->(m)");
        fixture
    }

    fn question(id: &str, text: &str) -> Question {
        Question {
            id: id.into(),
            text: text.into(),
            scope: Scope {
                account: Some("a".into()),
                anchor: Some("m".into()),
                zone: "UTC".into(),
                reference_date: "2026-12-20".into(),
                historical: false,
            },
            context: None,
        }
    }

    #[test]
    fn account_mentions_redact_matching_addresses_without_altering_other_words() {
        let accounts = [agr_domain::browse::AccountOption {
            id: "a".into(),
            address: "owner@example.invalid".into(),
            imported: true,
            historical: false,
        }];
        assert_eq!(
            account_mentions("Photos in OWNER@example.invalid?", &accounts),
            ("Photos in account_1?".into(), vec!["a".into()])
        );
        assert_eq!(
            account_mentions("Photos in coowner@example.invalid?", &accounts),
            ("Photos in coowner@example.invalid?".into(), vec![])
        );
        assert_eq!(
            account_mentions("Photos in account OWNER?", &accounts),
            ("Photos in account account_1?".into(), vec!["a".into()])
        );
        // One address can start or end with another.
        let accounts = ["first.last", "first.last.photos", "last", "o'last"].map(|name| {
            agr_domain::browse::AccountOption {
                id: name.into(),
                address: format!("{name}@example.invalid"),
                imported: true,
                historical: false,
            }
        });
        for (question, prompt, ids) in [
            (
                "Photos in account first.last.photos",
                "Photos in account account_2",
                vec!["first.last.photos".to_owned()],
            ),
            (
                "Photos in first.last@example.invalid.",
                "Photos in account_1.",
                vec!["first.last".to_owned()],
            ),
            (
                "Photos in account last... and more",
                "Photos in account account_3... and more",
                vec!["last".to_owned()],
            ),
            (
                "Photos in o'last@example.invalid",
                "Photos in account_4",
                vec!["o'last".to_owned()],
            ),
            (
                "Photos in x.last@example.invalid",
                "Photos in x.last@example.invalid",
                vec![],
            ),
        ] {
            assert_eq!(
                account_mentions(question, &accounts),
                (prompt.into(), ids),
                "{question}"
            );
        }
        assert!(!names_unknown_account("How many photos in account_1?"));
        assert!(names_unknown_account(
            "How many photos from unknown@example.invalid?"
        ));
        assert!(!names_unknown_account(
            "Find the caption 'contact unknown@example.invalid'."
        ));
    }

    #[test]
    fn explicit_relation_supplies_an_omitted_slot_without_overriding_a_conflict() {
        let text = "Where did the kayak outing take place?";
        let mut plan = Plan::parse(r#"{"operation":"describe","use_anchor":true,"text":{"field":"any_text","term":"kayak outing"}}"#).unwrap();
        bind_explicit_relation(&mut plan, text, false, requested_relation(text).unwrap());
        assert_eq!(plan.answer_predicate.as_deref(), Some("took_place_at"));
        assert!(!plan.use_anchor);

        let mut contradictory =
            Plan::parse(r#"{"operation":"describe","answer_predicate":"taken_at"}"#).unwrap();
        bind_explicit_relation(
            &mut contradictory,
            text,
            false,
            requested_relation(text).unwrap(),
        );
        assert_eq!(contradictory.answer_predicate.as_deref(), Some("taken_at"));
    }

    #[test]
    #[ignore = "requires a disposable Neo4j instance"]
    fn disposable_neo4j_investigates_ask_and_reconciles_attempts() {
        let fixture = seed();
        let db = fixture
            .connection("app")
            .open_for_browse(&fixture.open("app").unwrap().library_id, 1)
            .unwrap();
        let capture =
            std::sync::Arc::new(agr_ai::exchanges::Store::local(fixture.root.join("app")));
        let q = question("first", "Where did this outing take place?");
        let mut replies = VecDeque::from([
            r#"{"operation":"describe","use_anchor":true,"answer_predicate":"took_place_at"}"#,
            "{\"select\":0}\n{\"done\":true}\n",
        ]);
        let mut streamed = 0;
        let result = investigate(
            &db,
            &q,
            &Cancel::default(),
            "fixture",
            Some(&capture),
            |context, _, prompt, _, delta| {
                let answer = replies.pop_front().expect("unexpected dispatch");
                let exchange = capture
                    .begin(
                        context,
                        &agr_domain::exchanges::json!({"messages":[{"parts":[{"text":prompt}]}]}),
                    )
                    .unwrap();
                capture.append(
                    &exchange,
                    "terminal",
                    "response",
                    &agr_domain::exchanges::json!({"text":answer,"status":"Completed"}),
                );
                delta(answer);
                Reply::Answer(answer.into())
            },
            |event| {
                if matches!(event, Update::Block { .. }) {
                    streamed += 1
                }
            },
        )
        .unwrap();
        assert_eq!(result.status, "complete");
        assert!(result.blocks[0].text.contains("Lake Blue"));
        assert_eq!(result.blocks[0].citations.len(), 2);
        assert_eq!(streamed, 1);
        assert!(replies.is_empty());
        let trace = capture
            .inspect(db.library_id(), Some("first"), None, true)
            .unwrap();
        assert_eq!(
            trace.iter().filter(|row| row["kind"] == "request").count(),
            2
        );
        assert!(trace.iter().any(|row| row["kind"] == "synthesis_evidence"));
        assert!(trace.iter().any(|row| row["kind"] == "citation_validation"));
        assert!(
            trace
                .iter()
                .all(|row| row["kind"] != "request" || row["attempt"].as_str().is_some())
        );

        let mut full_seed = Evidence::default();
        let membership = result
            .evidence
            .facts
            .iter()
            .find(|fact| fact.predicate == "taken_during")
            .unwrap();
        full_seed.facts = (0..ask::MAX_FACTS)
            .map(|index| ask::Fact {
                id: format!("seed-{index}"),
                ..membership.clone()
            })
            .collect();
        merge_facts(&mut full_seed, result.evidence.facts.clone());
        let (_, handles) = ask::packet(&full_seed.facts, &[], |index| {
            ask::block(&full_seed.facts, index, Some("took_place_at")).is_some()
        });
        assert_eq!(handles.len(), 1);
        assert_eq!(
            ask::block(&full_seed.facts, handles[0], Some("took_place_at")),
            Some(result.blocks[0].clone())
        );
        let cached = investigate(
            &db,
            &q,
            &Cancel::default(),
            "fixture",
            Some(&capture),
            |_, _, _, _, _| panic!("cached question dispatched"),
            |_| {},
        )
        .unwrap();
        assert_eq!(cached.blocks, result.blocks);
        let q = question("mixed", "Where did this event take place?");
        let mut withdrew = false;
        let mixed = investigate(
            &db,
            &q,
            &Cancel::default(),
            "fixture",
            None,
            |_, stage, _, _, delta| match stage {
                "plan" => Reply::Answer(
                    r#"{"operation":"describe","use_anchor":true,"answer_predicate":"took_place_at"}"#.into(),
                ),
                "answer" => {
                    let framed = "{\"select\":0}\n{\"select\":1}\n{\"done\":true}\n";
                    delta(framed);
                    Reply::Answer(framed.into())
                }
                _ => panic!("unexpected stage: {stage}"),
            },
            |event| withdrew |= matches!(event, Update::Withdraw),
        ).unwrap();
        assert!(withdrew);
        assert_eq!(mixed.status, "partial");
        assert_eq!(mixed.blocks, result.blocks);
        let mut adaptive = question("adaptive", "Where did the kayak outing take place?");
        adaptive.scope.anchor = None;
        let mut replies = VecDeque::from([
            (
                "plan",
                r#"{"operation":"describe","text":{"field":"description","term":"kayak outing"},"answer_predicate":"took_place_at"}"#,
            ),
            ("investigate", r#"{"action":"expand","fact":99}"#),
            ("investigate", r#"{"action":"expand","fact":0}"#),
            ("answer", r#"{"action":"finish","selections":[0]}"#),
        ]);
        let answer = investigate(
            &db,
            &adaptive,
            &Cancel::default(),
            "fixture",
            None,
            |_, stage, _, _, _| {
                let (expected_stage, reply) = replies.pop_front().unwrap();
                assert_eq!(stage, expected_stage);
                Reply::Answer(reply.into())
            },
            |_| {},
        )
        .unwrap();
        assert!(replies.is_empty());
        assert_eq!(answer.blocks, result.blocks);
        adaptive.id = "adaptive-fallback".into();
        adaptive.text = "Where did the kayak outing take place again?".into();
        let mut replies = VecDeque::from([
            r#"{"operation":"describe","text":{"field":"description","term":"kayak outing"},"answer_predicate":"took_place_at"}"#,
            r#"{"action":"expand","fact":0}"#,
            r#"{"action":"inspect","fact":0}"#,
            ": {\"select\":0}\n: {\"done\":true}",
        ]);
        let fallback = investigate(
            &db,
            &adaptive,
            &Cancel::default(),
            "fixture",
            None,
            |_, _, _, _, _| Reply::Answer(replies.pop_front().expect("bounded dispatch").into()),
            |_| {},
        )
        .unwrap();
        assert_eq!(fallback.status, "partial");
        assert_eq!(fallback.blocks, result.blocks);
        let unsupported = question("omitted-date", "How many photos before 2020?");
        let answer = investigate(
            &db,
            &unsupported,
            &Cancel::default(),
            "fixture",
            None,
            |_, _, _, _, _| Reply::Answer(r#"{"operation":"count","media_kind":"photo"}"#.into()),
            |_| {},
        )
        .unwrap();
        assert_eq!(answer.status, "clarify");
        assert!(answer.evidence.rows.is_empty());
        let mut clarification = question("date-clarification", "Before 2020");
        clarification.context = answer.plan;
        let clarified = investigate(
            &db,
            &clarification,
            &Cancel::default(),
            "fixture",
            None,
            |_, stage, prompt, _, _| {
                assert_eq!(stage, "plan");
                assert!(prompt.contains("count"));
                Reply::Answer(
                    r#"{"operation":"count","media_kind":"photo","until_date":"2020-01-01"}"#
                        .into(),
                )
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(clarified.status, "complete");
        assert_eq!(clarified.evidence.coverage.total, 1);
        let multi = question(
            "multi-fact",
            "What is recorded about this item and its outing?",
        );
        let mut repeated = 0;
        let answer = investigate(
            &db,
            &multi,
            &Cancel::default(),
            "fixture",
            None,
            |_, stage, _, _, _| match stage {
                "plan" => Reply::Answer(r#"{"operation":"describe","use_anchor":true}"#.into()),
                "investigate" => {
                    repeated += 1;
                    Reply::Answer(r#"{"action":"inspect","fact":0}"#.into())
                }
                "answer" => Reply::Answer(r#"{"action":"finish","selections":[0,1]}"#.into()),
                _ => panic!("unexpected stage {stage}"),
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(repeated, ask::MAX_INVESTIGATION_TURNS);
        assert_eq!(answer.status, "complete");
        assert_eq!(answer.blocks.len(), 2);
        assert!(
            answer
                .blocks
                .iter()
                .all(|block| !block.citations.is_empty())
        );
        assert!(
            answer
                .reasoning
                .iter()
                .any(|line| line.starts_with("Skipped a graph operation"))
        );
        let q = question("second", "How many photos?");
        let answer = investigate(
            &db,
            &q,
            &Cancel::default(),
            "fixture",
            None,
            |_, _, _, _, _| Reply::Answer(r#"{"operation":"count","media_kind":"photo"}"#.into()),
            |_| {},
        )
        .unwrap();
        assert_eq!(answer.evidence.coverage.total, 1);
        let mut syntheses = 0;
        let q = question("changing", "What is the recorded site of this event?");
        let changed = investigate(
            &db,
            &q,
            &Cancel::default(),
            "fixture",
            None,
            |_, stage, _, _, _| match stage {
                "plan" => Reply::Answer(
                    r#"{"operation":"describe","use_anchor":true,"answer_predicate":"took_place_at"}"#.into(),
                ),
                "answer" => {
                    syntheses += 1;
                    fixture.query("MATCH (l:AGRLibrary {key:'library'}) SET l.revision=l.revision+1");
                    Reply::Answer(r#"{"action":"finish","selections":[0]}"#.into())
                }
                _ => panic!("unexpected stage: {stage}"),
            },
            |_| {},
        ).unwrap();
        assert_eq!(syntheses, 2);
        assert_eq!(changed.status, "changed");
        assert!(changed.blocks.is_empty());
        assert_eq!(changed.evidence.rows[0].id, "m");
        let q = question("third", "How many photos of the lake?");
        let answer = investigate(
            &db,
            &q,
            &Cancel::default(),
            "fixture",
            None,
            |_, _, _, _, _| Reply::Unknown,
            |_| {},
        )
        .unwrap();
        assert_eq!(answer.status, "unavailable");
        let mut missing_account = question("missing-account", "How many photos?");
        missing_account.scope.account = Some("removed-account".into());
        let fallback = local_suggestions(
            &db,
            &missing_account,
            &Cancel::default(),
            "Backend unavailable.",
        )
        .unwrap();
        assert_eq!(fallback.status, "clarify");
        let cancel = Cancel::default();
        let cancelled = investigate(
            &db,
            &question("cancel-planning", "How many videos?"),
            &cancel,
            "fixture",
            None,
            |_, _, _, _, _| {
                cancel.set();
                Reply::Unsent
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(cancelled.status, "stopped");
        assert!(cancelled.evidence.rows.is_empty());
        db.begin_question_attempt("abandoned", "plan").unwrap();
        db.reconcile_questions().unwrap();
        assert_eq!(
            fixture.query("MATCH (a:AGRQuestionAttempt {state:'unknown'}) RETURN count(a)")[0][0],
            agr_domain::exchanges::json!(2)
        );
        assert_eq!(
            fixture.query("MATCH (j:AGRJob) RETURN count(j)")[0][0],
            agr_domain::exchanges::json!(0)
        );

        fixture.query("UNWIND range(1,12) AS i
            CREATE (m:AGRMedia {id:'page-'+toString(i),kind:'photo'})
            CREATE (:AGRCopy {key:m.id+':a',account_id:'a',media_id:m.id})-[:AGR_COPY_OF]->(m)
            WITH count(*) AS added MATCH (l:AGRLibrary {key:'library'}) SET l.revision=l.revision+1");
        let mut inserted = false;
        let count = investigate(
            &db,
            &question("growing-count", "How many photos are in the library?"),
            &Cancel::default(),
            "fixture",
            None,
            |_, _, _, _, _| Reply::Answer(r#"{"operation":"count","media_kind":"photo"}"#.into()),
            |event| {
                if !inserted
                    && matches!(event, Update::Reasoning(ref line) if line.starts_with("Checked all matching"))
                {
                    inserted = true;
                    fixture.query("CREATE (m:AGRMedia {id:'zz-late-match',kind:'photo'})
                        CREATE (:AGRCopy {key:m.id+':a',account_id:'a',media_id:m.id})-[:AGR_COPY_OF]->(m)
                        WITH m MATCH (l:AGRLibrary {key:'library'}) SET l.revision=l.revision+1");
                }
            },
        ).unwrap();
        assert!(inserted);
        assert_eq!(count.evidence.coverage.total, 14);
        assert_eq!(count.evidence.rows.len(), ask::PAGE_SIZE);
        assert!(
            !count
                .evidence
                .rows
                .iter()
                .any(|row| row.id == "zz-late-match")
        );
        // Use the real erasure command, including its writer transaction.
        use agr_domain::removal::{RemovalStore, Remove};
        let mut writable = fixture.open("app").unwrap();
        writable.exchanges = Some(capture.clone());
        assert!(
            fixture.query("MATCH (cache:AGRAnswerCache) RETURN count(cache)")[0][0]
                .as_u64()
                .unwrap()
                > 0
        );
        writable
            .remove(&Remove {
                command_id: "ask-fixture-removal".into(),
                library_id: writable.library_id.clone(),
                media_id: "m".into(),
                revision: db.revision().unwrap(),
            })
            .unwrap();
        assert_eq!(
            fixture.query("MATCH (cache:AGRAnswerCache) RETURN count(cache)")[0][0],
            agr_domain::exchanges::json!(0)
        );
        assert!(!db.ask_anchor(&question("removed", "Where?").scope).unwrap());
        assert!(
            capture
                .inspect(db.library_id(), Some("first"), None, true)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    #[ignore = "requires disposable Neo4j and qualified oMLX text inference"]
    fn disposable_neo4j_qualifies_ask_omlx() {
        use agr_domain::ai::{Backend, Kind, Preferences, Task};
        let fixture = seed();
        let prefs = fixture.root.join("app");
        let mut preferences = Preferences::default();
        let mut backend = Backend::new("fixture-omlx".into(), Kind::Omlx);
        backend.alias = "fixture-omlx".into();
        backend.endpoint = std::env::var("AGR_FIXTURE_OMLX_ENDPOINT")
            .unwrap_or_else(|_| "http://127.0.0.1:8196".into());
        preferences.put_backend(backend);
        preferences.assign(Task::Answer, "fixture-omlx");
        preferences.set_model(
            Task::Answer,
            &std::env::var("AGR_FIXTURE_OMLX_MODEL")
                .unwrap_or_else(|_| "Qwen4-35B-A3B-oQ6e-mtp".into()),
            None,
        );
        agr_ai::preferences::save(&prefs, &preferences, agr_ai::preferences::FileState::Ready)
            .unwrap();
        let ai = agr_ai::Service::new(
            prefs.clone(),
            prefs.join("global_config.yaml"),
            Default::default(),
        )
        .unwrap();
        let db = fixture
            .connection("app")
            .open_for_browse(&fixture.open("app").unwrap().library_id, 1)
            .unwrap();
        let started = Instant::now();
        let mut count_question =
            question("live-count", "How many photos are in the selected account?");
        count_question.scope.anchor = None;
        let count = run(&db, &ai, &count_question, &Cancel::default(), |_| {}).unwrap();
        let count_supported = count.status == "complete"
            && count.evidence.coverage.total == 1
            && count
                .reasoning
                .iter()
                .any(|line| line.starts_with("Interpreted query"));
        eprintln!(
            "Ask oMLX count: {}, supported {count_supported}, {} ms",
            count.status,
            started.elapsed().as_millis()
        );
        let cases = [
            (
                "live-description",
                "What does the saved description say about this photo?",
                false,
                "kayak outing",
                1,
            ),
            (
                "live-location",
                "Where did this outing take place?",
                false,
                "Lake Blue",
                2,
            ),
            (
                "live-adaptive",
                "Where did the kayak outing take place?",
                true,
                "Lake Blue",
                2,
            ),
        ];
        let mut successful = usize::from(count_supported);
        let mut live_plan = None;
        for (id, text, unanchored, value, citations) in cases {
            let mut q = question(id, text);
            if unanchored {
                q.scope.anchor = None;
            }
            let start = Instant::now();
            let mut streamed = 0;
            let result = run(&db, &ai, &q, &Cancel::default(), |event| {
                if matches!(event, Update::Block { .. }) {
                    streamed += 1;
                }
            })
            .unwrap();
            let expanded = result
                .reasoning
                .iter()
                .any(|line| line.starts_with("Checked the saved relationships"));
            let supported = result
                .blocks
                .iter()
                .any(|block| block.text.contains(value) && block.citations.len() == citations)
                && (id != "live-adaptive" || expanded);
            eprintln!(
                "Ask oMLX {id}: {}, supported {supported}, expanded {expanded}, {streamed} streamed, {} ms",
                result.status,
                start.elapsed().as_millis()
            );
            successful += usize::from(supported);
            if id == "live-location" && supported {
                live_plan = result.plan;
            }
        }
        if let Some(context) = live_plan {
            let mut q = question(
                "live-follow-up",
                "And what place was recorded for that outing?",
            );
            q.context = Some(context);
            let result = run(&db, &ai, &q, &Cancel::default(), |_| {}).unwrap();
            let supported = result
                .blocks
                .iter()
                .any(|block| block.text.contains("Lake Blue") && block.citations.len() == 2);
            eprintln!(
                "Ask oMLX follow-up: {}, supported {supported}",
                result.status
            );
            successful += usize::from(supported);
        }
        let attempts = fixture.query("MATCH (a:AGRQuestionAttempt) RETURN a.request,a.stage,a.state ORDER BY a.request,a.created_ms");
        eprintln!("Ask oMLX attempts: {attempts:?}");
        eprintln!(
            "Ask oMLX: {successful}/5 supported questions, {} ms",
            started.elapsed().as_millis()
        );
        let captured = ai
            .exchanges
            .inspect(db.library_id(), None, None, true)
            .unwrap();
        let requests = captured
            .iter()
            .filter(|row| row["kind"] == "request")
            .count();
        let responses = captured
            .iter()
            .filter(|row| row["kind"] == "response")
            .count();
        let invalid_citations = captured
            .iter()
            .filter(|row| {
                row["kind"] == "citation_validation" && row["payload"]["verified_terminal"] == false
            })
            .count();
        let retrievals = captured
            .iter()
            .filter(|row| row["kind"] == "retrieval")
            .count();
        eprintln!(
            "M42 Ask capture: requests={requests}, responses={responses}, retrievals={retrievals}, invalid_terminal_citations={invalid_citations}"
        );
        assert_eq!(requests, attempts.len());
        assert_eq!(requests, responses);
        assert_eq!(successful, 5);

        fixture.query("CREATE (a:AGRAccount {id:'b',key:'b',address:'b@example.invalid'}),
            (m:AGRMedia {id:'winter-photo',kind:'photo',current_description_id:'winter-description'}),
            (v:AGRMedia {id:'quay-video',kind:'video',current_description_id:'quay-description'}),
            (g:AGRGeneratedText {id:'winter-description',kind:'photo_description',text:'A winter paddle'}),
            (h:AGRGeneratedText {id:'quay-description',kind:'video_description',text:'Old Quay'}),
            (event:AGRClaimValue {key:'winter-event',kind:'event',text:'winter paddle'}),
            (place:AGRClaimValue {key:'quay',kind:'place',text:'Old Quay'}),
            (c:AGRClaim {id:'winter-membership',predicate:'taken_during',origin:'ai',effective:true,provisional:true}),
            (p:AGRClaim {id:'winter-location',predicate:'took_place_at',origin:'ai',effective:true,provisional:true})
            CREATE (:AGRCopy {key:'winter-photo:b',account_id:a.id,media_id:m.id})-[:AGR_COPY_OF]->(m),
                (:AGRCopy {key:'quay-video:b',account_id:a.id,media_id:v.id})-[:AGR_COPY_OF]->(v),
                (g)-[:AGR_TEXT_OF]->(m),(h)-[:AGR_TEXT_OF]->(v),
                (c)-[:AGR_CLAIM_OF]->(m),(c)-[:AGR_CLAIM_VALUE]->(event),
                (p)-[:AGR_CLAIM_OF]->(m),(p)-[:AGR_CLAIM_SUBJECT]->(event),(p)-[:AGR_CLAIM_VALUE]->(place),
                (c)-[:AGR_CITES {version:g.id,field:'description',start:2,end:15,quote:'winter paddle'}]->(m),
                (p)-[:AGR_CITES {version:h.id,field:'nearby_description',start:0,end:8,quote:'Old Quay'}]->(v)
            WITH m MATCH (l:AGRLibrary {key:'library'}) SET l.revision=l.revision+1");
        let mut held_out = question("live-holdout", "Where did the winter paddle take place?");
        held_out.scope.account = Some("b".into());
        held_out.scope.anchor = None;
        let fixed = Plan::parse(r#"{"operation":"describe","text":{"field":"any_text","term":"winter paddle"},"answer_predicate":"taken_during"}"#).unwrap();
        let started = Instant::now();
        let fixed = db.ask_page(&fixed, &held_out.scope, None).unwrap().value;
        let fixed_ms = started.elapsed().as_millis();
        assert_eq!(fixed.rows.len(), 1);
        assert_eq!(fixed.facts.len(), 1);
        assert!(ask::block(&fixed.facts, 0, Some("took_place_at")).is_none());
        let started = Instant::now();
        let adaptive = run(&db, &ai, &held_out, &Cancel::default(), |_| {}).unwrap();
        let complete_path = adaptive.blocks.iter().any(|block| {
            block.text.contains("Tentative")
                && block.text.contains("Old Quay")
                && block
                    .citations
                    .iter()
                    .any(|cite| cite.media.id == "winter-photo")
                && block
                    .citations
                    .iter()
                    .any(|cite| cite.media.id == "quay-video")
        });
        let expanded = adaptive
            .reasoning
            .iter()
            .any(|line| line.starts_with("Checked the saved relationships"));
        eprintln!(
            "Ask oMLX held-out: fixed seed {fixed_ms} ms, status {}, complete path {complete_path}, expanded {expanded}, {} ms",
            adaptive.status,
            started.elapsed().as_millis()
        );
        assert!(complete_path && expanded);
    }
}
