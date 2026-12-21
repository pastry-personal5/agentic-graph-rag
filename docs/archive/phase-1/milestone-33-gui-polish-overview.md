# P1-M33 — GUI Polish Overview

Status: Done

Polish the main window's bottom pane, restore the layout across launches, and add deletion controls to Import History.

Plan: [Architecture](milestone-33-gui-polish-architecture.md)

## Owner decisions

Recorded on 2026-12-17.

- Center the bottom pane tab titles vertically in the tab strip.
- Restore the main window layout when the next session starts: the bottom pane height, whether the bottom pane is expanded and which tab is selected, each destination's list pane width, and the main window's size and position.
- Save the bottom pane height as its distance from the window bottom, so it holds when the window size changes.
- Save the layout with Qt's `Settings` type in `layout.ini`, in the private settings folder next to `preferences.sqlite3`. No new dependency and no database migration.
- Keep the hover box of a bottom pane tab inside the strip, below its top line. Before the centering fix it reached above the strip, and after it the box still covered the line.
- Keep the milestone open after these items. On 2026-12-21, the owner requested completion.

## Scope

- Give the bottom pane tab bar the tab strip's content height, so each tab fills the strip and its title is centered.
- Add `LayoutSettings.qml`, which restores and saves the layout. Only `Main.qml` creates it, with the file the settings controller names, so tests and fixture settings folders never touch the owner's layout.
- Restore the window position only when it is on a connected screen. Otherwise keep the default position and restore only the size.

Out of scope: restoring full screen or a zoomed window, the Settings window's layout, and each tab's scroll position.

## Completion checklist

- [x] A Qt Quick test shows each bottom pane tab starting just below the strip's top line with the strip's height, and its title centered in it.
- [x] A hover capture with the pane collapsed shows the strip's top line above the hovered tab's box.
- [x] A Qt Quick test saves a layout to a temporary `layout.ini`, opens a new window with it, and finds the bottom pane height, expanded state, tab, list widths, and window size restored, and an off-screen position ignored.
- [x] On the target Mac, Retina Peekaboo crops show the tab titles centered between the strip's top edge and the selection line.
- [x] On the target Mac, with a scratch settings folder, change all four parts of the layout, quit, and relaunch. The layout returns, `layout.ini` is in the scratch folder, and nothing new appears in `~/Library/Preferences`.
- [x] Run the [required validation](../../contribution-guide.md#required-validation) and update the GUI and user guide docs.
- [x] In **Import history**, verify the renamed sidebar entry, the bitmap trash button, and the confirmation dialog on macOS. Cancel keeps the entry and Delete removes it from the list.
- [x] Verify against disposable Neo4j that deletion persists across queue reopen and an unfinished import can still complete.

## Acceptance evidence

### Import history deletion

The import history check used a disposable library with synthetic imports. Peekaboo showed the renamed destination and trash icon. Cancel kept the row, and Delete removed it. The focused Neo4j test kept the job available to the queue, let it import media, and confirmed the entry stayed hidden after reopening. The offscreen Qt Quick suite passed with 95 tests and 17 skips. The required Rust checks and QML lint passed.

### Bottom pane and saved layout

Recorded on 2026-12-17.

- **Cause.** A probe showed each tab 42 points tall at y = −11.5 in the 43-point strip, centered on the tab bar's implicit 19-point content height. After the fix each tab is at y = 0 with a height of 42.
- **Automated.** The offscreen Qt Quick suite passed with 80 tests and 17 skipped, including `test_bottomTabsFillTheStrip` and `test_layoutRestoresInTheNextSession`. `tst_MainWindow.qml` also passed 18 tests on the Mac's display, where macOS limits the window to the screen. `make check` passed with 76 and 63 Rust tests and 28 ignored. `qmllint` passes with one line-scoped suppression, for `Qt.application.screens`, which the GUI application has but qmllint types as the core application.
- **Tab titles.** Retina crops before and after the fix: the titles sat about 4 points above the middle of the strip, and now sit centered between its top edge and the selection line.
- **Hover box.** A display capture of a hovered **Jobs** tab with the pane collapsed showed the box painting over the strip's 1-pixel top line. With a 1-pixel top padding on the tab bar, the line stays visible and the box starts below it. Expanded, the box starts below the divider.
- **Saved layout.** With a scratch settings folder, the app wrote `layout.ini` there. After moving and resizing the window, opening **Jobs**, and dragging the divider up 100 points, `bottomHeight` became 322. A relaunch restored the position, size, expanded pane, **Jobs** tab and height. `~/Library/Preferences` gained no file.
- **Not checked live.** List pane widths, because the scratch folder had no library and no destination showed a list pane. The Qt Quick test covers the round trip. The off-screen position fallback and the rule that full screen keeps the last windowed frame are also covered only by tests or code review.

### Closeout validation

On 2026-12-21, all 20 tests in `tst_MainWindow.qml` passed, including tab-strip geometry, per-destination list widths, and restoring the saved layout. `make check` passed with 429 tests and 76 skips (`target/test-runs/run-j3i6gqec/report.json`). The disposable `db-history` scenario passed after allowing the fixture to open its isolated loopback ports (`target/test-runs/run-e1uy4xwj/report.json`).

On the target Mac with a seeded disposable Neo4j library, Peekaboo verified the Search and Browse list panes restored to 364 points and the bottom pane reopened at 246 points with Jobs selected. A subsequent relaunch restored the resized native window at x = −1800, y = 73 with a frame of 1600 × 980 points. The app saved `layout.ini` in the scratch settings folder and created no app preference file in `~/Library/Preferences`. The fixture app and Neo4j service were stopped afterward.
