# P2-M23 — Keyboard Shortcuts

Status: Planned

Let the owner view, customize and restore the shortcuts for every canonical app action. Keep menus, buttons and keyboard commands synchronized across windows and destinations.

[Architecture](milestone-23-keyboard-shortcuts-architecture.md) · [Execution plan](milestone-23-keyboard-shortcuts-execution-plan.md) · [Phase 2](phase-2.md#p2-m23--keyboard-shortcuts)

Continued from [P1-M24](../archive/phase-1/phase-1.md#p1-m24--keyboard-shortcuts).

## Scope

- Complete the [canonical action catalog](../ux-actions.md) against the delivered features, including owner corrections (P1-M20), Ask (P1-M22), Theme Browser (P2-M20), Web Research (P2-M21), and confirmed transfers (P2-M22). Verify the current [SQLite store](../archive/phase-2/milestone-17-sqlite-preferences-overview.md) before adding preference overrides. Retain entries for upcoming Review actions even while they are unavailable.
- Deliver the [Keyboard Shortcuts table](../ux-settings-information-architecture.md#keyboard-shortcuts-layout) and its editor in Settings. Allow multiple alternative shortcuts per action, an explicitly empty list, replacement, removal and per-action factory reset.
- Preserve standard macOS editing, window and control-navigation commands. Keep the current factory bindings for Settings and Find photos.
- Reject duplicate, reserved and overlapping-context bindings with an explanation. Save valid edits in the existing private SQLite preferences store.
- Make every app command use the same target resolution, availability checks and confirmation workflow from its menu, button and shortcut.

System-wide hotkeys, global automation, and changing standard macOS controls are outside this milestone.

## Completion checklist

- [ ] Every catalog action has a stable ID, context, original list, explanation and an implemented command or explicit unavailable state.
- [ ] The Settings table shows factory and effective bindings, including empty and multiple binding lists. Add, replace, remove, cancel and reset behave as specified.
- [ ] Conflict validation handles overlapping and disjoint contexts, reserved commands and reset conflicts.
- [ ] Effective bindings survive restart, including cleared factory bindings. Failed saves preserve the previously active bindings and other preferences.
- [ ] Menus, buttons and shortcuts share availability, targets and confirmations. Capture mode suspends app shortcut dispatch.
- [ ] Existing settings migrate without losing their values. Record focused tests, aggregate checks and short native verification, with keyboard navigation and accessibility tests deferred under the existing [exemptions](../contribution-guide.md#test-scope-by-milestone).
