# P1-M1 — Research

Status: Done

Find out what the owner can reliably learn about a Google Photos image, how to represent it in a graph, and where human judgment is needed. Give P1-M2 evidence and alternatives for the current Mac.

## Scope

Review prior art, official documentation and research. Trace a synthetic photo through the proposed workflow. Leave architecture selection, dependency changes, implementation and live access to personal data out of this milestone.

## Follow-up research after the owner interview

Use the [current product decisions](../product-behavior.md) to evaluate the following questions. The original findings below predate those decisions.

- [x] **R8. Timeline** — [Test viewer resume and changed Next links](../archive/research/p1-m1/timeline-and-scale.md#r8-what-the-viewer-can-verify). The offline viewer traversed 100,000 items. A fresh viewer lost the old position.
- [x] **R9. Scale** — [Estimate time and storage and measure a vector lookup](../archive/research/p1-m1/timeline-and-scale.md#r9-what-100000-photos-imply). A warm exact search across 100,000 synthetic vectors took 31.25 ms at the median.
- [x] **R10. AI settings** — [Check backend combinations, search and usage limits](../archive/research/p1-m1/ai-backends-and-web-research.md). One shared selection still needs per-task readiness checks. A timed-out paid call may consume its reserved allowance.
- [x] **R11. Knowledge and corrections** — [Check owner precedence and reuse](../archive/research/p1-m1/graph-answers-and-corrections.md#r11-how-can-an-agent-publish-while-preserving-corrections). All 24 synthetic event orders preserved the correction.
- [x] **R12. Retrieval and GUI** — [Test a photo question and examine Qt exploration](../archive/research/p1-m1/graph-answers-and-corrections.md#r12-can-the-owner-verify-an-answer). Correcting the returned photo IDs left the result count unchanged.

### Closeout evidence

- [x] [Mixed-media order and recovery](../archive/research/p1-m1/timeline-and-scale.md#mixed-media-and-interrupted-writes). A synthetic transaction preserved the original links and position on rollback. A verified replacement kept the intervening video record. Deferred image work may need to reacquire the source.
- [x] [Paid usage retries and reset boundaries](../archive/research/p1-m1/ai-backends-and-web-research.md#retries-and-period-boundaries). A late settlement updated its original period exactly once in the fixture. The accounting unit and reset period remain architecture decisions.

Live viewer recovery and provider billing reconciliation remain implementation checks. The database and search provider remain open for architecture. The Qwen bundle remains an implementation decision.

## Original research questions and completion checklist

- [x] **R1. Access** — How does `bu` sign in and obtain images? [Compare coverage, consent and retention](../archive/research/p1-m1/google-photos.md#r1-what-sign-in-provides).
- [x] **R2. Metadata** — Which sources provide an ID, description, capture time, time zone and location? [Trace a missing offset and absent GPS](../archive/research/p1-m1/google-photos.md#r2-what-a-photo-can-tell-us).
- [x] **R3. Descriptions** — How does an image become a caption? [Trace the connectors and check the installed model](../archive/research/p1-m1/local-ai-and-qt.md#r3-from-image-to-description).
- [x] **R4. Similarity and themes** — What distinguishes copies, similar scenes, themes and events? [Compare methods and a synthetic ranking](../archive/research/p1-m1/photo-similarity.md).
- [x] **R5. Agentic extraction** — Which triples have evidence? [Trace a candidate kayak and a rejected city](../archive/research/p1-m1/agentic-photo-graph.md#r5-how-an-agent-could-build-grounded-triples).
- [x] **R6. Graph management** — How do writes affect later results? [Compare two stores and trace a photo through deletion](../archive/research/p1-m1/agentic-photo-graph.md#r6-which-graph-database-fits).
- [x] **R7. Qt integration** — What evidence carries over to this Mac? [Compare the CXX-Qt study, local toolchain and bu](../archive/research/p1-m1/local-ai-and-qt.md#r7-qt-integration-on-the-current-mac).

## Findings for P1-M2

The table records the original questions. Use the [owner interview](changelog.md#entries), [product behavior](../product-behavior.md), [GUI requirements](../ux-gui.md) and [follow-up findings](#follow-up-research-after-the-owner-interview) for current scope. See [deferred owner decisions](../product-behavior.md#deferred-owner-decisions) for the remaining choices and their timing.

| Question at the end of research | Evidence from P1-M1 |
|---|---|
| Interactive selection, bulk history or both? | Picker supports owner-selected batches and removes GPS. Exports can supplement local originals. Automated viewer traversal has terms and reliability risks. Verify permitted retention before committing to a source. |
| Which model and processing location? | The local Ollama server reported vision support, but the installed Qwen digest fails the exact JPEG check in both copies of `alt-ai`. A compatible bundle or new qualification is needed for that path. |
| What can the agent publish? | Separate observations, model proposals and owner corrections. Require support for place and time. Review uncertain claims and keep visual similarity separate from identity. |
| Which graph and search approach? | Embedded RDF fits explicit triples. A property graph offers another path with vector search. Compare using the same correction, retrieval and removal cases. |
| Which Qt frontend? | Both references support evaluating QML with a thin Rust bridge. Live editing, cancellation and model updates remain untested in this project. |

## Evidence standard

The [research approach](milestone-01-research-architecture.md) distinguishes local observations and published sources from proposals and synthetic examples. The closeout used offline viewer tests and temporary SQLite fixtures with synthetic data. P1-M1 is [exempt from the Rust checks](../development-process.md#definition-of-done).
