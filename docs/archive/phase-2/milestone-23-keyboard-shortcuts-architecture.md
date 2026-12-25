# P2-M23 — Keyboard Shortcuts Architecture

Status: Done

Use one action registry, overlap rules based on view states, a shortcut table that other settings saves never touch, and one native key filter that runs every shortcut.

[Overview](milestone-23-keyboard-shortcuts-overview.md) · [Execution plan](milestone-23-keyboard-shortcuts-execution-plan.md)

## Modules

| Owner | Change |
| --- | --- |
| `agr-domain` | New `shortcuts` module: the action registry, view states, reserved bindings, effective lists and the validator. It works on canonical text and has no Qt dependency. |
| `agr-ai` | `crates/ai/src/preferences.rs`: one migration, plus functions that read and change only the shortcut table. |
| `agr-desktop` | `src/settings_controller.rs`: load at launch, validate, save and publish. `src/shortcuts.rs` and `src/shortcut_keys.cpp`: the key filter, and canonical and display text from `QKeySequence`. |
| QML | `MainWindow.qml` routing, `MainMenu.qml` labels, an `actionId` on each button that runs an action, and the Settings table and editor. |

## Registry

[ux-actions.md](../../ux-actions.md) stays the specification. The Rust registry holds the same ID, name, context, factory list and explanation for each action. A domain test parses the catalog table and fails if the two differ, so neither can drift.

The effective list is the saved override if there is one, and the factory list otherwise. Never rename or reuse an ID after release, because overrides are stored by ID.

### Contexts and overlap

Define a short list of view states, each a situation that the owner can be in:

- the Settings window
- another app window, such as Import statistics or Activity Details
- the main window, once for each destination view, such as Basic Search, Ask, the Browse timeline, Browse by theme, Removed items or Traverse
- the main window with the Google Photos browser open

Each context is a set of view states, and **two actions overlap when their sets intersect.** That makes the rule symmetric without a hand-written matrix.

| Context in the catalog | View states |
| --- | --- |
| App | All |
| Main window, expanded bottom pane, selected job, or an Activity, Jobs or Problems entry | Every main window state, including the browser |
| Item details | Every view that shows Item details |
| Traverse, Graph details | Traverse |
| Google Photos browser and slideshow states | The browser |
| A setup, progress or history view | That destination's view |

Conditions that come and go, such as a running job, a selection or an expanded pane, are availability and never make a shared binding safe. **Stop** and **Resume** therefore conflict. The `views` function in the module assigns each catalog context to its view states. A test fails for a context that it does not know.

## Bindings

Store `QKeySequence` portable text, for example `Ctrl+Shift+F`. On macOS Qt maps `Ctrl` to Command and `Meta` to Control. Derive ⇧⌘F for display and never store it. Replace the menu's `StandardKey.Find` and `StandardKey.Preferences` with registry values. Record one key combination per binding, although Qt allows sequences of four.

A binding is accepted only if it passes every rule:

1. **Complete.** It has one key that is not a modifier.
2. **Safe while typing.** It includes ⌘ or ⌃, or is a function key. Bare keys, ⇧ and ⌥ alone would block typing or the arrow, Space and Return handling in lists, the graph and the viewer.
3. **Not reserved.** The reserved list covers the app's own Edit, Close and Minimize items, the commands macOS adds to every app (Quit, Hide, Hide Others, window cycling, full screen), common system shortcuts (Spotlight, app switching, screenshots) and the ⌃ text-editing keys such as ⌃A, ⌃E and ⌃K. An action's own factory binding is always allowed for that action.
4. **Not repeated** in the same list.
5. **Not in use** by an action with an overlapping context.

One function checks the whole proposed registry for add, replace, remove and reset. Its error gives the action and the reserved command or action it conflicts with. Both `undo_review_change` and `undo_transfer` are named **Undo**, so messages and the table add the context when two actions share a name.

A macOS shortcut that the owner has customized cannot be detected reliably. The system takes those keys before the app sees them, so recording simply gets nothing.

### Saved bindings that stop being valid

A later version can add an action or a reserved key that collides with a saved override. Resolve this at load and never dispatch an ambiguous key:

