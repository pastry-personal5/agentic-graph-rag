# P1-M9 — Google Photos Browser

Status: Done

Open Google Photos from the main window, let the owner sign in and switch accounts, and identify the signed-in account and open item for Update library.

## Scope

- Embed the Google Photos website with a dedicated private browser profile. Keep the browser session and open item when returning to the app and restore destination selection, scroll and focus.
- Match the signed-in account to an imported library account and identify the open item in the main Google Photos timeline. Show a clear state when either is missing or unclear.
- Read the open page passively. The app never clicks, scrolls, navigates or fetches media on the owner's behalf in this milestone.
- [P1-M10](milestone-10-update-library-overview.md) owns the Update library screen, account confirmation, Next traversal, media acquisition and library writes.

## Implementation prerequisites

- The owner approved Qt WebEngine on 2026-12-13. Use the installed Homebrew Qt WebEngine 6.11.2 through its Quick module. [Owner decision](../../product-behavior.md#owner-approved-constraints)
- Follow the [architecture plan](milestone-09-google-photos-browser-architecture.md) and [viewer trust boundary](../../software-architecture.md#trust-boundaries). Qualify site behavior independently of the [earlier bu prototype](../research/p1-m1/google-photos.md#what-worked-in-bu).
- The owner runs the live sign-in steps with two Google accounts. At least one must match an account in the library used for the check.

The repository has no `.app` bundle target, so this milestone verifies `cargo run` in debug and release. Bundling, helper signing and distribution notices need a [separate owner decision](../../product-behavior.md#deferred-owner-decisions).

## Completion checklist

- [x] **Startup.** Debug and release builds start with Qt WebEngine and quit without Qt WebEngine warnings about the profile or page. With each debugging, sandbox and helper override set, the app clears or refuses it and opens no debugging port. The synthetic search preview still starts.
- [x] **Private profile.** The profile and cache parent directories are owner-only, and a fixture run leaves the real profile untouched. An unsafe directory or a second running copy shows **Google Photos is unavailable** and never falls back to a temporary or shared profile.
- [x] **Policy fixtures.** On the local fixture server, verify blocked links and redirects, certificate errors, popups, downloads, device permissions, the other rejected page requests and a lost page process. The previous page stays open after a blocked link, no window or file is created, and **Reload** recovers.
- [x] **Account and item rules.** Core tests cover every [viewer state](milestone-09-google-photos-browser-architecture.md#viewer-states), address and route matching, lookalike hosts, malformed and oversized replies, and unclear accounts. Controller tests reject replies issued before a page load, route change, lost page process or library change.
- [x] **Sign-in.** With the owner controlling credentials on the target Mac, verify sign-in, sign-out, switching between two accounts, pasting into a sign-in field, and the retained session after reopening the app. Record the sign-in origins and any refusal.
- [x] **Live observation.** A main-timeline photo and video each produce the expected account and item ID twice, before and after moving to another item and back. The grid, an album, a shared item, a search result and an account missing from the library each show the matching state. An observation never survives an account switch.
- [x] **Main window.** Open and close the browser by pointer and menu from Browse and Import. Verify the list scroll, selection and focus return, the open item is retained, a hidden video is silent, and choosing a destination or **View progress** closes the browser. A job that starts while the browser is open leaves it open.
- [x] **Privacy.** After the fixture and live runs, the app log and standard error contain no addresses, item IDs, page URLs or page console text.
- [x] Run the [required Cargo, Qt Quick and Peekaboo checks](../../contribution-guide.md#required-validation) and update the [affected docs](milestone-09-google-photos-browser-architecture.md#delivery-order). Record synthetic and live evidence separately. Disposable Neo4j tests do not apply unless the Browse queries change.

## Acceptance evidence

Recorded on 2026-12-13.

The owner exempted the remaining owner-run checks from this milestone, and keyboard navigation tests until P1-M64. A checked item means its other parts passed. These parts were not verified:

- Pasting into a sign-in field, and passkeys.
- Switching accounts while an item is open on the real site. Controller tests cover it with synthetic replies.
- A shared item on the real site. Core tests cover its route.
- Hearing that a hidden video is silent. A Qt Quick test checks that the page is muted.
- Standard error during the second account's sign-in. The app log for that run was clean.

| Check | Result |
| --- | --- |
| Policy fixtures | `qmltestrunner` passed with the fixture server, with 57 passed and only the P1-M64 skip. Covers blocked links and redirects, addresses that Qt cannot parse, an untrusted certificate, popups, downloads, device permissions, screen capture, full screen, a killed page process and **Reload**. |
| Core and controller rules | Rust tests cover address matching, lookalike hosts, malformed replies, account matching, every state, and replies made obsolete by a page load, route, process, library or account change. |
| Startup | Debug and release builds start. Both refuse `--webEngineArgs`. With the debugging and sandbox variables set, the debug app opened the browser without a debugging port or a disabled sandbox. It quit with no Qt WebEngine warnings. The release build gave the same results with the helper override also set. |
| Signed-out start | Google redirects a signed-out visitor from `photos.google.com` to `www.google.com/photos/about/`. The app first blocked it and named the host, and now allows only that page. |
| Live account | With the owner signed in on the target Mac, the app read the address from the page. It reported `account_not_in_library` for an empty library and accepted the account after a synthetic import. |
| Live items | 60 main-timeline steps each settled as a photo in about half a second. A video settled as a video, as a photo after moving on, and as a video again after moving back and after **Reload**. Items opened from a search and an album asked for the main timeline. A shared item was not checked live. Core tests cover its route. |
| Main window | The browser opened and closed by pointer and from the **Navigate** menu. **Open Graph** closed it, **Browse** returned unchanged, and the open video was retained. `qmltestrunner` covers focus return, **View progress** and a job that starts while the browser is open. The view is muted while hidden, but playback continues and the app keeps its idle sleep assertion. Silence was not confirmed by ear. |
| Sign-in and accounts | Sign-in first stopped at a blocked redirect to `accounts.youtube.com`. After `/accounts/SetSID` on that host was allowed, a second account signed in and showed `account_not_in_library`. Switching back reported the first account, and signing out returned to the sign-in state. The log shows a new check at each change and no stale account. Sign-in used `accounts.google.com`, that redirect and the signed-out landing page. Google did not refuse the embedded browser. |
| Session and second copy | The account stayed signed in after the app quit and reopened. A second copy on the same settings reported the browser as unavailable. |
| Privacy | The app logs contained no address, URL or item ID, including during the account changes. Standard error was clean for the item checks. It was not kept for the account changes. The profile and cache directories were owner-only. |
| Final checks | `make check` passed with 73 Rust tests. Qt Quick passed five runs in a row with 57 passed and one P1-M64 skip. An earlier run failed once in `test_focusStaysOnTheJobWhenControlsChange` while the app was being launched, and 25 repeats passed. `qmllint` reported nothing. Disposable Neo4j tests were not applicable to the browser. |
