# P1-M35 — Browse Layout and Bulk Removal Overview

Status: Planned

This milestone narrows the navigation sidebar and splits Browse into two views, chosen from an icon bar. The owner can select capture date ranges or several thumbnails and remove them from the local library in one queued job.

Plan: [Architecture](milestone-35-browse-layout-and-bulk-removal-architecture.md)

## Owner decisions

Recorded on 2026-12-18.

- Make the navigation sidebar about 40 points narrower.
- From now on, the agent names new GUI components and records them in the [UX glossary](../ux-terms.md) and the UX docs.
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

- [ ] The UX glossary names the Browse view bar, capture date tree, remove selected button, thumbnail list and **More** button. The GUI specification, information architecture and action catalog match.
- [ ] The navigation sidebar is 160 points wide, and every destination label fits.
- [ ] Rust tests cover day and unknown-time counts per account and across all accounts, the date fallback when `local_time` is missing, union resolution of mixed nodes, and resolution at a stale revision.
- [ ] Rust tests cover a **Remove** job against disposable Neo4j: an item shared across accounts, an item already removed, stop and resume, cancel, a retry after a commit whose progress was not saved, a revision change from another writer, and an import that commits between confirmation and the job start.
- [ ] Qt Quick tests cover view switching, tree multi-select and union, the **More** menu items, the enabled state of the remove button, the confirmation count and its other-accounts line, and the job title in the **Jobs** tab.
- [ ] On the target Mac, Peekaboo captures of both Browse views on synthetic data, with keyboard focus visible in the tree and the list.
- [ ] Run the [required validation](../contribution-guide.md#required-validation) and update the user guide.

## Acceptance evidence

None yet.
