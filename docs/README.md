# Documentation index

Status: Active

Find guides, specifications, and plans by topic. See the [documentation conventions](contribution-guide.md#documentation) for writing docs.

| Doc | What it covers |
|-----|----------------|
| [user-guide.md](user-guide.md) | App setup, library workflows, and diagnostics. |
| [roadmap.md](roadmap.md) | Active phase and links to phase documents. |
| [v1.0.0 release notes](releases/v1.0.0.md) | Notes for the published v1.0.0 release. |
| [development-process.md](development-process.md) | Phases, milestones, IDs (`P1-M2`), definition of done, and where plans live. |
| [contribution-guide.md](contribution-guide.md) | Development setup, direct Qt Quick tests, live Peekaboo checks, and documentation conventions. |
| [Project skill usage](../AGENTS.md#required-skill-usage) | Project-local skills, when to use them, and the lockfile. |
| [product-behavior.md](product-behavior.md) | Product scope, owner-approved constraints, and deferred decisions. |
| [Software architecture](software-architecture.md) | Runtime boundaries, persistence, processing and retrieval contracts. |
| [ux-terms.md](ux-terms.md) | Canonical component names, UI labels and implementation identifiers. |
| [ux-actions.md](ux-actions.md) | Canonical app action IDs, behavior, shortcut contexts and factory defaults. |
| [ux-information-architecture.md](ux-information-architecture.md) | Main window structure and destination layouts. |
| [Basic Search information architecture](ux-basic-search-information-architecture.md) | Search workspace, account scope, item selection and the similarity view. |
| [Ask information architecture](ux-ask-information-architecture.md) | Chat navigation, conversation scope and citation detail. |
| [ux-graph-information-architecture.md](ux-graph-information-architecture.md) | Traverse workspace, navigation, relationships and evidence. |
| [ux-settings-information-architecture.md](ux-settings-information-architecture.md) | Settings window structure, sidebar categories and control placement. |
| [ux-gui.md](ux-gui.md) | Dark-only macOS interface, interaction and accessibility requirements, and GUI acceptance checks. |
| [Basic Search GUI](ux-basic-search-gui.md) | Search controls, results, item details, similarity and acceptance checks. |
| [Ask GUI](ux-ask-gui.md) | Chat layout, composer, reasoning, streaming and acceptance checks. |
| [ux-graph-gui.md](ux-graph-gui.md) | Graph canvas, inspector, controls, visual feedback and acceptance checks. |
| [Archived HTML UX prototype](archive/prototypes/index.html) · [Walkthrough](archive/prototypes/README.md) | Historical offline prototype of the destinations, settings and job queue. |

## Phase 2

This table lists the open plans. The [phase document](phase-2/phase-2.md#milestones) links the archived plans of each finished milestone.

| Doc | What it covers |
|-----|----------------|
| [Phase 2](phase-2/phase-2.md) | Exit criteria, Phase 1 handoff, and all milestones with their plans. |
| [Phase 2 changelog](phase-2/changelog.md) | Phase decisions and plan changes. |
| [P2-M5 overview](phase-2/milestone-05-media-describe-overview.md) | alt-ai 6.1.0, task-level Off reasoning effort, independent photo and video AI assignments, and a 2,180-pixel long-edge limit. |
| [P2-M5 architecture](phase-2/milestone-05-media-describe-architecture.md) | Reasoning controls, image connector paths, shared input preparation, request budgets and manifest recovery. |
| [P2-M24 overview](phase-2/milestone-24-review-overview.md) | Evidence-backed changes, owner decisions and undo acceptance. |
| [P2-M24 architecture](phase-2/milestone-24-review-architecture.md) | Review tasks, person identity, publication, history and undo. |
| [P2-M24 execution plan](phase-2/milestone-24-review-execution-plan.md) | Evidence validation, durable changes, recovery and Review UI. |
| [P2-M25 overview](phase-2/milestone-25-automatic-follow-up-jobs-overview.md) | Optional child jobs, separate budgets and completion checks. |
| [P2-M25 architecture](phase-2/milestone-25-automatic-follow-up-jobs-architecture.md) | Committed result membership and transactional enrollment. |
| [P2-M25 execution plan](phase-2/milestone-25-automatic-follow-up-jobs-execution-plan.md) | Payload, lifecycle, fault fixtures and UI sequence. |
| [P2-M26 overview](phase-2/milestone-26-live-video-descriptions-overview.md) | Qualify Google Photos video input for Update library. |
| [P2-M26 architecture](phase-2/milestone-26-live-video-descriptions-architecture.md) | Rendition identity, verified staging, and Describe recovery. |
| [P2-M30 overview](phase-2/milestone-30-status-next-transitions-overview.md) | Saved Google Photos slideshow counts in Status. |
| [P2-M30 architecture](phase-2/milestone-30-status-next-transitions-architecture.md) | Account-scoped link aggregation and dashboard display. |
| [P2-M31 overview](phase-2/milestone-31-compact-slideshow-bar-overview.md) | A slideshow bar whose follow-up option adds no row. |
| [P2-M31 architecture](phase-2/milestone-31-compact-slideshow-bar-architecture.md) | Bar layout, details popover and test sequence. |
| [P2-M32 overview](phase-2/milestone-32-background-updates-overview.md) | Updates that continue while the window is covered or minimized. |
| [P2-M32 architecture](phase-2/milestone-32-background-updates-architecture.md) | Why Qt stops drawing, the window override and its limits. |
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
