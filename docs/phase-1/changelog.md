# Phase 1 changelog

Status: Active

Owner decisions and changes to the phase.

## Entries

- 2026-12-12 — The owner decided that analysis continues after Stop, removed items stay removed until the removal is undone, and historical records are hidden by default. [Import and timeline order](../product-behavior.md#import-and-timeline-order) · [Bulk movement](../product-behavior.md#bulk-movement-between-accounts)
- 2026-12-12 — An architecture review matched the storage design to the installed Neo4j Community Edition, kept paging stable during imports, allowed timeline reordering across runs, defined accounting for paid question calls and let analysis finish after Stop. [Review checklist](milestone-02-software-overview.md#architecture-review-revision)
- 2026-12-12 — The owner identified multiple Google accounts as important source metadata. The design scopes Takeout imports, viewer updates and Google Photos order to each account and supports combined chronological browsing. [Source accounts](../software-architecture.md#source-accounts)
- 2026-12-12 — The owner chose Google Takeout for the initial import and the web viewer for incremental updates. The library supports both capture date and time and verified Google Photos order. [Import and timeline order](../product-behavior.md#import-and-timeline-order)
- 2026-12-12 — Revised P1-M2 around inward dependencies, focused Rust use cases and typed adapter contracts. Specified the first search path and boundary checks for the P1-M3 scaffold. [Software architecture](../software-architecture.md#runtime-boundaries) · [Delivery order](milestone-02-software-architecture.md#delivery-order)
- 2026-12-12 — P1-M2 produced the [software architecture](../software-architecture.md) and [design walkthroughs](milestone-02-software-architecture.md#design-walkthroughs). P1-M3 remains planned. No dependencies or services were installed.
- 2026-12-12 — The owner chose a [shared per-import allowance](../product-behavior.md#ai-processing) for paid AI calls and all web searches. Separate questions fall outside it. Text and visual search providers are configurable and will be selected later.
- 2026-12-12 — The owner chose to [analyze opening video frames](../software-architecture.md#video-evidence) and deferred the number of frames to implementation.
- 2026-12-12 — The owner chose a separately installed local Neo4j service with integrated vector search after the [storage comparison](milestone-02-software-architecture.md#storage-comparison). Keep exact scoring as a reference for recall.
- 2026-12-12 — Completed P1-M1 after researching [mixed-media order and paid usage recovery](milestone-01-research-overview.md#closeout-evidence). Archived the follow-up findings and recorded the remaining architecture and implementation checks.
- 2026-12-12 — [Follow-up evidence](milestone-01-research-overview.md#follow-up-research-after-the-owner-interview) covers offline viewer behavior, scale, backend capabilities, paid usage, corrections and cited answers. P1-M1 remains active. P1-M2 has not started.
- 2026-12-12 — The owner reopened P1-M1 after the interview. [R8–R12](milestone-01-research-overview.md#follow-up-research-after-the-owner-interview) investigate the selected workflow. The first seven findings remain archived as historical evidence.
- 2026-12-12 — The owner chose [selective web research](../product-behavior.md#ai-processing) with reuse for repeated subjects, a [configurable usage limit](../ux-gui.md#settings) and separate display of findings that conflict with owner corrections.
- 2026-12-12 — The owner selected Qt Quick and QML through CXX-Qt, set the [collection size target](../product-behavior.md) and allowed automatic visual search with crops or whole images. P1-M2 will evaluate and recommend a graph database.
- 2026-12-12 — The owner chose [automatic graph updates and web research](../product-behavior.md#ai-processing) and [per-task AI settings](../ux-gui.md#planned) with one button to use the same backend for all tasks. Revisit the [Qwen JPEG compatibility issue](../archive/research/p1-m1/local-ai-and-qt.md#local-compatibility-result) with the owner at implementation time.
- 2026-12-12 — The owner chose the signed-in `bu` viewer, a resumable import from the open photo and [main timeline order](../product-behavior.md#import-and-timeline-order). Changes to the sequence preserve skipped photos. The owner also specified [local retention](../product-behavior.md#local-data), configurable AI, interactive graph exploration and questions with supporting photos.
- 2026-12-12 — P1-M1 concluded with [seven research findings](milestone-01-research-overview.md). The Google Photos access limits and local model mismatch remain inputs to P1-M2. No architecture or dependency was selected.
- 2026-12-12 — The owner opened P1-M1 to investigate Google Photos access, descriptions, similarity, themes, time, location and agent-generated triples in a graph database. Use the current Mac, `bu`, `alt-ai` and the linked CXX-Qt study as references.
- 2026-12-12 — The owner set the order to Research, Software Architecture and Scaffolding, with a [validation exemption](../development-process.md#definition-of-done) for the first two milestones.
