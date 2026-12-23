# P2-M4 — Import Photos GUI Polish

Status: Done

Polish **Import → Import Photos** with full-width account entry, manageable recent-account and recent-folder lists, and compact information overlays. Make it quicker to fill in the setup for another Takeout import.

## Scope

- **Google account.** Give the account field the full usable width of its card. Put a **Recent accounts** disclosure control beneath it. Selecting an expanded row fills the account field. Preserve Gmail display conventions and inline completion.
- **Takeout export.** Keep the selected export field and **Choose Export…** button on their row. Add a **Recent folders** disclosure control underneath. Selecting a folder checks it through the same export-selection path as the system picker. Remember successfully checked extracted folders across app sessions, most recently selected first.
- Both disclosure controls start collapsed when the app launches. Give them matching dark surfaces, disclosure indicators, a compact list of selectable rows, and a **Clear all** button with a bitmap trash icon and text at the top right. Put an icon-only bitmap trash button at the right end of each row. Clearing an entire list requires confirmation. Removing an individual entry takes effect immediately.
- Move “Applies to photos removed before this import is queued.” and “Remote AI calls count toward this limit. Local AI calls are unmetered.” into bitmap information overlays beside the **Import options** and **AI call budget** headings. Keep the checkbox, limit, and estimate visible.

## Behavior

- Recent accounts continue to come from accepted imports in the current library. Removing an account from recents persists across reopening and removes its inline completion. A later accepted import for that account makes it recent again. Deleting the last visible Import History entry continues to remove its suggestion.
- Recent folders are local app preferences shared across library openings. Remember a folder after successful selection and validation, including when the owner has yet to start the import. Reusing a folder moves it to the top. Archive and multipart selections continue through the picker.
- The two lists are independent. Clearing or removing a recent entry only changes suggestions. The currently entered account, selected export, import history, queued jobs, imported media, and files on disk are preserved.

## Completion checklist

- [x] The account field spans the card's inner width. Both lists are initially collapsed, open independently, and have matching headers, row spacing, bitmap actions, and useful empty states.
- [x] Selecting a recent account fills the field, retains full-address matching and abbreviated Gmail display, and preserves existing inline completion behavior. Case variants are deduplicated.
- [x] Account row removal and **Clear all** persist across refresh and reopening the library and app. Removed accounts no longer appear in completion. A new accepted import restores that account to recents. Import History visibility and job state are preserved, including for unfinished imports.
- [x] Selecting a checked recent folder fills the existing export field and follows normal validation and Start Import readiness. Reselecting a folder promotes it without duplicating it. Same-named folders at different paths remain distinguishable.
- [x] Folder selection, individual removal, and **Clear all** survive an app restart alongside existing Settings preferences. Canceled, failed, stale, and archive selections do not add recent folders. A missing or inaccessible recent folder shows the existing selection error and can be removed or replaced.
- [x] Canceling either clear confirmation keeps its entries. Removing suggestions keeps the current account and export drafts. Persistence or library errors are visible and recoverable. Controls preserve the existing unconfirmed-start retry contract.
- [x] All four information buttons open the corresponding explanation, with a single overlay visible at a time. Overlays fit the available window and dismiss normally. The two relocated explanations are available from the new buttons and the compact cards retain usable controls.
- [x] At the production minimum 1500 × 900 window and a wider size, both collapsed and expanded layouts keep the cards and **Start Import** reachable. Long lists scroll within a bounded area, long account names and paths remain readable, and row selection and deletion have distinct hit areas.
- [x] Record preference, library history, controller and Qt Quick coverage, applicable aggregate checks, and a native Peekaboo walkthrough with disposable data, including stored data after a restart and overlay placement. On 2026-12-24 the owner moved the remaining native checks of **Clear all**, list scrolling and the display after a restart to [P2-M6](../../phase-2/milestone-06-import-activity-statistics-overview.md#completion-checklist), which replaces these lists.

[Architecture and delivery](milestone-04-import-setup-polish-architecture.md)

## Validation evidence

- The final native-access `make check` passed all 15 automated suites (454 passed, 76 skipped), formatting, Clippy, documentation links and architecture boundaries. Report: `target/test-runs/run-ft6af887/report.json`. The focused Import Qt Quick suite passed 47 checks with one existing exemption. The folder store tests cover first use, database reopen, deduplication, order, individual and bulk removal, preservation of Settings, migration and refusal to modify a newer database. The desktop controller checks cover stale selection replies and account epochs, mutation failure, removal while a selection is pending, and the unconfirmed-start retry.
- The disposable Neo4j `db-history` scenario passed, including removing account suggestions independently of history, replaying an accepted request, accepting a new request for an omitted account, and clearing suggestions across reopening. Report: `target/test-runs/run-vu40hg5w/report.json`.
- `make dev-build` and individual `qmllint` checks of ImportSetup, ImportPanes and RecentImportList passed. The initial sandboxed core and native media checks encountered the existing Geoapify accounting and macOS media failures, which passed with native access in the final aggregate.
- Native Peekaboo captures in `target/m4-captures/` show both lists initially collapsed at the 1500 × 900 content size, then expanded with two accounts and six same-named folders distinguished by paths. The account field spans the card. Selecting the second account and a recent folder populated the inputs, promoted the folder, and enabled Start Import. Removing the selected account and folder preserved both input drafts. Both information overlays opened independently, and switching from Import options to AI call budget closed the first overlay. The expanded layout and budget overlay remained within the 1700 × 900 content size. See `collapsed.png`, `both-expanded.png`, `folder-selected.png`, `account-removed.png`, `options-help.png`, `budget-help.png`, and `wide.png`.
- Restarted the disposable app and read its stores after restart. SQLite retained the five expected folders in order, and the library retained all four import jobs with only the second account eligible for recents. The synthetic data and app were cleaned up. The native GUI capture of the relaunched app was blocked by the locked macOS session. Native Clear all confirmation and actual wheel scrolling remain unverified (Peekaboo refused background scrolling for this Qt target). The Qt Quick tests qualify both lists' Clear all acceptance/cancellation, initial collapse state and bounded list scrolling to the final row. P2-M6 now covers these native checks on the dialogs that replace the lists.
- Keyboard navigation and accessibility retain the existing P2-M28 test exemptions. Live AI and unrelated disposable scenarios were outside this milestone's scope.
