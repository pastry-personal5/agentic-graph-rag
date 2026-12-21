# P1-M29 — Refactoring Overview

Status: Done

[P1-M10 Update Library](milestone-10-update-library-overview.md#december-16-owner-run) is complete. Use its code and fixtures to establish clear ownership for library writes, job execution, and desktop presentation before [P1-M11 Removal and Reimport](milestone-11-removal-and-reimport-overview.md) resumes. Refactor the associated test suites so a focused change can be verified quickly while preserving coverage of persistence, recovery, and native interactions.

## Scope

- Refactor the paths exercised by Import, Update library and Browse. Separate core policy, durable operations, worker execution and QML presentation within the existing two-crate workspace.
- Extract narrow abstractions around capabilities with existing callers. Give each affected test suite a selectable entry point, small fixtures, and explicit service requirements. Preserve the [required validation](../../contribution-guide.md#required-validation) and milestone-specific integration checks.
- Preserve schema 7, the supported upgrade paths, and existing job, checkpoint, and receipt formats. Keep current product behavior, data retention, and live viewer qualification rules. Run existing schema 7 removal regressions when an affected path reaches removal, Allow reimport, or asset cleanup.
- Prove each boundary through an existing use case. Use a test-only runner to exercise queue reuse. Walk through future owner corrections, repeated analysis, Review, undo and AI task categories against the resulting interfaces.
- Establish a visual baseline and a repeatable way to polish one existing UI surface at a time. Feature screens and their specific UX remain in their delivery milestones.

The [architecture plan](milestone-29-refactoring-architecture.md) lists the code candidates, implementation sequence, and extension cases. P1-M11 owns removal, suppression and Allow reimport acceptance. P1-M12 owns backend preferences, task assignments and qualification. P1-M13 owns task leasing, attempt settlement and call limits. P1-M14 and later milestones own AI output publication, graph authoring and live provider integration.

## Completion checklist

- [x] Record the completed P1-M10 baseline, the behavior fixtures that cover it, and the module owners for the changed paths. Verify that the core builds independently and that storage, source integration and Qt depend on the core contracts.
- [x] Map existing assertions to the [modular test suites](milestone-29-refactoring-architecture.md#modular-test-suites). Run each changed suite independently and as part of its documented validation path. Verify that fixtures can run in isolation and that coverage moves with each extraction.
- [x] Record before-and-after warm timings for the representative workflows in the [test timing plan](milestone-29-refactoring-architecture.md#test-timing-and-validation). Show the savings for workflows split out of umbrella tests and report timings for already focused selectors and applicable aggregate runs.
- [x] Verify that Import and Update library use the shared library write primitives through operation-specific commits. Recover uncertain writes by receipt and verify stale work and thumbnail repair behavior. Record the write, asset recovery and fixture boundaries P1-M11 will use for removal and Allow reimport.
- [x] Recover persisted Import jobs and foreground update sessions from their checkpoints. Verify queue scheduling for Import and direct browser control for Update library, including reopened libraries with migrated update records. Cover history, item issues and late callbacks for both paths. Record the existing scripted-runner queue tests as reuse evidence, decide whether the queued Update variants remain only for legacy decoding, and document the production wiring a future kind would require. Preserve the queue, playback, file and graph lock order.
- [x] Walk through two edits to the same claim, edits to different slots, repeated analysis, Review merge and conditional undo with a newer owner correction. Record which identity, revision, provenance and transaction each uses. Exercise analogous stale and replay cases on existing Import and Update library operations.
- [x] Trace two AI task categories with different inputs and results, plus a question outside the job queue, through the P1-M12 and P1-M13 handoffs. Identify the settings, work, dispatch and publication owners and the behavior when a profile changes, work stops, or its media is removed.
- [x] Capture a synthetic baseline and verify that the main window, Settings shell and shared job surfaces can be changed independently. Record the polish passes, their target screens and state coverage. Verify existing layouts and flows after the QML refactor.
- [x] Publish the [M11 handoff](#p1-m11-handoff) with the delivered revision, module paths, runnable selectors, schema 7 regression evidence, and any open acceptance gaps.
- [x] Run applicable [required validation](../../contribution-guide.md#required-validation), including the independent core build, each disposable Neo4j fixture whose covered area changed, Qt Quick tests, lint, and short live Peekaboo checks. Record commands, results and scoped exemptions. Update the architecture and milestone status with evidence.

## Acceptance evidence so far

### Stage 1 baseline

Implementation started from `63924f8` on a Mac17,7 with rustc 1.98.0. No [deferred owner decision](../../product-behavior.md#deferred-owner-decisions) applies to M29.

- The core crate builds alone with `cargo build -p agr-domain`. Its normal dependencies are `serde_json` and `sha2`, with no Qt, CXX or Neo4j crate.
- `make check` passed with 60 desktop and 48 core tests. `make dev-build` and `qmllint -I target/cxxqt/qml_modules qml/*.qml` passed with no warnings. The video-frame extraction failure recorded during M11 planning did not recur.
- `QT_QPA_PLATFORM=offscreen qmltestrunner -input tests` passed 58 tests and skipped 17: 16 browser tests without `tests/viewer_server.py` and the P1-M64 account-name case.
- Disposable Neo4j fixtures passed at the baseline, each on a fresh instance. Warm medians across three runs were 23.99 s for `disposable_neo4j_updates_the_library` and 22.38 s for `disposable_neo4j_imports_and_recovers`. Single runs took 14.33 s for the job queue, 7.84 s for removal, 6.59 s for planned initialization and 8.90 s for Browse capture time. Provisioning a fresh instance took about 4.8 s.
- Warm medians across three runs: the queue resume-priority selector took 36 ms, the job-control presentation selector 255 ms with 7 data rows, the whole core suite 680 ms, and the 60 non-ignored desktop tests 1,970 ms.

Traced ownership at the baseline:

- **Lock order.** The job worker holds queue ownership while a library is open. `Jobs::recover_updates` and a foreground run hold the playback lock. Import batches, update steps, job settlement, removal and session recovery take the library file lock before the library node. Allow reimport touches no assets and locks only the library node. No path takes them out of order.
- **Revisions.** `imports::advance_revision` bumps the visible revision for Import, Update steps and repair. `removal::advance` bumps the visible and suppression revisions together for Remove and Allow reimport. `removal::revision` reads the suppression revision for Import and Update commits, and `removal::marked` reads scoped markers for both.
- **Writable open.** `Connection::open_for_import` is called by the job worker, the Browse removal worker and the import fixture.
- **Queued Update variants.** `Payload::Update` and `Kind::Update` describe foreground sessions in job storage, the job controller, the viewer controller and update history. Only queue dispatch of updates is legacy, through the test-only [dispatcher](../../../src/library_update.rs). The variants stay. The core [queue tests](../../../crates/domain/src/jobs/tests.rs) already run Import and Update kinds through one scripted queue and serve as reuse evidence.

### Stages 2 and 3 writer, sessions and fixtures

- [writes.rs](../../../crates/library/src/writes.rs) owns the visible and suppression revision bumps, the suppression revision read and thumbnail properties. Update and Removal no longer reach into Import for them. [sessions.rs](../../../crates/library/src/sessions.rs) holds the foreground session lifecycle apart from queue storage. `open_for_import` became `open_writable`.
- Each umbrella fixture keeps its full run and gains focused selectors for its independent scenarios. A selector calls the same scenario helper on a fresh instance, so no assertion moved or was duplicated. Of the 18 candidate scenarios, 13 pass alone. Import interruptions and receipt replay pass after the formats scenario seeds the photo they reuse. The other five build on earlier commits, as shown by their failures alone: viewer reuse during import, legacy queue dispatch and the stored-photo port expect jobs and records from the update test's earlier steps, and duplicates and thumbnail repair expect earlier imports. Those five, including legacy update migration, stay in the full tests. Update step receipt replay runs in the update test's main body, which was not split, so it still needs the full update run.
- Every fixture whose covered area changed passed on a fresh instance: both umbrellas three times each, the job queue, removal, planned initialization, Browse capture time, and foreground recovery across a Neo4j restart. Umbrella medians were 23.56 s for updates and 22.25 s for imports, unchanged from the baseline. `disposable_neo4j_upgrades_a_previous_library` passed both runs, before and after an offline dump, for `6-populated` and `2-pending-v3`.
- Timing after M29, median of three warm runs with a fresh instance each and nothing else running. Import batch receipt replay through `disposable_neo4j_import_interruptions` took 11.95 s against 22.25 s for the full Import test. `disposable_neo4j_update_reconciles_qualified_ids` took 9.86 s and `disposable_neo4j_import_identity` 9.66 s, against 23.56 s for the full update test. Provisioning adds about 4.8 s to each. Update step receipt replay still takes the full 23.56 s. The already focused selectors held steady: queue resume priority at 36 ms and job controls at 250 ms. The core suite took 572 ms against 680 ms, and the 60 desktop tests 1,970 ms as before. An incremental rebuild after touching `writes.rs` took 0.81 s. At the merged revision, `make check` passed 60 desktop and 48 core tests, `qmllint` reported no warnings, and the Qt Quick suite passed 65 with 17 skips.

### Stage 4 desktop composition

- The bottom pane now decides which job summaries need attention and formats them, and Update library setup requests its own preview through the Browse controller. The shell routes controller signals and passes controllers only.
- Qt Quick tests passed offscreen with 65 passed and 17 skipped, the same skips as the baseline. New cases cover attention levels for five job states, refusals, and the setup's own preview requests. `qmllint` stayed clean. The project QML review lint flagged only `var` properties that follow the shell's existing convention and test-only model reads.
- A live Peekaboo check on a disposable library at 1500 × 932 covered initialization, the ready state, the empty Update library setup prerequisite and the Activity entries. The app log had no QML warnings.
- **Independent surfaces.** `MainWindow.qml` no longer owns `JobText` or the attention rules. `BottomPane.qml` owns job summaries and refusals, and `UpdateSetup.qml` requests its own preview through the Browse controller. Each has its own Qt Quick cases, so either can change without editing the shell.
- **Visual baseline.** Live capture through Peekaboo was not usable: the built-in display shows only 855 points of height, and the external displays reported the window as off screen. Instead, a throwaway Qt Quick test rendered the real `MainWindow.qml` and `SettingsWindow.qml` offscreen at `63924f8` and at the delivered revision. Both runs used the unchanged `StubJobs` and `StubViewer` controllers. Job, progress and problem rows were copied from the shapes in the existing tests. It captured 23 screens: Settings, plus 11 screens at 1500 × 900 and again at 1920 × 1080. The 11 are the uninitialized library, Browse, Import, the empty Update library prerequisite, the Activity, Jobs and Problems tabs, a busy import at 33% with a queued job, Problems listing a failed job, and Activity after five job events and a busy refusal. The last is the logic M29 moved into the bottom pane. The eleventh is Update library setup for an imported account with an open photo, through the preview path M29 moved into the setup. Twenty-two captures are byte-identical across the revisions. The one that differs, the 1920 × 1080 Activity events, differs only in the minute digit of the row times, because the runs were a minute apart. Neither run logged a QML warning other than the minimal Browse stub lacking a removal signal. Polish passes, their target screens and state coverage are in the [GUI polish passes](milestone-29-refactoring-architecture.md#gui-polish-passes) table.

## P1-M11 handoff

Delivered on branch `p1-m29-refactoring`. The code is complete at `357cfaf`; later commits add evidence only. Product behavior, schema 7 and the job, checkpoint and receipt formats are unchanged.

| Boundary | Module path |
|---|---|
| Writable open | `Connection::open_writable` in [writable.rs](../../../crates/library/src/writable.rs), formerly `open_for_import`. Called by the job worker, the Browse removal worker and the import fixture. |
| Lock order | Queue, playback, file, then the library node. `lock_queue`, `lock_playback` and `lock_files` live in [writable.rs](../../../crates/library/src/writable.rs). The graph lock is `Store::lock` in [neo4j.rs](../../../crates/library/src/neo4j.rs). |
| Library-wide revisions | `advance_visible`, `advance_suppression` and `suppression` in [writes.rs](../../../crates/library/src/writes.rs), shared by Import, Update, repair, Remove and Allow reimport |
| Thumbnail properties | `writes::thumbnail_properties`. File publication, unlink, orphan and staging recovery stay in [writable.rs](../../../crates/library/src/writable.rs). |
| Import commit and receipt | `commit_batch`, `batch_receipt` and `receipt` in [imports.rs](../../../crates/library/src/imports.rs). Job settlement imports `imports::receipt` explicitly. |
| Foreground step commit and receipt | `UpdateStore::commit` and `receipt` in [updates.rs](../../../crates/library/src/updates.rs) |
| Foreground session lifecycle | `Jobs::recover_updates`, `begin_update` and `interrupt_update` in [sessions.rs](../../../crates/library/src/sessions.rs), separate from queue storage in [jobs.rs](../../../crates/library/src/jobs.rs) |
| Remove and Allow reimport | `RemovalStore` for `Writable` in [removal.rs](../../../crates/library/src/removal.rs). Scoped markers stay there as `removal::marked`. |
| Repair | `recover`, `repairable` and `repair_thumbnail` in [imports.rs](../../../crates/library/src/imports.rs) |
| Browse commands and report invalidation | [browse_worker.rs](../../../src/browse_worker.rs) and [browse_controller.rs](../../../src/browse_controller.rs). `MainWindow` refreshes reports on `removalCommitted`. |

Selector successors for M11. Every pre-M29 selector M11 names still runs unchanged, each on a fresh instance with the [fixture setup](../../contribution-guide.md#test-data).

| Pre-M29 selector | Successor | Result after M29 |
|---|---|---|
| `disposable_neo4j_removes_shared_items` | Unchanged | Passed |
| `disposable_neo4j_imports_and_recovers` | Unchanged, plus eight focused `disposable_neo4j_import_*` scenarios | Passed three times. The focused scenarios passed. |
| `disposable_neo4j_updates_the_library` | Unchanged, plus five focused `disposable_neo4j_update_*` scenarios | Passed three times. The focused scenarios passed. |
| `disposable_neo4j_recovers_foreground_update_after_restart` | Unchanged, on its own instance started with `neo4j start` | Passed, including the service restart |
| Schema initialization | `disposable_neo4j_recovers_planned_initialization` | Passed |
| `6-populated` upgrade | `disposable_neo4j_upgrades_a_previous_library` | Passed both runs with the dump, as did `2-pending-v3` |

M11 still owns these, unchanged by M29:

- Qualified Takeout alias suppression and foreground viewer suppression. [Takeout suppression](milestone-11-removal-and-reimport-execution-plan.md#3-finish-takeout-suppression) · [Viewer suppression](milestone-11-removal-and-reimport-execution-plan.md#4-finish-foreground-viewer-suppression)
- Stale confirmations, refresh after a committed removal, and Removed items. [Browse cases](milestone-11-removal-and-reimport-execution-plan.md#5-finish-browse-confirmation-refresh-and-removed-items)
- Removal races in both commit orders, reply loss and cleanup. [Fixture cases](milestone-11-removal-and-reimport-execution-plan.md#6-run-focused-fixtures-and-close-the-milestone)
