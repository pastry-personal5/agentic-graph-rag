# P2-M3 — Import and Update Progress

Status: Done

Redesign the selected job in **Import → Import History** so the owner can see what the import is doing, act on it, and see its latest photo and generated text. Keep **Update → Update history** and the Google Photos slideshow bar current while an Update library session runs.

## Scope

- Use cards for import progress, recent activity, and AI usage. Group Problems and Duplicates in two compact cards below the main progress cards, each with its own scrollable list and small, scalable text.
- Add bitmap information buttons to explain progress, AI usage and the two kinds of recent activity. Each opens a short overlay next to the button.
- Show the latest eligible photo committed by the selected import and the latest title and description pair saved by that import. Identify the text's source when it differs from the photo preview. Keep the description compact and independently scrollable.
- Show live updates for committed entries, saved descriptions, usage and report availability. Preserve the existing Import History entry points, job controls and report paging.
- Refresh foreground Update library progress after each committed slide, before Describe or the playback wait for the next slide. Show the running session's playback phase and committed counts in the slideshow bar and its matching Update history entry. The slideshow bar follows the active session when the owner selects an earlier history entry.

## Completion checklist

- [x] The selected job's phase, committed entry count, saved description count and call usage update while the view is open, including while Describe is slow. Counts distinguish successful descriptions from failed items.
- [x] The progress card explains that a full entry bar means all known export entries are committed. The phase remains visible during verification, Describe or other settlement. Stop, Resume and existing recovery actions appear in the relevant states.
- [x] Bitmap info buttons open the right explanation, one overlay at a time. Test placement and dismissal at the minimum window size.
- [x] Recent Activity shows the latest eligible committed photo thumbnail and the newest saved title and description pair for the selected job. Their source identities are clear when they differ. Delayed text, absent thumbnails, empty results, removal and job or library switches have clear states.
- [x] A long description wraps and scrolls without moving the controls or interrupting the reader when newer text arrives. Cards stack at narrow content widths.
- [x] Long Problems and Duplicates reports scroll independently in their cards. Headings and counts stay visible, text remains legible at compact and larger sizes, and loading another page preserves the row being read.
- [x] Each committed Update slide appears in the active session's progress and the slideshow bar during the run, including while the next download, Describe request or report read is pending.
- [x] Update progress reflects playback and session states, including pausing, paused, resuming, stopping and terminal outcomes. Reopening the view shows the latest durable checkpoint and settled call counts. Delayed replies from another library opening, session or run cannot replace newer progress or a terminal state.
- [x] Record deterministic workflow coverage for import checkpoints and text provenance, Qt Quick checks for the changed cards and interaction states, and a native Peekaboo walkthrough with a synthetic import.
- [x] Record scripted slideshow coverage with delayed download, Describe and report reads, plus a native check that the slideshow bar and Update history advance during playback and remain correct after switching history selection. The owner exempted the real Google Photos playback run on 2026-12-22 under the long-running live test exemption; the native check stays deferred to P2-M28 live acceptance.

[Design and architecture](milestone-03-import-progress-architecture.md)

## Validation evidence

- `make check` passed formatting, Clippy, documentation and module boundaries. The automated report records 446 passes and 76 skips, including 45 passes in Import Jobs and 23 in Google Photos Browser. See `target/test-runs/run-3fspzclq/report.json`.
- The selected disposable Neo4j suites passed 17 scenarios across import, queue progress, Describe, history, Update, restart and receipt replay. See `target/test-runs/run-v_c6ux28/report.json`.
- The final queue and restart rerun passed three scenarios. The restart fixture observed the first committed checkpoint while playback was still waiting for verification before its next advance. See `target/test-runs/run-e_6pou84/report.json`.
- The focused rerun passed 330 tests across `core` (196), `rust-desktop` (54), `qml-import` (45) and `qml-shell` (35). See `target/test-runs/run-dnaixlhh/report.json`. The scripted slideshow coverage for delayed operations lives in `crates/domain/src/update/tests.rs` — pause and stop cancel in-flight reads and downloads, Describe commits before advancing, the dwell waits per slide and its commit, pause wakes a long dwell, and stopping during a dwell keeps the checkpoint. The controller tests in `src/job_controller.rs` keep the live counter bound to the active run, reject lower steps and stale epochs, and reconcile terminal counts from the persisted session. The Qt Quick card checks live in `tests/tst_ImportJobs.qml` (entry progress with refreshed saved text, exclusive info overlays, independent report scrolling during paging, issue and duplicate states) and `tests/tst_SlideshowBar.qml` (controls follow playback state).
- The Import regressions exercise a full entry bar while Describe is active, source labels when the photo and text differ, preserving text during reading, exclusive help overlays and independent report scrolling during pagination. The Update regressions exercise a slideshow counter that stays with the active run and a controller that rejects stale checkpoints.
- `make dev-build` passed. Targeted QML lint passed on the other changed files. Qt 6.11.2 `qmllint` exited with signal 11 on both the current and unmodified `JobText.qml`. The Qt Quick tests load and exercise that file.
- The native walkthrough completed against the disposable fixture: Neo4j plus oMLX configured, seeded preferences, and two synthetic Takeout exports. The selected completed import showed 8 added entries and 12 problems, with 8 duplicates listed. Captures live in `target/m3-captures/`.
  - All three bitmap info buttons opened the correct explanation overlays, only one stayed open at a time, Escape dismissed them, and the lowest-placed AI Usage overlay stayed fully visible inside the window running at the 1500-pixel production minimum width. See `overlay-progress-session.png`, `overlay-recent-session.png` and `overlay-usage-session.png`.
  - Recent Activity showed the committed photo thumbnail, the newest saved title, the source identity label when the text came from a different item, and the description wrapped inside its own scroll area without moving the controls. See `recent-activity-real.png`. The fixture description fit the viewport, so overflow scrolling is evidenced by the Qt Quick check that feeds a repeated long description, focuses the reader and confirms newer text preserves the open reading position.
  - Problems (12 rows) and Duplicates (8 rows) scrolled independently in both directions with the headings fixed above the rows, and each report reached its bottom while the other held its previous position. See `problems-scrolled.png` and `both-reports-scrolled.png`. Loading another page preserving the row being read is covered by the Qt Quick paging check.
  - The two report cards sit side by side at the minimum window width. See `report-cards-wide.png`. Narrow-width stacking is exercised by the Qt Quick tests, which run in a 700×450 window because the production window minimum is 1500.
- The owner exempted the real Google Photos playback run on 2026-12-22, closing the slideshow item under the existing [long-running live test exemption](../../contribution-guide.md#test-scope-by-milestone) that holds until P2-M28. The scripted coverage recorded above is the acceptance evidence for slideshow behavior, and the native playback check stays deferred to P2-M28 live acceptance.
