# P2-M32 — Background updates

Status: Active

Keep an update running, and keep saving Google Photos details, while the app window is covered by other windows or minimized.

[Architecture](milestone-32-background-updates-architecture.md) · [Phase 2](phase-2.md#p2-m32--background-updates)

## Owner decisions

On 2026-12-26 the owner asked for updates to continue while the window is hidden by another app or minimized, and approved the plan. The owner also asked that the slideshow collect the metadata that Google Photos shows. It already does, so this milestone keeps that working while the window is hidden. [Collected details](milestone-32-background-updates-architecture.md#collected-details)

## Scope

- Keep the page drawing while an update runs and the window is covered or minimized. Stop doing so when the update pauses or ends.
- Keep macOS from slowing the app down during an update, and let the Mac sleep when idle.
- Keep every account, item and adjacency check, and the existing time limits.

Closing Google Photos or opening another page in the app still stops the update. Mac sleep, a locked screen and **Hide** (Command-H) are not covered. An update kept running with the window on another desktop, but only one run shows this. Camera model, lens, exposure, albums, people tags and place names are not collected.

## Completion checklist

- [x] A page keeps drawing and finishing animations while its window is covered and while it is minimized, and stops again when the request ends.
- [x] A click on the Dock icon still restores a minimized window during an update.
- [x] The request follows the slideshow: on while it runs, off when it is paused, ends, or the page is hidden or closed.
- [ ] The applicable [required validation](../contribution-guide.md#required-validation) passes, and the user guide and product behavior describe the change.
- [ ] With the owner's account, short updates with the window visible, covered and minimized save the same kinds of details, with no added “Could not read Google Photos details” problems.

## Evidence

Recorded on 2026-12-26.

- `src/keep_drawing.mm` was compiled into a small Qt 6.11.2 app with a page that counts frames and transitions. A visible window drew about 60 frames a second.

  | Window | Without the request | With the request |
  | --- | --- | --- |
  | Covered | 0.4–0.8 frames a second, no finished transitions | 48–60, all transitions finished |
  | Minimized | 0.4 frames a second, no finished transitions | 54–55, all transitions finished |

- In the same app, a simulated Dock click restored a minimized window during the request. A first version failed this check, and the override was corrected. An app hidden with Command-H still stopped drawing.
- The app process used 4–8% of one processor core while drawing in the background and about 1% when it had stopped. This leaves out the web page's own processes.
- `make check` passed, including the new browser test. Report `target/test-runs/run-uresw_vg/report.json`.
- `make test-focused SUITES=native` passed three suites and failed `native-navigation`, because the Search screenshot was identical to the Status one before it. Report `target/test-runs/run-gcz5mb3b/report.json`. The cause wasn't found. That suite never opens Google Photos, so the new native code didn't run. The same switch then gave correct screenshots eight times out of eight, and one more run of the suite passed. Report `target/test-runs/run-jhryhctu/report.json`.
- The owner ran two real updates with this build. No automated check covers this, because it needs a signed-in account.
  - From 18:42 the update visited 27 items in 7 minutes, about 15.8 seconds apart, and was still running. It sent three **Next** steps in the 50 seconds that the window was seen minimized, and 19 in the 5 minutes that it was about 90% covered. The Info panel was read and a download was started for all 27 items.
  - Later in the same update, the window was off the screen for the 98 seconds recorded. It was neither minimized nor hidden, so it was most likely on another desktop. Six more **Next** steps were sent at the same pace, and all six items had their Info panel read and a download started.
  - At 19:07 the same update had visited 96 items without an error, and the window was minimized. No gap between items was longer than 17.5 seconds. The trace shows the Info panel read and the downloaded file checked for all 96.
  - The run from 18:28 stopped with “Google Photos did not settle on the next item” after 11 items. The app had been brought to the front and clicked shortly before. It wasn't traced, and the cause is unknown.
- **Not checked:** a fully covered window on the real site, and whether the details in the library match between visible and hidden windows.
