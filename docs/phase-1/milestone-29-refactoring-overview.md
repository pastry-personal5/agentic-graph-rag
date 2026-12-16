# P1-M29 — Refactoring Overview

Status: Planned

[P1-M10 Update Library](milestone-10-update-library-overview.md#december-16-owner-run) is complete. Use its code and fixtures to establish clear ownership for library writes, job execution, and desktop presentation before [P1-M11 Removal and Reimport](milestone-11-removal-and-reimport-overview.md) resumes. Refactor the associated test suites so a focused change can be verified quickly while preserving coverage of persistence, recovery, and native interactions.

## Scope

- Refactor the paths exercised by Import, Update library and Browse. Separate core policy, durable operations, worker execution and QML presentation within the existing two-crate workspace.
- Extract narrow abstractions around capabilities with existing callers. Give each affected test suite a selectable entry point, small fixtures, and explicit service requirements. Preserve the [required validation](../contribution-guide.md#required-validation) and milestone-specific integration checks.
- Preserve schema 7, the supported upgrade paths, and existing job, checkpoint, and receipt formats. Keep current product behavior, data retention, and live viewer qualification rules. Run existing schema 7 removal regressions when an affected path reaches removal, Allow reimport, or asset cleanup.
- Prove each boundary through an existing use case. Use a test-only runner to exercise queue reuse. Walk through future owner corrections, repeated analysis, Review, undo and AI task categories against the resulting interfaces.
- Establish a visual baseline and a repeatable way to polish one existing UI surface at a time. Feature screens and their specific UX remain in their delivery milestones.

The [architecture plan](milestone-29-refactoring-architecture.md) lists the code candidates, implementation sequence, and extension cases. P1-M11 owns removal, suppression and Allow reimport acceptance. P1-M12 owns backend preferences, task assignments and qualification. P1-M13 owns task leasing, attempt settlement and call limits. P1-M14 and later milestones own AI output publication, graph authoring and live provider integration.

## Completion checklist

- [ ] Record the completed P1-M10 baseline, the behavior fixtures that cover it, and the module owners for the changed paths. Verify that the core builds independently and that storage, source integration and Qt depend on the core contracts.
- [ ] Map existing assertions to the [modular test suites](milestone-29-refactoring-architecture.md#modular-test-suites). Run each changed suite independently and as part of its documented validation path. Verify that fixtures can run in isolation and that coverage moves with each extraction.
- [ ] Record before-and-after warm timings for the representative workflows in the [test timing plan](milestone-29-refactoring-architecture.md#test-timing-and-validation). Show the savings for workflows split out of umbrella tests and report timings for already focused selectors and applicable aggregate runs.
- [ ] Verify that Import and Update library use the shared library write primitives through operation-specific commits. Recover uncertain writes by receipt and verify stale work and thumbnail repair behavior. Record the write, asset recovery and fixture boundaries P1-M11 will use for removal and Allow reimport.
- [ ] Recover persisted Import jobs and foreground update sessions from their checkpoints. Verify queue scheduling for Import and direct browser control for Update library, including reopened libraries with migrated update records. Cover history, item issues and late callbacks for both paths. Record the existing scripted-runner queue tests as reuse evidence, decide whether the queued Update variants remain only for legacy decoding, and document the production wiring a future kind would require. Preserve the queue, playback, file and graph lock order.
- [ ] Walk through two edits to the same claim, edits to different slots, repeated analysis, Review merge and conditional undo with a newer owner correction. Record which identity, revision, provenance and transaction each uses. Exercise analogous stale and replay cases on existing Import and Update library operations.
- [ ] Trace two AI task categories with different inputs and results, plus a question outside the job queue, through the P1-M12 and P1-M13 handoffs. Identify the settings, work, dispatch and publication owners and the behavior when a profile changes, work stops, or its media is removed.
- [ ] Capture a synthetic baseline and verify that the main window, Settings shell and shared job surfaces can be changed independently. Record the polish passes, their target screens and state coverage. Verify existing layouts and flows after the QML refactor.
- [ ] Publish the [M11 handoff](milestone-29-refactoring-architecture.md#p1-m11-handoff) with the delivered revision, module paths, runnable selectors, schema 7 regression evidence, and any open acceptance gaps.
- [ ] Run applicable [required validation](../contribution-guide.md#required-validation), including the independent core build, each disposable Neo4j fixture whose covered area changed, Qt Quick tests, lint, and short live Peekaboo checks. Record commands, results and scoped exemptions. Update the architecture and milestone status with evidence.
