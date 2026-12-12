# P1-M8 — Browse by Capture Time

Status: Planned

Browse committed photos and videos in capture date and time order across all source accounts or within one account. Keep items with missing or incomparable timestamps visible in a separate group.

## Scope

- Fill the Browse timeline and selected-item details using the metadata, source accounts and thumbnails from [P1-M6](milestone-06-takeout-ingestion-overview.md).
- Keep Browse responsive while [P1-M7 imports](milestone-07-job-queue-and-import-controls-overview.md) commit in the background. Use stable item IDs for selection, keyboard interaction and deep links.
- Deliver capture order first. Google Photos order, local removal, AI findings and historical move records arrive through their [feature milestones](phase-1.md#milestones).

## Implementation prerequisites

Use the P1-M6 capture-time indexes and private asset store. Follow the [architecture plan](milestone-08-browse-by-capture-time-architecture.md), [independent library orders](../software-architecture.md#independent-library-orders) and [Browse GUI requirements](../ux-gui.md#search-browse-and-graph).

## Completion checklist

- [ ] Page synthetic records with tied instants, mixed offsets, date-only values and missing timestamps across two accounts. Verify stable order, account scope and the separate group. Each video occupies one row.
- [ ] Verify a selected item shows its source account, filename fallback, capture information and preview. A missing thumbnail gives a usable placeholder and keeps the row selectable.
- [ ] Switch accounts and scroll through multiple pages with the pointer and keyboard. Preserve selection by ID where visible, clear details when the selected item falls outside the scope, and reject delayed page, detail and image results for an obsolete selection.
- [ ] Browse while an import adds items before and after the current cursor. Preserve the visible position, indicate changes and verify refresh can recover the selected ID. The result and asset windows stay bounded on a multi-page fixture.
- [ ] Verify keyboard selection and focus through pane resizing, loading, changing filters and returning from another destination. Run the [required Cargo, Qt Quick and Peekaboo checks](../contribution-guide.md#required-validation).
