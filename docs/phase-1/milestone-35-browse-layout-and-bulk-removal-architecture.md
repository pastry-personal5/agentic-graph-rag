# P1-M35 — Browse Layout and Bulk Removal Architecture

Status: Planned

How the new Browse layout reaches QML and the browse controller, and how a **Remove** job reuses single-item removal. Decisions are in the [overview](milestone-35-browse-layout-and-bulk-removal-overview.md#owner-decisions).

## Component names

Add these rows to the [UX glossary](../ux-terms.md). Labels on icon-only controls are also their tooltip and accessible name.

- **Browse view bar** (`browseViewBar`, `browse_view_bar`). Icon-only strip with **Browse by capture time** and **Browse by Google Photos order**. It replaces the order `ComboBox` in `BrowseTimeline.qml`.
- **Capture date tree** (`captureDateTree`, `capture_date_tree`). Sidebar for capture time with nodes for all accounts, each account, year, month, day and unknown time.
- **Remove selected button** (`removeSelectedButton`, `remove_selected_button`). Labeled **Remove selected from library…**, at the top of the tree and in the list pane header in Google Photos order.
- **Thumbnail list** (`thumbnailList`, `thumbnail_list`). Single-column list pane that replaces the timeline rows.
- **More button** (`browseMoreButton`, `browse_more_button`). Three-dot menu in the list pane header with **Select all**, **Clear selection**, **Review…** and **Remove selected from library…**

Add `remove_selected_from_library` to the [action catalog](../ux-actions.md#action-catalog). It has no factory shortcut and opens the same confirmation sheet from the tree, the list header and the menu.

## Layout (`qml/MainWindow.qml`, `qml/Workspace.qml`)

- Change the navigation sidebar's `Layout.preferredWidth` from 200 to 160.
- `Workspace` gains an optional `sideContent` component, loaded between the navigation sidebar and the list pane, with its own resize divider. It saves its width in `widths` under the key `<destination>.side`, so `LayoutSettings` restores it with no change.
- Browse fills `sideContent` with the view bar, plus the date tree in capture time. Other destinations leave it empty. The view bar has a fixed width of about 44 points.
- `listMaximum` subtracts the side pane and its divider, so the content pane keeps its 520-point minimum. The tree is 160 to 320 points wide, 200 by default.
- At the 1500-point minimum window width, the 1340-point workspace holds the 44-point bar, a 200-point tree, a 220-point list and two 10-point dividers, which leaves 856 points for the content pane. When the owner widens the tree or the list, the other one keeps its width and only the content pane shrinks, down to 520 points.
- Add `browse_time`, `browse_order` and `remove_selected` bitmap icons, each with an `@2x` variant, to `qml/icons` and to the icon list in `build.rs`.

## Thumbnail list (`qml/BrowseRow.qml`)

- Each row shows a full-width thumbnail at its aspect ratio, capped at about 180 points tall, with one caption line: the capture time, then the title when there is one.
- Selection, focus and multi-select keys stay the same as today's timeline. Selected rows get the accent outline, and the focus ring stays distinct.
- The header shows the account selector in Google Photos order, the selected count, the remove selected button and the **More** button.

## Capture date tree

- Core adds `browse::DateNode { account: Option<String>, year: Option<u16>, month: Option<u8>, day: Option<u8>, unknown: bool }`, where an empty account means all accounts. It also adds a store query that returns the counts for each node.
- A node's year, month and day come from the date part of the item's `local_time`, which is the time the content pane shows. Without `local_time`, they come from `capture_ms` in the Mac's current time zone. Items with neither go under **Unknown capture time**. The date is the first 10 characters of `local_time`. For the fallback, the browse controller reads the zone ID with cxx-qt-lib's `QTimeZone::system_time_zone_id()` for each tree or page query. The query then computes `date(datetime({epochMillis: m.capture_ms, timezone: $zone}))` in Cypher, which uses Neo4j's built-in time zone data. This needs no new dependency, and a zone change applies at the next reload. Because the list orders by `capture_ms`, a day's rows can sit next to another day's rows near midnight when time zones differ.
- An account node counts the items that have a copy in that account, so one item can appear under several accounts. **All accounts** counts each item once.
- The counts come from one grouped Cypher query over the capture-time fields that the timeline already reads. Day counts load lazily when a month expands. The tree reloads its counts when the library revision changes and keeps the expanded and selected nodes that still exist.
- `BrowseController` exposes `dateTree` as JSON and adds `selectNodes(json)`. The selected nodes become the timeline's filter. The page query matches any node, `ORDER BY` stays the same as the capture-time cursor, and `DISTINCT` removes duplicates.
- The tree uses a QML `TreeView` with a JSON-backed model. Command-click, Shift-click and Shift–arrow keys extend the selection, as in the list.

## Remove job

- Add `Kind::Remove` with code `"remove"` in core and `Payload::Remove { media_ids, summary }` in `src/local_library/jobs.rs`. Every exhaustive `match` on `Kind` must handle it: the job store, `job_worker.rs`, `job_controller.rs` and `JobText.qml`, which titles the job "Remove from library · 1,240 items".
- When the owner opens the sheet, the browse worker resolves the selection to media IDs at the view revision. The selection is either the selected tree nodes or the list's `Selection` base and overrides. If the library revision has moved, the sheet shows today's stale notice and refreshes, as single removal does. Confirming stores the frozen ID list as the job's tasks. A job that waits behind an import therefore never removes items that the import adds.
- Each task stores the revision it uses before it calls `RemovalStore::remove`, with a command ID derived from the job and media IDs. The receipt binding includes the revision, so a retry after a crash must reuse the stored revision to find the receipt. If the call returns `Stale` and there is no receipt, the library changed for another reason, such as an update session. The task then stores the current revision and tries again, up to three times, before the job stops with a `library_changed` reason. A `Missing` result counts as already removed.
- Stop takes effect between items. Resume continues with the tasks still open. **Cancel** ends the job, keeps the removals that already committed and leaves the rest in the library. Progress reports removed, already removed and remaining items. The job makes no AI calls, so it has no call limit.
- The job runs in the queue one at a time, like the other jobs, and appears in the **Jobs** tab of the bottom pane. Each committed item gets its own group in **Removed items**, as after a single removal.

## Confirmation (`qml/RemoveItemSheet.qml`)

The sheet takes a count and a short range summary, such as "2019, March 2021 (1,240 items)". When some items also have copies in accounts that are not selected, it adds a line such as "312 of these items are also in other accounts and will be removed from them too." For a single item it keeps today's text. **Cancel** is the default button. Confirming queues the job and keeps the current Browse view. The rows disappear as each removal commits.

## Tests

- Core: node counts, date fallback from `local_time` to `capture_ms`, union resolution, and the frozen list ignoring an import that commits after confirmation.
- Neo4j (disposable): the job cases in the [overview checklist](milestone-35-browse-layout-and-bulk-removal-overview.md#completion-checklist).
- Qt Quick: `tst_MainWindow.qml` checks the sidebar width and the side pane width limits. `tst_Browse.qml` covers the view bar, the tree, the list selection, the menu and the sheet.
