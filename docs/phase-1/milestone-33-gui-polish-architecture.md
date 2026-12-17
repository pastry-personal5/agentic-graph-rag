# P1-M33 — GUI Polish Architecture

Status: In progress

How the tab centering fix and the saved layout reach QML and the settings controller. Decisions are in the [overview](milestone-33-gui-polish-overview.md#owner-decisions).

## Tab centering (`qml/BottomPane.qml`)

A `TabBar` lays out its tabs in its `contentHeight`, which by default is the tabs' implicit height, 19 points. Each tab asked for the strip's 42 points, so the bar centered it on 19 points. The tab started 11.5 points above the strip and its title sat high. The bar now sets `contentHeight` to the strip's height minus its top line, and the tabs take that height. A 1-pixel top padding starts the tabs below that line, so a hovered tab's box no longer covers it.

## Saved layout

- `SettingsController` gains a constant `layoutLocation` property, the `file:` URL of `layout.ini` in the private settings folder that `connect()` received. It is empty when no folder is set.
- `LayoutSettings.qml` takes the `shell` window and a `location`, and owns a QtCore `Settings` with plain properties: `geometry`, `bottomHeight`, `bottomExpanded`, `bottomTab`, and `listWidths`. `Settings` saves every property declared on it, so `shell` stays on the wrapper. On completion it applies the saved values to the window, then binds each property to the window, and `Settings` saves each change. The geometry follows the window only while it is windowed, so quitting in full screen keeps the last windowed frame. An out-of-range tab or unreadable widths are ignored.
- An empty `geometry` or a zero `bottomHeight` means nothing was saved yet, so the window keeps its defaults. The position is restored only when the top center of the saved window lies on a screen in `Qt.application.screens`. The window's minimum size still applies.
- `MainWindow` exposes `bottomHeight`, `bottomExpanded`, `bottomTab`, and `listWidths` as aliases. `Workspace` keeps its widths per destination as a JSON string, `widths`, because `Settings` stores plain values.
- The bottom pane already clamps its height to the space above the workspace, so a smaller window shows a shorter pane without changing the saved height.

## Import history

- Rename the sidebar destination and its menu action to **Import history**. Give each entry a trailing bitmap trash button and confirm against the entry's account and timestamp.
- Set an optional visibility flag on the import job under the library write lock. History paging and change notifications honor the flag. The job, the queue, and committed library data retain their existing lifecycle.
- If the deleted entry is open, return its content pane to the new import form.
- `Main.qml` creates `LayoutSettings` with `location: settingsController.layoutLocation`. `Settings` with an empty location would write to the default macOS preferences, so tests create it only with a temporary file.
