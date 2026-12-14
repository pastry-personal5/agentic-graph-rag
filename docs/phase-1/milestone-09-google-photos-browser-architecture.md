# P1-M9 — Google Photos Browser Architecture

Status: Done

Keep the embedded browser and its session in the desktop layer. The core decides what a page address and a bounded page reply mean, so those rules can be tested without a browser.

## Files

| File | Responsibility |
| --- | --- |
| `crates/agentic-graph-rag-core/src/viewer.rs` | Page classification, reply validation, account matching and viewer states. No Qt types. |
| `src/webengine.rs` | CXX-Qt bridge for `QtWebEngineQuick::initialize()` and the startup override checks. |
| `src/viewer_controller.rs` | `ViewerController`, which owns the profile paths and lock, the epochs and the current state. |
| `src/viewer-probe.js` | The read-only page script, embedded with `include_str!`. |
| `qml/GooglePhotosBrowser.qml` | Browser view, profile, request handlers and the status row above the page. |
| `tests/tst_GooglePhotosBrowser.qml`, `tests/viewer_server.py` | Policy fixtures against loopback servers. |

`build.rs` adds the `WebEngineQuick` Qt module and registers the new bridges and QML file. `qml/Main.qml`, `qml/MainWindow.qml` and `qml/MainMenu.qml` connect the browser to the shell. No new Cargo dependency is needed. Gate the Rust modules and Qt module to macOS like the library modules.

## Startup and profile

