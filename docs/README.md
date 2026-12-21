# Documentation index

Status: Active

Find guides, specifications, and plans by topic. See the [documentation conventions](contribution-guide.md#documentation) for writing docs.

| Doc | What it covers |
|-----|----------------|
| [user-guide.md](user-guide.md) | App setup, library workflows, and diagnostics. |
| [roadmap.md](roadmap.md) | Active phase and links to phase documents. |
| [v1.0.0 release notes](releases/v1.0.0.md) | Draft GitHub release notes, setup, and remaining qualification. |
| [development-process.md](development-process.md) | Phases, milestones, IDs (`P1-M2`), definition of done, and where plans live. |
| [contribution-guide.md](contribution-guide.md) | Development setup, direct Qt Quick tests, live Peekaboo checks, and documentation conventions. |
| [Project skill usage](../AGENTS.md#required-skill-usage) | Project-local skills, when to use them, and the lockfile. |
| [product-behavior.md](product-behavior.md) | Product scope, owner-approved constraints, and deferred decisions. |
| [Software architecture](software-architecture.md) | Runtime boundaries, persistence, processing and retrieval contracts. |
| [ux-terms.md](ux-terms.md) | Canonical component names, UI labels and implementation identifiers. |
| [ux-actions.md](ux-actions.md) | Canonical app action IDs, behavior, shortcut contexts and factory defaults. |
| [ux-information-architecture.md](ux-information-architecture.md) | Main window structure, current destination layouts, and planned views. |
| [Basic Search information architecture](ux-basic-search-information-architecture.md) | Search workspace, account scope, item selection and the similarity view. |
| [Ask information architecture](ux-ask-information-architecture.md) | Chat navigation, conversation scope and citation detail. |
| [ux-graph-information-architecture.md](ux-graph-information-architecture.md) | Traverse workspace, navigation, relationships and evidence. |
| [ux-settings-information-architecture.md](ux-settings-information-architecture.md) | Settings window structure, sidebar categories and control placement. |
| [ux-gui.md](ux-gui.md) | Dark-only macOS interface, interaction and accessibility requirements, and GUI acceptance checks. |
| [Basic Search GUI](ux-basic-search-gui.md) | Search controls, results, item details, similarity and acceptance checks. |
| [Ask GUI](ux-ask-gui.md) | Chat layout, composer, reasoning, streaming and acceptance checks. |
| [ux-graph-gui.md](ux-graph-gui.md) | Graph canvas, inspector, controls, visual feedback and acceptance checks. |
| [Archived HTML UX prototype](archive/prototypes/index.html) · [Walkthrough](archive/prototypes/README.md) | Offline prototype for the planned destinations, settings and job queue. |

## Phase 1

| Doc | What it covers |
|-----|----------------|
| [Phase 1](phase-1/phase-1.md) | Milestones, status and exit criteria. |
| [Phase 1 changelog](phase-1/changelog.md) | Phase history and links to decisions. |
| [Owner test checklist](phase-1/owner-test-checklist.md) | Live slideshow setup and checks, plus an optional removal walkthrough. |
| [P1-M1 overview](phase-1/milestone-01-research-overview.md) | Research questions, scope and completion evidence. |
| [P1-M1 research approach](phase-1/milestone-01-research-architecture.md) | How to trace a photo from source to graph and GUI. |
| [P1-M2 overview](phase-1/milestone-02-software-overview.md) | Architecture scope, decisions, delivery order and acceptance evidence. |
| [P1-M2 architecture evaluation](phase-1/milestone-02-software-architecture.md) | Storage comparison, boundary verification and design walkthroughs. |
| [P1-M3 overview](phase-1/milestone-03-scaffolding-overview.md) | Scaffold scope, dependency approval and completion checklist. |
| [P1-M3 architecture](phase-1/milestone-03-scaffolding-architecture.md) | Workspace boundaries, synthetic search contract, queued delivery and verification. |
| [P1-M4 overview](phase-1/milestone-04-local-library-connection-overview.md) | Secure Neo4j connection, first-use setup and completion checklist. |
| [P1-M4 architecture](phase-1/milestone-04-local-library-connection-architecture.md) | Listener and library checks, initialization and recovery. |
| [P1-M5 overview](phase-1/milestone-05-main-window-shell-overview.md) | Main window scope, feature handoffs and completion checklist. |
| [P1-M5 architecture](phase-1/milestone-05-main-window-shell-architecture.md) | Window layout, shared commands, library recovery and bottom pane state. |
| [P1-M6 overview](phase-1/milestone-06-takeout-ingestion-overview.md) | Takeout inputs, media matching, thumbnails and completion checklist. |
| [P1-M6 architecture](phase-1/milestone-06-takeout-ingestion-architecture.md) | Account binding, bounded ingestion, Neo4j writes and batch recovery. |
| [P1-M7 overview](phase-1/milestone-07-job-queue-and-import-controls-overview.md) | Durable queue, Import controls, history and recovery checks. |
| [P1-M7 architecture](phase-1/milestone-07-job-queue-and-import-controls-architecture.md) | Queue transitions, receipt recovery and bottom pane integration. |
| [P1-M8 overview](phase-1/milestone-08-browse-by-capture-time-overview.md) | Account filters, timeline, item details and acceptance checks. |
| [P1-M8 architecture](phase-1/milestone-08-browse-by-capture-time-architecture.md) | Indexed paging, stable selection and private thumbnails. |
| [P1-M9 overview](phase-1/milestone-09-google-photos-browser-overview.md) | Embedded sign-in, session continuity, and account and item checks. |
| [P1-M9 architecture](phase-1/milestone-09-google-photos-browser-architecture.md) | Startup, private profile, page policy, viewer states and main window integration. |
| [P1-M28 overview](phase-1/milestone-28-one-record-per-photo-overview.md) | One record per identical photo across accounts, and the Duplicates report. |
| [P1-M28 architecture](phase-1/milestone-28-one-record-per-photo-architecture.md) | Account copies, import matching, report query and the merging upgrade. |
| [P1-M10 overview](phase-1/milestone-10-update-library-overview.md) | Account-bound updates, Google Photos order and live acceptance. |
| [P1-M10 architecture](phase-1/milestone-10-update-library-architecture.md) | Job kinds, viewer requests, item matching, link rules and Google Photos order. |
| [P1-M29 overview](phase-1/milestone-29-refactoring-overview.md) | Refactoring scope, handoffs and completion checklist. |
| [P1-M29 architecture](phase-1/milestone-29-refactoring-architecture.md) | Library writes, job and GUI boundaries, graph and AI handoffs, and modular test suites. |
| [P1-M11 overview](phase-1/milestone-11-removal-and-reimport-overview.md) | Local removal, suppression, Allow reimport and acceptance checks. |
| [P1-M11 architecture](phase-1/milestone-11-removal-and-reimport-architecture.md) | Atomic removal, asset cleanup and source marker checks. |
| [P1-M11 execution plan](phase-1/milestone-11-removal-and-reimport-execution-plan.md) | Implementation sequence, race fixtures and milestone closeout. |
| [P1-M12 overview](phase-1/milestone-12-settings-and-ai-backends-overview.md) | Backends, task assignments, permissions and default call limit. |
| [P1-M12 architecture](phase-1/milestone-12-settings-and-ai-backends-architecture.md) | Private preferences, Codex model discovery and capability checks. |
| [P1-M30 overview](phase-1/milestone-30-ollama-local-settings-overview.md) | Local Ollama host, port and thinking controls. |
| [P1-M30 architecture](phase-1/milestone-30-ollama-local-settings-architecture.md) | Endpoint validation, settings sheet and backend preferences. |
| [P1-M31 overview](phase-1/milestone-31-sqlite-preferences-overview.md) | New SQLite preference storage, removal of `preferences.json` and completion checklist. |
| [P1-M31 architecture](phase-1/milestone-31-sqlite-preferences-architecture.md) | Dependency, `user_version` migrations, schema and the desktop store. |
| [P1-M32 overview](phase-1/milestone-32-ai-connectors-and-settings-polish-overview.md) | alt-ai v5.1.0, connector names, oMLX, Qwen Code removal, wider Type selector and completion checklist. |
| [P1-M32 architecture](phase-1/milestone-32-ai-connectors-and-settings-polish-architecture.md) | Type table, Qwen migration, oMLX sheet and shared API key. |
| [P1-M33 overview](phase-1/milestone-33-gui-polish-overview.md) | Bottom pane alignment, saved layout and history behavior. |
| [P1-M33 architecture](phase-1/milestone-33-gui-polish-architecture.md) | Window geometry and persistent pane state. |
| [P1-M13 overview](phase-1/milestone-13-recoverable-ai-tasks-and-call-limits-overview.md) | Job estimates, limits and deterministic recovery checks. |
| [P1-M13 architecture](phase-1/milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md) | Task leases, attempt settlement and shared controls. |
| [P1-M14 overview](phase-1/milestone-14-photo-titles-and-descriptions-overview.md) | Photo description scope, image preparation, and acceptance checks. |
| [P1-M14 architecture](phase-1/milestone-14-photo-titles-and-descriptions-architecture.md) | Qualified photo requests, recoverable ingestion, and atomic title and description publication. |
| [P1-M14 GPS place lookup research](phase-1/milestone-14-gps-place-lookup-research.md) | Free reverse-geocoding services and the optional place field in Describe. |
| [P1-M34 overview](phase-1/milestone-34-photo-capture-place-overview.md) | Geoapify capture place, credential precedence, and acceptance checks. |
| [P1-M34 architecture](phase-1/milestone-34-photo-capture-place-architecture.md) | Embedded GPS, persistent geographic cache, quota handling, and Browse publication. |
| [P1-M34 quota research](phase-1/milestone-34-geoapify-quota-research.md) | Provider usage statistics, reset-time evidence, and the in-app credit estimate. |
| [P1-M35 overview](phase-1/milestone-35-browse-layout-and-bulk-removal-overview.md) | Browse view bar, capture date tree, thumbnail list, bulk removal decisions and checklist. |
| [P1-M35 architecture](phase-1/milestone-35-browse-layout-and-bulk-removal-architecture.md) | Component names, side pane layout, date node queries and the Remove job. |
| [P1-M15 overview](phase-1/milestone-15-analyze-overview.md) | Analyze setup, evidence-backed triples and reanalysis checks. |
| [P1-M15 architecture](phase-1/milestone-15-analyze-architecture.md) | Durable work sets, evidence validation and atomic publication. |
| [P1-M36 overview](phase-1/milestone-36-gui-and-import-pipeline-polish-overview.md) | Navigation, Import views, Settings controls, Browse removal and acceptance checks. |
| [P1-M36 architecture](phase-1/milestone-36-gui-and-import-pipeline-polish-architecture.md) | Pane routing, saved import options, capture-place recovery and delivery sequence. |
| [P1-M37 overview](phase-1/milestone-37-refactoring-overview.md) | Modular code, agent-friendly validation, documentation and completion checklist. |
| [P1-M37 architecture](phase-1/milestone-37-refactoring-architecture.md) | Module ownership, proposed extractions, independent suites, test output and documentation audit. |
| [P1-M16 overview](phase-1/milestone-16-video-descriptions-and-evidence-overview.md) | Takeout video descriptions, owner decisions and acceptance checks. |
| [P1-M16 architecture](phase-1/milestone-16-video-descriptions-and-evidence-architecture.md) | Opening frame sampling, recoverable Describe, and timestamped Analyze evidence. |
| [P1-M17 overview](phase-1/milestone-17-photo-search-overview.md) | Searchable text, owner decisions, and Google Photos comparison. |
| [P1-M17 architecture](phase-1/milestone-17-photo-search-architecture.md) | Local text matching, result ranking, paging, and main window integration. |
| [P1-M19 overview](phase-1/milestone-19-graph-exploration-overview.md) | Graph destination, Relationships list, cross-links and acceptance checks. |
| [P1-M19 architecture](phase-1/milestone-19-graph-exploration-architecture.md) | Neighborhood and evidence queries, bounded rendering and navigation. |
| [P1-M19 graph presentation research](phase-1/milestone-19-graph-presentation-research.md) | Prior art, native and web renderer candidates, layout options, local QML probe and qualification plan. |
| [P1-M18 overview](phase-1/milestone-18-visual-similarity-overview.md) | Manual photo indexing, similarity in Search and Traverse, and acceptance checks. |
| [P1-M18 architecture](phase-1/milestone-18-visual-similarity-architecture.md) | Encoder port, recoverable Index jobs, embedding lifecycle and similarity ranking. |
| [P1-M18 execution plan](phase-1/milestone-18-visual-similarity-execution-plan.md) | Ordered implementation stages, approval gates and evidence. |
| [P1-M18 encoder research](phase-1/milestone-18-image-encoder-research.md) | Model comparison, recommendation and qualification procedure. |
| [P1-M18 similarity and retrieval research](phase-1/milestone-18-photo-similarity-research.md) | Combined-encoder ranking and cutoff audit, measured 100,000-vector Neo4j pilot, retrieval strategy. |
| [P1-M39 overview](phase-1/milestone-39-gui-polish-overview.md) | Browse, Traverse, Analyze and Update GUI polish and acceptance checks. |
| [P1-M39 architecture](phase-1/milestone-39-gui-polish-architecture.md) | View routing, selection feedback and details cards. |
| [P1-M20 overview](phase-1/milestone-20-owner-corrections-overview.md) | Correct details, owner precedence, competing findings and acceptance checks. |
| [P1-M20 architecture](phase-1/milestone-20-owner-corrections-architecture.md) | Correction command, slot control, invalidation and publication changes. |
| [P1-M40 overview](phase-1/milestone-40-status-overview.md) | Overall and Per-account coverage, owner decisions and acceptance checks. |
| [P1-M40 architecture](phase-1/milestone-40-status-architecture.md) | Canonical item counts, revision-bound refresh, table, cards and task setup routing. |
| [P1-M41 overview](phase-1/milestone-41-gui-polish-for-analyze-overview.md) | Cards for analysis setup and job details, scrollable Problems and acceptance checks. |
| [P1-M41 architecture](phase-1/milestone-41-gui-polish-for-analyze-architecture.md) | Card layout, per-item failure diagnostics, TRACE logging and delivery sequence. |
| [P1-M38 overview](phase-1/milestone-38-theme-browser-overview.md) | Shared theme browsing and owner decisions to resolve. |
| [P1-M38 architecture](phase-1/milestone-38-theme-browser-architecture.md) | Proposed theme retrieval and evidence boundaries. |
| [P1-M21 overview](phase-1/milestone-21-web-research-overview.md) | Web search ownership rules, provider research task and acceptance checks. |
| [P1-M21 architecture](phase-1/milestone-21-web-research-architecture.md) | Search ports, typed agent lookups, accounting and evidence cache. |
| [P1-M21 execution plan](phase-1/milestone-21-web-research-execution-plan.md) | Provider selection, agent protocol, accounting, evidence lifecycle and qualification sequence. |
| [P1-M21 provider research](phase-1/milestone-21-web-search-providers-research.md) | Current text and visual candidates, terms and retention gaps, costs, and qualification criteria. |
| [P1-M22 overview](phase-1/milestone-22-ask-overview.md) | Ask mode, citations, abstention and acceptance checks. |
| [P1-M22 architecture](phase-1/milestone-22-ask-architecture.md) | Typed queries, multi-turn graph retrieval, citation verification and answer refresh. |
| [P1-M22 execution plan](phase-1/milestone-22-ask-execution-plan.md) | Ordered retrieval, grounded synthesis, cache, streaming and qualification stages. |
| [P1-M22 research](phase-1/milestone-22-ask-research.md) | Agentic GraphRAG over Analyze triples, citation support and qualification experiments. |
| [P1-M42 overview](phase-1/milestone-42-ai-request-response-storage-overview.md) | Separate AI exchange database, seven-day retention, failure investigation, RL/RLHF and acceptance checks. |
| [P1-M42 architecture](phase-1/milestone-42-ai-request-response-storage-architecture.md) | Capture boundaries, separate database lifecycle, workflow correlation, feedback and learning examples. |
| [P1-M42 research](phase-1/milestone-42-ai-request-response-storage-research.md) | Source audit, observability approaches, retention probe, diagnostic metrics and learning readiness. |
| [P1-M23 overview](phase-1/milestone-23-confirm-moves-and-copies-overview.md) | Cross-account transfer review, historical records and acceptance checks. |
| [P1-M23 architecture](phase-1/milestone-23-confirm-moves-and-copies-architecture.md) | Candidates, confirmation commits and the historical filter. |
| [P1-M24 overview](phase-1/milestone-24-keyboard-shortcuts-overview.md) | Shortcut editing, context conflicts and completion checks. |
| [P1-M24 architecture](phase-1/milestone-24-keyboard-shortcuts-architecture.md) | Action registry, SQLite overrides and native command dispatch. |
| [P1-M24 execution plan](phase-1/milestone-24-keyboard-shortcuts-execution-plan.md) | Command inventory, migration, UI and validation sequence. |
| [P1-M25 overview](phase-1/milestone-25-review-overview.md) | Evidence-backed changes, owner decisions and undo acceptance. |
| [P1-M25 architecture](phase-1/milestone-25-review-architecture.md) | Review tasks, person identity, publication, history and undo. |
| [P1-M25 execution plan](phase-1/milestone-25-review-execution-plan.md) | Evidence validation, durable changes, recovery and Review UI. |
| [P1-M26 overview](phase-1/milestone-26-automatic-follow-up-jobs-overview.md) | Optional child jobs, separate budgets and completion checks. |
| [P1-M26 architecture](phase-1/milestone-26-automatic-follow-up-jobs-architecture.md) | Committed result membership and transactional enrollment. |
| [P1-M26 execution plan](phase-1/milestone-26-automatic-follow-up-jobs-execution-plan.md) | Payload, lifecycle, fault fixtures and UI sequence. |
| [P1-M27 overview](phase-1/milestone-27-scale-and-recovery-overview.md) | Synthetic target-size qualification and backup/restore checks. |
| [P1-M27 architecture](phase-1/milestone-27-scale-and-recovery-architecture.md) | Corpus, measurement budgets, asset manifest and isolated recovery. |
| [P1-M27 execution plan](phase-1/milestone-27-scale-and-recovery-execution-plan.md) | Scale runs, recovery faults and acceptance evidence. |

## Research archive

| Doc | What it covers |
|-----|----------------|
| [Timeline and import scale](archive/research/p1-m1/timeline-and-scale.md) | R8–R9. Offline viewer results, interrupted imports, storage estimates and a 100,000-vector lookup on the target Mac. |
| [AI backends and web research](archive/research/p1-m1/ai-backends-and-web-research.md) | R10. Settings, capability combinations, visual search, result reuse and usage limits. |
| [Graph answers and corrections](archive/research/p1-m1/graph-answers-and-corrections.md) | R11–R12. Automatic publication, owner precedence, supporting photos and Qt Quick exploration. |
| [Google Photos access and metadata](archive/research/p1-m1/google-photos.md) | R1–R2. Sign-in, coverage, retention, photo identity, capture time and location. |
| [Local captions and Qt integration](archive/research/p1-m1/local-ai-and-qt.md) | R3 and R7. Model compatibility on the owner's Mac, CXX-Qt and background work. |
| [Photo similarity, themes and events](archive/research/p1-m1/photo-similarity.md) | R4. Matching methods, a synthetic ranking check and evaluation criteria. |
| [Agent-generated triples and graph management](archive/research/p1-m1/agentic-photo-graph.md) | R5–R6. Evidence, claim review, database options and photo lifecycle. |
