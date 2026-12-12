# P1-M5 — Main Window Shell Architecture

Status: Active

Keep window state and command routing in the desktop layer. Compose the shell around the existing library controller so future destinations can use the same verified library and shared controls. [Runtime boundaries](../software-architecture.md#runtime-boundaries)

## Window and destination state

- Keep `qml/Main.qml` as the production composition root and keep the separate `--search-preview` path in `src/main.rs`, including the non-macOS preview fallback and its worker lifecycle. The shell consumes library presentation state and emits owner intents. Qt Quick tests can supply library state and destination content without starting a service. Register added QML components in `build.rs` using the existing module.
- Keep the shared toolbar above the middle row. Place the sidebar on the left and use a horizontal split for the optional list pane and content pane. Let a destination supply its list and content independently. Hide the list and remove its divider from the tab order when no list is supplied. Store the owner's requested list width by destination for the session. Clamp the rendered width to both panes' minimums and restore the requested width when space returns. Give the divider keyboard resize controls and an accessible name and value. Exercise the split with test content until a feature supplies a list.
- Select Search on launch. Sidebar entries and menu commands select the same destination by stable identity. Keep the selection when the library enters recovery. Show concise, destination-specific availability text for unfinished views. Keep live search separate from the synthetic preview and keep **Open Google Photos** visible and disabled until the embedded viewer can open.
- Build Settings on the shared dark window foundation with its own 1500 × 900 minimum. Open or raise one instance. Start on General and retain the selected category for the session. On close, return focus to the invoking control if it is still usable, or to the Settings gear. Closing Settings leaves the main window and library worker running. Main window shutdown closes Settings and the library controller. [Settings information architecture](../ux-settings-information-architecture.md)
- Extend the existing Fusion palette in `qml/ScaffoldWindow.qml` to app-owned windows, controls and popups. Use the system font, solid surfaces, Retina-ready bitmap icons and distinct selection and focus treatments. Check the spec's text contrast in active, inactive, selected and focused states, and verify disabled controls remain identifiable. Keep layout changes immediate. Verify Increase Contrast, Reduce Transparency and Reduce Motion on the target Mac. macOS-managed title bars and menus follow system presentation. [Dark appearance](../ux-gui.md#dark-appearance)

## Commands and focus

Bind each command by its [canonical action ID](../ux-actions.md#action-catalog). Have menus, controls and shortcuts use the same availability check and handler, including a check at invocation. Route both the Search row and its menu item through `open_search`. Give each shortcut one dispatch path and preserve the standard macOS editing and window commands.

| Active context | Commands in P1-M5 |
| --- | --- |
| Main window, including inline library setup | Seven destination commands, **Open Settings** (Command–Comma), the three bottom pane tab commands and **Collapse bottom pane** while expanded. **Open Google Photos** is disabled. |
| Settings | **Open Settings** raises the existing window. Main window commands are inactive. |
| Library confirmation | The dialog owns confirmation, cancellation and focus. Shell commands are suspended. |
| Synthetic search preview | **Find photos** (Command–F) focuses the query field and preserves its text and results. The preview keeps its own window and worker. |

Enable live **Find photos** in P1-M17 when a query field exists in the main window. Enable other feature commands when their destination supports them.

Keep focus scoped to each visible region. A navigation action retains focus in the sidebar when invoked there. Closing a temporary surface returns focus to its trigger or a stable control in the same region. Tab and Shift–Tab follow the visual order, and arrow keys move within the sidebar, bottom pane tabs and Settings categories. Pair visible labels with accessible names. Expose selection separately from focus and name the icon-only Settings control and the resize divider using the [UX glossary](../ux-terms.md).

## Local library setup and recovery

Keep one `LibraryController`, the startup check, periodic readiness check and close hook in `qml/Main.qml`. Reuse `LibrarySetup.qml` in the content pane and `LibraryConfirmation.qml` for consent. The shell keeps the selected destination while setup occupies the content pane. The controller remains the authority for verified library access, including invalidation during a recheck and rejection of stale or closed-receiver results. A passive check can leave the displayed state at `ready` while access is suspended. Use controller commands for retry, password submission, confirmation and cancellation. [P1-M4 architecture](milestone-04-local-library-connection-architecture.md)

Make focus and dialog opening explicit in the shell integration. `LibrarySetup.qml` currently requests focus when a field or button becomes visible and opens the consent dialog when its loader becomes ready. Gate those effects on startup or an owner-initiated recovery in the active main window. When Settings is active, keep a pending setup action inline until the owner returns and chooses it.

| Event | Presentation and focus |
| --- | --- |
| Startup check or owner action | Show checking inline. Focus the password or retry control when available in the active main window. Show consent only for the current controller outcome, with Cancel focused initially. Use **Continue…** to open a pending consent dialog. |
| Passive check finds a block | Update content and Problems without opening a dialog or activating the main window. Preserve the destination, bottom tab and any focus that remains visible. If the active main window loses its focused control, focus the selected sidebar row. |
| Owner acts on a Problems entry | Focus the corresponding inline recovery control, such as the password field, **Retry**, or **Continue…**. Route the next action through the existing setup controls. |
| Ready, canceled or closed | Clear password input on submit or when leaving password entry. On ready, restore the selected destination and move focus to its sidebar row if the recovery control disappears. On cancellation, show the existing retry state. Keep manual **Recheck** reachable from the ready library status through the controller's foreground retry path. |

## Bottom pane

Place the pane beneath the entire middle row. Start collapsed with Activity selected and the tab strip visible. Selecting a tab expands the pane. Provide **Collapse bottom pane** in the strip while expanded and through the menu. Preserve the selected tab, each tab's scroll position and the owner's requested expanded height across destinations and collapse. Clamp the rendered height to leave room for the tab strip, its content and a usable workspace above. The top divider supports pointer dragging and Up and Down Arrow with the same bounds and exposes its current size to accessibility. Move focus to the selected tab when collapse hides the focused element.

| Tab | Data in P1-M5 |
| --- | --- |
| Activity | Keep up to 200 entries in memory with a timestamp, severity label and message for each meaningful change in settled library outcome. Skip progress states and repeated settled outcomes, including failed retries with the same reason. Append in arrival order. Follow new entries when already at the end. Elsewhere, preserve the first visible retained entry and its offset when trimming old rows. Keep diagnostic file logging independent. |
| Jobs | Show an empty state. P1-M7 supplies real queue rows, progress and job controls. |
| Problems | Show one unresolved entry when a settled outcome requires owner action, including password, consent, canceled setup or a failure. Keep the entry during a retry, disable its action while checking and replace its text if the outcome changes. Clear it on ready. The strip shows the library summary and includes the nonzero count in the visible and accessible Problems label. |

Map controller outcome codes to allowlisted display messages and keep the setup target and other payloads out of Activity and Problems. Use a generic message for unrecognized outcomes. Announce a new or changed unresolved block once, without moving focus or announcing routine health checks. The initial expanded bottom pane height is 222 logical pixels and the initial list width is 340 logical pixels, matching the archived prototype. [Bottom pane behavior](../ux-gui.md#bottom-pane) · [HTML UX prototype](../archive/prototypes/README.md)

## Delivery and verification

1. Read the [required skills](../../AGENTS.md#required-skill-usage) before implementation and verification. Prove native menu roles, editing and window commands, and single shortcut dispatch in the running macOS app using the existing launch workflow. Exercise Settings-active and modal contexts early. Record any native integration blocker before adding tooling.
2. Build the shared window, navigation and Settings. Wire the P1-M4 flow into the content pane. Use a deterministic controller substitute for passive outcomes, owner intents and focus. Retain the existing bridge tests for stale and closed-receiver delivery and the preview regression tests.
3. Add bottom pane sizing, keyboard behavior, Activity and Problems. Use Qt Quick tests for both layout axes, constraints, restoration, collapse focus, deduplication, bounded history and problem clearing. Use synthetic list and history content where needed to test geometry and scrolling.
4. Run `make check`, build and lint the QML module, and run `qmltestrunner -input tests`. Use the [Peekaboo workflow](../contribution-guide.md#gui-verification-with-peekaboo) and a [disposable local library](../contribution-guide.md#test-data) on the target Mac. Verify native shortcut dispatch, full screen, VoiceOver and live library recovery in the running app. Record automated and target Mac evidence in the [completion checklist](milestone-05-main-window-shell-overview.md#completion-checklist).