- Call `QtWebEngineQuick::initialize()` before creating `QGuiApplication`.
- Before that call, and before the log worker starts a thread, remove `QTWEBENGINE_REMOTE_DEBUGGING`, `QTWEBENGINE_CHROMIUM_FLAGS`, `QTWEBENGINE_DISABLE_SANDBOX` and `QTWEBENGINEPROCESS_PATH` from the environment. Exit with a message if the arguments contain `--webEngineArgs`, because Qt passes everything after it to Chromium. Both routes opened a debugging port in a [local check](#verified-qt-behavior).
- Store the profile in `browser/profile` and the cache in `browser/cache` under the app settings directory. `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` already redirects that directory, which keeps fixture sessions separate. The profile is shared by every library opened from it.
- Create each directory with `settings::private_directory`. Chromium creates some files, such as `Visited Links`, with mode 0644, so the owner-only parent directory is the protection. The profile holds live session cookies. Never copy it into a library, log or backup made by the app.
- Hold `settings::lock_file` on `browser/browser.lock` until the app exits. Two app copies must not write one Chromium profile.
- Create the profile with `WebEngineProfilePrototype`, setting its name, both paths and `persistentPermissionsPolicy` to ask every time. If the directories, lock or `instance()` fail, report `unavailable` and create no view. Qt's default profile would load Google without the saved session.
- Keep Qt's user agent. If Google refuses the embedded browser, record the blocker for the owner and do not disguise the browser. App-initiated OAuth is outside this milestone. [Google OAuth policy](https://developers.google.com/identity/protocols/oauth2/policies#use-secure-browsers)

## Page policy

`viewer::classify(scheme, host, port, path)` returns `Outside`, `SignIn`, `Timeline`, `Item(id)` or `Other { item }`. The desktop parses the URL with `QUrl` and passes its parts. Every comparison is exact, requires `https` and the default port, and rejects user information.

| Page | Match |
| --- | --- |
| `Timeline` | `photos.google.com` with path `/` or `/u/<n>/` |
| `Item(id)` | `photos.google.com` with path `/photo/<id>` or `/u/<n>/photo/<id>`. The ID is 1 to 256 characters from `A–Z`, `a–z`, `0–9`, `_` and `-`. |
| `Other` | Any other path on `photos.google.com`, including album, shared, search and archive pages. `item` is true when the path opens an item. |
| `SignIn` | `accounts.google.com`, its Korean domain `accounts.google.co.kr`, the signed-out landing page `www.google.com/photos/about/`, and the sign-in redirect `accounts.youtube.com/accounts/SetSID`. Other origins found during [qualification](#delivery-order) are added here. |
| `Outside` | Everything else |

- In `navigationRequested`, reject a main-frame request whose page is `Outside`. Qt sends this signal again for each redirect. Leave subframes alone, because Google's pages embed their own. Show the blocked host in the status row and keep the current page. A request from an active `SignIn` page to `https://myaccount.google.com` on the default port, without user information, returns the browser to Google Photos after the refusal. Google uses that destination when sign-in has no return address.
- In `newWindowRequested`, never open a window. If the owner started the request and its address is allowed, load it in the current view, since account pages may open a new tab. Otherwise ignore it.
- Deny every `permissionRequested`. Cancel every `downloadRequested` in P1-M9. [P1-M10](milestone-10-update-library-architecture.md#viewer-requests) qualifies a narrow exception for a foreground session’s current photo. Reject `fileSystemAccessRequested`, `desktopMediaRequested`, `registerProtocolHandlerRequested`, `selectClientCertificate` and `fullScreenRequested`. Leave certificate errors unhandled, which rejects them. Handle `javaScriptConsoleMessage` with an empty handler, because page console text can contain private addresses and would reach standard error.
- Start at `https://photos.google.com/?hl=en` on first open. Prefer page structure over label text, since the account language can differ.

Use fixtures for the request handlers with an injected `allows(url)` function that accepts only the fixture origin. Production code has no setting that widens the policy.

## Observation

1. **Epochs.** The controller keeps a document epoch and a route epoch. Advance both when a main-frame load starts, the page process is lost, or the open library changes. Advance only the route epoch when `urlChanged` reports a new address in the same document. Google Photos moves between items with the History API, which sends `urlChanged` and no `navigationRequested`. Each advance clears the current observation at once.
2. **Evidence.** Take the page type and item ID from the URL. Run the probe in `WebEngineScript.ApplicationWorld`, only after a successful load of `Timeline`, `Item` or `Other`. The script checks `location.origin` itself and returns JSON with the address from the element that marks the active account, the displayed item key and whether the item is a photo or video. Other signed-in accounts listed on the page are never read. The script returns no names, links, image data or page text. A failed load can leave the requested address in `view.url` while an error page is shown, so the address alone never permits a script.
3. **Reply.** Send the raw reply to the controller with the epochs captured at dispatch. Discard it if either epoch has advanced. A missing account is retried until the time runs out, because it can appear after the item. `viewer::Reply::parse` accepts at most 4 KiB, the exact field types, at most one address and a valid item ID. Treat anything else as an unsupported page.
4. **Account.** Normalize the address with `import::Account::new` and compare its `key` with the accounts in the open library. A missing address, or more than one element marking the active account, means `account_unclear`. The `/u/<n>` number, display name, picture and profile name identify nothing. Dots and plus tags stay significant, matching the import rule.
5. **Item.** The displayed item key must equal the ID in the URL. Accept the observation after two consecutive equal replies 250 ms apart. Retry every 250 ms for up to 15 seconds, then report `unsupported`. An unknown media kind does not block verification.

Use the account list that `BrowseController` already publishes, and extend its polling condition to run while the browser is open. An account appears there once an import has committed media. [P1-M10](milestone-10-update-library-architecture.md#setup) checks that the initial import finished.

## Viewer states

The status row shows the current host and one state as plain text. Evaluate the states in this order. Add the labels to [UX terms](../ux-terms.md) during implementation.

| State | Text |
| --- | --- |
| `unavailable` | Google Photos is unavailable. Quit other copies of the app and check folder access, then reopen the app. |
| `load_failed` | Google Photos could not be loaded. Check your connection, then select Reload. |
| `signed_out` | Sign in to Google Photos. |
| `checking` | Checking the open page… |
| `unsupported` | The app could not read this page. Select Reload or open the item again. |
| `account_unclear` | The signed-in account could not be identified. |
| `account_not_in_library` | *address* has no imported items in this library. If the library needs an upgrade, its accounts are unknown: Upgrade the local library in Import to look for *address*. |
| `no_item` | Signed in as *address*. Open a photo or video to choose where an update starts. |
| `wrong_context` | Open this item from the main Photos timeline. |
| `verified` | *address* · Photo, Video or Item open |

`verified` carries `Observation { account_id, item_id, kind, document, route }`. P1-M10 receives this value, or the `account_unclear` state below. That state keeps the page type and any item ID. Only a settled `Item` page is eligible for P1-M10 to ask the owner to [confirm the account](milestone-10-update-library-architecture.md#setup). Album, shared and search items stay ineligible. No confirmation can replace a different address that was read from the page.

The log records state changes as static codes only.

## Main window

- **Cover the workspace.** Load the browser once, on first open, as an opaque item above `Workspace` in the same area. Disable `Workspace` beneath it. Setting `Workspace.visible` to false would unload its list pane and lose Browse scroll and focus.
- **Hide and retain.** Closing sets the view invisible and mutes it. The page and its observation stay alive, and the browser cannot take focus. Do not freeze or discard the page.
- **Availability.** **Open Google Photos** follows `mainCommandsAvailable` and requires a ready library, since library setup uses the same area. If the library stops being ready, hide the browser so recovery is visible.
- **Closing.** Only owner navigation closes the browser. This covers **Close Google Photos**, choosing a destination, **View progress**, **New import** and reveal in Browse. A job starting on its own can update Import underneath, so `onStarted` must not close the browser or move focus.
- **Focus.** Remember the focused item on open and restore it on close, as Settings does. Fall back to the destination's existing focus function.
- **Menus.** Add **Close Google Photos** to Navigate, so the keyboard can leave the page even if the page keeps Tab. Both commands use the IDs in the [action catalog](../ux-actions.md#action-catalog). The Edit menu acts only on `TextInput` today and is disabled inside the page. While the page has focus, send Undo, Redo, Cut, Copy, Paste and Select All to the view with `triggerWebAction`.
- **Recovery.** Offer **Reload** beside the status. After a lost page process, wait for the owner to select it. An automatic reload could loop.

## Delivery order

1. **Startup.** Add the Qt module, bridge, override checks, directories and lock. Unit test the argument check and the unsafe and locked directory cases. Confirm debug and release startup.
2. **Policy.** Write `viewer::classify` with its tests, then the browser item and its fixtures. The fixture suite skips when `tests/viewer_server.py` is not running, so `qmltestrunner -input tests` still works alone. Acceptance needs a run with no viewer skips.
3. **Live qualification.** Before writing the probe, have the owner sign in to both accounts. Record the exact origins used for sign-in, account switching, sign-out and the signed-out landing page. Check whether passkeys work with device permissions denied. Find which element exposes the account address and item key on the grid and item pages, and whether an account switch always loads a new document. Record sanitized structure only. Also check these points:
   - With both accounts signed in, exactly one element marks the active account and exposes one address.
   - A bare `/photo/<id>` address means the main timeline. Compare one item opened from the grid, from a direct link and from a memory. If they share an address but differ in context, add the page evidence that separates them before accepting `Item`.
   - The passkey dialog from `webAuthUxRequested` works and stays legible in the dark interface.
4. **Observation.** Add reply validation, account matching, the controller and the probe. Build synthetic pages from the recorded structure.
5. **Main window.** Connect the toolbar, menus, overlay, focus and account polling. Extend `tests/tst_MainWindow.qml` with a stub browser.
6. **Docs and evidence.** Add Qt WebEngine and the fixture command to the [contribution guide](../contribution-guide.md), the profile location and sign-out to the [user guide](../user-guide.md), the confirmed origins to the [trust boundary](../software-architecture.md#trust-boundaries), and the new labels to UX terms.

Stop after step 3 and report to the owner if Google refuses sign-in, or if an account switch can happen without a page load. If the page never exposes an address, deliver the browser with `account_unclear` and record that P1-M10 depends on owner confirmation.

## Handoff to Update library

P1-M10 reads the current `Observation`, asks for a fresh probe before each use, and checks the epochs again when the reply arrives. A restored session is unverified until a probe succeeds. A hidden page reports itself as hidden, which can pause Google's rendering. P1-M10 must qualify traversal while the browser is closed.

## Verified Qt behavior

Checked on 2026-12-13 with Homebrew Qt WebEngine 6.11.2 on the target Mac, using synthetic pages on loopback servers. No Google page was opened.

| Check | Result |
| --- | --- |
| `pushState` and `replaceState` | Changed `view.url` and sent `urlChanged`. Sent no `navigationRequested` or load signal. |
| Redirect to a rejected address | Sent a second main-frame `navigationRequested`. Rejecting it kept the previous page. |
| Untrusted certificate | Rejected without a handler. `view.url` became the failed address. |
| Isolated script world | A page variable was visible in the main world and undefined in `ApplicationWorld`. |
| Hidden view | Scripts still ran, the lifecycle stayed active, and the page reported `hidden`. |
| Debugging port | Opened with `QTWEBENGINE_REMOTE_DEBUGGING`, with `QTWEBENGINE_CHROMIUM_FLAGS`, and with `--webEngineArgs`. Stayed closed without them and with a bare `--remote-debugging-port` argument. |
| Qt Quick tests | A `WebEngineView` loaded pages under `qmltestrunner` with the offscreen platform. |
