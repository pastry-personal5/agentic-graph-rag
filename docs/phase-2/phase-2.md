# Phase 2 — Complete and release v2.0.0

Status: Active

Finish the photo graph workflows carried over from Phase 1, qualify v2.0.0 on the owner's Mac, and release it. Close out the implemented features first, then deliver the remaining workflows before synthetic scale, recovery, and live acceptance.

## Exit criteria

- Each milestone has recorded acceptance evidence or an owner-approved disposition under the [development process](../development-process.md#definition-of-done).
- A reproducible run with approximately 100,000 synthetic items records import and retrieval behavior. An isolated restore preserves library identity, durable work, and evidence.
- The owner verifies the complete [v2.0.0 workflow](../product-behavior.md#intended-capabilities), including account-bound import and update, Browse, Analyze, graph correction, Review, and cited Ask answers. The final run covers deferred keyboard, accessibility, and full-size live checks under the [validation scope](../contribution-guide.md#test-scope-by-milestone).
- v2.0.0 is published as a Git tag and GitHub release, with all nine workspace crates at `2.0.0`, after every other Phase 2 milestone is `Done` or `Dropped`. [P2-M64](#p2-m64--release-v200)

## Phase 1 handoff

Phase 1 closed on 2026-12-21 with 32 milestones done, three in progress, and eight planned. The [Phase 1 record](../archive/phase-1/phase-1.md#milestones) preserves the original IDs and status at handoff. Existing scope, owner decisions, and evidence carry forward with each plan.

| Phase 1 | Status at handoff | Phase 2 |
| --- | --- | --- |
| P1-M31 | In progress | [P2-M17 SQLite Preferences](#p2-m17--sqlite-preferences) |
| P1-M16 | In progress | [P2-M18 Video Descriptions and Evidence](#p2-m18--video-descriptions-and-evidence) |
| P1-M40 | In progress | [P2-M19 Status](#p2-m19--status) |
| P1-M38 | Planned | [P2-M20 Theme Browser](#p2-m20--theme-browser) |
| P1-M21 | Planned | [P2-M21 Web Research](#p2-m21--web-research) |
| P1-M23 | Planned | [P2-M22 Confirm Moves and Copies](#p2-m22--confirm-moves-and-copies) |
| P1-M24 | Planned | [P2-M23 Keyboard Shortcuts](#p2-m23--keyboard-shortcuts) |
| P1-M25 | Planned | [P2-M24 Review](#p2-m24--review) |
| P1-M26 | Planned | [P2-M25 Automatic Follow-up Jobs](#p2-m25--automatic-follow-up-jobs) |
| P1-M27 | Planned | [P2-M27 Scale and Recovery](#p2-m27--scale-and-recovery) |
| P1-M64 | Planned | [P2-M28 Version 2.0.0 Acceptance](#p2-m28--version-200-acceptance) |

The previously unnumbered Update library video follow-up is [P2-M26](#p2-m26--live-video-descriptions). Video similarity and frame indexing stay deferred pending an owner decision on scope. The owner deferred visual web search until after v2.0.0.

## Milestones

Use the order below for delivery. Check early whether Google Photos can supply a verifiable video rendition for P2-M26. If an owner decision or live environment blocks a milestone, document it and advance independent work.

### P2-M1 — AI Task Settings Polish

Status: Done

Delivered task cards with a wide backend/model tree, reasoning effort and status. Qualified copying a selected pair to every assignment and persisting the result in SQLite.

[Overview](../archive/phase-2/milestone-01-ai-task-settings-polish-overview.md) · [Acceptance evidence](../archive/phase-2/milestone-01-ai-task-settings-polish-overview.md#acceptance-evidence) · [Architecture](../archive/phase-2/milestone-01-ai-task-settings-polish-architecture.md)

### P2-M2 — Relaxed AI Qualification

Status: Done

Enabled opt-in one-shot inference on the implemented backend paths when exact model-specific qualification is missing, and verified both oMLX preset IDs through disposable live workflows.

[Overview](../archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md) · [Architecture](../archive/phase-2/milestone-02-relaxed-ai-qualification-architecture.md)

### P2-M3 — Import and Update Progress

Status: Done

Redesigned Import History with progress cards, bitmap information overlays and a live preview, and kept Update history and the slideshow bar current during foreground playback. The owner exempted the native real-Google-Photos playback check on 2026-12-22.

[Overview](../archive/phase-2/milestone-03-import-progress-overview.md) · [Acceptance evidence](../archive/phase-2/milestone-03-import-progress-overview.md#validation-evidence) · [Architecture](../archive/phase-2/milestone-03-import-progress-architecture.md)

### P2-M4 — Import Photos GUI Polish

Status: Done

Implemented full-width Google account entry, collapsible recent accounts and persistent recent folders with bitmap removal actions, and both lower-card information overlays. Aggregate and disposable history checks passed. The owner moved the remaining native Clear all, scrolling, and post-restart display checks to [P2-M6](#p2-m6--import-activity-and-statistics), which replaces these lists, and approved closing this milestone on 2026-12-24.

[Overview](../archive/phase-2/milestone-04-import-setup-polish-overview.md) · [Validation evidence](../archive/phase-2/milestone-04-import-setup-polish-overview.md#validation-evidence) · [Architecture](../archive/phase-2/milestone-04-import-setup-polish-architecture.md)

### P2-M5 — Photo and Video Describe Pipelines

Status: Active

Upgrade alt-ai to 6.1.0, add task-level Off reasoning effort, support independent photo and video Describe assignments, and limit newly prepared photos and sampled video frames to a 2,180-pixel long edge while preserving aspect ratio. The work is built and checked, except for the live Codex run, which is blocked until the Codex usage limit resets on 2026-12-27. [Remaining work](milestone-05-media-describe-overview.md#remaining-work)

[Overview](milestone-05-media-describe-overview.md) · [Architecture](milestone-05-media-describe-architecture.md)

### P2-M6 — Import Activity and Statistics

Status: Done

Moved the recent accounts and folders into dialogs, showed a matching photo and text in Recent Activity, added the Statistics and Activity Details windows, and made the number of parallel Describe and Analyze requests a setting. The owner exempted the checks run by hand and approved closing it on 2026-12-24. [Owner decisions](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#owner-decisions)

[Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md) · [Architecture](../archive/phase-2/milestone-06-import-activity-statistics-architecture.md)

### P2-M17 — SQLite Preferences

Status: Done

Verified on the target Mac that Settings opens with defaults, removes the legacy JSON, and restores an edited call limit after restart.

[Overview](../archive/phase-2/milestone-17-sqlite-preferences-overview.md) · [Acceptance evidence](../archive/phase-2/milestone-17-sqlite-preferences-overview.md#acceptance-evidence) · [Architecture](../archive/phase-2/milestone-17-sqlite-preferences-architecture.md)

### P2-M18 — Video Descriptions and Evidence

Status: Done

Described Takeout videos from up to eight opening frames and showed the supporting timestamps beside their findings in Browse. Qualified Import, Analyze, Browse, reanalysis and Settings status on the target Mac with synthetic clips and local oMLX.

[Overview](../archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md) · [Closeout evidence](../archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md#native-closeout) · [Architecture](../archive/phase-2/milestone-18-video-descriptions-and-evidence-architecture.md)

### P2-M19 — Status

Status: Done

Qualified coverage counts through library changes, both native views, and all four account-scoped setup routes. Measured guarded reads at 10,000, 50,000 and 101,000 synthetic items. P2-M21 owns the web-triple count, and P2-M28 owns full-size live responsiveness.

[Overview](../archive/phase-2/milestone-19-status-overview.md) · [Closeout evidence](../archive/phase-2/milestone-19-status-overview.md#closeout-qualification) · [Architecture](../archive/phase-2/milestone-19-status-architecture.md)

### P2-M29 — Analyze Response Repair

Status: Done

Repaired invalid event claims, enforced event subjects in structured output, and resolved unique citation offsets locally. Replaying eight original replies recovered sixteen verified findings, including eight from the failed item. Live oMLX Analyze published both synthetic items without repair.

[Overview](../archive/phase-2/milestone-29-analyze-response-repair-overview.md) · [Architecture](../archive/phase-2/milestone-29-analyze-response-repair-architecture.md)

### P2-M20 — Theme Browser

Status: Done

Added **Browse by theme**, which groups photos and videos by the labels of their effective findings, with owner corrections applied. Text and visual matches stay in Search. Themes are read on demand within the chosen speed target. The owner approved closing it on 2026-12-24. [Owner decisions](../archive/phase-2/milestone-20-theme-browser-overview.md#owner-decisions)

[Overview](../archive/phase-2/milestone-20-theme-browser-overview.md) · [Architecture](../archive/phase-2/milestone-20-theme-browser-architecture.md)

### P2-M21 — Web Research

Status: Done

Let Analyze make up to two text lookups per item on Tavily, with Wikipedia as the free fallback, and save confirmed names, place links, maker links and background notes with their web source. Added the Status web-triple count and closed Review's web evidence check. [Owner decisions](../archive/phase-2/milestone-21-web-research-overview.md#owner-decisions)

[Overview](../archive/phase-2/milestone-21-web-research-overview.md) · [Architecture](../archive/phase-2/milestone-21-web-research-architecture.md) · [Execution plan](../archive/phase-2/milestone-21-web-research-execution-plan.md) · [Provider research](../archive/phase-2/milestone-21-web-search-providers-research.md)

### P2-M22 — Confirm Moves and Copies

Status: Done

Implemented batch confirmation of cross-account moves and copies, with undo, and kept both accounts' history. Each account's copy has its own historical state, and one visibility rule applies across Browse, Search, Traverse and Ask. P2-M20 applies it to Themes. `make check`, the database suites and the native Peekaboo walkthrough passed, and the owner approved the results. [Owner decisions](../archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md#owner-decisions)

[Overview](../archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md) · [Evidence](../archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md#implementation-evidence) · [Architecture](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md)

### P2-M23 — Keyboard Shortcuts

Status: Done

Added **Settings → Keyboard Shortcuts**, where the owner can change the shortcuts of every catalog action. One native key filter runs them, and they work from launch. Closed on 2026-12-25.

[Overview](../archive/phase-2/milestone-23-keyboard-shortcuts-overview.md) · [Architecture](../archive/phase-2/milestone-23-keyboard-shortcuts-architecture.md) · [Execution plan](../archive/phase-2/milestone-23-keyboard-shortcuts-execution-plan.md)

### P2-M24 — Review

Status: Active

Publish evidence-backed triple fixes over frozen work sets, honor owner corrections, and support individual and whole-review undo. It is built and tested. Only the owner's review of their own photos remains. [Remaining work](milestone-24-review-execution-plan.md#remaining-work)

[Overview](milestone-24-review-overview.md) · [Architecture](milestone-24-review-architecture.md) · [Execution plan](milestone-24-review-execution-plan.md)

### P2-M7 — Shared Concepts

Status: Done

Connect photos and videos through shared concepts, such as one “tree” that leads to every tree photo, and place each concept under broader ones, such as tree → plant. An AI job places each label once, for Browse by theme, Basic Search and Traverse. The owner approved closing it on 2026-12-26. [Owner decisions](../archive/phase-2/milestone-07-shared-concepts-overview.md#owner-decisions)

[Overview](../archive/phase-2/milestone-07-shared-concepts-overview.md) · [Architecture](../archive/phase-2/milestone-07-shared-concepts-architecture.md) · [Execution plan](../archive/phase-2/milestone-07-shared-concepts-execution-plan.md) · [Research](../archive/phase-2/milestone-07-shared-concepts-research.md)

### P2-M25 — Automatic Follow-up Jobs

Status: Active

Enroll opt-in Analyze and Review jobs from the exact results of a completed job or update. Give each follow-up an independent budget and make enrollment safe to replay. It is built and tested. Only starting an update with the option, and its progress view, have not been checked in the live app. [Evidence](milestone-25-automatic-follow-up-jobs-overview.md#evidence)

[Overview](milestone-25-automatic-follow-up-jobs-overview.md) · [Architecture](milestone-25-automatic-follow-up-jobs-architecture.md) · [Execution plan](milestone-25-automatic-follow-up-jobs-execution-plan.md)

### P2-M26 — Live Video Descriptions

Status: Planned

Qualify a verified Google Photos video rendition for foreground Update library. Reuse the Takeout sampling and evidence path once acquisition qualifies. If the source cannot be qualified, record the evidence and get the owner's disposition before release acceptance.

[Overview](milestone-26-live-video-descriptions-overview.md) · [Architecture](milestone-26-live-video-descriptions-architecture.md)

### P2-M30 — Next transitions in Status

Status: Active

Show the count of saved Google Photos main slideshow transitions across the library and for each account.

[Overview](milestone-30-status-next-transitions-overview.md) · [Architecture](milestone-30-status-next-transitions-architecture.md)

### P2-M31 — Compact slideshow bar

Status: Done

Kept the follow-up option of Update library on the existing lines of the slideshow bar, with its details in a popover, so that it adds no row.

[Overview](milestone-31-compact-slideshow-bar-overview.md) · [Architecture](milestone-31-compact-slideshow-bar-architecture.md)

### P2-M32 — Background updates

Status: Active

Keep an update running while the app window is covered or minimized. It works on the real Google Photos site with the window minimized. A fully covered window and the saved details remain to be checked there.

[Overview](milestone-32-background-updates-overview.md) · [Architecture](milestone-32-background-updates-architecture.md)

### P2-M27 — Scale and Recovery

Status: Planned

Run the approximately 100,000-item synthetic import and retrieval workload against the delivered feature set. Verify a consistent backup, isolated restore, and safe continuation of stopped work before the full-size live run.

[Overview](milestone-27-scale-and-recovery-overview.md) · [Architecture](milestone-27-scale-and-recovery-architecture.md) · [Execution plan](milestone-27-scale-and-recovery-execution-plan.md)

### P2-M28 — Version 2.0.0 Acceptance

Status: Planned

Complete the deferred checks and qualify one end-to-end owner workflow on the target Mac after synthetic scale and recovery pass. Record the release acceptance evidence and any owner-approved exclusions.

[Overview](milestone-28-version-200-acceptance-overview.md) · [Architecture](milestone-28-version-200-acceptance-architecture.md)

### P2-M64 — Release v2.0.0

Status: Planned

Publish Phase 2 as v2.0.0 after every other Phase 2 milestone is finished. Verify the upgrade from a v1.0.0 library, set the crate version, validate the release commit, and publish the tag and GitHub release.

[Overview](milestone-64-release-v200-overview.md) · [Architecture](milestone-64-release-v200-architecture.md)
