# P1-M42 — AI Exchange Storage Research and Design Review

Status: Done

Research and review on 2026-12-21, covering local inference observability, retention, GraphRAG diagnostic evaluation, and future learning from recent exchanges. The recommendations informed the storage contract and its acceptance criteria. [Implementation evidence](milestone-42-ai-request-response-storage-overview.md#implementation-evidence)

[Overview](milestone-42-ai-request-response-storage-overview.md) · [Architecture](milestone-42-ai-request-response-storage-architecture.md) · [Ask qualification](milestone-22-ask-research.md)

## Approaches considered

| Approach | Advantages | Fit for M42 |
| --- | --- | --- |
| Extend ordinary TRACE logs | Very small change, familiar logs | Existing metadata-only traces are useful for correlation, but payload search, consistent retention, feedback and ordered multi-stage reconstruction would be difficult. |
| Store exchanges inside Neo4j | Direct traversal to facts and items | Adds high-volume transient text to the authoritative graph and its backups, conflicts with the separate-database decision, and complicates revision isolation. |
| Separate SQLite store | Local transactional recording, indexed joins and expiry, existing dependency | Recommended. Record typed workflow runs and exchange events with stable cross-store references. Requires explicit reconciliation for removal and outcome delivery. |
| OpenTelemetry/OpenInference instrumentation and a local observability server | Established tracing structure, visual tooling and interoperability | Useful vocabulary for a later adapter or viewer. Additional services and payload copies increase maintenance and retention complexity. Adopt conceptual compatibility through the local record format first. |

Use the trace/span model from [OpenInference span kinds](https://openinf.dev/spec/general/span-kinds.html) and the [OpenTelemetry GenAI conventions](https://github.com/open-telemetry/semantic-conventions-genai) as design references. Distinguish inference, retrieval, evaluation, and local flow events, and record parent relationships, model identity and timing. M42 can implement this with the existing Rust and SQLite stack. Keep captured content local and version the application-specific fields, particularly evidence revisions, settlement, and delivery status.

## Source audit and corrections

| Observation in the current code | Implication for the implementation |
| --- | --- |
| `RunProvider::send_traced` receives `_attempt` but drops it before `Service::send`. The domain `Attempt` has an ID, job, task and revision. | Propagate the actual task attempt and explicit library/item/evidence identities across the boundary. [Provider](../../../crates/ai/src/execution.rs) · [Attempt](../../../crates/domain/src/jobs/tasks.rs) |
| The Analyze closure selects structured or text content and clears oversized workflow replies. Describe parses and keeps selected fields. | Store both exposed terminal content forms before these mappings, including content rejected by application limits. [Execution](../../../crates/ai/src/execution.rs) |
| Ask `dispatch` creates a durable question attempt, then calls the model closure without that ID. `Service::question` limits streamed display and may return before draining buffered events. | Pass the durable attempt to capture. Consume the single event stream once, preserving provisional and terminal content independently. [Ask dispatch](../../../crates/workflows/src/ask.rs) · [AI execution](../../../crates/ai/src/execution.rs) |
| Ask's worker and controller can reject or withdraw a completed answer after workflow return. | Record delivery decisions after revision, session and generation checks. A valid synthesis can still fail to reach the user. [Ask controller](../../../src/ask_controller.rs) |
| Settings uses a separate `test_backend` call. Qualification invokes `capabilities`, which is documented as inspection without user content. | Capture library inference and qualification context according to scope. Keep standalone Settings diagnostics separate. [Backends](../../../crates/ai/src/backends.rs) |
| The pinned alt-ai API exposes sanitized diagnostics, locally validated structured output and a bounded stream of text/progress/tool events. It supplies token totals when available but has no token log probabilities in its outcome. | Preserve exposed fields faithfully and mark unavailable or overflowed content. Raw provider wire data and unexposed model state cannot be reconstructed. [Pinned alt-ai source](https://github.com/pastry-personal5/alt-ai/tree/9c9c14115852b591e95dca3f53d2654811230868/src/api) |
| Existing preferences already use rusqlite and app-private file helpers. Existing removal receipts identify a command and binding, but the store will need a durable way to clean up all linked exchange payloads. | Build exchange-specific migrations and a removal outbox without changing dependency directions. [Preferences](../../../crates/ai/src/preferences.rs) · [Removal](../../../crates/library/src/removal.rs) |

The phase summary still said three days after the owner changed retention to seven days. The summary now uses 168 hours, consistent with the owner decision. The earlier three-day changelog entry remains historical.

## Retention and capacity

SQLite's normal delete semantics hide rows from new queries. `secure_delete=ON` overwrites deleted content in ordinary tables. WAL checkpoints can be blocked by active reader snapshots and virtual-table shadow storage has additional limitations. Use short read transactions, indexed expiration, secure deletion, checkpoint maintenance and app-mediated reads that enforce removal and expiry at each request. [SQLite secure deletion](https://www.sqlite.org/pragma.html#pragma_secure_delete) · [SQLite WAL](https://www.sqlite.org/wal.html)

A synthetic local probe with Python's SQLite 3.50.4 used one 1,400-byte marker blob, WAL, and `secure_delete=ON`. After an insert and checkpoint, a reader held a snapshot open while a second connection deleted the row. A fresh query counted zero rows, the snapshot still counted one, and `wal_checkpoint(TRUNCATE)` reported busy `(1, 1, 0)`. The marker was still present in the main file. After closing the reader, checkpoint returned `(0, 0, 0)`, the marker was absent from the main file, and the WAL length was zero. This supports the proposed reader and cleanup design. It is a small synthetic probe of the local Python SQLite build. Qualify the bundled Rust SQLite implementation separately, including sidecars, larger payloads and interruption.

Illustrative capacity scenarios (decimal units, payload bytes only):

| Calls per day | Mean stored size per call | Seven-day payload volume |
| ---: | ---: | ---: |
| 1,000 | 10 kB | 70 MB |
| 10,000 | 20 kB | 1.4 GB |
| 50,000 | 50 kB | 17.5 GB |

These are sensitivity estimates. Measure real prompt, response, event and workflow-context sizes, including local unmetered calls and no-call Ask turns. Track both the logical volume and actual file size plus WAL high-water mark. Exercise a synthetic seven-day arrival/expiry cycle with a controlled clock. Report median and p95 capture latency, peak database and journal size and capture-gap rate. Preserve unexpired payloads under load and make storage errors visible.

## Diagnostic experiment design

RAGChecker (Ru et al., NeurIPS 2024) evaluates retrieval and generation separately at the claim level. For an evidence-backed photo graph, this suggests instrumenting each local query and candidate filter and judging both the evidence supplied to the model and the claims it subsequently makes. [RAGChecker paper](https://proceedings.neurips.cc/paper_files/paper/2024/hash/27245589131d17368cccdfa990cbf16e-Abstract-Datasets_and_Benchmarks_Track.html)

### Analyze

Start with the four oMLX failures recorded in M41, and include at least one complete successful item, zero-triple item, repaired response and verified fallback. Replay saved responses through the same version of parsing and validation against the original evidence snapshot. Compare first-pass and final outcomes and inspect claim-level rejection rules. Supplement those cases with fixtures for preparation failure, transport failure, missing or malformed structured output, ambiguous evidence, and stale publication.

| Metric | Definition |
| --- | --- |
| Item failure rate | Terminal failed eligible items / settled eligible items, with skipped and pending counts separate. |
| First-pass validation | First responses passing the applicable parser and evidence validator / first responses with an available terminal reply. |
| Repair rate | Items invoking at least one repair / items reaching extraction. |
| Verified fallback rate | Items publishing prior verified findings after an unsuccessful repair / items reaching extraction. |
| Supported claim precision and coverage | Human-supported published claims / reviewed published claims, and supported expected claims recovered / annotated expected claims. |

A zero-triple success may be correct for an item with insufficient evidence. A high triple count alone has no demonstrated quality benefit. Record missing inputs, excluded cases and each denominator. [M41 live failure evidence](milestone-41-gui-polish-for-analyze-overview.md#verification-evidence)

### Ask

Build a labeled case set from the existing M22 qualification questions, adding owner-reported cases. Include correct answers, reasonable abstentions, poor but completed answers, follow-ups, scoped accounts and dates, exact counts and a changed graph. For each case, annotate the intended scope, required evidence and supported answer claims before examining the generated result. Compare the following stages on the same inputs and graph/evidence snapshot.

1. Intent and scope. Check the accepted plan against the question, account, date and follow-up context.
2. Graph coverage. Determine whether the expected facts and media were actually present and eligible at that revision.
3. Retrieval. Compare the expected evidence with the materialized candidates, filters, cutoffs, adaptive query decisions and final synthesis packet. Distinguish an absent graph fact from a retrieval miss or a ranking/budget exclusion.
4. Synthesis. Replay against saved evidence; compare claim correctness, relevance, completeness and citations. With an explicitly labeled oracle evidence packet, regenerate one controlled answer to investigate whether retrieval or synthesis limits quality. Perform new inference only as part of a separately metered qualification run.
5. Delivery. Verify the final answer shown, including revision-driven invalidation, cache reuse, fallback, cancellation or withdrawal.

| Metric | Definition |
| --- | --- |
| Intent/scope accuracy | Cases with the intended question and account/date/follow-up interpretation / labeled cases. |
| Evidence recall | Required available facts or media present in the synthesis packet / required available facts or media. Report graph coverage against all expected evidence separately. |
| Claim precision and recall | Supported correct answer claims / judged answer claims, and required answer claims delivered / annotated required claims. |
| Citation support and coverage | Claims whose cited sources support them / claims with citations, and claims requiring evidence with supporting citations / claims requiring evidence. |
| Abstention and fallback | Appropriate abstentions / labeled insufficient-evidence cases. Report inappropriate abstentions and fallback / all applicable cases separately. |

Use fixed case IDs, versions, and sample counts by backend/task. Report unresolved and incomplete captures instead of dropping them from the case set. A missing stage is evidence of a capture gap unless an authoritative record establishes that it did not execute. Compare one change at a time, using held-out cases from different media or question groups for later quality improvements. Preserve private per-case payloads only in the seven-day store. Keep synthetic regression cases and aggregate measurements free of owner photo text, questions, and identifiers that would reconstruct expired examples.

## Learning methods and data readiness

The InstructGPT work used human demonstrations followed by preference comparisons, reward modeling and RL. DPO optimizes a policy directly from preference data. Both motivate capturing explicit supervision and provenance; neither implies that a trace of arbitrary calls is already a training dataset. [InstructGPT (Ouyang et al., 2022)](https://arxiv.org/abs/2203.02155) · [Direct Preference Optimization (Rafailov et al., 2023)](https://arxiv.org/abs/2305.18290)

| Candidate method | Example M42 can prepare | Further requirements |
| --- | --- | --- |
| Offline evaluation and prompt optimization | Fixed prompt, evidence, completion, validator outcome and human label | Freeze the evaluation corpus and test prompt variants against it. This can benefit all configured backends. |
| Supervised fine-tuning | Original input and explicitly verified or corrected target completion | Trainable model, compatible chat template and output schema, quality screening. |
| Preference tuning or reward modeling | Same effective input and two compared completions with explicit preference | Identical evidence/scope and output contract, attributable judgment, compatible model. A repair changes the prompt and is not automatically a preference pair. |
| Reinforcement learning with verifiable or human-derived rewards | Prompt, typed observations/actions and versioned outcome signals | Trainable policy, rollout generation, reward design and any algorithm-required probabilities/checkpoint identities. Stored remote model responses alone cannot provide all of these. |

The current TRL dataset conventions illustrate distinct prompt/completion, paired preference, unpaired preference and rollout-oriented prompt formats. Design M42's reader around source trace identity and validated labels, with future adapters to these formats. [TRL dataset formats](https://huggingface.co/docs/trl/dataset_formats)

Candidate rewards include valid schema, evidence support and citation completeness. Track task success, true claim coverage, inappropriate abstention and human quality as separate signals to detect reward shortcuts such as publishing no claims or adding superficial citations. Avoid learning from transport errors as if they were rejected linguistic completions. Use explicit positive/negative/unknown judgments and retain rubric/version and whether the judge was a human, validator or model evaluator. Keep multiple ratings attributable to their source and record reversals. Group training/validation splits by media, nearby evidence clusters and related Ask turns to reduce leakage. Use only recent examples and exclude incomplete or incompatible targets from training views while retaining them for debugging.

The seven-day window is sufficient for recent-case evaluation and data-contract qualification. A durable curated corpus, training infrastructure, model and algorithm selection, and a separate retention policy remain subsequent owner decisions. The local reader should make examples available promptly without copying them into a permanent dataset.
