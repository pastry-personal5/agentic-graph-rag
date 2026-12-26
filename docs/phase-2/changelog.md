# Phase 2 changelog

Status: Active

Decisions and plan changes for completing, qualifying and releasing v2.0.0.

## Entries

- 2026-12-26 — The owner asked for updates to continue while the window is covered or minimized. P2-M32 keeps the Google Photos page drawing during an update. [Overview](milestone-32-background-updates-overview.md)

- 2026-12-26 — The owner asked for a compact slideshow bar in Update, where the follow-up option takes no new row. P2-M31 moved the option under the interval and its details into a popover, without changing what it does. [Overview](milestone-31-compact-slideshow-bar-overview.md)

- 2026-12-26 — Reviewed P2-M30. Status now shares column dimensions between the header and rows, exposes metric labels with values to assistive technology, and tests sorting and link retirement during refresh. The four native suites passed using Peekaboo’s classic capture engine. [Review evidence](milestone-30-status-next-transitions-overview.md#review-follow-up)

- 2026-12-26 — The owner requested recorded slideshow Next counts in Status. P2-M30 covers the library total and the per-account counts. [Overview](milestone-30-status-next-transitions-overview.md)

- 2026-12-26 — Archived the finished P2-M7 plans, and reviewed all active docs against the code. Removed “planned” wording for delivered features and repeated rules, corrected the glossary identifiers, and listed only open plans in the documentation index. No owner decision changed.

- 2026-12-26 — The owner set the P2-M7 limit for the theme list to 16 seconds at 100,000 items, up from 7. The app now stops a list read after 20 seconds instead of 10, and the next refresh waits 10 seconds from the end of a read, so that a slow list doesn't hold up Browse. [Finished reads](../archive/phase-2/milestone-07-shared-concepts-architecture.md#finished-reads)

- 2026-12-26 — Finished the open work of P2-M7. **Change concept…** now also moves a label that joined its concept's row, such as “배” in Boats, which had no way out before. The theme list counts items in two parallel parts, with a p95 of 6.3 seconds at 100,000 items. All suites passed, native ones included. The owner approved closing the milestone. [Evidence](../archive/phase-2/milestone-07-shared-concepts-overview.md#evidence)

- 2026-12-26 — Archived the P2-M21 plans at the owner's request. The milestone was already done. [Overview](../archive/phase-2/milestone-21-web-research-overview.md)

- 2026-12-26 — Built P2-M25: an import or update can add an analysis of its new items, and an analysis can add a review. The final review found that every finishing run contacted the next task's AI backend, even with the option off, and that Status left out an added review. Both are fixed. The native check then found that an added review lost its account, which is fixed too. The milestone stays open until the option in the Update library browser bar is seen in the live app. [Evidence](milestone-25-automatic-follow-up-jobs-overview.md#evidence)

- 2026-12-26 — Revised the P2-M25 plan against the code. Saved results already name the run that made them, so the milestone needs no result records, no receipt for the follow-up and no schema change. The review also found that nothing wakes the queue after an update, so its follow-up would not have started by itself. [Architecture](milestone-25-automatic-follow-up-jobs-architecture.md#starting-point)

- 2026-12-26 — Finished the native checks of P2-M24 and measured person identity. Review had confirmed a person from a name on a nearby shop sign or poster. It now needs one sentence that gives the same person both the name and the detail. In three runs of the labeled set, now 66 scenes, no wrong person was confirmed and no true finding was removed or corrected. That holds at High effort only. The owner's review of their own photos remains. [Evidence](milestone-24-review-execution-plan.md#stage-11-evidence)

- 2026-12-25 — Checked the P2-M24 plans against the code and planned the rest with the owner. Review stays open until the owner has used it on their own library. Before that come five native checks and a first measurement of person identity with a real model. The reader check is closed, because all 15 database suites passed with P2-M7 included. Corrected `software-architecture.md`, which said that a changed item is checked again once instead of up to three times, and the Phase 1 handoff table, where later edits had marked P1-M21 and P1-M24 Done. [Remaining work](milestone-24-review-execution-plan.md#remaining-work)

- 2026-12-25 — Built P2-M7: a job that places labels in a fixed list of concepts, a tree of themes in Browse, concepts in Basic Search and Traverse, and schema 19. The limit for the theme list is now 7 seconds, because the list with concepts takes 6.8 seconds (p95) at 100,000 items. The owner had accepted a longer wait. A live run on oMLX placed 112 of 115 hand-labeled words as expected. The milestone stays open until the owner approves closing it. [Evidence](../archive/phase-2/milestone-07-shared-concepts-overview.md#evidence)

- 2026-12-25 — The owner settled the open P2-M7 choices. It comes next, before P2-M25, and takes schema 19. People also collects unnamed people, searches work in English and Korean, the job can place all labels again, and Traverse gets a one-step **Undo**. The theme list may take longer than 4 seconds if concepts need it. The review of the plan also added a saved label on each finding's value and moved the speed trial to the start. [Owner decisions](../archive/phase-2/milestone-07-shared-concepts-overview.md#owner-decisions)

- 2026-12-25 — The owner decided how P2-M7 works: an AI job that the owner starts places each label under a short concept list, and Browse by theme, Basic Search and Traverse use it. This replaced a draft that used WordNet and changed only Browse by theme. The milestone now needs schema 19. [Owner decisions](../archive/phase-2/milestone-07-shared-concepts-overview.md#owner-decisions)

- 2026-12-25 — The owner added P2-M7 Shared Concepts, with only its theme and early research for now. It is listed before P2-M27, and its place in the order is open. [Research](../archive/phase-2/milestone-07-shared-concepts-research.md)

- 2026-12-25 — Row shortcuts, such as **Undo**, **View change** and **Allow reimport**, now work without macOS Keyboard Navigation, as the owner chose. Clicking a row or moving to it with the arrow keys makes it current. [Action rules](../ux-actions.md#context-and-availability)

- 2026-12-25 — Built P2-M23. A prototype with real key presses showed that a disabled menu item swallows its key and that QML shortcuts miss Command keys with a Korean input source, so one native key filter runs every shortcut. The final checks with a real keyboard passed, and the milestone is closed. [Prototype results](../archive/phase-2/milestone-23-keyboard-shortcuts-execution-plan.md#prototype-results)

- 2026-12-25 — Revised the P2-M23 plan against the delivered code. Shortcuts load at launch and are saved apart from the other settings, 24 actions need a route, and a native dispatch prototype comes first. [Architecture](../archive/phase-2/milestone-23-keyboard-shortcuts-architecture.md)

- 2026-12-25 — Added a **Cache** card to **Settings → Web search** at the owner's request, with the size and location of saved searches and a confirmed **Clear cache…**. Another spelling of an apostrophe no longer repeats a search. [Settings and Analyze](../archive/phase-2/milestone-21-web-research-architecture.md#settings-and-analyze)

- 2026-12-25 — Built P2-M21: web search in Analyze, its Settings page, sources in Browse and Traverse, and support in Ask, Review and Status, with schema 18. Live runs and a final review tightened the finding rules, so a page can't name a person and a doubtful name gains nothing. The owner exempted Ollama and asked for oMLX wherever an AI backend is needed. The owner accepted the pilot. The owner approved closing the milestone, before the merge. [Evidence](../archive/phase-2/milestone-21-web-research-overview.md#evidence)

- 2026-12-24 — The owner approved the remaining choices in the P2-M21 plan, including the project's public repository address as the contact that Wikipedia requires. Coding waits for the owner's go-ahead. [Planning calls](../archive/phase-2/milestone-21-web-research-overview.md#approved-planning-calls)

- 2026-12-24 — Added Wikipedia's free search to the P2-M21 plan at the owner's request, for when Tavily can't be used. A missing key or a used-up plan no longer stops an Analyze job. [Fallback](../archive/phase-2/milestone-21-web-research-architecture.md#fallback-to-wikipedia)

- 2026-12-24 — Reviewed and rewrote the P2-M21 plan with the owner. The owner chose Tavily, text search only, excerpts instead of opened pages, at most two searches per item, and four kinds of web findings, which the earlier plan had not defined. Searches may include people's names. Visual search is deferred until after v2.0.0. Live tests may use only free searches, all counted, which replaces the hold of 2026-12-20. The plan now uses fixed steps instead of an open-ended loop, and starts with a pilot. [Owner decisions](../archive/phase-2/milestone-21-web-research-overview.md#owner-decisions) · [Planning calls](../archive/phase-2/milestone-21-web-research-overview.md#approved-planning-calls)

- 2026-12-24 — The owner approved closing P2-M20. `make check`, the native suites and `db-themes` passed again with the review fixes and the later P2-M5 and P2-M6 changes included. [Evidence](../archive/phase-2/milestone-20-theme-browser-overview.md#evidence)

- 2026-12-24 — The owner exempted P2-M6 from the checks run by hand (trackpad pinch, and dragging both windows to another screen) and approved closing it. [Evidence](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#evidence)

- 2026-12-24 — Finished the remaining P2-M6 checks in the native app and fixed a photo that stayed blurry in **Activity Details** after moving the window to a sharper screen. [Evidence](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#evidence)

- 2026-12-24 — Finished the P2-M5 fixes, tests and native Settings check. On Ollama, Review now offers only the efforts that its support check accepts. An Analyze reply saved without a connector version is no longer recorded as 5.4.0. The live oMLX and Ask suites pass. The live Codex suite is blocked by the account's weekly usage limit, so the milestone stays open. [Evidence](milestone-05-media-describe-overview.md#evidence)

- 2026-12-24 — Checked the P2-M5 plans against the code. The features were built on 2026-12-23, but the checklist showed nothing as done. The architecture now describes the code, and the checklist separates finished work, with its evidence, from open work. The review found two small defects that are planned but not fixed: on Ollama, Review can offer an effort that its support check rejects, and an Analyze reply saved without a connector version is recorded as 5.4.0. The live runs predate later fixes and must be repeated. [Remaining work](milestone-05-media-describe-overview.md#remaining-work)

- 2026-12-24 — The P2-M6 Statistics window now accounts for entries that are already in the library. **Estimated time remaining** counts the photos and videos that still need text instead of extending the share described so far, which was far too low after a partly finished import. Import speed and pace count only entries that weren't already in the library. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#statistics)

- 2026-12-24 — Reviewed the built P2-M20. Removing the open item now shows the next item's details at once, **Filter themes** accepts singular and plural forms, the theme list keeps a visible focus while the filter hides the chosen theme, and the account and kind menus show the right choice when the owner returns to a view. The account menus in Search and Google Photos order had the same fault. [Evidence](../archive/phase-2/milestone-20-theme-browser-overview.md#evidence)

- 2026-12-24 — Built **Browse by theme** for P2-M20. The owner chose on-demand reads, with a warm p95 of at most 4 seconds for the list and 1.25 seconds to open a theme at 100,000 items, so the schema stays at 17. The native walkthrough found that a list could lose its scroll position on return, which also affected Search, and **Edit → Select All** now reaches **Similar photos** as well. [Owner decisions](../archive/phase-2/milestone-20-theme-browser-overview.md#owner-decisions)

- 2026-12-24 — Started P2-M20 at the owner's direction while P2-M6 is still active. Built the word pairs, the theme reads and their database suites, and measured the reads on 100,000 items. [Measurements](../archive/phase-2/milestone-20-theme-browser-architecture.md#measurements)

- 2026-12-24 — The owner reopened the P2-M6 Statistics window. It now shows average speeds with and without sleep, the average sleep interval, output speeds in tok/s, and **Active AI backend** with two cells to a row. The exchange log records the sleep after each AI call, so earlier imports show “Not recorded” for the values that need it. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#statistics)

- 2026-12-24 — The owner approved six more word pairs for P2-M20: volcano, mango, loaf, snowman, bookshelf and TV. A trial of the rule showed that exact pairs would stop Search from matching “mango” with “mangos”, so the plan now lists all valid plurals of a word together. [Architecture](../archive/phase-2/milestone-20-theme-browser-architecture.md#theme-membership)

- 2026-12-24 — Checked the P2-M20 plans against the code on `main` after P2-M6 landed there. The refresh design covered polling only, but opening an item during an Analyze job would also have cleared the list, and a refresh would have lost any position beyond the first page. Added those paths, failed and slow reads, the missing empty states, saved scroll positions and leaving Themes for **Show in Browse**. No owner decision changed. [Architecture](../archive/phase-2/milestone-20-theme-browser-architecture.md#states-and-refresh)

- 2026-12-24 — Reviewed the P2-M20 plans again after P2-M22 and P2-M24 were built. Corrected the theme key, which would have split pairs such as “prize” and “prizes”, and the content pane, which lacked the actions for several selected items. Added the effect of review fixes, the wiring each new view needs, separate read lanes and the P2-M24 Themes check. The owner decided to keep uncertain findings in themes, add five irregular word pairs to the shared word forms, choose the speed target after measuring, and finish P2-M6 first. [Owner decisions](../archive/phase-2/milestone-20-theme-browser-overview.md#owner-decisions) · [Architecture](../archive/phase-2/milestone-20-theme-browser-architecture.md)

- 2026-12-24 — The owner split **Average speed** in the P2-M6 Statistics window into rows for the session and the last 1, 5 and 15 minutes, and added **Pace** rows for the session average and the latest work. Import batches now save when they were committed and how long they took. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#statistics)

- 2026-12-24 — Implemented P2-M6 with two departures from its plan. The app remembers which file held each TGZ or ZIP part it has read, instead of saving archive names with the import, so earlier imports benefit too. Decoding a photo for Activity Details is a function of the media adapter, not a new `MediaDecoder` method. The milestone stays active until the open checks pass and the owner approves. [Evidence](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#evidence)

- 2026-12-24 — Built P2-M24 with schema 17: saved frame previews, the Review job, its changes and undo, and the **Review** view. A live review of a photo and a video exposed two faults that the labeled set had missed, so frames now know which findings are theirs, and a place or event changes only on a saved text. The set grew to 45 scenes with no wrong removal or correction in 97 true findings. A review of the branch then fixed eight more defects, including ways that a refused value could return. The Themes, web evidence and shortcut registry checks stay open, so the milestone is not Done. [Evidence](milestone-24-review-execution-plan.md#stage-9-evidence)

- 2026-12-24 — Started P2-M24 before P2-M20, P2-M21 and P2-M23 at the owner's direction. The assigned model made no wrong removal or correction on 78 true findings in the labeled set, and the owner accepted that as the limit. [Owner decisions](milestone-24-review-overview.md#owner-decisions) · [Evidence](milestone-24-review-execution-plan.md#stage-1-evidence)

- 2026-12-24 — Renamed P2-M6 from GUI Polish to Import Activity and Statistics, because it now adds two windows and AI request settings and several earlier milestones share the old name. The number and scope are unchanged. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md)

- 2026-12-24 — The owner moved the P2-M6 parallel requests setting to **Settings → AI backends**, next to **Throttling**, so it covers Analyze as well as Describe. Both now default to 1. This replaces the placement and the Analyze exception noted below. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#parallel-requests)

- 2026-12-24 — The owner added a **Settings → Import** setting to P2-M6 for the number of parallel Describe requests, which was fixed at 2. The default is 1. The plan allows 1 to 4, the most the connector runs at once per backend profile, and leaves Analyze at 2. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#parallel-requests)

- 2026-12-24 — Reviewed the P2-M6 plan against the code. The library already records where each imported file sits in its export, so nothing new is saved and earlier imports can show originals too. This replaces the preview-only limit noted below. Speed and time remaining now account for Describe requests running at the same time and for items still waiting for text. [Architecture](../archive/phase-2/milestone-06-import-activity-statistics-architecture.md#statistics)

- 2026-12-24 — The owner chose to show both tokens and bytes in the P2-M6 Statistics and Activity Details windows, with output tokens per second in Statistics. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#statistics)

- 2026-12-24 — The owner added a **Settings → Import** switch to P2-M6 for original photos in Activity Details. It is on by default, and off shows a resized photo. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#activity-details)

- 2026-12-24 — The owner approved closing P2-M4. [Validation evidence](../archive/phase-2/milestone-04-import-setup-polish-overview.md#validation-evidence)

- 2026-12-24 — After an interview, the owner chose the full original photo with zoom and scrolling, and **Previous**, **Next** and **Latest** buttons, for the P2-M6 Activity Details window. Imports must save where each photo sits in its export, so earlier imports show a preview only. [Owner decisions](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#owner-decisions)

- 2026-12-24 — The owner added timing and inference details to the P2-M6 Activity Details window. Photo conversion time is a new measurement saved with each logged request. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#activity-details)

- 2026-12-24 — The owner added two splitters to the P2-M6 Activity Details window. Their positions and the window position are saved across restarts. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#activity-details)

- 2026-12-24 — The owner set the P2-M6 Activity Details layout: title and description below the photo at full width, metadata and other cards in a scrollable column on the right. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#activity-details)

- 2026-12-24 — The owner moved the remaining native P2-M4 checks (**Clear all**, list scrolling and the display after a restart) to P2-M6, which replaces the collapsible lists. [P2-M6 checklist](../archive/phase-2/milestone-06-import-activity-statistics-overview.md#completion-checklist)

- 2026-12-24 — Planned P2-M6 at the owner's request: dialogs for recent accounts and folders, a matching photo and text in Recent Activity, and Statistics and Activity Details windows. The owner dropped automatic database backup and Neo4j restart from the request, and must approve closing the milestone. [Overview](../archive/phase-2/milestone-06-import-activity-statistics-overview.md)

- 2026-12-24 — Planned P2-M64 to release v2.0.0. Phase 2 now targets v2.0.0, since v1.0.0 was published on 2026-12-21, and P2-M28 became the v2.0.0 acceptance milestone. The owner decided that v2.0.0 waits for all unfinished Phase 2 milestones. [Overview](milestone-64-release-v200-overview.md)

- 2026-12-24 — Completed P2-M22 with schema 16, the **Confirm moves and copies** review, undo, and one historical-record rule for every view. The owner approved a target of one second at the warm p95 for a page of matches found on demand, which measured 132 ms on 100,000 items, and moved the Themes part of the rule and its checks to P2-M20. The native Peekaboo walkthrough found two defects in Browse, a false missing-item message and stale date tree counts, which were fixed. The owner approved the results. [Evidence](../archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md#implementation-evidence)

- 2026-12-23 — After the owner traced a failed video description to valid model replies that exceeded the 450-character frame observation cap, raised the cap to 2,048 characters and adjusted video assembly to fit the approved maximum of eight frames. [P2-M5 architecture](milestone-05-media-describe-architecture.md) · [P2-M5 plan](milestone-05-media-describe-overview.md)

- 2026-12-23 — Reviewed the P2-M24 plans against the current claim, slot, job, import and reader code. Found that a queued job cannot reach originals or video frames, that review fixes would be bypassed when a repeat analysis quotes another passage, and that entity redirects cannot hold for events and places. Proposed saved frame previews, one request per frame with a combination rule, held review slots, merges and undo as claim versions, and the reader, merge and removal changes they need. A canonical merge now drops the retired record's review fixes along with its analysis, and keeps owner decisions. The owner chose saved 512-pixel previews as the image source and approved **Marked uncertain** and **Identity confirmed** as kinds of change. [Owner decisions](milestone-24-review-overview.md#owner-decisions) · [Architecture](milestone-24-review-architecture.md)

- 2026-12-23 — Reviewed the P2-M22 plans against the current import, merge, removal and reader code. Corrected digest matching, since identical files share one record, and moved historical state from the record to each account's copy so a move cannot hide an item from another account. Proposed on-demand matches in place of stored candidates, and specified undo, merge and removal effects, a selection rule that keeps hidden records out of bulk removal, gaps in Google Photos order, and delivery order. The owner approved all five open decisions, covering identical files, undo, one filter command, removal of the destination and later sightings. Updated the software architecture, UX specifications and related milestone plans to match. [Owner decisions](../archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md#owner-decisions) · [Architecture](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md)

- 2026-12-23 — Completed P2-M18 with a native Import, Analyze and Browse walkthrough on synthetic clips. The plan review corrected the request-path, preparation-version and Browse refresh descriptions. Video analysis now rejects people citations from coordinated absence lists, and Settings reports supported tasks and unavailable workflows accurately. [Closeout evidence](../archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md#native-closeout)

- 2026-12-23 — Reviewed the P2-M20 plans against the current claim, correction, search and Browse code. Defined theme membership by finding label, since Analyze gives most findings their own graph node, and added correction rules, bounded reads, a measurement gate, interface states and delivery order. The owner approved all seven design decisions, including keeping text and visual matches out of theme results, which replaces the earlier plan to show them as tentative. [Owner decisions](../archive/phase-2/milestone-20-theme-browser-overview.md#owner-decisions) · [Architecture](../archive/phase-2/milestone-20-theme-browser-architecture.md)

- 2026-12-22 — Reviewed the P2-M5 plans against the app and alt-ai 6.1.0 release source. Specified capability discovery limits, inheritance and profile migration, actual frame request shapes and Import call estimates, the 2,180-pixel recipe and byte budgets, and cross-version manifest/provenance recovery. [Architecture](milestone-05-media-describe-architecture.md) · [Completion checklist](milestone-05-media-describe-overview.md#completion-checklist)

- 2026-12-22 — Expanded P2-M5 at the owner's request to upgrade the app to alt-ai 6.1.0 first and expose Off in each supported task's Reasoning Effort dropdown. Off disables thinking for that task. [Architecture](milestone-05-media-describe-architecture.md#per-task-off-reasoning-effort)

- 2026-12-22 — Planned P2-M5 at the owner's request. Support independent photo and video title and description backend, model, and reasoning effort assignments, and resize both Describe inputs proportionally to a maximum long edge of 2,180 pixels. Preserve recovery of existing frame manifests. [Overview](milestone-05-media-describe-overview.md)

- 2026-12-22 — Implemented P2-M4 with independent account suggestion removal, SQLite schema version 6 for ordered recent folders, matching disclosure controls and both information overlays. Aggregate validation and disposable history passed. The locked macOS session blocked the remaining native GUI checks after app restart. [Validation evidence](../archive/phase-2/milestone-04-import-setup-polish-overview.md#validation-evidence)

- 2026-12-22 — Planned P2-M4 at the owner's request. Give Google account entry the full card width, add collapsible recent accounts and persistent recent folders with bitmap removal actions, and move the two lower-card explanations into information overlays. [Overview](../archive/phase-2/milestone-04-import-setup-polish-overview.md)

- 2026-12-22 — Reviewed P2-M29. Advanced the prompt and output schema versions, recovered unusable numeric quotation offsets, tightened event-subject validation and evidence boundaries, and added regression coverage for ambiguous event links. [Review evidence](../archive/phase-2/milestone-29-analyze-response-repair-overview.md#review-and-follow-up-validation)

- 2026-12-22 — Completed P2-M29. The replay of the original eight Analyze replies recovered sixteen verified findings and the live oMLX Analyze qualification published both items. [Validation evidence](../archive/phase-2/milestone-29-analyze-response-repair-overview.md#validation-evidence)

- 2026-12-22 — The owner requested P2-M29 after an Analyze failure caused by a missing event subject and recurring incorrect citation offsets. [Overview](../archive/phase-2/milestone-29-analyze-response-repair-overview.md)

- 2026-12-22 — Completed P2-M3 with the import progress cards, exclusive information overlays, the live recent-activity preview and independently scrollable Problems and Duplicates reports, qualified by a native minimum-size walkthrough. The owner exempted the real Google Photos playback run; the scripted slideshow coverage is its acceptance evidence and the native check stays deferred to P2-M28. [Validation evidence](../archive/phase-2/milestone-03-import-progress-overview.md#validation-evidence)

- 2026-12-21 — P2-M3 groups Import Progress and Recent Activity, makes Problems and Duplicates independently scrollable, and binds Update progress to committed checkpoints from the active slideshow session. Batch receipts record the ordered source keys for the latest-photo preview. Older imports without that metadata can show a photo when their existing Describe task provenance records its entry order. [P2-M3 design](../archive/phase-2/milestone-03-import-progress-architecture.md)

- 2026-12-21 — Added oMLX Qwen4 reasoning effort to the existing backend toggle and per-task settings. [P2-M2 Qwen4 follow-up](../archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md#qwen4-reasoning-effort-follow-up)

- 2026-12-21 — Upgraded the P2-M2 alt-ai pin to v6.0.0 with the owner-approved relaxed qualification branch merge. [Follow-up evidence](../archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md#v600-follow-up)

- 2026-12-21 — Completed P2-M2 with the relaxed one-shot alt-ai pin, passing adapter and aggregate checks, 15 disposable scenarios, and five live oMLX scenarios using the owner's two preset IDs. [Validation evidence](../archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md#validation-evidence)

- 2026-12-21 — Planned P2-M2 at the owner's request. Relax one-shot model qualification across all four AI backend types and publish the updated alt-ai dependency revision. [Owner decision](../archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md#owner-decision)

- 2026-12-21 — Completed P2-M1 with atomic backend/model selection, the radio-selected copy action, SQLite round-trip coverage and native Settings qualification at minimum and wider window sizes. [Acceptance evidence](../archive/phase-2/milestone-01-ai-task-settings-polish-overview.md#acceptance-evidence)

- 2026-12-21 — Planned P2-M1 at the owner’s request. Redesign AI Task settings with per-task cards, a three-level backend and model tree, and a radio-selected source task for copying its backend and model to every task. [Owner decisions](../archive/phase-2/milestone-01-ai-task-settings-polish-overview.md#owner-decisions)

- 2026-12-21 — Closed P2-M19 after qualifying revision-bound Status counts, account-scoped setup and progress routes, and both native views. Measured synthetic coverage reads through 101,000 items and recorded a proposed P2-M27 latency target. [Closeout evidence](../archive/phase-2/milestone-19-status-overview.md#closeout-qualification)
- 2026-12-21 — Closed P2-M17 after verifying Settings defaults, legacy JSON removal, and SQLite persistence across a native app restart on the target Mac. [Acceptance evidence](../archive/phase-2/milestone-17-sqlite-preferences-overview.md#acceptance-evidence)
- 2026-12-21 — Opened Phase 2 at the owner's request and moved unfinished Phase 1 work to P2-M17 through P2-M28. Close out the three implemented features first, preserve the feature dependencies, and complete synthetic scale and restore before live acceptance. Assigned the existing Update library video follow-up to P2-M26 with a viewer rendition qualification gate. [Phase 1 handoff](phase-2.md#phase-1-handoff)
