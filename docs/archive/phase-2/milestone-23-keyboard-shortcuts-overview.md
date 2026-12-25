# P2-M23 — Keyboard Shortcuts

Status: Done

Let the owner view, customize and restore the shortcuts for every canonical app action. Keep menus, buttons and keyboard commands synchronized across windows and destinations.

[Architecture](milestone-23-keyboard-shortcuts-architecture.md) · [Execution plan](milestone-23-keyboard-shortcuts-execution-plan.md) · [Phase 2](../../phase-2/phase-2.md#p2-m23--keyboard-shortcuts)

Continued from [P1-M24](../phase-1/phase-1.md#p1-m24--keyboard-shortcuts).

## Starting point

Checked against `main` at `04cbe5e` on 2026-12-25.

- The [action catalog](../../ux-actions.md#action-catalog) lists 69 actions. QML routes 45 of them by command ID. The other 24 have no command ID in QML and need a route.
- Only **Find photos** (⌘F) and **Settings** (⌘,) have factory shortcuts. The native menu sets them, along with the standard Edit, Close and Minimize commands.
- The **Keyboard Shortcuts** category in Settings is a placeholder.
- The [SQLite store](milestone-17-sqlite-preferences-overview.md) is at version 9 and has no table for shortcuts.

## Dependencies

- **Delivered:** owner corrections (P1-M20), Ask (P1-M22), Theme Browser (P2-M20), transfers (P2-M22) and the Review view (P2-M24). Their actions are in scope now.
- **P2-M21 Web Research** is on its own branch. It adds no catalog action, but it also appends a preferences migration and edits the Settings window, its controller and its tests. Neither milestone waits for the other. The second to land [renumbers its migration](milestone-23-keyboard-shortcuts-architecture.md#storage).
- **P2-M24 Review** stays open until its actions are in this registry. Stage 6 closes that check.

## Scope

- Give every catalog action one route that its menu item, button and shortcut share, with the same target, availability check and confirmation.
- Deliver the [Keyboard Shortcuts table](../../ux-settings-information-architecture.md#keyboard-shortcuts-layout) and its [editor](../../ux-gui.md#keyboard-shortcuts). An action can have several alternative shortcuts or none.
- Reject duplicate, reserved, unsafe and overlapping bindings with an explanation.
- Save changes in the private preferences store and apply them from launch, before Settings is opened.
- Keep standard macOS editing, window and control-navigation commands, and keep the two factory shortcuts.

**Out of scope:** system-wide hotkeys, multi-step chords such as ⌘K ⌘S, new factory shortcuts, changing standard macOS commands, searching or filtering the table, and importing or exporting shortcuts.

## Completion checklist

- [x] The registry and the action catalog list the same IDs, names, contexts, factory shortcuts and explanations, and a test compares them.
- [x] Every catalog action runs through one route from each of its entry points, with the same target, availability and confirmation.
- [x] One key press runs an action once, whether the binding belongs to a menu item, is an alternative, or belongs to an action without a menu item. Holding the keys does not repeat it.
- [x] A saved shortcut works after a restart without opening Settings. A cleared factory shortcut stays cleared.
- [x] The table shows factory and current bindings. Add, replace, remove, cancel and reset behave as specified, and focus returns to the row.
- [x] Validation rejects duplicate, reserved, unsafe and overlapping bindings, including on reset, and names what it conflicts with.
- [x] A failed save keeps the active bindings and the other preferences. Saving other settings keeps the shortcuts, including those of action IDs this version does not know.
- [x] Recording, a confirmation sheet, and typing in a field or the Google Photos page do not run app actions by accident.
- [x] An existing version 9 store upgrades without losing a value.
- [x] The P2-M24 shortcut registry check is recorded as passed.
- [x] `make check`, the focused suites and the native checks have recorded evidence. Keyboard navigation and accessibility tests are deferred under the [exemptions](../../contribution-guide.md#test-scope-by-milestone).

## Evidence

Recorded on 2026-12-25 from the uncommitted `p2-m23-keyboard-shortcuts` branch.

- `make check` passed: formatting, Clippy, documentation, boundaries, and all 17 suites. The registry, validation, storage and upgrade rules have Rust tests. Routing, the table and the editor have Qt Quick tests.
- The native Settings suite passed, and its screenshot shows the table with aligned columns.
- The native navigation suite failed once and passed on the next run, after a layout fix in Settings. In the failed run, two screenshots showed the previous page. The same suite passed on unmodified `main`. The cause is not confirmed.
- The [checks with the real keyboard](milestone-23-keyboard-shortcuts-execution-plan.md#checks-that-need-the-real-keyboard) passed on a normally launched app with disposable data. Holding ⌘B ran without a visible repeat, but opening Browse twice looks the same as opening it once, so the prototype and a Qt Quick test are the evidence that a held key does not repeat. The Korean input source was tested only in the prototype, which used the same filter.
