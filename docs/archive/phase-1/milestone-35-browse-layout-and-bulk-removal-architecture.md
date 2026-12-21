# P1-M35 — Browse Layout and Bulk Removal Architecture

Status: Done

How the new Browse layout reaches QML and the browse controller, and how a **Remove** job reuses single-item removal. Decisions are in the [overview](milestone-35-browse-layout-and-bulk-removal-overview.md#owner-decisions).

## Component names

Add these rows to the [UX glossary](../../ux-terms.md). Labels on icon-only controls are also their tooltip and accessible name.

- **Browse view bar** (`browseViewBar`, `browse_view_bar`). Icon-only strip with **Browse by capture time** and **Browse by Google Photos order**. It replaces the order `ComboBox` in `BrowseTimeline.qml`.
- **Capture date tree** (`captureDateTree`, `capture_date_tree`). Sidebar for capture time with nodes for all accounts, each account, year, month, day and unknown time.
- **Remove selected button** (`removeSelectedButton`, `remove_selected_button`). Labeled **Remove selected from library…**, at the top of the tree and in the list pane header in Google Photos order.
- **Thumbnail list** (`thumbnailList`, `thumbnail_list`). Single-column list pane that replaces the timeline rows.
- **More button** (`browseMoreButton`, `browse_more_button`). Three-dot menu in the list pane header with **Select all**, **Clear selection**, **Review…** and **Remove selected from library…**

Add `remove_selected_from_library` to the [action catalog](../../ux-actions.md#action-catalog). It has no factory shortcut and opens the same confirmation sheet from the tree, the list header and the menu.

## Layout (`qml/MainWindow.qml`, `qml/Workspace.qml`)

- Change the navigation sidebar's `Layout.preferredWidth` from 200 to 160.
- `Workspace` gains two optional components between the navigation sidebar and the list pane: `sideBar`, whose width is its item's implicit width, and `sidePanel`, which has its own resize divider. The panel saves its width in `widths` under the key `<destination>.side`, so `LayoutSettings` restores it with no change.
- Browse fills `sideBar` with the 44-point view bar (`BrowseViewBar.qml`) and, in capture time, `sidePanel` with the date tree (`CaptureDateTree.qml`). Other destinations leave both empty.
- `listMaximum` subtracts the side pane and its divider, so the content pane keeps its 520-point minimum. The tree is 160 to 320 points wide, 200 by default.
- At the 1500-point minimum window width, the 1340-point workspace holds the 44-point bar, a 200-point tree, a 220-point list and two 10-point dividers, which leaves 856 points for the content pane. When the owner widens the tree or the list, the content pane shrinks first, down to 520 points. After that, widening the list narrows the tree, down to 160 points.
- Add `browse_time` and `browse_order` bitmap icons, each with an `@2x` variant, to `qml/icons` and to the icon list in `build.rs`. The remove selected buttons reuse the existing `trash` icon.

## Thumbnail list (`qml/BrowseRow.qml`)

- Each row shows a full-width thumbnail at its aspect ratio in a 150-point frame, with one caption line: the capture time, then the title when there is one. The source accounts move into the row's accessible name.
- Selection, focus and multi-select keys stay the same as today's timeline. Selected rows get the accent outline, and the focus ring stays distinct.
- The header shows the selected count and the **More** button. In Google Photos order it also shows the account selector and the remove selected button. In capture time, the tree's own button removes the selected nodes, and **More** removes the selected list items.

## Capture date tree

- Core adds `browse::DateNode { account: Option<String>, year: Option<u16>, month: Option<u8>, day: Option<u8>, unknown: bool }`, where an empty account means all accounts. It also adds a store query that returns the counts for each node.
- A node's year, month and day come from the date part of the item's `local_time`, which is the time the content pane shows. Without `local_time`, they come from `capture_ms` in the Mac's current time zone. Items with neither go under **Unknown capture time**. The date is the first 10 characters of `local_time`. For the fallback, the browse controller reads the zone ID with cxx-qt-lib's `QTimeZone::system_time_zone_id()` for each tree or page query. The query then computes `date(datetime({epochMillis: m.capture_ms, timezone: $zone}))` in Cypher, which uses Neo4j's built-in time zone data. This needs no new dependency, and a zone change applies at the next reload. Because the list orders by `capture_ms`, a day's rows can sit next to another day's rows near midnight when time zones differ.
- An account node counts the items that have a copy in that account, so one item can appear under several accounts. **All accounts** counts each item once.
- The counts come from one grouped Cypher query (`Browse::date_counts`) that unwinds each item to all accounts and to each of its accounts. Core's `date_rows` builds the ordered rows: **All accounts** first, then each account, years, months and days newest first, and **Unknown capture time** last. All day counts load at once. The tree reloads its counts on the `DateTree` lane when the library revision changes, and drops selected nodes that no longer exist.
- `BrowseController` exposes `dateTree` and `dateNodes` in its view JSON and adds `selectDateNodes(json)`. The selected nodes become `Browse::filter`, a `DateFilter` with the nodes and the zone. Capture-time pages then read all accounts, and the seek query keeps only items in any node, so each item appears once. `ORDER BY` stays the same as the capture-time cursor. An empty selection shows everything.
- The filter skips the range index's capture-time bounds, so a filtered page can scan more rows than an unfiltered one. Correct paging matters more than speed here.
- The tree is a flattened `ListView` with depth and expanded state kept in QML, not a `TreeView`. Click, Command-click, Shift-click and Shift–arrow keys select nodes, as in the list. Left and Right close and open nodes, and Option-click on a triangle opens or closes every node inside.

## Remove job

- Add `Kind::Remove` with code `"remove"`, `Payload::Remove { summary, media_ids }`, `Phase::Removing` and `Reason::LibraryChanged` in core. Every exhaustive `match` on `Kind` handles it: the job store, `job_worker.rs`, `job_controller.rs`, `ImportRunner` and `JobText.qml`, which titles the job "Remove from library · *summary*", or "· 1,240 items" without one. Remove jobs have no history list and no account.
- When the owner opens the sheet, the browse worker resolves the selection to media IDs on its own `Resolve` lane in one read, so it neither replaces nor is replaced by a removal command. Any scope change drops a pending or running resolve. The selection is either the selected tree nodes (`Browse::resolve` with the date filter) or the list's `Selection` base and overrides (`resolve`, or `viewer_resolve` in Google Photos order). The same read counts the items with a copy in another account (`held_elsewhere`). Confirming stores the frozen IDs as `AGRRemoveTask` nodes linked by `AGR_REMOVES` from the job, so a job that waits behind an import never removes items that the import adds. Confirming does not check the revision again, because the IDs are already fixed.
- Progress reuses the job's analysis counters: total, succeeded for removed and skipped for already removed.
- Each task stores the library revision it uses before it calls `RemovalStore::remove`, with the command ID `<job>:<media>`. The receipt binding includes the revision, so a retry after a crash reuses the stored revision and finds the receipt. If the call returns `Stale` and there is no receipt, the library changed for another reason, such as an update session. The task then clears its revision and tries again with the current one, up to three times, before the job stops with the `library_changed` reason. A `Missing` result counts as already removed. `WrongLibrary` and `Unavailable` stop the job as a lost library.
- Stop takes effect between items. Resume continues with the tasks still open, in no set order. **Cancel** ends the job, keeps the removals that already committed and leaves the rest in the library. It deletes its open task nodes. Progress reports removed, already removed and remaining items. The job makes no AI calls, so it has no call limit.
- The job runs in the queue one at a time, like the other jobs, and appears in the **Jobs** tab of the bottom pane. Each committed item gets its own group in **Removed items**, as after a single removal.

## Confirmation (`qml/RemoveItemSheet.qml`)

The sheet takes a count and a short range summary, such as "2019, March 2021 (1,240 items)". When some items also have copies in accounts that are not selected, it adds a line such as "312 of these items are also in other accounts and will be removed from them too." For a single item it keeps today's text. **Cancel** is the default button. Confirming queues the job through the job controller and keeps the current Browse view. When the job completes with committed removals, the main window reloads Browse and refreshes affected reports without changing the current destination. If **Removed items** is open, its list reloads once any current removal command finishes.

## Tests

- Core: node counts, date fallback from `local_time` to `capture_ms`, union resolution, and the frozen list ignoring an import that commits after confirmation.
- Neo4j (disposable): the job cases in the [overview checklist](milestone-35-browse-layout-and-bulk-removal-overview.md#completion-checklist).
- Qt Quick: `tst_MainWindow.qml` checks the sidebar width and the side pane width limits. `tst_Browse.qml` covers the view bar, the tree, the list selection, the menu and the sheet.
