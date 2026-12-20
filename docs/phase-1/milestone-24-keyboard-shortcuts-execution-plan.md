# P1-M24 — Keyboard Shortcuts Execution Plan

Status: Planned

Deliver the schema, command registry and Settings editor in that order. Qualify native menu dispatch early so the rest of the application can reuse a stable contract.

[Overview](milestone-24-keyboard-shortcuts-overview.md) · [Architecture](milestone-24-keyboard-shortcuts-architecture.md)

## Stages

- [ ] **1. Command inventory.** Compare `ux-actions.md` with main window, menu, pane and job action handlers. Identify missing IDs and standard reserved bindings. Record the context matrix and factory lists in the catalog. Prototype normalization and native menu activation with two alternative bindings on the target Mac.
- [ ] **2. Registry and migration.** Implement the effective list and validation rules, then append the preferences migration. Verify an existing populated SQLite file, empty overrides, multiple alternatives, invalid data, reset conflicts and failed saves. Use `make test-focused SUITES=core,preferences`.
- [ ] **3. Command routing.** Wire the registry to existing shell commands, menu labels, active contexts and capture suspension. Verify equivalent target resolution, confirmation and disabled states for menu and shortcut activation. Preserve native editing and window shortcuts.
- [ ] **4. Settings UI.** Build the table and editor according to the architecture. Verify add, replace, remove, cancel and reset, including a save error and row focus restoration. Register focused Settings and shell cases using the existing suite catalog.
- [ ] **5. Native integration.** Run `make test-focused SUITES=rust-desktop,qml-settings,qml-shell,browser`, build and lint QML, then use the [Peekaboo workflow](../contribution-guide.md#gui-verification-with-peekaboo) to check the Settings table, live menu labels, recording and conflict feedback. Test shortcut functionality as a feature and defer keyboard navigation and accessibility acceptance to P1-M64.
- [ ] **6. Closeout.** Run `make check`, update the user guide, UX catalog and changelog, and attach evidence to the overview. Record applicable skipped suites. Database suites are outside the expected preference and presentation change unless implementation alters library behavior.
