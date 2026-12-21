# Phase 1 — Photo graph foundations

Status: Closed

Phase 1 established the app's photo graph foundations. At handoff on 2026-12-21, 32 milestones were done, three were in progress, and eight were planned. Phase 2 takes over the open work and the outstanding v1.0.0 exit criteria. [Phase 2 plan](../../phase-2/phase-2.md) · [Phase 1 changelog](changelog.md)

## Exit criteria at handoff

Research, architecture and scaffolding were completed in P1-M1 through P1-M3. The owner’s end-to-end v1.0.0 validation, approximately 100,000-item qualification and isolated restore remain pending in [Phase 2](../../phase-2/phase-2.md#exit-criteria).

## Milestones

The entries retain Phase 1 IDs and delivery order. Transferred entries show their status at the handoff and point to their Phase 2 plans.

### P1-M1 — Research

Status: Done

The [overview](milestone-01-research-overview.md) links the original research, the follow-up after the owner interview and the closeout evidence.

### P1-M2 — Software Architecture

Status: Done

The [overview](milestone-02-software-overview.md) and [evaluation](milestone-02-software-architecture.md) trace the [architecture](../../software-architecture.md) from viewer to editable graph and cited answers.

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

Notes: The owner [approved Qt WebEngine](../../product-behavior.md#owner-approved-constraints) on 2026-12-13. Live sign-in and account identification [passed on the target Mac](milestone-09-google-photos-browser-overview.md#acceptance-evidence). Sign-in through `accounts.google.co.kr` is [not yet verified](changelog.md#entries).

### P1-M28 — One Record per Photo

Status: Done

Goal: Store each byte-identical photo or video once across accounts and list the copies that an import finds.

Plan: [Overview](milestone-28-one-record-per-photo-overview.md) · [Architecture](milestone-28-one-record-per-photo-architecture.md) · [Implementation plan](milestone-28-one-record-per-photo-plan.md)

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

Status: Transferred

At handoff: In progress. Continued in [P2-M17](../../phase-2/phase-2.md#p2-m17--sqlite-preferences).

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

Status: Transferred

At handoff: In progress. Continued in [P2-M18](../../phase-2/phase-2.md#p2-m18--video-descriptions-and-evidence).

### P1-M17 — Photo Search

Status: Done

Goal: Find library items by text and filters, including saved titles and descriptions before Analyze runs.

Plan: [Overview](milestone-17-photo-search-overview.md) · [Architecture](milestone-17-photo-search-architecture.md)

Notes: The owner deferred the **Wuliangye**, **Woman**, and **Tea** Google Photos comparison to P1-M64, carried forward as [P2-M28](../../phase-2/phase-2.md#p2-m28--version-100-acceptance). The expected photo can appear anywhere in the app's results. [Owner decisions](milestone-17-photo-search-overview.md#owner-decisions)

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

Status: Transferred

At handoff: In progress. Continued in [P2-M19](../../phase-2/phase-2.md#p2-m19--status).

### P1-M41 — GUI Polish for Analyze

Status: Done

Goal: Group Analyze setup and job details into cards and make item failures easy to scan and explain in ongoing and past analyses.

Plan: [Overview](milestone-41-gui-polish-for-analyze-overview.md) · [Architecture](milestone-41-gui-polish-for-analyze-architecture.md)

Notes: Analyze cards, failure details, and TRACE reasons are implemented and verified in native Peekaboo harnesses at wide and compact widths. [Verification evidence](milestone-41-gui-polish-for-analyze-overview.md#verification-evidence)

### P1-M38 — Theme Browser

Status: Transferred

At handoff: Planned. Continued in [P2-M20](../../phase-2/phase-2.md#p2-m20--theme-browser).

### P1-M21 — Web Research

Status: Transferred

At handoff: Planned. Continued in [P2-M21](../../phase-2/phase-2.md#p2-m21--web-research).

### P1-M22 — Ask

Status: Done

Goal: Answer natural-language questions over saved graph triples and media evidence, with citations to the supporting items.

Plan: [Overview](milestone-22-ask-overview.md) · [Architecture](milestone-22-ask-architecture.md) · [Execution plan](milestone-22-ask-execution-plan.md) · [Ask information architecture](../../ux-ask-information-architecture.md) · [Ask GUI](../../ux-ask-gui.md) · [Research](milestone-22-ask-research.md)

Notes: Scoped graph answers, citation validation, durable question accounting, revision-safe chat and the schema-15 upgrade are complete. The short oMLX qualification, disposable fixtures and native video-citation walkthrough passed. Larger retrieval measurements are part of M27 and full-size live qualification is part of M64. [Implementation evidence](milestone-22-ask-overview.md#implementation-evidence)

### P1-M42 — AI Request and Response Storage

Status: Done

Goal: Persist unredacted AI backend exchanges and workflow outcomes in a separate local database for seven days, to diagnose Analyze failures and poor Ask answers and support later RL or RLHF.

Plan: [Overview](milestone-42-ai-request-response-storage-overview.md) · [Architecture](milestone-42-ai-request-response-storage-architecture.md) · [Research](milestone-42-ai-request-response-storage-research.md)

Notes: The separate seven-day store, receipt recovery, local inspection, and feedback and learning-example commands passed validation. The final live Ask run supported all five baseline questions and returned a complete answer on the held-out case. [Implementation evidence](milestone-42-ai-request-response-storage-overview.md#implementation-evidence)

### P1-M23 — Confirm Moves and Copies

Status: Transferred

At handoff: Planned. Continued in [P2-M22](../../phase-2/phase-2.md#p2-m22--confirm-moves-and-copies).

### P1-M24 — Keyboard Shortcuts

Status: Transferred

At handoff: Planned. Continued in [P2-M23](../../phase-2/phase-2.md#p2-m23--keyboard-shortcuts).

### P1-M25 — Review

Status: Transferred

At handoff: Planned. Continued in [P2-M24](../../phase-2/phase-2.md#p2-m24--review).

### P1-M26 — Automatic Follow-up Jobs

Status: Transferred

At handoff: Planned. Continued in [P2-M25](../../phase-2/phase-2.md#p2-m25--automatic-follow-up-jobs).

### P1-M27 — Scale and Recovery

Status: Transferred

At handoff: Planned. Continued in [P2-M27](../../phase-2/phase-2.md#p2-m27--scale-and-recovery).

### P1-M64 — Version 1.0.0 Acceptance

Status: Transferred

At handoff: Planned. Continued in [P2-M28](../../phase-2/phase-2.md#p2-m28--version-100-acceptance).
