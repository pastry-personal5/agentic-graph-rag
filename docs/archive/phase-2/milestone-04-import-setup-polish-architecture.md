# P2-M4 — Import Photos GUI Polish Architecture

Status: Done

Extend the existing four-card Import Photos layout. Use a shared disclosure component for the recent lists, the current library's accepted-import records for account suggestions, and the private SQLite preference store for folder recents. [Overview](milestone-04-import-setup-polish-overview.md)

## Layout and interaction

In [ImportSetup.qml](../../../qml/ImportSetup.qml), remove the side-by-side account ComboBox and give `GoogleAccountField` the full `ColumnLayout` width. Keep inline validation and completion feedback near the field. Set the recent accounts control to fill the card below it. Under the export field and picker button, add the corresponding folder control. Keep selection errors and multipart names visible near their field.

Illustrative expanded layout of the top two cards (both lists start collapsed):

```text
 Google account  (i)                    Takeout export  (i)
 ┌─────────────────────────────┐        ┌─────────────────┐ ┌───────────────┐
 │ Gmail name or email address │        │ No export selected│ │ Choose Export…│
 └─────────────────────────────┘        └─────────────────┘ └───────────────┘
 ┌─────────────────────────────┐        ┌──────────────────────────────────┐
 │ ▾ Recent accounts  Clear all│        │ ▾ Recent folders        Clear all│
 │ alice                [trash]│        │ Example Takeout            [trash]│
 │ name@example.org     [trash]│        │ /Volumes/Archive/Example         │
 └─────────────────────────────┘        └──────────────────────────────────┘
```

- Share a QML disclosure-list component with a stable entry key, display text, optional secondary path, and separate select, remove, and clear signals. Register the component and any added chevron bitmap assets in the existing QML resource build. Keep expansion state in the setup view, initialized to collapsed. Each header has a leading right/down disclosure indicator and a trailing trash bitmap with **Clear all**. Both headers remain visible when empty or collapsed. Disable clearing when empty and show a short empty-state label when expanded.
- Use the existing palette, rounded card styling, `ShellButton` and `BitmapButton`. Reuse `icons/trash.png` and its Retina counterpart. Use the existing right/down disclosure triangle convention from the model and capture-date trees. Give each row a selectable main area and an independent trailing trash button. Make hover, active focus, disabled, and error states clear. Bound the list viewport to approximately four visible rows and scroll longer lists independently. Let the setup page scroll normally and preserve the existing responsive one-/two-column card layout. Keep each section usable with either list expanded.
- Use the abbreviated Gmail display label and the normalized full address as the account key. Show the folder basename with its full path as secondary text, eliding long paths with a tooltip containing the full value. Clicking a row selects that entry. Clicking its trash button removes only the suggestion and leaves the current draft intact. Keep the list open for additional actions. Confirm **Clear all** with a list-specific description of the effect.
- Give disclosure controls accessible labels and expanded states, row actions item-specific accessible names and tooltips, and a visible focus ring. After deleting a row, return focus to its disclosure header. Return focus to the account field after account selection. Keep the existing Tab/Right Arrow completion handling in `GoogleAccountField`.
- Add `InfoHelpButton` beside both lower-card headings, using the exact existing explanation text for each. Generalize the existing two-button overlay coordination in `ImportSetup` to all four buttons. Close the current overlay before opening another, follow the existing Escape/outside-click dismissal, and check popup geometry within the available window when the setup scrolls. Update the account and export help to mention their recent lists.

## Recent accounts

The existing `Jobs::import_accounts` query in [crates/library/src/jobs.rs](../../../crates/library/src/jobs.rs) derives suggestions from visible accepted imports, newest first. Preserve that source and ordering. Add a durable optional boolean on import job records to omit a record from the recent-account query. Treat missing values on earlier jobs as false. Independent omission preserves the existing Import History visibility flag and job identities. No backfill is needed.

