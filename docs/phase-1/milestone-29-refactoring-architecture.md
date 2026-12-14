# P1-M29 — Refactoring Architecture

Status: Planned

Bring the existing Import, Update library, Browse and removal paths into line with the [runtime boundaries](../software-architecture.md#runtime-boundaries). Verify each extraction against an existing use case and use later milestones to check that the resulting interfaces support realistic additions.

## Refactoring candidates

These candidates come from the current source and the P1-M11 design. Confirm them against the completed P1-M11 tree before moving code. Start with cross-feature dependencies and correctness risks.

| Boundary | Current pressure | Planned change |
|---|---|---|
| Library writes | [Update storage](../../src/local_library/updates.rs) uses `imports::advance_revision`. [Job storage](../../src/local_library/jobs.rs) uses the receipt decoder from Import. Removal and thumbnail repair also need durable access to shared media. | Give library-wide revision and transaction mechanics a neutral owner in `local_library`. Keep import receipt decoding with its format, and keep viewer steps, removal and Allow reimport in their respective write operations. Move genuinely shared media persistence and asset ownership to narrow modules as the existing paths justify them. |
| Library opening and recovery | [Writable](../../src/local_library/writable.rs) opens the library through `open_for_import` even for the shared queue. [Neo4j](../../src/local_library/neo4j.rs) houses transport, schema definitions and upgrade operations. | Name writable access for the library. Give schema inspection and upgrade sequencing a clear owner apart from query transport where the split can be made mechanically. Keep backups, staged files, reference checks and orphan recovery discoverable at their owning boundary. |
| Queue and runners | The [core queue](../../crates/agentic-graph-rag-core/src/jobs/queue.rs) already has store and runner ports. The [job record](../../crates/agentic-graph-rag-core/src/jobs/mod.rs) carries Import progress and an Update checkpoint. [Update dispatch](../../src/library_update.rs) borrows its store through the Import runner, and the [desktop worker](../../src/job_worker.rs) also handles source selection, reports and upgrades. | Keep one queued lifecycle for queued job kinds. Keep foreground Update library dispatch and history separate. Share presentation and persistence primitives where both paths use the same rules. |
| Browse and request delivery | [Browse storage](../../src/local_library/browse.rs) combines reads, revision checks and order-specific paging. [Browse](../../src/browse_controller.rs) and the [job bridge](../../src/job_controller.rs) manage asynchronous selections and reports. | Keep queries and cursor validation near the read adapter. Separate request acceptance, view snapshots and action forwarding where responsibilities already diverge. Preserve stable selection and order-specific cursors. Share request guards only when identity and invalidation rules match. |
| GUI composition | [MainWindow](../../qml/MainWindow.qml) routes global actions, parses Import state and connects setup, history and reports. [SettingsWindow](../../qml/SettingsWindow.qml) already supplies category navigation. | Give the shell destination placement, global action routing and window focus. Give each destination its setup, detail and report state. Let the bottom pane render common job summaries. Reuse existing controls and palette roles across windows, adding a shared component only when two screens use the same interaction. |

## Library writes and future graph edits

Keep identities and pure decisions in core feature modules. Application operations ask for a typed read or an atomic write. The Neo4j adapter owns fixed parameterized Cypher, the library lock, row decoding and commit recovery. The desktop owns concrete wiring. Introduce a new port when an existing use case needs an external capability. Keep each complete transaction with one adapter operation so its caller cannot publish part of a change.

- Make transaction preconditions explicit. Use the library identity and the affected record revisions, plus generation, checkpoint or lease when the caller owns running work. Keep the library's visible revision distinct from the revision of a media item, claim slot or evidence input. Preserve P1-M11's confirmation and suppression checks.
- Preserve each operation's receipt identity and replay semantics. Resolve an uncertain commit before retrying a write or deleting assets. Bump the visible revision and update dependent records in the same transaction. Invalidate affected views after commit and drop late work scoped to retired media. Preserve filesystem-before-graph lock ordering and reference checks before reclaiming files.
- Use distinct operations for source reconciliation, removal, Allow reimport, and future owner edits, AI publication and Review changes. Build on the [claim, evidence and revision rules](../software-architecture.md#records-and-invariants). Keep the stable claim slot separate from its versions, with author and evidence tied to each version. A change to one slot leaves other slots independently editable. Conflicting AI output can be retained alongside the effective owner value.
- For a future multi-edit action, define its scope up front. One coherent item change commits with its evidence and affected state. Whole-review undo traverses recorded edits in reverse commit order in bounded replayable transactions. Check each target's current revision and report superseded changes as skipped. Follow the existing [Review and undo contract](../software-architecture.md#review-and-repair).

Use P1-M11 removal and Allow reimport to exercise the write boundary now. Use the following scenarios to test the design and hand off concrete acceptance cases.

| Extension case | Expected behavior |
|---|---|
| Edit the same claim twice, then replay the first edit | Replay returns its receipt. The second edit remains effective, with both versions traceable to their inputs. |
| Edit two distinct slots, then publish an analysis based on an older revision | Apply each edit against its own preconditions. Stale analysis cannot overwrite the edits. A current conflicting finding follows the existing owner precedence rules. |
| Review merges two entities, then a newer edit moves one of their claims | Undo checks the affected revisions and restores eligible changes only. Preserve newer edits and links made after the merge under the Review rules. |
| Correct capture time or remove an item during background work | Capture-time correction can reorder Browse without changing observed Google Photos order. Removal fences later publication and purges private content while leaving the minimum data needed to settle a call. |

## Jobs and AI task handoff

Keep typed job kind, scope and command identity at the queue boundary. Preserve the required single account for Import and for the separate foreground update session. Check that a future all-account or selected-item job can express its scope without a placeholder account. Keep generation, queue position and common control state in the lifecycle. Make runner-specific progress and resume data explicit. Preserve the persisted codes, generation and checkpoint values and decode legacy rows at the storage boundary. Treat export selection, viewer routing and image acquisition as feature capabilities. Use existing typed dispatch with exhaustive matching so adding a kind has visible wiring in the runner, persistence and presentation.

Expose one bounded job summary and shared controls for the bottom pane and history, with details and report requests owned by the job kind. The UI sends job ID and current action context. Rust decides which actions are allowed and handles stale requests. Use a test-only runner with its own checkpoint to show it can start, stop, resume, finish and report a problem without constructing Import or Update input. Reuse existing fixtures for both real kinds.

| Concern | Owner and extension test |
|---|---|
| Task category and profile resolution | [P1-M12](milestone-12-settings-and-ai-backends-architecture.md#task-assignments) owns stable task IDs, capability requirements and resolved profile identity. Adding a category adds a descriptor and its validation. Settings reads that catalog. Saved assignments retain their identities when aliases change, and queued work reports unavailable profiles without silently substituting another backend. |
| Task lifecycle and call attempts | [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md#task-and-attempt-state) owns leasing, retry, checkpoints and call settlement. A job can schedule several task categories per item or one task per item. A question can use the dispatch boundary under its own request ID without drawing from a job. |
| Task inputs, outputs and publication | Describe uses verified media inputs and produces versioned text. Analyze uses a description revision and bounded evidence to publish claims. Review proposes evidence-backed changes against claim and entity revisions. Each use case owns typed output validation and its publication operation. A provider adapter translates protocol messages. It supplies no database commands. |
| Late replies | Settle against the original attempt. Publication separately checks the current lease, generation and input revisions. A stopped job may reuse an eligible saved result after revalidation, while cancellation or removal discards the result content. |

Trace photo title and graph extraction as contrasting task categories. Check that Import and Update library can both supply Describe inputs, that Analyze can freeze a work set at first run, and that a later Review job can reuse the lifecycle with its own inputs. Record where each addition changes domain code, adapter code and QML. Leave concrete task storage, providers, and new job kinds to the linked feature milestones.

## GUI polish passes

Use synthetic library content and capture the same ready, busy, empty and error states at the minimum 1500 × 900 logical pixels and at a larger supported size. Follow the dark appearance, canonical actions and macOS window behavior in the [GUI specification](../ux-gui.md). Keep selection, dialog targets and request identity independent of presentation so layout and styling changes can be reviewed on their own.

| Pass | Work and evidence |
|---|---|
| 1. Baseline and composition in P1-M29 | Capture Browse, Import, the bottom pane, Settings and P1-M11 removal states. Move destination-specific bindings out of the shell where practical and check the same screen states and action paths afterward. Preserve native picker and sheet behavior and verify focus restoration after an action. |
| 2. Shared visual polish | Use shared palette and control roles for spacing, typography, dividers, selection and status. Start with the shell, Settings and the bottom pane. Compare long labels, disabled controls, and resized panes with the baseline. |
| 3. Workflow polish | Apply the shared controls to setup, progress, history, Problems and removal confirmations. Check action hierarchy, busy and stopped reasons, empty results, and selection after removal. Apply the same conventions to task assignments and call limits as P1-M12 and P1-M13 deliver them. |
| 4. Graph and evidence polish | As Graph, owner corrections and Review ship, check selection across Browse and Graph, evidence and edit history in the inspector, pending and conflict states, and results for multi-item changes and undo. Use stable item and claim IDs to drive selection and retain it after compatible refreshes. |

Capture the baseline and perform the composition pass in P1-M29. Use the later passes as focused changes when their screens are ready. Run existing Qt Quick tests and short [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo) for each changed surface. Apply the [P1-M64 exemptions](../contribution-guide.md#test-scope-by-milestone) to live accessibility, keyboard navigation and long-running checks while preserving their implementation requirements.

## Implementation sequence

1. After P1-M11, map imports between the core, adapters, worker and Qt bridge. Record the schema and job formats and identify the fixtures that cover replay, stale delivery, and reopened libraries. Establish the visual baseline.
2. Extract library-wide write mechanics from feature modules one caller at a time. Verify Import, Update library, removal and repair with existing fixtures, including lost responses and both writer orderings. Split schema and upgrade code only where it clarifies ownership without changing the upgrade behavior.
3. Separate job lifecycle from per-kind setup, checkpoint and reporting. Verify legacy records, queue recovery and the fixture runner before changing the bridge. Review future graph and AI extension cases against the resulting interfaces.
4. Move destination-specific state out of the shell and wire common job controls to shared job summaries. Check affected QML flows and capture the baseline states again. Record the polish handoffs and update the architecture with the boundaries actually delivered.

Treat these passes as targeted extractions within the two crates. The [project rules](../product-behavior.md#owner-approved-constraints) govern any broader restructuring, dependency changes or changes to agreed product behavior.
