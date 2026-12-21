# P1-M8 — Browse by Capture Time

Status: Done

Browse committed photos and videos newest first across all source accounts or within one account. Keep items with missing or incomparable timestamps visible in a separate group.

## Scope

- Fill the Browse timeline and Item details using [P1-M6](milestone-06-takeout-ingestion-overview.md) metadata and retained thumbnails. Each video occupies one row and uses its retained poster in Item details.
- Keep Browse responsive while [P1-M7 imports](milestone-07-job-queue-and-import-controls-overview.md) commit. Preserve selection and viewport position by stable media ID, and provide the reveal-by-ID entry point for later navigation links.
- Deliver capture order first. Google Photos order, local removal, Graph links, AI findings and historical move records arrive through their [feature milestones](phase-1.md#milestones).

## Implementation prerequisites

Reuse the P1-M6 capture-time indexes and private asset store. Add indexes for the separate group through the backed-up library upgrade flow. Follow the [architecture plan](milestone-08-browse-by-capture-time-architecture.md), [independent library orders](../../software-architecture.md#independent-library-orders) and [Browse GUI requirements](../../ux-gui.md#search-browse-and-graph).

## Completion checklist

- [x] On disposable Neo4j, traverse both directions with tied instants across page boundaries, mixed offsets including equal UTC instants, date-only and offset-free values, missing timestamps, and two accounts. Cover first and last pages, either group empty and a group boundary. Compare IDs and order with the fixture, including one row per video and one row per media ID with multiple source aliases. Record query plans for both scopes and groups, including continuation through a dense tie.
- [x] Upgrade a populated v3 library using the existing backup confirmation and recovery flow. Verify fresh and upgraded libraries return the same rows and that interrupted backfill and lost publication replies recover. Verify an import that later supplies a comparable time moves the item between groups under the same ID.
- [x] Verify Item details shows the source account, filename fallback, available capture precision and provenance, and the retained photo or video preview. Missing, corrupt and oversized assets yield placeholders and leave rows selectable. Verify a repaired asset can be displayed without changing the media ID.
- [x] Exercise a filter change, rapid selection changes, page eviction, navigation away and return, and a same-library reconnect or different-library open. Verify obsolete page, count, detail and image replies are ignored. Resolve a target ID beyond the first page, and report a missing or out-of-scope target without showing old details.
- [x] Browse during a multi-batch import. Verify committed rows are readable before the job finishes, uncommitted rows stay out, the first account becomes available once it has rows, and inserts on both sides of a cursor leave focus and scroll stable. Refresh around the visible row and keep a valid selected ID. Verify the retained row window, pending work and decoded cache stay within their configured limits during extended scrolling.
- [x] Exercise Command-click, Shift-click, Shift–Arrow, Command–A, Escape and **Clear selection** across pages and groups. Verify the count includes matching rows outside the retained window, the timeline owns its shortcuts only while focused, and pane resizing and background loads leave keyboard focus usable.
- [x] Run [required Cargo and Qt Quick validation](../../contribution-guide.md#required-validation) and the [related disposable Neo4j tests](../../contribution-guide.md#test-data), including the schema regression tests affected by v4. Verify Browse with Peekaboo on the target Mac at 1500 × 900 logical pixels, including keyboard focus, pane resizing, filtering and concurrent import. Apply the [P1-M64 accessibility test deferral](../../contribution-guide.md#test-scope-by-milestone) and record evidence for each completed check.

## Acceptance evidence

The implementation and automated checks ran on 2026-12-13 with synthetic data.

| Check | Result |
| --- | --- |
| Browse fixture on Neo4j 2026.11.0 | Verified both directions, equal UTC instants from opposing offsets, two accounts, both versions of an empty group, aliased media, selection counts outside the window, and reads before and after a commit. |
| 16 Browse execution plans | Each index operator read 49 rows or fewer. Both unscoped first dated pages streamed `agr_media_capture`. The dated continuations used `agr_media_capture` and `agr_media_account_capture` seeks. Both directions used `agr_media_unknown` or `agr_media_account_unknown` seeks for unknown times. No plan sorted or scanned past a dense tie. |
| Schema upgrade and initialization | The v1, v2, populated v2, populated v3, and pending v3 upgrade cases passed with offline dumps. The 521-row v3 fixture recovered after the first backfill batch and a lost publication reply. The fresh and upgraded queries returned the same 521 rows in the same order. Initialization passed uninterrupted and at each of the three interruption points. |
| Import and job queue regressions | Both passed. The import fixture exposed the first committed account before job completion, moved a local-only item to the dated group under the same ID, read the saved capture source and video poster, and read repaired thumbnail bytes under the original media ID. |
| Cargo, Qt Quick and presentation | `make check` passed with 55 Rust tests on the M8 commit snapshot. `make dev-build` and `qmllint` passed. Qt Quick reported 41 passed and two P1-M64 skips. The queued-controller and provider fixtures covered stale results, both library reconnect paths, asset limits and same-digest repair. Inspected an offscreen 1500 × 900 render of the Browse panes using synthetic rows. |
| Retained rows, pending work and thumbnail cache | The controller stayed at 144 rows over 100 additional page loads and kept each viewport anchor. After 200 selection changes while a detail read was in flight, only the latest detail and count were pending. The provider decoded more than 16 MiB of distinct JPEGs, stayed within the 16 MiB cache limit, evicted the oldest image and denied cached requests for assets outside the registered window. |

### Live macOS verification

Peekaboo verified the native app on 2026-12-13 at 1500 × 900 logical content pixels. The app read from a disposable Neo4j library while a fixture writer ran the Takeout importer and paused it between commits.

- **Concurrent import.** The second account appeared after its first 48 of 4,500 rows committed. Its account filter showed those rows before the import finished. As later batches added photos on both sides of the current position, the focused and selected photo stayed in place and the top visible row stayed two pixels above the viewport edge. **Refresh** brought in the surrounding new rows while preserving that offset and the selected media ID. The completed import contained 2,297 newer rows, 2,202 older rows and one tied instant relative to the selected photo.
- **Selection and resizing.** Command-click selected two items and Shift-click extended the selection to three. The list pane widened from 340 to 440 logical pixels and Shift–Arrow still worked. Repeated Shift–Arrow scrolled across several pages into **Unknown capture time** and selected 192 items. **Clear selection** and Escape restored single selection. Command–A selected all 4,500 rows with the second account's timeline focused and left the account unchanged when the filter had focus.
- **Native picker and navigation.** The live run exposed a crash when navigation destroyed the Import pane while the native picker was still running. After deferring picker calls to the main window and gating navigation while the picker is open, the app opened and canceled the picker, then returned to Browse with its previous selection.
