# P1-M8 — Browse by Capture Time Architecture

Status: Planned

Read bounded timeline pages and details through the existing verified library adapter. The core defines the capture-order, cursor and selection contracts, and Qt Quick manages the display.

## Reads and paging

- Add core requests for an account-scoped page, an item detail and a page around an item ID. The Neo4j adapter projects committed media records and account labels through the [P1-M6 indexes](milestone-06-takeout-ingestion-architecture.md#open-and-upgrade-the-library). Use separate bounded queries for comparable instants and the separate group. Avoid offsets and full result materialization. Use the saved effective instant with its provenance, preserving local-only date or time precision without assigning the Mac's time zone.
- Use newest-first capture order with a fixed media ID tie break. Use a stable media ID order in the group without comparable instants. Bind cursors to library identity, order, account scope, group and the last sort key. Keep filtering inside the queries. A scope change or reconnect requests fresh cursors. A new library revision alone leaves an active cursor valid. When changes affect the loaded view, signal refresh and reload around the selected ID where possible. Within a loaded window, apply changes by ID so a moved item appears once.
- Return logical thumbnail references and expected asset revision, never raw graph paths to QML. Read through the private asset adapter with bounded requests and memory, including asynchronous detail previews. Missing or invalid files use a placeholder and the P1-M6 repair path. Pages, details and images each check the active library and request or item revision before updating the model. Limit the retained page window and thumbnail cache so scrolling the whole library does not retain every item.

## Browse and delivery

1. Wire the timeline into the shell list pane with an account filter and the capture-order label. Put the selected photo or video preview and metadata in the content pane. Use the source filename until a generated title exists. Render source text as plain text and distinguish loading, empty, unavailable and no visible selection.
2. Store the selection and scroll anchor by media ID. Preserve them through navigation and refresh when they remain in scope. Implement timeline selection with the [existing keyboard and pointer rules](../ux-gui.md#search-browse-and-graph). A Select All on a paged result represents the active filter or scope with bounded exclusions, so it needs no unbounded list of IDs. The selection count and Clear selection are useful with the Browse timeline alone. The Review action becomes available with its feature.
3. Test page boundaries and asynchronous invalidation in core and adapter fixtures, then verify the timeline and details at the minimum window size and with concurrent imports. Record full-library measurements in [P1-M27](phase-1.md#p1-m27--scale-and-recovery).
