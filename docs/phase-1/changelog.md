# Phase 1 changelog

Status: Active

History of Phase 1 changes. Current owner decisions and deferred choices are recorded in [product behavior](../product-behavior.md).

## Entries

- 2026-12-16 — Implemented P1-M29 stages 1 to 4 on `p1-m29-refactoring`. Shared revisions and thumbnail properties moved to `local_library::writes`, and the foreground session lifecycle to `local_library::sessions`. `open_for_import` became `open_writable`. Both umbrella fixtures gained focused selectors, cutting Import receipt replay from 22.25 s to 11.95 s. Departures from the plan: update step receipt replay and legacy update migration have no focused selector, because they run in the update test's unsplit main body and in scenarios that build on it. The core tests and `tst_ImportJobs.qml` were not split, because test-name and function selectors already isolate single cases. Five scenarios that build on earlier commits stay in the full tests. The bottom pane and Update library setup took over their own presentation from the shell. The visual before-and-after capture remains open. [Evidence](milestone-29-refactoring-overview.md#acceptance-evidence-so-far)
- 2026-12-16 — Reviewed P1-M29 against the completed foreground Update library code and existing schema 7 removal work. Clarified queue and session ownership, write and recovery checks, fixture timing, and the deliverables for P1-M11. Recorded the full lock order, mapped the queue, Browse, initialization and upgrade fixtures to the stages that change their code, added the Import umbrella to the timing baseline, and kept core tests in place unless their module moves. [Refactoring plan](milestone-29-refactoring-architecture.md)

