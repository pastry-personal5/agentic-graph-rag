# Phase 1 — Photo graph foundations

Status: Active

Establish how the owner's Mac can turn Google Photos content into a graph, then design, scaffold and build the application described in [product behavior](../product-behavior.md).

## Exit criteria

- Research identifies the available photo evidence, its limits and the choices that affect the architecture.
- The software architecture describes how to get from photos to a managed graph.
- The application scaffold passes the [required checks](../contribution-guide.md#required-validation).
- The owner verifies the [v1.0.0 workflow](../product-behavior.md#intended-capabilities) on their Mac, from account-bound import and update through Browse, Analyze, graph correction, Review, and cited answers.
- A run with approximately 100,000 synthetic items records import and retrieval performance, and a restore recovers the library and preserves its evidence.

## Milestones

Follow the milestones in order. Use the [architecture delivery order](milestone-02-software-overview.md#delivery-order) for verification guidance. Start with synthetic exports, viewer observations, and deterministic AI responses. Qualify live inputs and connectors in their feature milestones.

### P1-M1 — Research

Status: Done

The [overview](milestone-01-research-overview.md) links the original research, the follow-up after the owner interview and the closeout evidence.

### P1-M2 — Software Architecture

Status: Done

The [overview](milestone-02-software-overview.md) and [evaluation](milestone-02-software-architecture.md) trace the [architecture](../software-architecture.md) from viewer to editable graph and cited answers.

### P1-M3 — Scaffolding

Status: Done

The desktop app searches synthetic records through the Qt bridge and an independently buildable Rust core. See the [completion evidence](milestone-03-scaffolding-overview.md#completion-checklist) and [architecture](milestone-03-scaffolding-architecture.md).

### P1-M4 — Local Library Connection

Status: Done

Goal: Open, check and initialize the owner's Neo4j library securely.

Plan: [Overview](milestone-04-local-library-connection-overview.md) · [Architecture](milestone-04-local-library-connection-architecture.md)

### P1-M5 — Main Window Shell

Status: Done

Goal: Provide the navigation, menus, dark appearance and bottom pane that later features use.

Plan: [Overview](milestone-05-main-window-shell-overview.md) · [Architecture](milestone-05-main-window-shell-architecture.md)

### P1-M6 — Takeout Ingestion

Status: Done

Goal: Ingest account-bound Takeout exports with retry-safe batches, stable media IDs, metadata, and thumbnails.

Plan: [Overview](milestone-06-takeout-ingestion-overview.md) · [Architecture](milestone-06-takeout-ingestion-architecture.md)

### P1-M7 — Job Queue and Import Controls

Status: Done

Goal: Run jobs one at a time from a queue. Start, stop, resume and cancel imports from the GUI and follow their progress, history and problems.

Plan: [Overview](milestone-07-job-queue-and-import-controls-overview.md) · [Architecture](milestone-07-job-queue-and-import-controls-architecture.md)

Notes: Verify queue order, restart behavior, and checkpoint recovery with Import. Analyze and Review use the same queue as they are added. Update library runs separately in the foreground.

### P1-M8 — Browse by Capture Time

Status: Done

Goal: Page through thumbnails and item details by capture date and time across accounts.

Plan: [Overview](milestone-08-browse-by-capture-time-overview.md) · [Architecture](milestone-08-browse-by-capture-time-architecture.md)

Notes: Verified capture-time paging, schema recovery, selection and live Browse during a multi-batch import. [Evidence](milestone-08-browse-by-capture-time-overview.md#acceptance-evidence)

### P1-M9 — Google Photos Browser

Status: Done

Goal: Sign in through the embedded viewer and verify the account and open item.

Plan: [Overview](milestone-09-google-photos-browser-overview.md) · [Architecture](milestone-09-google-photos-browser-architecture.md)

Notes: The owner [approved Qt WebEngine](../product-behavior.md#owner-approved-constraints) on 2026-12-13. Live sign-in and account identification [passed on the target Mac](milestone-09-google-photos-browser-overview.md#acceptance-evidence). Sign-in through `accounts.google.co.kr` is [not yet verified](changelog.md#entries).

### P1-M28 — One Record per Photo

Status: Done

Goal: Store each byte-identical photo or video once across accounts and list the copies that an import finds.

Plan: [Overview](milestone-28-one-record-per-photo-overview.md) · [Architecture](milestone-28-one-record-per-photo-architecture.md)

Notes: Completed before P1-M10. The native upgrade, export picker, and account filters passed on the target Mac with disposable data. [Acceptance evidence](milestone-28-one-record-per-photo-overview.md#acceptance-evidence)

### P1-M10 — Update Library

Status: Done

Goal: Reconcile slides from an owner-started, foreground Google Photos update and browse verified Google Photos order independently for each account.

Plan: [Overview](milestone-10-update-library-overview.md) · [Architecture](milestone-10-update-library-architecture.md)

Notes: Live playback passed on two test accounts, including stored-file comparisons and verified timeline end. Standard builds enable Start and Resume for eligible accounts. [Acceptance evidence](milestone-10-update-library-overview.md#december-16-owner-run)

### P1-M29 — Refactoring

Status: Done

Goal: Establish reusable library write, job and GUI boundaries, and shorten focused verification with independently runnable test suites.

Plan: [Overview](milestone-29-refactoring-overview.md) · [Architecture](milestone-29-refactoring-architecture.md)

Notes: P1-M10 is complete. Deliver the [writer, asset recovery, and fixture handoff](milestone-29-refactoring-architecture.md#p1-m11-handoff) before P1-M11 resumes.

### P1-M11 — Removal and Reimport

Status: Done

Goal: Remove shared items and their private evidence across all holding accounts and suppress known source keys until the owner allows reimport. Extend cleanup coverage as later milestones add generated text, vectors, and review history.

Plan: [Overview](milestone-11-removal-and-reimport-overview.md) · [Architecture](milestone-11-removal-and-reimport-architecture.md) · [Execution plan](milestone-11-removal-and-reimport-execution-plan.md)

Notes: Completed with the stage 6 fixture runs. Removal, suppression, recovery and Allow reimport passed the focused disposable fixtures on fresh instances, the Qt Quick confirmation suite, and the implementer's native sheet run; owner-run tests are exempt, and the post-removal native UI checks remain blocked by the locked GUI session. [Acceptance evidence](milestone-11-removal-and-reimport-overview.md#acceptance-evidence-so-far)

### P1-M12 — Settings and AI Backends

Status: Done

Goal: Save backend choices per AI task, backend permissions, and the default job call limit in Settings.

Plan: [Overview](milestone-12-settings-and-ai-backends-overview.md) · [Architecture](milestone-12-settings-and-ai-backends-architecture.md)

Notes: Completed with four backend types described in one type table. Settings saves backends, task assignments, permissions, and the call limit, and shows alt-ai's task support. The native folder picker and the 1× bitmap checks are exempt. Qwen Code ACP - Local's test prompt still fails on Qwen Code 0.30.3, which alt-ai has not qualified. [Acceptance evidence](milestone-12-settings-and-ai-backends-overview.md#acceptance-evidence-so-far)

### P1-M30 — Ollama - Local Settings

Status: Done

Goal: Let the owner set the host, port, and thinking of an Ollama - Local backend from its row in Settings.

Plan: [Overview](milestone-30-ollama-local-settings-overview.md) · [Architecture](milestone-30-ollama-local-settings-architecture.md)

Notes: Completed with a **More** menu and a **Settings…** sheet on Ollama - Local rows. Hosts are limited to this Mac. The live check covered an unreachable port, Restore Defaults, and thinking on. [Acceptance evidence](milestone-30-ollama-local-settings-overview.md#acceptance-evidence-so-far)

### P1-M31 — SQLite Preferences

Status: In progress

Goal: Store Settings preferences in a private, schema-versioned SQLite database, replacing `preferences.json` without carrying it over.

Plan: [Overview](milestone-31-sqlite-preferences-overview.md) · [Architecture](milestone-31-sqlite-preferences-architecture.md)

Notes: Runs before P1-M13, which reads the saved call limit. An unreadable database is deleted and recreated on the next valid save. [Owner decisions](milestone-31-sqlite-preferences-overview.md#owner-decisions)

### P1-M32 — AI Connectors and Settings Polish

Status: Done

Goal: Move to alt-ai v5.1.0 and its connector names, add oMLX, drop Qwen Code, and widen the Type selector in Settings.

Plan: [Overview](milestone-32-ai-connectors-and-settings-polish-overview.md) · [Architecture](milestone-32-ai-connectors-and-settings-polish-architecture.md)

Notes: Completed on alt-ai v5.1.0 (`251ea0d`). An oMLX row listed its model, answered **Test Backend** with the key from the config file, and showed both photo tasks as supported. Without a key, the test reported the backend is not signed in. A live fix keeps the settings worker's runtime running, so idle HTTP connections no longer fail every second test. Runs before P1-M13. [Acceptance evidence](milestone-32-ai-connectors-and-settings-polish-overview.md#acceptance-evidence) · [Owner decisions](milestone-32-ai-connectors-and-settings-polish-overview.md#owner-decisions)

### P1-M33 — GUI Polish

Status: Done

Goal: Fix small main window issues the owner reports, starting with centered bottom pane tab titles and a layout restored across sessions.

Plan: [Overview](milestone-33-gui-polish-overview.md) · [Architecture](milestone-33-gui-polish-architecture.md)

Notes: Closed at the owner's request after the native relaunch verified window geometry, bottom pane state, and Search and Browse list widths with a disposable library. [Acceptance evidence](milestone-33-gui-polish-overview.md#closeout-validation)

### P1-M13 — Recoverable AI Tasks and Call Limits

Status: Done

Goal: Use deterministic providers to verify per-job estimates and limit overrides, call accounting through stop and resume, and safe handling of late results.

Plan: [Overview](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md) · [Architecture](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md)

Notes: Completed with schema version 8, one attempt path for metered calls and per-job call limits in setup and job controls. No production task runs yet: P1-M14 freezes profiles, creates tasks and calls the dispatcher. Started while P1-M31 and P1-M33 still waited for owner live checks. [Acceptance evidence](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md#acceptance-evidence)

### P1-M14 — Photo Titles and Descriptions

Status: Done

Goal: Generate and store versioned photo titles and descriptions during Import and Update library. Make described photos available before Analyze runs.

Plan: [Overview](milestone-14-photo-titles-and-descriptions-overview.md) · [Architecture](milestone-14-photo-titles-and-descriptions-architecture.md)

Notes: Import and Update library publish a versioned title and description from one request per eligible photo. The combined-request oMLX fixtures passed for WebP input and label recognition. [Acceptance evidence](milestone-14-photo-titles-and-descriptions-overview.md#acceptance-evidence)

### P1-M34 — Photo Capture Place

Status: Done

Goal: Add an optional Geoapify capture place to the saved photo title and description using embedded GPS.

Plan: [Overview](milestone-34-photo-capture-place-overview.md) · [Architecture](milestone-34-photo-capture-place-architecture.md)

Notes: Follows M14 Describe. Reads `GEOAPIFY_API_KEY` before the private YAML fallback and uses a persistent geography-aware cache capped at 128 GB per library. M15 Analyze can run while place lookup is pending. [Acceptance evidence](milestone-34-photo-capture-place-overview.md#acceptance-evidence)

### P1-M35 — Browse Layout and Bulk Removal

Status: Done

Goal: Narrow the navigation sidebar, split Browse into capture time with a date tree and Google Photos order, and remove selected ranges or items in one queued job.

Plan: [Overview](milestone-35-browse-layout-and-bulk-removal-overview.md) · [Architecture](milestone-35-browse-layout-and-bulk-removal-architecture.md)

Notes: Reuses single-item removal for each item. [Owner decisions](milestone-35-browse-layout-and-bulk-removal-overview.md#owner-decisions) · [Acceptance evidence](milestone-35-browse-layout-and-bulk-removal-overview.md#acceptance-evidence)

### P1-M15 — Analyze

Status: Done

Goal: Run Analyze on waiting or all described items for one or all accounts, publishing validated, connected triples with evidence and replacing prior AI findings after successful reanalysis.

Plan: [Overview](milestone-15-analyze-overview.md) · [Architecture](milestone-15-analyze-architecture.md)

Notes: Live extraction passed on Ollama. Analyze uses saved text and local evidence, with repair for citation mismatches and provisional person links across corroborating photos. The native Analyze walkthrough passed on synthetic data. [Acceptance evidence](milestone-15-analyze-overview.md#acceptance-evidence)

### P1-M36 — GUI and Import Pipeline Polish

Status: Done

Theme: Polish the GUI and Import pipeline as the owner requests.

Plan: [Overview](milestone-36-gui-and-import-pipeline-polish-overview.md) · [Architecture](milestone-36-gui-and-import-pipeline-polish-architecture.md)

Notes: Import has separate setup and history views, recent-account completion, saved reimport and capture-place choices, and a continuation action for blocked capture-place lookups. Settings has Import and AI Task categories, and Browse has a header removal menu. The navigation sidebar collapses to an icon rail. [Acceptance evidence](milestone-36-gui-and-import-pipeline-polish-overview.md#completion-validation)

### P1-M37 — Refactoring

Status: Done

Goal: Establish clear module boundaries for application workflows, adapters and desktop presentation, modularize test suites and provide quick, concise validation for coding agents, and reconcile the documentation with the implementation.

Plan: [Overview](milestone-37-refactoring-overview.md) · [Architecture](milestone-37-refactoring-architecture.md)

Notes: Feature runners for Import, Analyze and Remove and a separate foreground Update session. Shared AI execution and Qt-free evidence validation. Extracted desktop pane components. Nine Cargo packages whose layers `make check-boundaries` checks against Cargo metadata, with Qt-free workflows, storage, sources and AI adapters. A cataloged suite runner with quick, focused, changed and full modes. Schema 11 and the existing preferences remain current. [Completion evidence](milestone-37-refactoring-overview.md#completion-evidence)

### P1-M16 — Video Descriptions and Evidence

Status: In progress

Goal: Describe videos from verified Takeout files, keep each video as one timeline item, and show the timestamps supporting Analyze findings in Browse.

Plan: [Overview](milestone-16-video-descriptions-and-evidence-overview.md) · [Architecture](milestone-16-video-descriptions-and-evidence-architecture.md)

Notes: Use one oMLX request per usable opening frame through the pinned connector. Live Update library video descriptions follow once a viewer rendition can be acquired and verified. Videos also get a capture place through the P1-M34 path, and Takeout photos and videos use sidecar GPS in the owner's order. The acceptance fixes reject the unsupported people finding from the first live walkthrough and correct the job progress labels. The native rerun remains open after the macOS GUI session locked. [Live test evidence](milestone-16-video-descriptions-and-evidence-overview.md#implementation-evidence) [Single-frame request](milestone-16-video-descriptions-and-evidence-architecture.md#qualify-the-single-frame-request) · [Owner decisions](milestone-16-video-descriptions-and-evidence-overview.md#owner-decisions)

### P1-M17 — Photo Search

Status: Done

Goal: Find library items by text and filters, including saved titles and descriptions before Analyze runs.

Plan: [Overview](milestone-17-photo-search-overview.md) · [Architecture](milestone-17-photo-search-architecture.md)

Notes: The owner deferred the **Wuliangye**, **Woman**, and **Tea** Google Photos comparison to P1-M64. The expected photo can appear anywhere in the app's results. [Owner decisions](milestone-17-photo-search-overview.md#owner-decisions)

### P1-M19 — Graph Exploration

Status: Done

Goal: Explore media, entities, relationships and evidence interactively in Traverse, with links to Browse and Search.

Plan: [Overview](milestone-19-graph-exploration-overview.md) · [Architecture](milestone-19-graph-exploration-architecture.md) · [Presentation research](milestone-19-graph-presentation-research.md)

Notes: The owner chose on 2026-12-19 to deliver M19 before M18. Traverse initially explores effective claims, entities, and observed Next. M18 adds computed photo similarity to the delivered destination.

Notes: Traverse implementation, renderer qualification, automated and disposable database validation, and the completed native walkthrough are recorded in the overview.

### P1-M18 — Visual Similarity

Status: Done

Goal: Let the owner index retained photo thumbnails in a recoverable Index job and find visually similar photos with Neo4j vector search in Search and Traverse.

Plan: [Overview](milestone-18-visual-similarity-overview.md) · [Architecture](milestone-18-visual-similarity-architecture.md) · [Execution plan](milestone-18-visual-similarity-execution-plan.md) · [Encoder research](milestone-18-image-encoder-research.md) · [Similarity and retrieval research](milestone-18-photo-similarity-research.md)

Notes: Manual photo-only indexing, recoverable schema 13 writes, similar-photo Search, and computed Traverse relationships are delivered. The owner approved DINOv2 and raw cosine cutoff 0.268864 after independent qualification. Full-size live indexing and timing are deferred to P1-M64. [Validation evidence](milestone-18-visual-similarity-overview.md#implementation-evidence--2026-12-19).

### P1-M39 — GUI Polish

Status: Done

Goal: Polish Browse selection and item details, Traverse Graph details, and navigation in Analyze and Update.

Plan: [Overview](milestone-39-gui-polish-overview.md) · [Architecture](milestone-39-gui-polish-architecture.md)

Notes: Closed at the owner's request. Automated validation passed, and native Peekaboo verification remains pending. [Validation evidence](milestone-39-gui-polish-overview.md#validation-evidence)

### P1-M20 — Owner Corrections

Status: Done

Goal: Correct metadata and claims, with owner edits taking precedence over AI findings.

Plan: [Overview](milestone-20-owner-corrections-overview.md) · [Architecture](milestone-20-owner-corrections-architecture.md)

Notes: Schema 14, correction and merge sheets, and owner-aware Analyze publication delivered. Automated, disposable and macOS checks passed. [Validation evidence](milestone-20-owner-corrections-overview.md#validation-evidence)

### P1-M40 — Status

Status: Active

Goal: Show overall and per-account local library coverage, unfinished processing and account-scoped task setup shortcuts.

Plan: [Overview](milestone-40-status-overview.md) · [Architecture](milestone-40-status-architecture.md)

Notes: Status, Takeout inventory counts, and Analyze triple totals are implemented on the completed M20 baseline. See [implementation evidence](milestone-40-status-overview.md#implementation-evidence) for validation and remaining acceptance checks.

### P1-M41 — GUI Polish for Analyze

Status: Done

Goal: Group Analyze setup and job details into cards and make item failures easy to scan and explain in ongoing and past analyses.

Plan: [Overview](milestone-41-gui-polish-for-analyze-overview.md) · [Architecture](milestone-41-gui-polish-for-analyze-architecture.md)

Notes: Analyze cards, failure details, and TRACE reasons are implemented and verified in native Peekaboo harnesses at wide and compact widths. [Verification evidence](milestone-41-gui-polish-for-analyze-overview.md#verification-evidence)

### P1-M38 — Theme Browser

Status: Planned

Goal: Browse shared subjects using current descriptions, effective findings, owner corrections, and tentative visual candidates.

Plan: [Overview](milestone-38-theme-browser-overview.md) · [Architecture](milestone-38-theme-browser-architecture.md)

### P1-M21 — Web Research

Status: Planned

Goal: Let Analyze use independently configured text and visual search providers, meter the calls, and retain evidence for reuse in later analyses and reviews.

Plan: [Overview](milestone-21-web-research-overview.md) · [Architecture](milestone-21-web-research-architecture.md) · [Execution plan](milestone-21-web-research-execution-plan.md)

Notes: Research and document the text and visual search providers before implementation. See the [deferred search provider choices](../product-behavior.md#deferred-owner-decisions).

### P1-M22 — Ask

Status: Done

Goal: Answer natural-language questions over saved graph triples and media evidence, with citations to the supporting items.

Plan: [Overview](milestone-22-ask-overview.md) · [Architecture](milestone-22-ask-architecture.md) · [Execution plan](milestone-22-ask-execution-plan.md) · [Ask information architecture](../ux-ask-information-architecture.md) · [Ask GUI](../ux-ask-gui.md) · [Research](milestone-22-ask-research.md)

Notes: Scoped graph answers, citation validation, durable question accounting, revision-safe chat and the schema-15 upgrade are complete. The short oMLX qualification, disposable fixtures and native video-citation walkthrough passed. Larger retrieval measurements are part of M27 and full-size live qualification is part of M64. [Implementation evidence](milestone-22-ask-overview.md#implementation-evidence)

### P1-M42 — AI Request and Response Storage

Status: Done

Goal: Persist unredacted AI backend exchanges and workflow outcomes in a separate local database for seven days, to diagnose Analyze failures and poor Ask answers and support later RL or RLHF.

Plan: [Overview](milestone-42-ai-request-response-storage-overview.md) · [Architecture](milestone-42-ai-request-response-storage-architecture.md) · [Research](milestone-42-ai-request-response-storage-research.md)

Notes: The separate seven-day store, receipt recovery, local inspection, and feedback and learning-example commands passed validation. The final live Ask run supported all five baseline questions and returned a complete answer on the held-out case. [Implementation evidence](milestone-42-ai-request-response-storage-overview.md#implementation-evidence)

### P1-M23 — Confirm Moves and Copies

Status: Planned

Goal: Confirm likely transfers between accounts in batches, preserve both records' histories, and hide historical move sources by default.

Plan: [Overview](milestone-23-confirm-moves-and-copies-overview.md) · [Architecture](milestone-23-confirm-moves-and-copies-architecture.md)

### P1-M24 — Keyboard Shortcuts

Status: Planned

Goal: View, edit and reset shortcuts for every app action.

Plan: [Overview](milestone-24-keyboard-shortcuts-overview.md) · [Architecture](milestone-24-keyboard-shortcuts-architecture.md) · [Execution plan](milestone-24-keyboard-shortcuts-execution-plan.md)

### P1-M25 — Review

Status: Planned

Goal: Review selected or filtered analyzed photos and videos, apply evidence-backed triple fixes, and let the owner undo individual changes or a whole review.

Plan: [Overview](milestone-25-review-overview.md) · [Architecture](milestone-25-review-architecture.md) · [Execution plan](milestone-25-review-execution-plan.md)

Notes: Verify that repeat analysis preserves applicable review fixes, undone changes, and owner corrections. Use evidence saved by earlier milestones.

### P1-M26 — Automatic Follow-up Jobs

Status: Planned

Goal: Offer opt-in Analyze after Import or Update library, and opt-in Review after Analyze, each with its own call limit and only the eligible items from the completed job or foreground update session.

Plan: [Overview](milestone-26-automatic-follow-up-jobs-overview.md) · [Architecture](milestone-26-automatic-follow-up-jobs-architecture.md) · [Execution plan](milestone-26-automatic-follow-up-jobs-execution-plan.md)

Notes: Verify that completing or replaying a job or update session creates at most one follow-up and that a follow-up cannot schedule another.

### P1-M27 — Scale and Recovery

Status: Planned

Goal: Measure import and retrieval on the owner's Mac with approximately 100,000 synthetic items, then verify backup and restore of the library, job state, and graph evidence.

Plan: [Overview](milestone-27-scale-and-recovery-overview.md) · [Architecture](milestone-27-scale-and-recovery-architecture.md) · [Execution plan](milestone-27-scale-and-recovery-execution-plan.md)

### P1-M64 — Version 1.0.0 Acceptance

Status: Planned

Goal: Verify the complete [v1.0.0 workflow](../product-behavior.md#intended-capabilities), [GUI acceptance checks](../ux-gui.md#gui-acceptance-checks), [Graph GUI acceptance checks](../ux-graph-gui.md#graph-gui-acceptance-checks), and [trust boundaries](../software-architecture.md#trust-boundaries) on the owner's Mac, including an end-to-end run at the target library size.

Notes: Run the tests [deferred to this milestone](../contribution-guide.md#test-scope-by-milestone) and remove their skips. The owner-approved live Ollama exemption applies throughout Phases 1 and 2.

- `test_jobControlsNameTheirAccount` in `tests/tst_ImportJobs.qml`.
- `disposable_neo4j_imports_a_private_export` with the owner's export.
- Live checks of accessible names, roles and values, contrast, larger text, and the macOS appearance, Increase Contrast, Reduce Transparency and Reduce Motion settings for every screen.
- Automated and live checks of keyboard navigation for every screen.
- Long-running live tests deferred by earlier milestones, as recorded in their evidence.
- Full-size live photo indexing and visual similarity timing deferred from P1-M18.
- Full-size live graph exploration deferred from P1-M19.
- Full-size live Status responsiveness during processing deferred from P1-M40.
- Full-size live Ask retrieval, evidence responsiveness and sustained chat qualification deferred from P1-M22.
- The owner’s [three-query Google Photos comparison](milestone-17-photo-search-overview.md#google-photos-comparison) deferred from P1-M17.
