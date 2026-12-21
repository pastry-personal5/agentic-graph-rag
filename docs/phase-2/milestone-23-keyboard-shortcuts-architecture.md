# P2-M23 — Keyboard Shortcuts Architecture

Status: Planned

Use a shared action catalog, a context-aware registry of effective shortcuts and transactional preference updates. Extend the existing desktop command routing instead of establishing a second action system.

[Overview](milestone-23-keyboard-shortcuts-overview.md) · [Execution plan](milestone-23-keyboard-shortcuts-execution-plan.md)

## Modules and interfaces

| Owner | Proposed change |
| --- | --- |
| `agr-domain` | Stable action IDs, ordered shortcut overrides and pure conflict rules over normalized bindings and contexts. |
| `agr-ai` | Extend the existing SQLite adapter in `crates/ai/src/preferences.rs` with a migration and override round trips. |
| `agr-desktop` | Extend `src/settings_controller.rs` with draft validation and save results. Normalize keys using Qt, expose effective action bindings and route invocation through the existing shell commands. |
| QML | Extend `qml/SettingsWindow.qml`, `qml/MainMenu.qml` and main window command routing. Add a table and a recording editor using the shared settings and sheet controls. |

Keep Qt key event handling in the desktop crate. Store portable canonical representations of shortcuts and derive macOS-readable labels from them. The plan uses one key combination per shortcut, with several alternatives allowed for each action. Qualify normalization, modifier handling and non-US keyboard behavior before choosing the final representation.

## Registry and conflicts

Use [ux-actions.md](../ux-actions.md) as the catalog specification. Reconcile actual actions, including Remove, history navigation and the future Review and transfer commands, before defining the registry.

Each action declares its ID, display name, explanation, contexts and ordered factory list. The effective list is the saved override when present and the factory list otherwise. Provide the same command availability and target lookup to every invocation. Commands requiring a selection resolve the current selection at dispatch time. Commands with a destructive effect enter the existing confirmation path.

Model context overlap as the intersection of possible simultaneous active window, destination, pane and focus states. Temporary conditions such as a job being running or stopped cannot make two bindings safe to reuse. Define an overlap matrix and exercise symmetry and all action pairs. A binding can be shared when those contexts are disjoint. Standard macOS and editing bindings remain reserved, except for the appropriate canonical action using its own standard binding.

Use one validator for add, replacement, removal and reset. Check the proposed effective registry in full before saving. Reject unrecognized or incomplete chords, repeated bindings, reserved bindings and collisions. Give the row and conflicting action in the error. Keep known action IDs stable when adding capabilities later. During a future catalog change, surface any affected saved override and resolve it before dispatching an ambiguous binding.

## Preferences and dispatch

- Append a migration using the existing `PRAGMA user_version` convention. Represent overrides with an action row and ordered binding rows, so zero bindings and an absent override have distinct meanings. Reset or applying an exact factory list removes the override.
- Save the edited registry together with existing preferences in a transaction. Publish the new effective binding list only after success. Preserve the existing busy, unreadable and newer-version file behavior. Store unknown action IDs for compatibility without registering them.
- Audit the native menu's existing Settings and Find photos shortcuts, plus standard Edit and Window commands. Qualify a single activation path for each binding so native menu accelerators and context-specific shortcut objects cannot both trigger. The native menu displays the primary effective binding and the Settings table displays all alternatives.
- Suspend app dispatch while the recording editor is active or a modal confirmation blocks commands. Keep ordinary focused text and web editing behavior. Unavailable actions never invoke a fallback target. Prevent repeat-triggered starts, undo and destructive operations.

## Settings experience

Follow the existing [GUI specification](../ux-gui.md#keyboard-shortcuts) and table layout. Use the Action, Original, Current, Explanation, Add and Reset columns, a fixed header, variable-height rows and shared bitmap controls. The Add button opens a recording draft. Current opens its existing bindings for replacement or removal. Escape cancels recording, and Cancel discards the draft. Apply commits the complete edited list and returns focus to the row. Reset uses the same validator and restores the full factory list.

Use the project dark palette, minimum Settings geometry, focus indicators and appropriate accessible labels. Preserve standard key conventions and visible explanations following the project-local Apple HIG keyboard guidance. Implement keyboard interaction while observing the P2-M28 navigation and accessibility test exemptions.

## Extension contract

P2-M24 adds Review actions by registering their contexts and handlers in this same catalog. Future jobs and settings extend the registry without requiring their own shortcut storage. No Neo4j schema change is expected.