- Implement single-account removal by normalized account key and clear-all removal for the current library using the existing library-bound transaction path. Mark all matching accepted import records at the time of the transaction, including older entries for an account, so another entry cannot immediately restore the suggestion. Subsequent distinct accepted imports default to eligible. Retrying an existing accepted request preserves its prior omission flag. Keep job-progress property updates from overwriting omission metadata.
- Extend the job worker's command/update flow in [src/job_worker.rs](../../../src/job_worker.rs) and [src/job_controller.rs](../../../src/job_controller.rs). On successful mutation, republish the authoritative existing `accountHistory` setup property. Use the same filtered list for `GoogleAccountField.history`. Continue refreshing on library open, accepted import and history deletion. Fence the mutation and its result to the active library opening and serialize it with other account-history updates. When a commit reply is uncertain, settle by reading the current matching records. Publish failures without reporting an unconfirmed deletion as successful.
- Keep the existing behavior that deleting the last visible Import History entry removes its account suggestion. A removed suggestion does not affect account validity, Status account routing, or the source identity of any job or item.

## Recent folders

Use [crates/ai/src/preferences.rs](../../../crates/ai/src/preferences.rs) and the existing private `preferences.sqlite3` database from [P2-M17](milestone-17-sqlite-preferences-architecture.md). Append a `user_version` migration for an ordered recent-folder table with a unique absolute path and persistent recency order. Earlier databases start with an empty table. Provide transactional list, remember/promote, remove and clear operations. Use the existing private-directory, migration and SQLite transaction behavior. Keep the regular Settings save transaction scoped to its own tables so saving an older Settings draft cannot overwrite newer recent-folder changes.

- Pass the app preferences directory through the desktop startup and job worker wiring. Read the folder list on attach and publish it to Import setup. Serialize preference mutations with folder selection results, keep a last confirmed snapshot on failure, and expose a concise retryable recent-list error. Persist list changes before publishing the successful result.
- Extend the setup JSON with recent-folder entries and the corresponding mutation state. Wire selecting a path from the disclosure list through the same `chooseExport` path as `MainWindow`'s picker, preserving the existing request IDs and selection checking. Remember a folder only after the current setup selection has been checked successfully as `Selection::Folder`. Use the full validated absolute path as identity and move an existing entry to the front. The native picker may also return archive selections, which continue to work through the existing path and do not enter the folder list. Export replacement for an existing job remains a separate flow.
- Revalidate every selected recent folder, including entries from a previous session. Leave the selection empty at launch. A moved, missing, or unreadable path stays in the list until removed, with existing export error feedback on attempted selection. Ignore canceled picker results and superseded validation results. When the owner clears the list or removes a folder while its selection check is pending, suppress the corresponding recent-folder write from that check while allowing normal selection validation to finish. A fresh successful selection can remember the folder again.
- Preserve the start-pending lock for account and export inputs, and disable recent-list mutations during an unconfirmed start. Apply the same guards in the controller. Use the existing `ImportPanes` setup route for all new controller invocations and keep `start` and its durable request payload unchanged.

## Delivery and validation

1. Implement account omission and folder preferences with persistence, error handling, and regression coverage. Extend worker/controller and `StubJobs` setup contracts. Verify migration preserves settings, list ordering, deduplication, failure handling, and restart behavior.
2. Build the shared disclosure list and wire both cards. Move the lower-card explanations into information overlays. Update the existing Qt Quick Import Jobs tests for the new interaction. Include empty, collapsed, expanded, selection, deletion, clear/cancel, pending start, stale checks, long paths, scrolling and all four overlays.
3. Update the active [product behavior](../../product-behavior.md#import-and-timeline-order), [GUI specification](../../ux-gui.md#importing-and-updating-the-library), [information architecture](../../ux-information-architecture.md), [component terms](../../ux-terms.md), and [user guide](../../user-guide.md) with the delivered behavior.
4. Run `make test-quick`, `make test-focused SUITES=preferences,rust-desktop,qml-import`, `make test-focused SUITES=db-history`, and `make check`. Build and lint the affected QML. Verify the changed `db-history` scenario with disposable Neo4j. Unrelated provider and scale suites follow the existing [milestone validation scope](../../contribution-guide.md#test-scope-by-milestone).
5. Use the project [Peekaboo workflow](../../contribution-guide.md#gui-verification-with-peekaboo) with a disposable library and preferences directory. Seed several accepted imports and valid extracted folders, including same-named folders at different paths. Verify both lists collapsed after launch, individual and all-entry deletion, cancellation, selection, field widths, the bounded scrolling list, information overlays at 1500 × 900 and a wider window, and the persisted list state after restarting. Record evidence in the overview and apply the existing keyboard/accessibility test exemptions until P2-M28.
