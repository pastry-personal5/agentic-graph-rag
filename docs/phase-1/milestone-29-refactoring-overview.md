# P1-M29 — Refactoring Overview

Status: Planned

Run P1-M29 after [Removal and Reimport](milestone-11-removal-and-reimport-overview.md) and before [Settings and AI Backends](milestone-12-settings-and-ai-backends-overview.md). Use the completed P1-M11 code and fixtures to establish clear ownership for library writes, job lifecycles, and desktop presentation. Prepare the same boundaries for successive graph edits, additional AI tasks and job kinds, and several GUI polish passes.

## Scope

- Refactor the paths already exercised by Import, Update library, Browse and removal. Separate core policy, durable operations, worker execution and QML presentation within the existing two-crate workspace.
- Preserve persisted compatibility, including job and receipt formats, existing schema upgrades, and the post-P1-M11 library. Keep current product behavior, data retention, and live viewer qualification rules.
- Use actual code paths to prove the boundaries. Walk through future cases for owner corrections, repeated analysis, Review and undo, and test a new job or AI task through fixtures where an implemented boundary can support it.
- Establish a visual baseline and a repeatable way to polish one existing UI surface at a time. Feature screens and their specific UX remain in their delivery milestones.

The [architecture plan](milestone-29-refactoring-architecture.md) lists the code candidates, implementation sequence, and extension cases. P1-M12 owns backend preferences, task assignments and qualification. P1-M13 owns task leasing, attempt settlement and call limits. P1-M14 and later milestones own AI output publication, graph authoring and live provider integration.

## Completion checklist

- [ ] Record the completed P1-M11 baseline, the behavior fixtures that cover it, and the module owners for the changed paths. Verify that the core builds independently and that storage, source integration and Qt depend on the core contracts.
- [ ] Verify that Import, Update library and removal all use the shared library write primitives through operation-specific commits. Recover an uncertain write by receipt, exercise both orders of removal versus ingestion and repair, and verify suppression, Allow reimport and shared thumbnail cleanup.
- [ ] Recover persisted Import jobs and foreground update sessions from their checkpoints. Verify queue scheduling for Import and direct browser control for Update library. Cover history, item issues, reopen and late callbacks for both, and use a fixture to demonstrate adding another queued job kind.
- [ ] Walk through two edits to the same claim, edits to different slots, repeated analysis, Review merge and conditional undo with a newer owner correction. Record which identity, revision, provenance and transaction each uses. Exercise the analogous stale and replay cases on the library operations shipped by P1-M11.
- [ ] Trace two AI task categories with different inputs and results, plus a question outside the job queue, through the P1-M12 and P1-M13 handoffs. Identify the settings, work, dispatch and publication owners and the behavior when a profile changes, work stops, or its media is removed.
- [ ] Capture a synthetic baseline and verify that the main window, Settings shell and shared job surfaces can be changed independently. Record the polish passes, their target screens and state coverage. Verify existing layouts and flows after the QML refactor.
- [ ] Run applicable [required validation](../contribution-guide.md#required-validation), including the independent core build, affected disposable Neo4j fixtures, Qt Quick tests, lint, and short live Peekaboo checks. Record commands, results and scoped exemptions. Update the architecture and milestone status with evidence.
