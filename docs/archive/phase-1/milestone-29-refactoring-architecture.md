# P1-M29 — Refactoring Architecture

Status: Done

Bring the Import, Update library and Browse paths from completed P1-M10 into line with the [runtime boundaries](../../software-architecture.md#runtime-boundaries). Verify each extraction against an existing use case and hand off the shared write and test boundaries to P1-M11 for removal and Allow reimport.

## Baseline and refactoring candidates

The plan review used `5516579`, which includes the P1-M10 closeout at `7dde358`, existing schema 7 removal code, and newer Browse regression coverage. Record the actual starting revision when implementation begins and recheck prior failures and skips on that revision. [P1-M10 closeout](milestone-10-update-library-overview.md#december-16-owner-run) · [P1-M11 baseline findings](milestone-11-removal-and-reimport-execution-plan.md#scope-and-review-findings) · [Prior validation evidence](milestone-11-removal-and-reimport-overview.md#acceptance-evidence-so-far)

| Boundary | Current pressure | Planned change |
|---|---|---|
| Library writes | [Update storage](../../../crates/library/src/updates.rs) uses Import's revision and thumbnail helpers. [Import storage](../../../crates/library/src/imports.rs) and Update storage both read suppression markers and the suppression revision through [Removal](../../../crates/library/src/removal.rs). [Job storage](../../../crates/library/src/jobs.rs) uses Import's receipt decoder during job settlement. | Give library-wide revision and shared asset mechanics a neutral owner in `local_library`. Keep receipt decoding and atomic commits with their operation. Make the Import dependency explicit where job settlement needs its receipt. Preserve the atomic visible and suppression revision bump for Remove and Allow reimport. |
| Library opening and recovery | The queue, Browse removal worker, and fixtures all call `Connection::open_for_import`. [Writable](../../../crates/library/src/writable.rs) owns attachment and file mechanics. Schema definitions and upgrade queries live alongside transport in [Neo4j](../../../crates/library/src/neo4j.rs). | Name writable access for the library and preserve its binding checks. Keep schema and upgrade moves conditional on a concrete caller. Keep backups, private staging, reference checks and orphan recovery discoverable at their owning boundary. |
| Queue and runners | The [desktop worker](../../../src/job_worker.rs) opens `JobQueue` with `ImportRunner` and calls `update::run_foreground` directly. [Job storage](../../../crates/library/src/jobs.rs) still decodes both record kinds and contains session migration and foreground lifecycle methods. The [legacy queue dispatcher](../../../src/library_update.rs) is test-only. | Preserve both production entry points. Separate foreground session lifecycle and source wiring from queue scheduling where they share worker or adapter code. Retain legacy fixture coverage through the compatibility boundary. Use the existing [core queue ports](../../../crates/domain/src/jobs/queue.rs) to test runner reuse. |
| Browse and request delivery | [Browse storage](../../../crates/library/src/browse.rs) combines reads, revision checks and order-specific paging. [Browse](../../../src/browse_controller.rs) and the [job bridge](../../../src/job_controller.rs) manage asynchronous selections and reports. | Keep queries and cursor validation near the read adapter. Separate request acceptance, view snapshots and action forwarding where responsibilities already diverge. Preserve stable selection and order-specific cursors. Share request guards only when identity and invalidation rules match. |
| GUI composition | [MainWindow](../../../qml/MainWindow.qml) routes global actions, parses Import state and connects setup, history and reports. [SettingsWindow](../../../qml/SettingsWindow.qml) already supplies category navigation. | Give the shell destination placement, global action routing and window focus. Give each destination its setup, detail and report state. Let the bottom pane render common job summaries. Reuse existing controls and palette roles across windows, adding a shared component only when two screens use the same interaction. |

## Abstraction boundaries

Keep pure decisions in concrete core types and functions. Reuse existing ports for external capabilities. For each proposed extraction, identify the caller, the invariant it needs, and a test at the boundary. Extract shared code when the callers need the same invariant. Keep dispatch explicit and use feature-specific commands and results.

| Abstraction | Contract to verify |
|---|---|
| Writable library and transaction helpers | Writable open checks database and library identity. The locked adapter operation checks ownership and command preconditions, and uses shared revision and asset helpers. Each operation owns its writes, receipt interpretation and recovery. Checkpoint and graph changes commit in the same transaction. |
| Queued lifecycle and foreground session | The existing queue owns claims, generation and transitions. A runner owns setup, typed progress and checkpoints. The foreground update owns its browser session, viewer verification and step receipts. The desktop wires both directly to their dependencies and exposes the actions each supports. |
| Presentation and request state | Rust publishes bounded snapshots and accepts typed actions. Shared summary fields and action availability feed the bottom pane. The owning destination handles its details and reports. Extract a request guard only where request identity, target lifetime and stale-reply handling match. |

## Library writes and future graph edits

Keep identities and pure decisions in core feature modules. Application operations ask for a typed read or an atomic write. The Neo4j adapter owns fixed parameterized Cypher, the library lock, row decoding and commit recovery. The desktop owns concrete wiring. Introduce a new port when an existing use case needs an external capability. Keep each complete transaction with one adapter operation so its caller cannot publish part of a change.

- Make transaction preconditions explicit. Keep the library's visible revision, suppression revision, and work generation or checkpoint distinct. Removal validates the visible revision bound to the confirmation. Import, viewer steps, and repair apply their existing suppression revision and claim checks. Preserve the ability of future operations to check individual media, evidence, or claim revisions.
- Preserve each operation's receipt identity, binding, and replay order. A matching receipt can settle a command whose original generation or cursor has already advanced. Reacquire the write lock and check the receipt after an uncertain commit before retrying or deleting assets. Publish any revision change, graph updates, checkpoint and receipt together. Invalidate affected views after commit.
- Prepare or decode media outside the graph lock. Preserve the existing acquisition order: queue ownership, then foreground playback, then the library file lock, then the library node in the graph. The job worker holds queue ownership while a library is open. A foreground run and `Jobs::recover_updates` hold playback. Asset publication and cleanup, batch and step commits, job settlement and session recovery take the file lock before the library node. An operation may skip an earlier lock it does not need but never takes one out of order. Publish private thumbnail files before committing their references. For cleanup, verify surviving references under the graph lock while holding the file lock, settle the write, and keep the file lock through unlink. Reopen recovery reconciles orphaned files and schedules repair for missing assets. Keep repair's source, target and revision checks before publication.
- Use distinct operations for source reconciliation, removal, Allow reimport, and future owner edits, AI publication and Review changes. Build on the [claim, evidence and revision rules](../../software-architecture.md#records-and-invariants). Keep the stable claim slot separate from its versions, with author and evidence tied to each version. A change to one slot leaves other slots independently editable. Conflicting AI output can be retained alongside the effective owner value.
- For a future multi-edit action, define its scope up front. One coherent item change commits with its evidence and affected state. Whole-review undo traverses recorded edits in reverse commit order in bounded replayable transactions. Check each target's current revision and report superseded changes as skipped. Follow the existing [Review and undo contract](../../software-architecture.md#review-and-repair).

Verify the shared writer through the existing entry points. Use the real adapter to check committed rows, receipts, revision changes and asset paths after interruption and reopen.

| Operation | Regression evidence |
|---|---|
| Import batch | Interruption before commit leaves no committed progress or receipt. A lost reply after commit settles the same batch and advances the cursor and counts once. A stale claim or cursor cannot publish a new batch. |
| Foreground update step | A lost reply settles by the existing step receipt. Media, links, counts and the checkpoint advance once. A stale generation or mismatched predecessor cannot commit a new step. The browser advances only after settlement. |
| Thumbnail recovery and repair | Recover an asset left without a committed reference, retain a thumbnail with a surviving reference, and repair a missing or damaged thumbnail. Exercise the existing stale-work guards when repair shares a changed boundary. |
| Schema 7 removal and Allow reimport | Run affected existing fixtures to preserve receipt replay, scoped suppression, revision changes, order gaps, reference checks and cleanup. Record baseline limitations and carry the remaining suppression and race acceptance to P1-M11. [P1-M11 execution plan](milestone-11-removal-and-reimport-execution-plan.md) |

Use the following scenarios to review how the boundary will support later operations.

| Extension case | Expected behavior |
|---|---|
| Edit the same claim twice, then replay the first edit | Replay returns its receipt. The second edit remains effective, with both versions traceable to their inputs. |
| Edit two distinct slots, then publish an analysis based on an older revision | Apply each edit against its own preconditions. Stale analysis cannot overwrite the edits. A current conflicting finding follows the existing owner precedence rules. |
| Review merges two entities, then a newer edit moves one of their claims | Undo checks the affected revisions and restores eligible changes only. Preserve newer edits and links made after the merge under the Review rules. |
| Correct capture time or remove an item during background work | Capture-time correction can reorder Browse without changing observed Google Photos order. Removal fences later publication and purges private content while leaving the minimum data needed to settle a call. |

## Jobs and AI task handoff

Keep typed job kind, scope and command identity at the queue boundary. Preserve the required single account for Import and for the separate foreground update session. Document how a future all-account or selected-item job would express its scope when its milestone adds the kind. Keep generation, queue position and common control state in the lifecycle. Keep progress and resume data explicit to each runner or session. Treat export selection, viewer routing and image acquisition as feature capabilities. Use exhaustive matching for typed dispatch in the runner, persistence and presentation.

Preserve persisted codes, generations, receipts and checkpoint values. The desktop's queue open obtains writable access and queue ownership, then runs `Jobs::recover_updates` under the playback, file and library locks before dispatch. After a foreground run ends, the worker settles its pending stop through the same recovery before the next foreground start. Preserve both call sites and their ordering and the migration's in-place IDs, history, issues, eligibility, and private and visible anchors. Verify migrated updates stay out of queue dispatch, and that a queued or running legacy update requires explicit foreground Resume after reopening. Verify interrupted migration, a repeated open, and foreground restart with existing Import jobs still readable and dispatchable. [Queued-update migration contract](milestone-10-update-library-architecture.md#queued-update-migration)

Expose one bounded work summary for shared presentation, with details and report requests owned by the job or session. Route actions using the job or session ID and its current action context. Rust decides which actions are allowed and rejects callbacks from an old library, run, or request using the identity checks at that boundary. The core queue's scripted runner and in-memory store in its [tests](../../../crates/domain/src/jobs/tests.rs) already verify start, stop, resume, finish and problem reporting, and `import_and_update_share_queue_but_keep_separate_history_and_problems` runs a second kind through the same queue. Record these as baseline queue-reuse evidence and add a case only for a gap found in the baseline. The core still defines `Kind::Update` and `Payload::Update` for queued updates, although production updates run as foreground sessions and migration keeps them out of dispatch. Record in the baseline whether those variants remain only for legacy decoding and the test dispatcher. If the queued Update payload is later retired, replace the shared-queue test with a test-only kind so queue reuse stays covered. Use production fixtures to verify the Import and foreground Update payloads, storage and dispatch. Record where a future queued kind would add typed input, persistence and presentation.

| Concern | Owner and extension test |
|---|---|
| Task category and profile resolution | [P1-M12](milestone-12-settings-and-ai-backends-architecture.md#task-assignments) owns stable task IDs, capability requirements and resolved profile identity. Adding a category adds a descriptor and its validation. Settings reads that catalog. Saved assignments retain their identities when aliases change, and queued work reports unavailable profiles without silently substituting another backend. |
| Task lifecycle and call attempts | [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md#task-and-attempt-state) owns leasing, retry, checkpoints and call settlement. A job can schedule several task categories per item or one task per item. A question can use the dispatch boundary under its own request ID without drawing from a job. |
| Task inputs, outputs and publication | Describe uses verified media inputs and produces versioned text. Analyze uses a description revision and bounded evidence to publish claims. Review proposes evidence-backed changes against claim and entity revisions. Each use case owns typed output validation and its publication operation. A provider adapter translates protocol messages. It supplies no database commands. |
| Late replies | Settle against the original attempt. Publication separately checks the current lease, generation and input revisions. A stopped job may reuse an eligible saved result after revalidation, while cancellation or removal discards the result content. |

Trace photo title and graph extraction as contrasting task categories. Check that Import and Update library can both supply Describe inputs, that Analyze can freeze a work set at first run, and that a later Review job can reuse the lifecycle with its own inputs. Record where each addition changes domain code, adapter code and QML. Leave concrete task storage, providers, and new job kinds to the linked feature milestones.

## Extension walkthroughs

These walkthroughs check the boundaries above against later operations. They add no code.

### Successive graph edits

Each future edit follows the shape of the existing Remove command. One adapter operation locks the library node, checks a receipt keyed by command ID and binding before any precondition, then checks its own revision, writes, saves the receipt and bumps the visible revision. Graph-only edits touch no assets and need no file lock, like Allow reimport.

| Case | Identity | Revision checked | Provenance | Transaction |
|---|---|---|---|---|
| Two edits to one claim, replay the first | Command ID and a binding over library, slot and expected version | The slot's current version. The replay matches its receipt first and returns the original version. | Each version links to its predecessor and to the owner edit as evidence | One per edit |
| Edits to two slots, then stale analysis | One command per slot | Each slot's own version. Analysis checks its description ID and slot ownership. | An owner-held slot turns the analysis value into a competing finding | One per edit, one per analyzed item |
| Review merge, newer edit, conditional undo | The review change record and an undo command ID | Each moved claim must still be the recorded new version | Undo is an owner decision on the slot or entity pair. Claims added after the merge stay. | Bounded batches in reverse commit order, each with a receipt |
| Capture-time correction or removal during background work | Media ID | Correction bumps the visible revision. Removal bumps both revisions. | Observed Google Photos order and `NEXT` edges stay unchanged | One per command |

Per-slot versions are new. Today's preconditions are library-wide: the visible revision for removal and the suppression revision for Import and Update. A per-slot check fits the same place in the adapter operation, after the lock and receipt lookup. Capture-time correction can reuse `updates::refresh_capture` and `updates::positions`, which already recompute Browse order for Import, Update and removal.

The existing analogues run in the baseline fixtures. Import replays a lost batch reply and rejects a stale claim or cursor. Update replays a lost step reply and rejects a stale generation. Removal replays by receipt and rejects a stale visible revision.

### AI task categories

Photo title generation and graph extraction take different inputs and produce different results. A question shows a third path outside the job queue.

| Concern | Title generation | Graph extraction | Question |
|---|---|---|---|
| Settings | P1-M12 resolves the title category to a qualified profile, frozen at job setup | Same, for the extraction category | Profile frozen at submission |
| Work | A P1-M13 task per item, leased to the running generation, input: verified image digest and source revision | A P1-M13 task per item, input: description ID and bounded nearby evidence, work set frozen at first run | No job and no task, only a request ID |
| Dispatch | P1-M13 reserves one unit against an attempt ID | Same, plus one unit per search | Attempt under the request ID with no reservation |
| Publication | A generated-text writer operation checks the lease, media revision and receipt | A per-item writer operation retires earlier AI claims and records analysis state | No graph write |

- **Profile change.** Queued and running work keeps its frozen profile and reports it as unavailable. Nothing substitutes another backend.
- **Stop.** The lease is invalidated. A late reply settles its attempt. A saved result can be reused after revalidation under the new lease.
- **Media removal.** Removal invalidates the lease and purges reusable content. A late reply settles the call and recreates nothing. Import and Update already show this fence: both recheck markers and the suppression revision under the library lock.

A new job kind changes code in three places. The core `Payload` and `Kind` enums carry its typed input. [Job storage](../../../crates/library/src/jobs.rs) decodes and persists its record and checkpoint. Exhaustive matches in the [job controller](../../../src/job_controller.rs), the [desktop worker](../../../src/job_worker.rs) and the QML job text pick up its presentation. The core [queue](../../../crates/domain/src/jobs/queue.rs) owns claims, generations and transitions for every kind, and needs no change.

## Modular test suites

Assign each behavior to the smallest suite that can prove it. Keep one test per behavior under the [test scope rules](../../contribution-guide.md#test-scope-by-milestone). A deterministic transition test and a real receipt replay test cover different failure modes. Before moving or removing tests, map each existing assertion to its destination and name the retained assertion for any duplicate.

| Suite | Planned split | Setup and selection |
|---|---|---|
| Core Rust | Keep [jobs tests](../../../crates/domain/src/jobs/tests.rs) and [update tests](../../../crates/domain/src/update/tests.rs) in place. Each has about a dozen cases that test-name filters already select. Move a case only when the production module it tests moves. Keep the in-memory store and scripted viewer close to their consumers. | Use Cargo's package and module filters. Run without Qt, Neo4j, WebEngine or a network service. Use the existing test clock and synchronization hooks for dwell and races. |
| Desktop Rust and disposable Neo4j | Keep controller and adapter mapping tests independently selectable. Give receipt replay, source reconciliation, order, legacy migration, and foreground worker-close recovery focused selectors where they are currently buried in the [Takeout import](../../../crates/workflows/src/tests/import.rs) and [update storage](../../../src/library_tests/update.rs) umbrella tests. Keep the existing foreground service-restart selector. Run each existing fixture whose covered area a stage changes, using the [fixture trigger table](../../contribution-guide.md#test-data). Writable open and schema moves run `disposable_neo4j_recovers_planned_initialization` and `disposable_neo4j_upgrades_a_previous_library` with `6-populated` and `2-pending-v3`. Queue, job storage or runner changes run `disposable_neo4j_runs_the_job_queue`. Browse storage changes run `disposable_neo4j_browses_capture_time`, which is inline in [Browse storage](../../../crates/library/src/browse.rs) and moves with that code. Removal, Allow reimport or thumbnail cleanup changes run the [removal suite](../../../src/library_tests/removal.rs). P1-M11 owns the remaining suppression, removal race, and cleanup acceptance. | Reuse the disposable library setup and small seed helpers. Give each fixture run a fresh instance under the [fixture rules](../../contribution-guide.md#test-data). Run service restart, backup/upgrade and scale cases with their dedicated setup when applicable. |
| Qt Quick components and shell | Keep [Import Jobs](../../../tests/tst_ImportJobs.qml) as one file. Its function selectors already run a single case in about 255 ms, so splitting it by component would not shorten the loop. Keep a small [MainWindow](../../../tests/tst_MainWindow.qml) suite for routing, cross-destination refresh and focus restoration. P1-M11 uses the Browse component boundary to verify removal confirmation and Allow reimport. Settings and the foreground Update surfaces have no Qt Quick suite. Add a stub-controller component test where the composition pass moves their bindings out of the shell, and otherwise cover them through the synthetic capture and Peekaboo. | Run each test file directly with stub controllers. Reset fixture state between cases, create only the needed component and wait for observable changes with bounded assertions. Component and shell runs must work without the viewer fixture server. |
| Qt WebEngine and live macOS | Keep real page navigation, profile behavior and downloads in the [browser suite](../../../tests/tst_GooglePhotosBrowser.qml). Move ordinary status and control assertions to a component suite when they can use the same presentation without a live page. Keep native picker, confirmation and window verification in the short Peekaboo workflow. | Run WebEngine against the loopback server with private fixture state. Require the browser run to execute its selected cases when affected. Run short native checks for changed surfaces under the existing milestone exemptions. |

Keep helpers small and local to their suite unless multiple suites need the same setup. Give each focused case the seed data it needs and preserve the populated-library integrity, privacy, and reopen assertions currently made at the end of umbrella runs. Split independent scenarios, and retain a shared fixture where one case deliberately depends on earlier commits. Reset clocks, fault injection, callbacks and temporary state on exit, including failure. Use deterministic clocks, scripted replies and barriers for scheduling tests. Keep bounded waits for real asynchronous boundaries. Keep restart and upgrade steps together where they deliberately span the same database, and isolate that flow from other scenarios.

### Test timing and validation

Measure the narrowest current selector that proves each behavior before making a split.

| Workflow | Baseline command |
|---|---|
| Queue resume priority | `cargo test -p agr-domain --quiet a_resumed_job_goes_ahead_without_interrupting_the_running_one` |
| Job control presentation | `qmltestrunner -input tests/tst_ImportJobs.qml 'ImportJobs::test_controlsFollowTheAvailableActions'` |
| Update step receipt replay | `cargo test --quiet disposable_neo4j_updates_the_library -- --ignored` with a fresh disposable instance per run |
| Import batch receipt replay | `cargo test --quiet disposable_neo4j_imports_and_recovers -- --ignored` with a fresh disposable instance per run |

The first two selectors already run a single focused case and serve as regression comparisons. The two fixture selectors are the umbrella runs the split must shorten.

1. After the split, publish equivalent focused selectors and their setup in the [contribution guide](../../contribution-guide.md). Confirm each selector executes the intended nonzero set and the aggregate validation still discovers the moved tests. Run the affected ignored fixtures explicitly because the ordinary Rust aggregate skips them.
2. Compare median wall time across three warm-build runs on the same Mac with consistent test inputs, build profile and Qt platform. Record selectors, test counts and skips. Time rebuild and service provisioning separately and include them in the practical end-to-end feedback time. Use fresh disposable instances across database runs.
3. Show that the split removes unrelated work from umbrella runs and shortens the measured loop while retaining the relevant assertions. Use already focused selectors as regression comparisons. Record applicable aggregate timings and investigate regressions. Run the [required validation](../../contribution-guide.md#required-validation), affected disposable fixtures, and short native checks. Record blocked and exempt checks separately, and keep checklist items unchecked where evidence is missing.

## GUI polish passes

Use synthetic library content and capture the same ready, busy, empty and error states at the minimum 1500 × 900 logical pixels and at a larger supported size. Follow the dark appearance, canonical actions and macOS window behavior in the [GUI specification](../../ux-gui.md). Keep selection, dialog targets and request identity independent of presentation so layout and styling changes can be reviewed on their own.

| Pass | Work and evidence |
|---|---|
| 1. Baseline and composition in P1-M29 | Capture Browse, Import, the bottom pane, Settings and foreground Update library states. Move destination-specific bindings out of the shell where practical and check the same screen states and action paths afterward. Preserve native picker and sheet behavior and verify focus restoration after an action. |
| 2. Shared visual polish | Use shared palette and control roles for spacing, typography, dividers, selection and status. Start with the shell, Settings and the bottom pane. Compare long labels, disabled controls, and resized panes with the baseline. |
| 3. Workflow polish | Apply the shared controls to setup, progress, history, Problems and removal confirmations. Check action hierarchy, busy and stopped reasons, empty results, and selection after removal. Apply the same conventions to task assignments and call limits as P1-M12 and P1-M13 deliver them. |
| 4. Graph and evidence polish | As Graph, owner corrections and Review ship, check selection across Browse and Graph, evidence and edit history in the inspector, pending and conflict states, and results for multi-item changes and undo. Use stable item and claim IDs to drive selection and retain it after compatible refreshes. |

Capture the baseline and perform the composition pass in P1-M29. Use the later passes as focused changes when their screens are ready. Run existing Qt Quick tests and short [Peekaboo checks](../../contribution-guide.md#gui-verification-with-peekaboo) for each changed surface. Apply the [P1-M64 exemptions](../../contribution-guide.md#test-scope-by-milestone) to live accessibility, keyboard navigation and long-running checks while preserving their implementation requirements.

Cover the shell's cross-destination contracts in the focused pass. Verify that the browser returns focus to the prior surface, foreground progress leaves an open Import view in place, and an existing removal completion refreshes reports without moving the owner away from Import. Check native picker, confirmation and focus behavior with synthetic data. Use the [project-local skills](../../../AGENTS.md#required-skill-usage) for QML implementation and review, Qt Quick test changes, and native verification.

## Implementation sequence

| Stage | Work | Exit evidence |
|---|---|---|
| 1. Baseline | Trace one Import batch, one foreground step, one repair, and the existing Remove and Allow reimport paths from their normal callers. Map the library locks, durable bindings, receipt settlement and refresh events. Record the schema and job formats, assertion ownership, timing and synthetic GUI baseline. | Starting revision, current module paths and selectors, and known failures or skips. |
| 2. Writer and fixtures | Make the first affected fixture independently runnable before moving production code. Extract shared write mechanics one caller at a time. Split schema inspection or upgrade code where an existing caller needs the boundary. | Existing operations pass the applicable writer regressions, with the same receipt, revision and asset effects. Run the initialization and populated upgrade fixtures when their shared paths change, and the Browse capture-time fixture when Browse storage moves. |
| 3. Queue and foreground sessions | Separate queue scheduling from feature setup, progress, recovery and reporting. Move core assertions alongside the production changes. Review future graph and AI cases using the resulting interfaces. | Core builds and tests independently. Scripted queue tests, the job queue fixture, production Import recovery and foreground recovery pass against the applicable fixtures. Migrated records retain history and remain outside queue dispatch. |
| 4. Desktop composition | Move destination-specific state out of the shell and wire common presentation to the owning job or session summary. Move component assertions with their behavior. | Focused component and shell tests, applicable browser integration, and short native checks cover the same workflows as the baseline. |
| 5. Validation and handoff | Run the focused timing comparisons and applicable aggregate validation. Publish selectors, compatibility results, GUI evidence, and the M11 handoff. | Each checked overview item has a command or walkthrough and a result at the delivered revision. |

Treat these passes as targeted extractions within the two crates. The [project rules](../../product-behavior.md#owner-approved-constraints) govern any broader restructuring, dependency changes or changes to agreed product behavior.

## P1-M11 handoff

Add a closeout record to the M29 overview and link it from the M11 execution plan. Include the delivered revision and module paths for writable open, the queue, playback, file and graph lock order, Import and foreground commits, Remove and Allow reimport, receipt settlement, asset recovery and repair, Browse command handling, and report invalidation.

For each affected pre-M29 selector referenced by M11, including the schema initialization and `6-populated` upgrade fixtures, give its runnable successor, required fixture setup, and regression result, including a service restart or backup where applicable. Record initialized, upgraded, and reopened schema 7 coverage where the changed paths require it. Identify unresolved suppression, removal races, stale confirmation, and committed-refresh behavior for M11 by linking to its acceptance cases. [P1-M11 baseline and acceptance cases](milestone-11-removal-and-reimport-execution-plan.md#1-establish-the-post-m29-baseline)
