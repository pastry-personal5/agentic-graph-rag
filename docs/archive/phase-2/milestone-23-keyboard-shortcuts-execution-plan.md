# P2-M23 — Keyboard Shortcuts Execution Plan

Status: Done

Prove native dispatch first, then deliver the registry, storage, routing and editor. Each stage leaves the app working and can be reviewed on its own.

[Overview](milestone-23-keyboard-shortcuts-overview.md) · [Architecture](milestone-23-keyboard-shortcuts-architecture.md)

## Stages

- [x] **1. Prototype and catalog.** Settle the unknowns before writing the registry.
  - Build a throwaway prototype on the target Mac. [Results](#prototype-results)
  - Assign each catalog context to its view states. Compare the catalog with every menu item and button, and correct any missing action or wrong context.
  - Write the reserved list.
  - *Done when* the answers are recorded here and no catalog row has an unclear context or target.
- [x] **2. Registry and validator.** Add the `agr-domain` module and the test that compares it with the catalog.
  - Test each validation rule, overlap for all pairs of actions, reset conflicts, and saved bindings that stop being valid.
  - *Done when* `make test-focused SUITES=core` passes and the factory registry validates without a conflict.
- [x] **3. Storage and launch.** Add the migration, the shortcut read and change functions, and loading at launch.
  - Test an upgrade from a populated version 9 store, cleared and multiple bindings, order, unknown IDs, each file state, a failed save, and a normal settings save that leaves shortcuts unchanged.
  - *Done when* `make test-focused SUITES=preferences,rust-desktop` passes and shortcuts load without starting a backend check.
- [x] **4. Routing.** Add the single entry point, then move the 24 unrouted actions to it one area at a time. Connect the menu and the alternative shortcuts.
  - The prototype replaced the alternative `Shortcut` items with one key filter, and the 24 actions run by clicking their tagged buttons.
  - Test that button and shortcut reach the same target, confirmation and disabled state, that a missing target does nothing, and that a sheet or an active recording blocks dispatch.
  - *Done when* the suites of each changed view pass and every catalog action has a route.
- [x] **5. Settings table and editor.** Replace the placeholder.
  - Test add, replace, remove, cancel and reset, a conflict, a failed save, an inactive saved binding, and where focus goes afterward.
  - *Done when* `make test-focused SUITES=qml-settings,qml-shell` passes and QML lint is clean.
- [x] **6. Verification and closeout.** Run the [validation](#validation) and the native checks.
  - Update the user guide, the action catalog, the UX documents that call the editor planned, and the changelog.
  - Record the shortcut registry check in the [P2-M24 execution plan](../../phase-2/milestone-24-review-execution-plan.md#stage-9-evidence).
  - Attach evidence to the overview, then archive the milestone.

## Prototype results

Run on the target Mac with real key presses and Qt 6.11.2 on 2026-12-25. The first prototype paired a menu item with a QML `Shortcut`.

| Question | Result |
| --- | --- |
| Does each key press run the action once? | Yes with different bindings. If both owned the same key, only the menu fired. |
| Does a changed or cleared menu binding take effect live? | Yes. |
| Does a disabled menu item let its key through? | **No.** Neither the `Shortcut` nor the focused field received it. |
| Does holding the keys repeat a menu item? | **Yes.** |
| Which side gets ⌘ and ⌃ keys in a text field or web page? | The app gets the keys it has bound. Plain keys and unbound ⌃A go to the field or page. |
| Can the editor record a key that a menu item owns? | Yes, if it accepts the shortcut override. |
| Does it work with a Korean input source? | **Not for `Shortcut` with Command.** Menu items and ⌃ keys worked. |

A second prototype used one application event filter instead. It passed every case, including the three failures above, shifted symbols such as ⌘+ and both input sources, so the [design](milestone-23-keyboard-shortcuts-architecture.md#one-key-filter) uses it.

## Validation

- `make test-quick`
- `make test-focused SUITES=rust-desktop,desktop` — routing touches most views, so run every Qt Quick suite, including the browser
- `make dev-build`, then QML lint
- `make test-focused SUITES=native`, and look at its screenshots
- `make check`

Extend `native-settings` to open **Keyboard Shortcuts** and capture the table. Database and live AI suites don't apply unless the implementation changes library behavior.

### Checks that need the real keyboard

The background helper can't test the visible menu bar or real key presses. The owner allowed both sessions on 2026-12-25. The prototype session is done. The second one passed the same day. [Rules](../../contribution-guide.md#checks-the-suites-dont-cover)

On a normally launched app with disposable data:

1. Press ⌘F and ⌘,. Each acts once.
2. Give **Open Browse** two shortcuts. The menu shows the first, and both work.
3. Record ⌘F for another action. The editor names **Find photos**, and Search does not open.
4. Restart. Both shortcuts work before Settings is opened.
5. Clear **Find photos**. ⌘F does nothing, and the menu shows no shortcut. Reset restores both.
6. Type in the search field and in the Google Photos page. Editing commands work as before.

In check 6, the page was the Google sign-in form. Typing, ⌘A, ⌘X and ⌘V worked in its email field, nothing was submitted, and ⌘B then opened Browse.

## Risks

| Risk | Response |
| --- | --- |
| The menu and the key filter both fire, or neither does | The filter accepts the key before the menu sees it. Check with real key presses. |
| A new button has no shortcut because its `actionId` is missing | A test fails for an action without a route. |
| P2-M21 lands first and changes the same files | The second to land renumbers its migration. |
| A shortcut starts metered or destructive work by accident | Actions keep their setup requirements and confirmation sheets, holding a key doesn't repeat, and these actions have no factory shortcut. |
