# P2-M32 — Background updates architecture

Status: Active

While an update runs, report the app window to Qt as visible, so that Qt keeps drawing the Google Photos page.

[Overview and checklist](milestone-32-background-updates-overview.md)

## Cause

Qt stops drawing a window that is covered or minimized. Scripts and timers in the page keep running at full speed, but animation frames stop and transitions never finish. The [playback script](../../src/viewer-playback.js) waits for the next item to reach the center of the page, and the driver gives up after 24 seconds. The Info panel has 3 seconds to open, so a slow panel would lose details without stopping the update.

This was measured on a local page. It has not been confirmed that the real site stalls for this reason.

## Approach

Qt decides whether to draw from two answers of the macOS window: `occlusionState`, which reports a covered window, and `isVisible`, which is false for a minimized one. [`keep_drawing`](../../src/keep_drawing.mm) overrides both for one window while an update runs, then posts the notification that makes Qt read them again.

- **One window.** The overrides are added to Qt's window class and change the answer only for the kept window.
- **Dock icon.** macOS restores a minimized window on a Dock click only if no window is visible. The override gives the real answer while the app handles that event.
- **App Nap.** An `NSProcessInfo` activity keeps macOS from slowing the app down, and allows idle system sleep.
- **Lifetime.** [`GooglePhotosBrowser`](../../qml/GooglePhotosBrowser.qml) asks for drawing while the page is attached and the slideshow is in any state but paused. Pausing and stopping count as running, because a sent **Next** must still settle. Destroying the browser ends the request.

| Alternative | Result |
| --- | --- |
| Request page snapshots on a timer | Rejected. It didn't restart drawing. |
| Override `occlusionState` alone, as the [native test helper](../../scripts/test_native_background.m) does | Rejected. A minimized window still stopped drawing. |
| Advance without animation | Kept as a fallback if the live check fails. It depends on how Google Photos behaves. |

## Collected details

The slideshow already reads these for each item, and this milestone doesn't change them:

- From the Info panel: file name, description, dimensions, capture time with its offset, and map location.
- From the downloaded photo: GPS location, format and dimensions.

Takeout evidence takes precedence under the [existing rules](../archive/phase-1/milestone-10-update-library-architecture.md#match-viewer-items).

## Testing

- The browser suite checks when the page asks for drawing.
- Offscreen Qt has no macOS window, and the native test helper already reports every window as visible. Measure `src/keep_drawing.mm` in a separate Qt app without that helper, on a page that counts frames and transitions.
- The live check needs the owner's signed-in account.
