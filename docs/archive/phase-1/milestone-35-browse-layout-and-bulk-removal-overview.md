# P1-M35 — Browse Layout and Bulk Removal Overview

Status: Done

This milestone narrows the navigation sidebar and splits Browse into two views, chosen from an icon bar. The owner can select capture date ranges or several thumbnails and remove them from the local library in one queued job.

Plan: [Architecture](milestone-35-browse-layout-and-bulk-removal-architecture.md)

## Owner decisions

Recorded on 2026-12-18.

- Make the navigation sidebar about 40 points narrower.
- From now on, the agent names new GUI components and records them in the [UX glossary](../../ux-terms.md) and the UX docs.
- Browse shows a narrow bar of bitmap icons to the right of the navigation sidebar, with two views: **Browse by capture time** and **Browse by Google Photos order**.
- In capture time, a date tree sidebar follows the bar. Its **All accounts** root merges every account, then each account has its own node. Each node has years, months and days, plus an **Unknown capture time** node. The owner can select several nodes. A bulk removal icon sits at the top of the tree.
- The list pane shows the union of the selected tree nodes, newest first, without duplicates.
- A tree day is the date of the item's local capture time. The tree is 160 to 320 points wide, 200 by default.
- The bulk removal job removes the items resolved when the owner confirms. Items that are imported later stay, even if they fall in a selected range.
- In Google Photos order, the list pane holds the account selector, the bulk removal button and a list in which several thumbnails can be selected.
- The list pane is a single column of thumbnails that the agent designs. Its header holds a three-dot **More** menu.
- Bulk removal removes the whole item, as **Remove from library…** does today, including copies from other accounts and the item's analysis and corrections.
- Bulk removal runs as a queued job with progress, **Stop** and **Resume**.
- The confirmation sheet states the item count and the selected ranges, and **Cancel** is the default. No typed confirmation.

## Scope

- Navigation sidebar width, the Browse view bar, the capture date tree, the thumbnail list and the **More** menu.
- A **Remove** job kind that removes a frozen set of items through the existing removal path.
- Update the UX glossary, the GUI specification, the information architecture, the action catalog, product behavior and the user guide.

Out of scope:

- Removing one account's copy while keeping the item.
- Undo after the job commits. **Removed items** and **Allow reimport** still apply to each item.
- Bulk actions in Search.
- Changes to the content pane.

## Completion checklist

- [x] The UX glossary names the Browse view bar, capture date tree, remove selected button, thumbnail list and **More** button. The GUI specification, information architecture and action catalog match.
- [x] The navigation sidebar is 160 points wide, and every destination label fits.
- [x] Rust tests cover day and unknown-time counts per account and across all accounts, the date fallback when `local_time` is missing, union resolution of mixed nodes, and resolution at a stale revision. Confirmation freezes the resolved IDs instead of checking the revision again, so the job tests cover the stale case.
- [x] Rust tests cover a **Remove** job against disposable Neo4j: an item shared across accounts, an item already removed, stop and resume, cancel, a retry after a commit whose progress was not saved, a revision change from another writer, and an import that commits between confirmation and the job start.
- [x] Qt Quick tests cover view switching, tree multi-select and union, the **More** menu items, the enabled state of the remove button, the confirmation count and its other-accounts line, and the job title in the **Jobs** tab. The job title is checked through `JobText`, which the **Jobs** tab uses.
- [x] On the target Mac, Peekaboo captures of both Browse views on synthetic data, with keyboard focus visible in the tree and the list.
- [x] Run the [required validation](../../contribution-guide.md#required-validation) and update the user guide.

## Acceptance evidence

Run on 2026-12-18 on the target Mac, with synthetic data only.

- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (111 and 79 passed, 42 ignored), `make dev-build` and `qmllint` passed.
- `qmltestrunner -input tests` passed 123 tests with 1 skip, deferred to P1-M64. The new tests cover the view bar, tree multi-select and union, Option-click expansion, the **More** menu, the remove button, the bulk sheet with its other-accounts line, the remove job's title and status, and the side panel widths.
- Each disposable Neo4j test passed on its own fresh Community 2026.11.0 instance: `disposable_neo4j_browses_capture_time` (date counts in UTC and Pacific/Honolulu, `local_time` dates, unions without duplicates, unknown time, filtered paging, `held_elsewhere`), `disposable_neo4j_runs_bulk_removal`, `disposable_neo4j_removes_shared_items` and `disposable_neo4j_runs_the_job_queue`. Other Neo4j tests are not applicable.
- Peekaboo checked the built app against a fresh disposable library. Two synthetic Takeout folders were imported through Import history: 10 generated photos for one account and 5 for another, 2 of them byte-identical. Captures showed:
  - The view bar, the date tree (**All accounts** 13, the accounts 10 and 5) and the thumbnail list with its focus ring.
  - Shift–Down range selection in the tree with its focus ring, and Right Arrow opening months.
  - The **More** menu, and **Google Photos order** with its account selector and remove button.
  - The bulk sheet with its range summary, its other-accounts line ("2 of these items…") and **Cancel** focused.
  - A Remove job of 10 items that left 3 items, and a second job from **Select all** that removed the rest. **Removed items** listed one group per item, with both accounts on the shared items.
- The GUI check found and fixed five defects:
  - Two destination labels were truncated at 160 points. The sidebar padding is now 10 points and the row padding 8.
  - Activity repeated a job's entry for every progress count. It now skips an entry whose text matches the job's last one.
  - Return did not choose **Cancel** in the removal sheet. It now does, and a test covers it.
  - The tree showed an account ID after that account lost its last item, until **Refresh**. The tree now keeps the addresses from when it loaded.
  - A queued remove job was titled "0 items". It now shows "Remove from library" until the job has counts. A test covers it.
- Not checked live: Google Photos order with observed positions (needs a Google Photos update session), and Option-click, which the Qt Quick test covers.

## Automatic refresh verification

- Qt Quick tests cover a completed job with removals, a completed job with zero removals, and a job still running. They also cover refreshing an open **Removed items** list once its current operation finishes.
- On a fresh disposable Neo4j fixture, Peekaboo observed the **All accounts** count drop from 202 to 200 and the 2026 node disappear after the two-item **Remove** job completed, without a manual refresh.
