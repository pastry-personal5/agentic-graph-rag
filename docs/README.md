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

## Phase 2

| Doc | What it covers |
|-----|----------------|
| [Phase 2](phase-2/phase-2.md) | Active milestones, Phase 1 handoff, and exit criteria. |
| [Phase 2 changelog](phase-2/changelog.md) | Phase decisions and plan changes. |
| [P2-M1 overview](archive/phase-2/milestone-01-ai-task-settings-polish-overview.md) | Per-task cards, wide backend/model trees and the task assignment shortcut. |
| [P2-M1 architecture](archive/phase-2/milestone-01-ai-task-settings-polish-architecture.md) | Model catalog, atomic selection, bulk copy and validation sequence. |
| [P2-M2 overview](archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md) | Owner decision and acceptance checks for relaxed AI qualification. |
| [P2-M2 architecture](archive/phase-2/milestone-02-relaxed-ai-qualification-architecture.md) | Shared connector policy, readiness and dispatch. |
| [P2-M3 overview](archive/phase-2/milestone-03-import-progress-overview.md) | Import History redesign, foreground Update progress and acceptance checks. |
| [P2-M3 architecture](archive/phase-2/milestone-03-import-progress-architecture.md) | Import cards, information overlays, live previews and Update checkpoints. |
| [P2-M4 overview](archive/phase-2/milestone-04-import-setup-polish-overview.md) | Import Photos card polish, manageable recent selections and acceptance checks. |
| [P2-M4 architecture](archive/phase-2/milestone-04-import-setup-polish-architecture.md) | Disclosure lists, durable account removal, SQLite folder recents and information overlays. |
| [P2-M5 overview](phase-2/milestone-05-media-describe-overview.md) | alt-ai 6.1.0, task-level Off reasoning effort, independent photo and video AI assignments, and a 2,180-pixel long-edge limit. |
| [P2-M5 architecture](phase-2/milestone-05-media-describe-architecture.md) | Reasoning controls, image connector paths, shared input preparation, request budgets and manifest recovery. |
| [P2-M6 overview](archive/phase-2/milestone-06-import-activity-statistics-overview.md) | Recent selection dialogs, matching import activity, and the Statistics and Activity Details windows. |
| [P2-M6 architecture](archive/phase-2/milestone-06-import-activity-statistics-architecture.md) | Paired activity query, statistics sources, original photo reads and window lifecycle. |
| [P2-M7 overview](phase-2/milestone-07-shared-concepts-overview.md) | Shared and broader concepts, such as Trees → Plants, owner decisions and completion checklist. |
| [P2-M7 architecture](phase-2/milestone-07-shared-concepts-architecture.md) | Concept list, saved placements, the Concepts job, and changes to Themes, Search and Traverse. |
| [P2-M7 execution plan](phase-2/milestone-07-shared-concepts-execution-plan.md) | Ten tasks with their tests, starting with a speed trial. |
| [P2-M7 research](phase-2/milestone-07-shared-concepts-research.md) | Prior art, candidate hierarchies such as WordNet, and ways to keep Neo4j small. |
| [P2-M17 overview](archive/phase-2/milestone-17-sqlite-preferences-overview.md) | New SQLite preference storage, removal of `preferences.json` and completion checklist. |
| [P2-M17 architecture](archive/phase-2/milestone-17-sqlite-preferences-architecture.md) | Dependency, `user_version` migrations, schema and the desktop store. |
| [P2-M18 overview](archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md) | Takeout video descriptions, owner decisions and acceptance checks. |
| [P2-M18 architecture](archive/phase-2/milestone-18-video-descriptions-and-evidence-architecture.md) | Opening frame sampling, recoverable Describe, and timestamped Analyze evidence. |
| [P2-M19 overview](archive/phase-2/milestone-19-status-overview.md) | Overall and Per-account coverage, owner decisions and acceptance checks. |
| [P2-M19 architecture](archive/phase-2/milestone-19-status-architecture.md) | Canonical item counts, revision-bound refresh, table, cards and task setup routing. |
| [P2-M29 overview](archive/phase-2/milestone-29-analyze-response-repair-overview.md) | Analyze event claims, citation repair and acceptance checks. |
| [P2-M29 architecture](archive/phase-2/milestone-29-analyze-response-repair-architecture.md) | Claim validation, structured output and deterministic quotation spans. |
| [P2-M20 overview](archive/phase-2/milestone-20-theme-browser-overview.md) | Browsing items by shared subject, owner decisions and acceptance checks. |
| [P2-M20 architecture](archive/phase-2/milestone-20-theme-browser-architecture.md) | Theme membership, on-demand reads, measurement gate, Browse view and delivery order. |
| [P2-M21 overview](archive/phase-2/milestone-21-web-research-overview.md) | What web search adds, owner decisions, planning calls and acceptance checks. |
| [P2-M21 architecture](archive/phase-2/milestone-21-web-research-architecture.md) | Finding rules, search steps, accounting, saved results and the views that use them. |
| [P2-M21 execution plan](archive/phase-2/milestone-21-web-research-execution-plan.md) | Seven stages, starting with a pilot of both search services. |
| [P2-M21 provider research](archive/phase-2/milestone-21-web-search-providers-research.md) | The selected services, the alternatives, terms, costs and the pilot. Visual search findings for later. |
| [P2-M22 overview](archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md) | Cross-account transfer review, owner decisions and acceptance checks. |
| [P2-M22 architecture](archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md) | On-demand matches, decisions and undo, per-copy historical state, visibility rule and delivery order. |
| [P2-M23 overview](archive/phase-2/milestone-23-keyboard-shortcuts-overview.md) | Shortcut editing, context conflicts and completion checks. |
| [P2-M23 architecture](archive/phase-2/milestone-23-keyboard-shortcuts-architecture.md) | Action registry, SQLite overrides and native command dispatch. |
| [P2-M23 execution plan](archive/phase-2/milestone-23-keyboard-shortcuts-execution-plan.md) | Command inventory, migration, UI and validation sequence. |
| [P2-M24 overview](phase-2/milestone-24-review-overview.md) | Evidence-backed changes, owner decisions and undo acceptance. |
| [P2-M24 architecture](phase-2/milestone-24-review-architecture.md) | Review tasks, person identity, publication, history and undo. |
| [P2-M24 execution plan](phase-2/milestone-24-review-execution-plan.md) | Evidence validation, durable changes, recovery and Review UI. |
| [P2-M25 overview](phase-2/milestone-25-automatic-follow-up-jobs-overview.md) | Optional child jobs, separate budgets and completion checks. |
| [P2-M25 architecture](phase-2/milestone-25-automatic-follow-up-jobs-architecture.md) | Committed result membership and transactional enrollment. |
| [P2-M25 execution plan](phase-2/milestone-25-automatic-follow-up-jobs-execution-plan.md) | Payload, lifecycle, fault fixtures and UI sequence. |
| [P2-M26 overview](phase-2/milestone-26-live-video-descriptions-overview.md) | Qualify Google Photos video input for Update library. |
| [P2-M26 architecture](phase-2/milestone-26-live-video-descriptions-architecture.md) | Rendition identity, verified staging, and Describe recovery. |
| [P2-M27 overview](phase-2/milestone-27-scale-and-recovery-overview.md) | Synthetic target-size qualification and backup/restore checks. |
| [P2-M27 architecture](phase-2/milestone-27-scale-and-recovery-architecture.md) | Corpus, measurement budgets, asset manifest and isolated recovery. |
| [P2-M27 execution plan](phase-2/milestone-27-scale-and-recovery-execution-plan.md) | Scale runs, recovery faults and acceptance evidence. |
| [P2-M28 overview](phase-2/milestone-28-version-200-acceptance-overview.md) | Deferred checks and owner acceptance for v2.0.0. |
| [P2-M28 architecture](phase-2/milestone-28-version-200-acceptance-architecture.md) | Qualification environments, run order, and release evidence. |
| [P2-M64 overview](phase-2/milestone-64-release-v200-overview.md) | Release gate, scope and completion checks for v2.0.0. |
| [P2-M64 architecture](phase-2/milestone-64-release-v200-architecture.md) | Upgrade check, version change, validation and publishing order. |

## Phase 1 archive

| Doc | What it covers |
|-----|----------------|
| [Phase 1 milestones](archive/phase-1/phase-1.md) | Closed phase, delivered milestones, and Phase 2 successors. |
| [Phase 1 changelog](archive/phase-1/changelog.md) | Phase history and decision evidence. |
| [Owner test checklist](archive/phase-1/owner-test-checklist.md) | Historical slideshow setup and optional removal walkthrough. |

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