- The owner's saved binding wins over another action's factory binding.
- If two saved bindings collide, or one is now reserved, those bindings are inactive.
- The affected row says why its shortcut is inactive until the owner changes it. Loading never rewrites the store.

## Storage

- **Table.** One script in `MIGRATIONS` adds `shortcuts`, with an action ID and its bindings as a JSON list. An empty list means **None**. No row means the factory list.
- **Separate writes.** `preferences::save` deletes and rewrites the settings, backend and assignment tables from memory. Keep shortcuts out of `Preferences` and that function. Read and change them the way `recent_folders` does, so other settings saves cannot drop shortcuts or unknown action IDs.
- **One change, one transaction.** A change replaces or deletes the rows of one action, and leaves unknown IDs alone. Publish the new list only after the commit.
- **File states.** `Newer` and `Busy` refuse the edit and keep the active shortcuts, which are the factory ones if the store could not be read at launch. For `Unreadable`, first save the preferences through the existing replacement path and then apply the edit, as the Settings message promises.
- **Migration number.** `main` is at version 9, and P2-M21 also adds version 10. The milestone that lands second moves its script after the other's and reruns the upgrade test. Never reorder or edit a script that is on `main`. A development store that already ran the branch's version 10 has to be recreated, so use a disposable store until then.

No Neo4j schema change is needed.

## Loading at launch

`SettingsController.open()` loads preferences, but it runs only when the Settings window opens, and it also starts backend checks. Shortcuts must work before that. Load them when the app starts, without calling `open()`, and publish them in their own property. The menu and dispatch then don't parse the full settings view, and a backend update doesn't rebuild the menu. Opening Settings reads them again, which also recovers from a store that was busy at launch.

## Dispatch

### One key filter

`src/shortcut_keys.cpp` installs one event filter on the application. For each key that could be a shortcut, it asks `MainWindow.handleKey` twice: first when Qt offers the key as a shortcut, then when the key is pressed. If an action owns the key and is available, the filter accepts the offer and runs the action on the press. Otherwise the key continues to the menu, field or web page.

Menu items show the first current binding and work by click, but never receive a key that the filter handled. The [prototype](milestone-23-keyboard-shortcuts-execution-plan.md#prototype-results) ruled out the first plan, which let menu items own a binding and used a QML `Shortcut` for the rest:

- A disabled menu item swallows its key, so an action in another context could never share it.
- A held menu shortcut repeats.
- QML's `Shortcut` misses Command keys while a Korean input source is active.

The recorder and the filter use the same function to turn a key event into canonical text, so a recorded shortcut always matches its key press. Dispatch stops while the editor records. A repeated key runs nothing.

### Finding the target

`MainWindow.actionAvailable` and `runAction` take an action ID. The menu uses them too.

- **Menu actions** go to the existing routers: `run` for navigation, `runJob` for jobs and `runGraph` for the graph.
- **Every other action** belongs to a button. The button carries the action's ID in `actionId`, and the shortcut clicks it. The target, availability and confirmation are therefore the button's own. An action that only a closed menu offers has an invisible `ActionTarget`.
- **A button on every row**, such as **View change** or **Undo**, also names its row. It counts only while keyboard focus is in that row, or the row is current in a focused list.
- If several buttons qualify, the one that shares the closest parent with the focused control runs. A tie runs nothing.

Nothing runs behind an open sheet. `consentOpen` blocks the main commands, and an open popup with focus also blocks buttons.

## Settings experience

[ux-gui.md](../../ux-gui.md#keyboard-shortcuts) and the [table layout](../../ux-settings-information-architecture.md#keyboard-shortcuts-layout) specify the behavior. Two points affect the structure:

- **Scrolling.** `SettingsWindow` puts every category in one `ScrollView`, so a table inside it could not keep its header fixed. Show this category outside that `ScrollView`, as a fixed header above a `ListView` that creates only visible rows.
- **When changes apply.** The minus button and **Reset** save at once. The editor collects add, replace and remove edits, and saves them together with **Apply**. Both use the same validator and save function.

Reuse `BitmapButton`, `ShellButton`, the shared palette and the existing sheet pattern. Only the reset icon is new.

## Extension

A later milestone adds an action by adding a catalog row, a registry entry, and either a menu route or a button with its `actionId`. Tests fail if the catalog and registry differ or an action has no route.
