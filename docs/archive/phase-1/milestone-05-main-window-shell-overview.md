# P1-M5 — Main Window Shell

Status: Done

Build the dark macOS window that will host the library workflows. The owner can navigate destinations, open Settings, and see and resolve local library connection problems from the same window.

## Scope

- Use the standard macOS title bar, window controls and menu bar. The main window resizes and enters full screen with a minimum size of 1500 × 900 logical pixels. Share a dark appearance across app-owned windows, menus, controls and dialogs. [GUI specification](../../ux-gui.md#dark-appearance)
- Add the full-width toolbar, seven labeled sidebar destinations in the specified order, the optional resizable list pane and the content pane. Give each destination a clear empty state while its feature is pending. Show **Open Google Photos** with its label and bitmap icon, disabled until the viewer milestone. [Main window layout](../../ux-information-architecture.md#main-window-layout)
- Use shared actions for navigation, Settings and bottom pane commands. Open or raise one separate dark Settings window from the gear, app menu or Command–Comma. Provide the category navigation and defer preference controls. [Canonical app actions](../../ux-actions.md) · [Settings layout](../../ux-settings-information-architecture.md)
- Add the collapsed and expanded bottom pane with Activity, Jobs and Problems. Use real local library status and recovery for Activity and Problems. Show the Jobs empty state until the queue is available. [Bottom pane](../../ux-gui.md#bottom-pane)
- Keep the P1-M4 startup, consent and recovery flow in the content pane and keep the synthetic search preview available through `--search-preview`. [P1-M4 overview](milestone-04-local-library-connection-overview.md) · [Search preview](../../user-guide.md#try-the-search-preview)

Takeout ingestion starts in [P1-M6](phase-1.md#p1-m6--takeout-ingestion), job data and controls in [P1-M7](phase-1.md#p1-m7--job-queue-and-import-controls), and the embedded viewer in [P1-M9](phase-1.md#p1-m9--google-photos-browser). Settings controls arrive with [P1-M12](phase-1.md#p1-m12--settings-and-ai-backends) for General and AI backends, [P1-M21](phase-1.md#p1-m21--web-research) for Web search, and [P1-M24](phase-1.md#p1-m24--keyboard-shortcuts) for Keyboard Shortcuts. [P1-M17](phase-1.md#p1-m17--photo-search) adds live Find photos, and [P1-M22](phase-1.md#p1-m22--ask) adds Ask within Search. The remaining destination workflows follow their [own milestones](phase-1.md#milestones).

The Qt shell follows the archived prototype's dark palette, toolbar and sidebar proportions, bitmap symbols, and underlined bottom tabs. The standalone search preview uses sample photos from the prototype for selected synthetic results. [HTML UX prototype](../prototypes/README.md)

## Implementation prerequisites

P1-M4 is complete. The shell has no dependency on a deferred product choice. Use the existing toolchain and obtain owner approval if implementation requires a dependency or build-tool change. [Owner-approved constraints](../../product-behavior.md#owner-approved-constraints)

## Completion checklist

Follow the [project accessibility scope](../../product-behavior.md#owner-approved-constraints) for P1-M5 acceptance. Use Peekaboo to inspect accessible names, roles, and values and verify keyboard behavior in the running shell.

- [x] Launch the normal app on the target Mac. Verify the toolbar, disabled Google Photos button, sidebar order, default Search selection and content at the minimum size, a larger size and in full screen. Verify the bottom pane spans every column with and without a list pane. With a synthetic list, verify pointer and keyboard resizing, both pane minimums and per-destination width restoration after shrinking and regrowing the window.
- [x] Verify the same selection through sidebar and macOS menu navigation. Open Settings from the gear, menu and Command–Comma, verify one window and check category order, session selection and return focus. Check close and quit with Settings open. Verify native editing in the library password field, shell command gating while Settings or consent owns input, and Command–F focusing the synthetic query without changing its text or results.
- [x] Start with the bottom pane collapsed. Open all three tabs by pointer and keyboard, drag the divider and resize it with arrow keys. Verify height bounds, height restoration after collapse and window shrinkage, per-tab scroll positions and focus after collapse and destination changes.
- [x] With a disposable library, exercise first launch, rejected and accepted passwords, consent cancellation and approval, saved-library reopen, manual recheck and recovery after a failed background recheck. Verify the initialization requires explicit consent. Test passive password and consent outcomes with a deterministic controller substitute, including while Settings is active. Verify that recovery returns to the selected destination and obsolete results have no UI effect.
- [x] Verify the Problems count and recovery action, including the same problem during retry, an updated reason on changed failure and clearing on success. Verify chronological, sanitized Activity entries, deduplication across retries and scroll preservation as the bounded history trims.
- [x] Verify app-owned surfaces under macOS Light, Dark and Auto, including Settings, tooltips and library confirmation. Check contrast, Increase Contrast, Reduce Transparency and Reduce Motion. Verify keyboard order, focus restoration, accessible names and roles, Problems count and both divider values using the [GUI verification workflow](../../contribution-guide.md#gui-verification-with-peekaboo).
- [x] Pass [required validation](../../contribution-guide.md#required-validation), record automated and target Mac evidence here, and update the [user guide](../../user-guide.md) for the available shell and recovery controls.

## Acceptance evidence

- On macOS 27.2.1 with Qt 6.11.2, `make check` passed with 12 desktop tests and four core tests. QML lint passed and Qt Quick Test reported 19 passing cases. Shell tests covered pointer and keyboard resizing, pane size restoration, focus, Settings command gating, manual recheck dispatch, passive recovery, and Activity retention and deduplication.
- Peekaboo verified the dark main and Settings windows, native menu selection of Browse, Settings category navigation, and the single Settings window opened by Command–Comma. Native menu commands were disabled while Settings or the library confirmation owned input. Closing Settings restored the main window commands. The native full-screen command filled the display, and the expanded pane exposed its resize value to Accessibility, where increment changed it from 260 to 284 logical pixels. In the preview, Command–F focused the existing query without changing its three results.
- A disposable Neo4j 2026.11.0 instance exercised a rejected password, explicit initialization consent, cancellation and retry, successful initialization, and saved-library reopen through Keychain. A passive recheck showed a permissions problem while Settings stayed open. Recovery restored Browse and cleared the problem.
- For the prototype styling pass, Peekaboo captured the Qt main and Settings windows and the synthetic preview with the selected coast photo. `make check`, QML lint, and 20 Qt Quick test cases passed. The prototype palette's primary and muted text pairs measured at least 8.47:1 against their corresponding surfaces.
- Peekaboo captures of the synthetic shell showed dark app surfaces under macOS Light, Dark, and Auto in the main window, Settings, the Settings tooltip, and library confirmation. Increase Contrast strengthened separators and focus outlines. Reduce Transparency left the surfaces solid. With Reduce Motion enabled, the bottom pane expanded and collapsed immediately and reopened at 222 logical pixels. The original macOS preference was restored afterward.
- Keyboard and Peekaboo checks covered sidebar and Settings category focus, focus restoration on close, initial Cancel focus in library confirmation, and recovery focus on Retry. The native accessibility tree reported `Problems (1)` and slider values of 340 and 222 logical pixels for the list and bottom dividers.
- Closeout validation passed with 12 desktop Rust tests, four core Rust tests, and 20 Qt Quick Test cases. `make dev-build` and QML lint passed. `make check` skipped the opt-in disposable Neo4j test. Live Neo4j acceptance came from the earlier disposable instance run.
