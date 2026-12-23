# P2-M1 — AI Task Settings Polish Architecture

Status: Done

Extend the existing Settings view and assignment controller to expose the backend catalog as a hierarchy and commit backend/model selections together. Reuse the current provider discovery, capability checks and preference storage.

[Overview](milestone-01-ai-task-settings-polish-overview.md) · [Target layout](../../ux-settings-information-architecture.md#p2-m1-ai-task-layout)

## Modules and interfaces

| Owner | Change |
| --- | --- |
| QML | Rework `qml/SettingsTasks.qml` into a section of per-task cards and a separate copy section. Keep the category scroll area and call limit placement in `qml/SettingsWindow.qml`. Use a reusable tree control with consistent rows, indentation, disclosure and selection. |
| `agr-desktop` | Extend `src/settings_controller.rs` to expose the discovered models, pinned model and listing state for every saved backend, including those with no assigned tasks. Add operations to choose a backend/model pair for a task and to copy a source task's pair to all tasks. |
| `agr-domain` | Reuse `Preferences::assign`, `Preferences::set_model`, and the existing task catalog in `crates/domain/src/ai/`. Apply the combined selection and bulk mutations to a single candidate preferences value. |
| `agr-ai` | Use the existing SQLite preference save path and backend discovery contracts. The existing assignment schema represents the required values. |

## Tree data and selection

The controller already requests model lists by saved backend ID and revision, including unassigned backends. Publish the current saved catalog once in the view. Each card uses the same catalog with independent selection and expansion state. Backend nodes display the saved alias and type. Model nodes display discovered model names, falling back to model IDs. A Claude Code backend has one pinned model leaf without a discovery request. Use stable backend IDs and backend-qualified model IDs as node identities. Avoid unsaved drafts in the selection catalog.

The root node is expanded on first display. Expand the assigned backend and highlight its selected model when the card opens. Root and disclosure actions affect expansion only. Selecting a backend row permits an incomplete backend-only assignment under the existing change rules. Selecting an available model leaf commits its backend and model together. Display a pinned model as the effective selection when its backend is assigned. Keep saved model selections visible under their backend during loading or failure, including a model that is no longer listed, and show the reason. Loading, empty-list and error messages are nonselectable tree rows or branch status text.

Use a backend-scoped catalog and current revision to validate a model selection before committing it. Asynchronous list/support changes refresh the relevant nodes and task status without resetting unrelated expansion state or selecting a different model. Apply the existing `set_model` semantics: retain effort for a model change within the same backend if supported, otherwise use the discovered default when provided. Changing backend first resets the task's model and effort, then assigning the new model establishes its effort through the same rules. Expose supported efforts in the dropdown and show a dash when none apply.

## Copy operation

Maintain a single source task ID as UI state. The radio group initially has no selection. The copy button becomes enabled when the selected source has a saved backend and a currently selectable model (or a pinned model). The source can have an unsupported task status, since each destination needs its own capability evaluation. Show the effective selected pair beside the button or in its accessible description so the scope is clear before applying.

On activation, resolve the source from the latest committed preferences in the controller. Validate its pair and snapshot it before mutating destination assignments. For each task in the canonical catalog, assign the backend and choose the same model using the same rules as an individual selection. For a pinned backend, its effective model follows from its kind and uses the established pinned representation. Preserve the source's effort and use each destination's ordinary assignment effort rules. Identical backend/model assignments need no mutation. Save the entire candidate once through the controller's existing save-and-restore path and refresh all affected task readiness checks. On a failed save, the published assignments reflect the previous preferences and the existing Settings save error explains the failure.

Re-run or reuse capability checks for each task independently. For example, copying a Codex assignment to video description can show the current video-frame support restriction. The existing task readiness gate still controls job dispatch. Keep the same permission checks and model discovery keys.

## Implementation and qualification order

1. Add the catalog data and atomic pair/copy operations alongside deterministic domain and controller regression checks. Cover pinning, duplicate model IDs across different backends, changes in catalogs, missing sources, effort defaults and preservation, save failure, and restart persistence.
2. Build the card tree and radio shortcut using the existing Fusion controls and Settings palette. Follow the project-local `qt-ui-design`, `apple-design`, and `qt-qml` skills. Use an outline hierarchy with clear expand/collapse affordances and visible selected paths. Keep one logical tab sequence through the card controls and the radio group. Make labels, expanded states and selected states accessible under the GUI requirements.
3. Update `tests/StubSettings.qml` and `tests/tst_Settings.qml` for the new operations and layout. Exercise independent cards, model discovery state changes, radio selection and bulk application. Run `make test-quick` and `make test-focused SUITES=qml-settings` plus the relevant desktop and preferences suites identified by `make test-list`.
4. Build, lint and run `make check`. Use Peekaboo to verify the minimum-size and wider Settings window, long model names, card scrolling, selection, and copying with a deterministic backend catalog. Follow existing [test exemptions](../../contribution-guide.md#test-scope-by-milestone). Update the user guide and record acceptance evidence before closing P2-M1.