- 2026-12-16 — Exempted all owner-run tests for P1-M11. Assigned acceptance to automated Qt Quick, controller and disposable Neo4j tests, with applicable native GUI checks run by the implementer. [M11 validation](milestone-11-removal-and-reimport-execution-plan.md#6-run-focused-fixtures-and-close-the-milestone)
- 2026-12-16 — Reviewed P1-M11 against the existing schema 7 implementation and M10 closeout. Planned the remaining qualified Takeout alias and foreground suppression work, and specified post-M29 checks for replay, cleanup and shared-item removal. The execution plan adds explicit handling for decode failures, stale confirmation libraries, lost refreshes after a committed command, and both orders of ingestion and removal commits. [Removal architecture](milestone-11-removal-and-reimport-architecture.md) · [Execution plan](milestone-11-removal-and-reimport-execution-plan.md)

- 2026-12-16 — Completed P1-M10 after live playback through the end of the timeline, stored-file comparisons for both upload qualities, and Takeout ID qualification on six pairs. Standard builds now enable eligible accounts to start and resume updates. [Owner run evidence](milestone-10-update-library-overview.md#december-16-owner-run)

- 2026-12-14 — The owner moved P1-M29 immediately after P1-M10 completion. P1-M11 resumes after P1-M29 and uses its library write and test boundaries. [Phase 1 order](phase-1.md#p1-m29--refactoring)

- 2026-12-14 — Refined P1-M29 around existing library write and worker contracts. Added independently runnable test suites, coverage checks and a timing baseline for focused changes. [Architecture](milestone-29-refactoring-architecture.md#modular-test-suites)

- 2026-12-14 — The owner approved HTTPS navigation to `*.google.com` in the embedded browser after sign-in stopped at a blocked link to `gds.google.com`. [Page policy](milestone-09-google-photos-browser-architecture.md#page-policy)

- 2026-12-14 — The owner asked to complete synthetic M10 verification before live qualification. Bound account confirmation to the current Google Photos slot and corrected how update entries appear in Problems. [Synthetic closeout](milestone-10-update-library-overview.md#december-14-synthetic-closeout)

- 2026-12-13 — The owner kept automatic Google Photos timeline order in P1-M10 and made live acceptance a technical qualification of playback, item reads, and downloads. The owner will enable Peekaboo for the fixture walkthrough and can provide test accounts, photos, and a small Takeout sample. [M10 checklist](milestone-10-update-library-overview.md#completion-checklist)

- 2026-12-13 — Added the foreground update worker, migration of queued update history, and browser slideshow controls. The worker preserves step receipts and requires the stored-photo input for each photo. Live controls remain gated on access and viewer qualification. [M10 completion checklist](milestone-10-update-library-overview.md#completion-checklist)

- 2026-12-13 — Reviewed the P1-M10 foreground plan against the queued prototype. Specified how to migrate schema 6 and 7 development libraries, settle playback and writer races, and reverify suppression after migration. Identified the foreground fixture checks and the outstanding live acceptance evidence. [Update plan](milestone-10-update-library-overview.md)

- 2026-12-13 — P1-M10 now requires a verified download of the stored photo before committing each photo slide. Qualify original-quality files separately from Storage saver files, and stop on an unavailable download. [Update plan](milestone-10-update-library-architecture.md#viewer-requests)

- 2026-12-13 — Made the P1-M10 slideshow interval user-editable before Start. New sessions default to 15 seconds and retain the selected interval on Resume. [Update plan](milestone-10-update-library-architecture.md#setup)

- 2026-12-13 — Removed slideshow updates from queue scheduling. The embedded browser controls foreground sessions, with their own history and checkpoints and per-photo writes through the shared library writer. [Update plan](milestone-10-update-library-architecture.md)

- 2026-12-13 — Changed P1-M10 to a foreground, app-controlled slideshow that the owner starts from an open photo. Planned Start, Pause, Resume and Stop controls and a 30-second interval. Require verified adjacency across playback transitions and qualify page behavior separately from automated read access. [Update plan](milestone-10-update-library-architecture.md)

- 2026-12-13 — Scheduled P1-M29 after P1-M11 and before P1-M12 to refactor library writes, shared jobs and desktop presentation. Added extension cases for successive graph edits, AI tasks and job kinds, plus a sequence for GUI polish. [Plan](milestone-29-refactoring-overview.md)

- 2026-12-13 — Added a **Task assignments** card to P1-M12. Each AI task category gets its own backend assignment, including separate photo and video title and description rows. Codex assignments support per-task model and reasoning effort. [Layout](../ux-settings-information-architecture.md#task-assignments)

- 2026-12-13 — Expanded P1-M12 to cover adding, editing, and removing Codex, Claude Code, and Ollama Qwen configurations, with validated aliases and a typed or picked Codex profile folder. [Plan](milestone-12-settings-and-ai-backends-overview.md)

- 2026-12-13 — Revised P1-M10 and P1-M11 for the shared media model. Planned schema 6 viewer occurrences, import merges and copy reporting, and schema 7 all-account removal, suppression and recovery. Live update acceptance now tracks service permission separately from page behavior. [Update plan](milestone-10-update-library-architecture.md) · [Removal plan](milestone-11-removal-and-reimport-architecture.md)

- 2026-12-13 — Completed P1-M28 after verifying the native backup and export pickers, a disposable schema 4 upgrade started in the app, and Browse under both accounts and **All accounts**. [Acceptance evidence](milestone-28-one-record-per-photo-overview.md#acceptance-evidence)

- 2026-12-13 — Fixed **Duplicates** pagination at the last full page and when a reply arrives after reopening or refreshing the report. [Report design](milestone-28-one-record-per-photo-architecture.md#duplicates-report)

- 2026-12-13 — Built P1-M28. Imports keep one record for byte-identical files across accounts, Browse lists every account that holds an item, and a finished import lists its copies under **Duplicates**. The upgrade to schema version 5 merges existing duplicates. The owner's library still has to be upgraded. [Evidence and unverified parts](milestone-28-one-record-per-photo-overview.md#acceptance-evidence)

- 2026-12-13 — The owner decided to keep one record for byte-identical files across accounts and to report the copies, which replaces separate records for each account. Added P1-M28 before P1-M10. [Plan](milestone-28-one-record-per-photo-overview.md)

- 2026-12-13 — The owner decided that AI-generated titles can repeat across items. [Describe](../product-behavior.md#ai-processing)

- 2026-12-13 — The owner decided not to show filenames of library items. Browse now names an item by its capture time and leaves out the filename and source path, which changes the filename fallback accepted in P1-M8. P1-M14 will add the generated title and description. [Owner decision](../product-behavior.md#owner-approved-constraints)

- 2026-12-13 — The owner approved opening items, pressing **Next** and fetching images in Google Photos from **Update library** jobs. The owner also decided that a Takeout import must not add an item again after **Update library** added it. Planned how an import finds and reuses that item, with one more index in schema version 5. [Owner decisions](../product-behavior.md#owner-approved-constraints) · [Import reuse](milestone-10-update-library-architecture.md#reuse-viewer-items-during-import)

- 2026-12-13 — Reviewed the P1-M10 plan again after P1-M9 was completed. Replaced the link-by-link loop search with one path query, measured on a synthetic 100,000-item chain. Corrected filename matching, repeated imports, capture time after a later import, position markers, eligibility after an import, and items of a second signed-in account. Listed the job code and interface that still assume Import. [Architecture](milestone-10-update-library-architecture.md)

- 2026-12-13 — Allowed `accounts.google.co.kr` in the Google Photos browser. Sign-in stopped after the password because the app blocked Google's redirect to that domain. When a sign-in ends on the blocked `myaccount.google.com`, the app now opens Google Photos. A completed sign-in with this change is not yet verified. [Page policy](milestone-09-google-photos-browser-architecture.md#page-policy)

- 2026-12-13 — Completed P1-M9. The embedded Google Photos browser signs in, recognizes the account and the open item, and keeps its session. The owner exempted the remaining owner-run checks. [Evidence and unverified parts](milestone-09-google-photos-browser-overview.md#acceptance-evidence)

- 2026-12-13 — The owner exempted keyboard navigation tests until P1-M64. [Test scope](../contribution-guide.md#test-scope-by-milestone)

- 2026-12-13 — Changed the Neo4j settings and password to come from `config/global_config.yaml`. Removed the password prompt, the Keychain adapter and `connection.json`. The owner approved the change and the `serde-saphyr` dependency. [Owner decision](../product-behavior.md#owner-approved-constraints) · [Connection settings](../user-guide.md#customize-the-connection)

- 2026-12-13 — The owner approved a small Python script, `tests/viewer_server.py`, as the local server for the Google Photos browser tests. [Qt Quick validation](../contribution-guide.md#qt-quick-validation)

- 2026-12-13 — Reviewed the P1-M10 plan against the queue, import, schema and Browse code. P1-M7's queue needs job kinds, separate Problems per kind and kind-aware storage, which departs from its note that the queue stays unchanged. Defined item matching, the outcome table, link rules, schema version 5 and paging in Google Photos order, and corrected account confirmation, which a job's own page load would have expired. Recorded live viewer access as a deferred owner decision. [Overview](milestone-10-update-library-overview.md) · [Architecture](milestone-10-update-library-architecture.md)

- 2026-12-13 — The owner approved Qt WebEngine for the embedded Google Photos browser. Use the installed Homebrew 6.11.2 build, linked dynamically through its Quick module. [Owner decision](../product-behavior.md#owner-approved-constraints)

- 2026-12-13 — Reviewed the P1-M9 plan against the main window code and the installed Qt WebEngine. Separated page and route changes, specified the navigation policy, viewer states, profile lock and startup override checks, and moved live qualification ahead of the page script. Moved account confirmation to the P1-M10 setup screen and removed packaged startup, because the repository has no bundle target. [Overview](milestone-09-google-photos-browser-overview.md) · [Architecture](milestone-09-google-photos-browser-architecture.md)

- 2026-12-13 — The owner exempted long-running live tests until P1-M64. Short live checks of changed behavior still apply. [Test scope](../contribution-guide.md#test-scope-by-milestone)

- 2026-12-13 — Completed P1-M8 after live macOS Browse verification during a multi-batch import. Fixed a native picker crash during navigation and kept Command–A from switching the focused account filter. [Acceptance evidence](milestone-08-browse-by-capture-time-overview.md#acceptance-evidence)

- 2026-12-13 — Started P1-M8. Clarified how to resume a pending v3 upgrade, retain partial capture dates, and reconcile Browse reads with concurrent commits. [Architecture](milestone-08-browse-by-capture-time-architecture.md)

- 2026-12-13 — Refined the P1-M9 through P1-M11 implementation handoffs and planned Settings, recoverable AI tasks, and Analyze. Recorded the existing photo-description contracts and acceptance checks under P1-M14, pending the owner's JPEG compatibility decision. [Milestones](phase-1.md#p1-m9--google-photos-browser)

- 2026-12-13 — Reviewed P1-M8 against the Takeout and queue implementations. Specified indexed paging for undated rows, a backed-up schema upgrade, refresh during imports, private thumbnail reads, and selection across pages. Expanded the acceptance checklist. [Overview](milestone-08-browse-by-capture-time-overview.md) · [Architecture](milestone-08-browse-by-capture-time-architecture.md)

- 2026-12-13 — The owner exempted accessibility tests until P1-M64 and asked to skip disposable Neo4j tests in milestones unrelated to them. Moved the accessible name checks and the private export import to P1-M64, and removed a synthetic search test that the search controller test already covers. [Test scope](../contribution-guide.md#test-scope-by-milestone) · [Deferred tests](phase-1.md#p1-m64--version-100-acceptance)

- 2026-12-13 — Completed P1-M7. Verified the queue, import controls, recovery and library upgrades in the running app on the target Mac, and fixed five defects found there, including a resumed job that could be left Running with no work in progress. [Acceptance evidence](milestone-07-job-queue-and-import-controls-overview.md#acceptance-evidence)

- 2026-12-12 — Implemented the P1-M7 queue, schema version 3, import controls and library upgrade screen. Automated and disposable Neo4j checks passed. The milestone stays Active until the live checks on the target Mac are done. [Evidence](milestone-07-job-queue-and-import-controls-overview.md#acceptance-evidence)

- 2026-12-12 — The owner asked to keep queue management out of UI code. The P1-M7 queue now lives in the core behind storage and runner ports, and the Qt controller and QML only send commands and show snapshots. [Layers](milestone-07-job-queue-and-import-controls-architecture.md#layers)

- 2026-12-12 — The owner approved linking AppKit for the single **Choose Export…** picker, and letting a newer finished import for an account clear the older import's problems without a Dismiss action. [P1-M7 prerequisites](milestone-07-job-queue-and-import-controls-overview.md#implementation-prerequisites)

- 2026-12-12 — Reviewed the P1-M7 plan against the P1-M6 implementation. Added the library upgrade screen and schema version 3, saved export selections, write fencing, cancellation, single queue ownership, an outcome table and rules for Problems. Job state is no longer written on quit, because reopening handles a quit and a crash the same way. [Overview](milestone-07-job-queue-and-import-controls-overview.md) · [Architecture](milestone-07-job-queue-and-import-controls-architecture.md)

- 2026-12-12 — Completed P1-M6. Verified imports from folders, ZIP and TGZ, recovery, and the library upgrade with disposable Neo4j instances, then imported the owner's extracted export on the target Mac. [Acceptance evidence](milestone-06-takeout-ingestion-overview.md#acceptance-evidence)

- 2026-12-12 — The owner chose to leave Trash and Locked Folder items out of Takeout imports and to report each skipped folder. [Import and timeline order](../product-behavior.md#import-and-timeline-order)

- 2026-12-12 — Planned P1-M7 through P1-M11. Specified durable Import queue recovery, capture-time paging, embedded viewer qualification, incremental reconciliation and local removal. Recorded live viewer access as an open P1-M10 acceptance dependency. [Milestones](phase-1.md#milestones)

- 2026-12-12 — Completed P1-M5 after verifying the macOS appearance matrix, keyboard focus, accessible divider values, and Problems count. [Acceptance evidence](milestone-05-main-window-shell-overview.md#acceptance-evidence)

- 2026-12-12 — The owner confirmed that VoiceOver support and verification are out of scope project-wide. Updated the GUI specification and milestone acceptance plans. [Project constraints](../product-behavior.md#owner-approved-constraints)

- 2026-12-12 — Qualified the owner-selected extracted Takeout layout and sidecar mapping through a read-only inventory. Added the Korean Google Photos root and retained the same export for target-Mac import acceptance. [Sample qualification](milestone-06-takeout-ingestion-architecture.md#extracted-sample-qualification)

- 2026-12-12 — Reviewed the P1-M6 plan against P1-M4 and the later job and browsing contracts. Specified settings compatibility, source verification, ranked sidecar matching, session replay, and receipt-based recovery. Expanded the acceptance cases for the disposable library. [Overview](milestone-06-takeout-ingestion-overview.md) · [Architecture](milestone-06-takeout-ingestion-architecture.md)

- 2026-12-12 — Matched the P1-M5 shell styling to the archived HTML prototype, including its toolbar, symbols, navigation, and bottom pane. Reused sample photos in the standalone synthetic search preview. [Prototype](../archive/prototypes/README.md) · [P1-M5](milestone-05-main-window-shell-overview.md)

- 2026-12-12 — Implemented the P1-M5 shell, native commands, Settings, and library status and recovery panels. Automated validation passed. The milestone remains Active while remaining target Mac acceptance checks are open. [Evidence](milestone-05-main-window-shell-overview.md#acceptance-evidence)

- 2026-12-12 — Refined P1-M6 after review. Specified source verification during reads, deterministic matching and replay, schema upgrade recovery, and thumbnail publication. Added acceptance cases for interrupted imports, stale commits and exports with no usable media. [Overview](milestone-06-takeout-ingestion-overview.md) · [Architecture](milestone-06-takeout-ingestion-architecture.md)

- 2026-12-12 — Planned P1-M6. The owner chose ZIP, TGZ and extracted Takeout exports, thumbnails for photos and videos, same-account reuse only for an unambiguous match with compatible observations, and a private export check on the target Mac. The owner approved ZIP, TAR, gzip and SHA-256 dependencies subject to license and version review, plus macOS Image I/O and AVFoundation. [Overview](milestone-06-takeout-ingestion-overview.md) · [Architecture](milestone-06-takeout-ingestion-architecture.md)
- 2026-12-12 — Planned P1-M5 around the shared macOS window shell, existing library recovery, and the bottom pane that later job milestones will populate. Added a Search navigation action and defined command availability, passive recovery and bottom pane acceptance checks. [Overview](milestone-05-main-window-shell-overview.md) · [Architecture](milestone-05-main-window-shell-architecture.md)
- 2026-12-12 — Completed P1-M4. Verified listener identity, pinned HTTPS, Keychain reopen, and initialization recovery on the target Mac with disposable Neo4j instances. [Completion evidence](milestone-04-local-library-connection-overview.md#acceptance-evidence)
- 2026-12-12 — The owner approved `serde_json`, libcurl, and the macOS Security and libproc interfaces for P1-M4. The desktop uses the verified TCP socket for the Query API and opens the synthetic search scaffold with `--search-preview`. [P1-M4 architecture](milestone-04-local-library-connection-architecture.md)

- 2026-12-12 — The owner authorized completing P1-M3 with the proposed CXX-Qt and `cxx` dependencies. The scaffold passed workspace, Qt delivery, and macOS GUI verification. [P1-M3 completion evidence](milestone-03-scaffolding-overview.md#completion-checklist)
- 2026-12-12 — Clarified where Takeout ingestion, queue recovery, call accounting, and media descriptions are delivered. Moved Review to P1-M25, scheduled automatic follow-up jobs as P1-M26, and moved Scale and Recovery to P1-M27 so it covers both features before v1.0.0 acceptance. [Milestones](phase-1.md#milestones)
- 2026-12-12 — The owner added a separate call limit for the follow-up job in setup, so a large unattended run can finish. [Starting the next step automatically](../product-behavior.md#starting-the-next-step-automatically)
- 2026-12-12 — The owner chose to keep review fixes when items are analyzed again, to offer an optional follow-up step that is off by default, to make the call limit a default that each job can change, and to rename the transfer screen to **Confirm moves and copies**. [AI processing](../product-behavior.md#ai-processing) · [Starting the next step automatically](../product-behavior.md#starting-the-next-step-automatically)
- 2026-12-12 — The owner chose to put resumed jobs at the front of the queue, to defer naming people and to use American English throughout. [Jobs and the job queue](../product-behavior.md#jobs-and-the-job-queue) · [AI processing](../product-behavior.md#ai-processing)
- 2026-12-12 — The owner added **Review** to the navigation sidebar. A review checks a set of photos and videos, chosen by filter or by hand, against the images and saved evidence. The AI agent corrects, removes, adds and merges triples automatically, shows progress and lists each change with undo. Review was originally scheduled as P1-M26. [Review](../product-behavior.md#review) · [Current milestone](phase-1.md#p1-m25--review)
- 2026-12-12 — The design for Review runs it as a job in the existing queue, gives it its own AI backend setting, leaves titles and descriptions unchanged, makes no new web searches and never merges people. [Review and repair](../software-architecture.md#review-and-repair)
- 2026-12-12 — The owner confirmed that P1-M3 will create multiple Rust crates. The scaffold uses one desktop package and one independently buildable core library in the same Cargo workspace. [Workspace plan](milestone-03-scaffolding-architecture.md#build-and-startup)
- 2026-12-12 — The owner introduced jobs and a single job queue that runs one import, update or analyze job at a time. The owner can start, stop, resume and cancel a job. Cancel keeps saved results. [Jobs and the job queue](../product-behavior.md#jobs-and-the-job-queue)
- 2026-12-12 — The design for the job queue made Stop resumable in place of Pause, left all jobs stopped after the app closes, gave each job its own call limit, replaced the Progress tab with **Jobs** and named the units inside a job tasks. This ends the earlier rule that analysis continues after Stop. [Job queue design](../software-architecture.md#job-queue) · [Job controls](../ux-gui.md#job-controls)
- 2026-12-12 — The owner added **Analyze** to the navigation sidebar as a separate step that the owner starts. Import and Update library now produce only an AI title and description for each item, and Analyze builds connected triples for waiting items or all items. This supersedes triple extraction during import. [AI processing](../product-behavior.md#ai-processing) · [Analyzing the library](../ux-gui.md#analyzing-the-library)
- 2026-12-12 — The owner asked for milestone themes from P1-M4 onward. Added P1-M4 through P1-M25 and the final acceptance milestone as P1-M64, leaving P1-M26 through P1-M63 unassigned, and extended the phase goal and exit criteria to cover the v1.0.0 capabilities. [Milestones](phase-1.md#milestones)
- 2026-12-12 — The owner required AI-generated descriptions and scripts for photos and videos to be stored in the local database. [Generated media text](../software-architecture.md#generated-media-text)
- 2026-12-12 — The owner chose direct selection of media nodes in Graph and bitmap links between Graph and Browse for the same item. Import uses a Google account text field and the system file picker for one export. [GUI specification](../ux-gui.md#search-browse-and-graph) · [Import controls](../ux-gui.md#importing-and-updating-the-library)
- 2026-12-12 — The owner specified that import analysis must generate an AI description for each photo or video and use it to extract multiple supported graph triples for that item. [AI processing](../product-behavior.md#ai-processing) · [Acceptance cases](milestone-02-software-overview.md#import-enrichment-acceptance-cases)
- 2026-12-12 — The owner placed [Search photo actions](../ux-gui.md#search-browse-and-graph) above the image and details on the right. The [shortcut table](../ux-settings-information-architecture.md#keyboard-shortcuts-layout) now has an Add column beside Reset and a remove button on each shortcut line.
- 2026-12-12 — The owner added **Keyboard Shortcuts** to Settings, with a compact table for editing current shortcuts and resetting each action to its factory defaults. [App actions](../ux-actions.md) · [Keyboard Shortcuts](../ux-gui.md#keyboard-shortcuts)
- 2026-12-12 — The owner chose a left sidebar with bitmap category icons for Settings and optional cards for related controls in the settings pane. [Settings information architecture](../ux-settings-information-architecture.md)
- 2026-12-12 — Added a full-width bottom pane with **Activity**, **Progress**, and **Problems** tabs. The activity log moved into the **Activity** tab. [Bottom pane](../ux-gui.md#bottom-pane)
- 2026-12-12 — The owner chose a dark-only interface. The macOS UX review added labeled sidebar navigation, keyboard and VoiceOver behavior, and an expandable activity log. [GUI specification](../ux-gui.md)
- 2026-12-12 — The terminology review named the incremental update destination **Update library**, named the toolbar action **Open Google Photos** and standardized component names and UI labels. [UX terms](../ux-terms.md)
- 2026-12-12 — The owner made **Import** specific to Takeout and added a destination for incremental Google Photos updates. A bitmap button in the shared toolbar opens the embedded Google Photos browser. [Main window layout](../ux-information-architecture.md#main-window-layout) · [Importing and updating the library](../ux-gui.md#importing-and-updating-the-library)
- 2026-12-12 — The owner chose **Ask** as a mode within **Search**, added graph and import destinations, and put the **Settings** gear at the bottom of the navigation sidebar. **Browse** places the timeline in the list pane and the selected item in the content pane. The activity log shows import and analysis messages, and the import destination provides live progress and controls. [GUI specification](../ux-gui.md)
- 2026-12-12 — The owner specified a navigation sidebar and optional list pane to the left of the content pane, an optional input field above the content, a full-width activity log and a minimum size of 1500 × 900 for the main and settings windows. [Main window layout](../ux-information-architecture.md#main-window-layout)
- 2026-12-12 — The owner deferred setting a pull request policy until the first pull request. [Contribution guide](../contribution-guide.md#pull-requests)
- 2026-12-12 — The owner deferred UX design. P1-M3 calls for a minimal QML view to verify the search flow with synthetic data. [Scaffold plan](milestone-02-software-overview.md#delivery-order)
- 2026-12-12 — After the security review, the owner limited answer regeneration to one retry, allowed the extraction agent to use nearby photos in web searches and made backend modes with file or command access selectable in Settings. [AI processing](../product-behavior.md#ai-processing) · [Settings](../ux-gui.md#settings)
- 2026-12-12 — A security review added trust boundaries to the architecture. It limits what agents can read and send, protects the library from other local accounts, and checks who owns the Neo4j listener before sending its password. [Trust boundaries](../software-architecture.md#trust-boundaries) · [Review checklist](milestone-02-software-overview.md#security-review-revision)
- 2026-12-12 — The owner decided that analysis continues after Stop, removed items stay removed until the removal is undone, and historical records are hidden by default. [Import and timeline order](../product-behavior.md#import-and-timeline-order) · [Bulk movement](../product-behavior.md#bulk-movement-between-accounts)
- 2026-12-12 — An architecture review matched the storage design to the installed Neo4j Community Edition, kept paging stable during imports, allowed timeline reordering across runs, defined accounting for paid question calls and let analysis finish after Stop. [Review checklist](milestone-02-software-overview.md#architecture-review-revision)
- 2026-12-12 — The owner identified multiple Google accounts as important source metadata. The design scopes Takeout imports, viewer updates and Google Photos order to each account and supports combined chronological browsing. [Source accounts](../software-architecture.md#source-accounts)
- 2026-12-12 — The owner chose Google Takeout for the initial import and the web viewer for incremental updates. The library supports both capture date and time and verified Google Photos order. [Import and timeline order](../product-behavior.md#import-and-timeline-order)
- 2026-12-12 — Revised P1-M2 around inward dependencies, focused Rust use cases and typed adapter contracts. Specified the first search path and boundary checks for the P1-M3 scaffold. [Software architecture](../software-architecture.md#runtime-boundaries) · [Delivery order](milestone-02-software-overview.md#delivery-order)
- 2026-12-12 — P1-M2 produced the [software architecture](../software-architecture.md) and [design walkthroughs](milestone-02-software-architecture.md#design-walkthroughs). P1-M3 remains planned. No dependencies or services were installed.
- 2026-12-12 — The owner chose a [shared per-import allowance](../product-behavior.md#ai-processing) for paid AI calls and all web searches. Separate questions fall outside it. Text and visual search providers are configurable and will be selected later.
- 2026-12-12 — The owner chose to [analyze opening video frames](../software-architecture.md#video-evidence) and deferred the number of frames to implementation.
- 2026-12-12 — The owner chose a separately installed local Neo4j service with integrated vector search after the [storage comparison](milestone-02-software-architecture.md#storage-comparison). Keep exact scoring as a reference for recall.
- 2026-12-12 — Completed P1-M1 after researching [mixed-media order and paid usage recovery](milestone-01-research-overview.md#closeout-evidence). Archived the follow-up findings and recorded the remaining architecture and implementation checks.
- 2026-12-12 — [Follow-up evidence](milestone-01-research-overview.md#follow-up-research-after-the-owner-interview) covers offline viewer behavior, scale, backend capabilities, paid usage, corrections and cited answers. P1-M1 remains active. P1-M2 has not started.
- 2026-12-12 — The owner reopened P1-M1 after the interview. [R8–R12](milestone-01-research-overview.md#follow-up-research-after-the-owner-interview) investigate the selected workflow. The first seven findings remain archived as historical evidence.
- 2026-12-12 — The owner chose [selective web research](../product-behavior.md#ai-processing) with reuse for repeated subjects, a [configurable usage limit](../ux-gui.md#settings) and separate display of findings that conflict with owner corrections.
- 2026-12-12 — The owner selected Qt Quick and QML through CXX-Qt, set the [collection size target](../product-behavior.md) and allowed automatic visual search with crops or whole images. P1-M2 will evaluate and recommend a graph database.
- 2026-12-12 — The owner chose [automatic graph updates and web research](../product-behavior.md#ai-processing) and [per-task AI settings](../ux-gui.md#settings) with one button to use the same backend for all tasks. Revisit the [Qwen JPEG compatibility issue](../archive/research/p1-m1/local-ai-and-qt.md#local-compatibility-result) with the owner at implementation time.
- 2026-12-12 — The owner chose the signed-in `bu` viewer, a resumable import from the open photo and [main timeline order](../product-behavior.md#import-and-timeline-order). Changes to the sequence preserve skipped photos. The owner also specified [local retention](../product-behavior.md#local-data), configurable AI, interactive graph exploration and questions with supporting photos.
- 2026-12-12 — P1-M1 concluded with [seven research findings](milestone-01-research-overview.md). The Google Photos access limits and local model mismatch remain inputs to P1-M2. No architecture or dependency was selected.
- 2026-12-12 — The owner opened P1-M1 to investigate Google Photos access, descriptions, similarity, themes, time, location and agent-generated triples in a graph database. Use the current Mac, `bu`, `alt-ai` and the linked CXX-Qt study as references.
- 2026-12-12 — The owner set the order to Research, Software Architecture and Scaffolding, with a [validation exemption](../development-process.md#definition-of-done) for the first two milestones.
