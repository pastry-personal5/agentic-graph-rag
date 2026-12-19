# P1-M19 — Graph Exploration

Status: Active

Enable **Traverse** so the owner can explore photos, videos, entities, relationships and their supporting evidence interactively. Link Browse and Search to Traverse by canonical media ID, and link Traverse back to Browse.

Plan: [Architecture](milestone-19-graph-exploration-architecture.md) · [Graph presentation research](milestone-19-graph-presentation-research.md)

## Owner decisions

- Show photos and videos as nodes alongside other graph entities. Load a bounded set of nearby nodes and relationships as the owner explores, and pair the graph with a keyboard-operable **Relationships** list. [Search, Browse and Graph](../ux-gui.md#search-browse-and-graph)
- When items are waiting for analysis, show the count and offer **Go to Analyze**. An unanalyzed item's details explain its analysis state.
- Deliver M19 before M18. M19 completes Traverse using existing claims and observed Next. M18 adds computed photo similarity to Traverse.
- Keep observed Next distinct from computed similarity when M18 adds it. Show an owner correction as authoritative and conflicting AI findings separately. [Search, exploration and answers](../software-architecture.md#search-exploration-and-answers)
- Offer **Show in Graph** from Browse and Search details, and **Show in Browse** from Graph details, as bitmap icon links with tooltips and accessible names.

### Traverse interaction and layout (owner interview, 2026-12-19)

- On first entry without a current media focus, prompt the owner to select a photo or video in Browse. Restore a valid remembered focus within the current library session.
- Double-clicking a node selects it and opens its details in the existing right-hand **Graph details** pane. Expanding and refocusing are separate actions.
- Offer both a **+** control on an expandable node and an **Expand** action in Graph details.
- Offer toggles for individual relationship types and entity categories. Apply the same active filters to Graph view and the Relationships list. Retain them across root changes, navigation and app restarts.
- Provide **Radial** and **Force-directed** layouts with a layout selector. Start with Radial on first use and restore the most recently selected layout on restart.
- In Force-directed mode, keep already placed nodes fixed during expansion. Provide **Rearrange** to explicitly recalculate the layout.
- Each **Expand** action loads a bounded page across enabled relationship types and directions. Provide a separate **−** control alongside **+** to collapse earlier expansion. At capacity, add as many relationships as fit, then pause expansion. The Relationships list remains available.
- Keep the root visible even if its entity category is disabled. Hide branches disconnected by filters; restore their expansion state and positions when filters are re-enabled. Hidden branches still count toward scene capacity.
- Back navigation restores the previous root's expanded branches, node positions, selection and zoom within the session. Keep separate remembered positions for each layout when switching modes.
- At normal zoom, display relationship labels wherever space permits. Reduce secondary label density at lower zoom.
- Allow dragging individual nodes in Force-directed mode. **Rearrange** recalculates positions including manually moved nodes.
- After an app restart, start from Browse guidance until a media focus is supplied. Restore only the persistent layout and filter choices.
- Graph details has dedicated **Relationships** and **Evidence** tabs with a compact selected-node header and actions pinned above both. Selecting a relationship automatically opens Evidence. Selecting a different node returns to Relationships. Preserve the selected row and its scroll position when switching tabs.
- Media nodes show a thumbnail or video poster with a short title underneath. Entity nodes use neutral surfaces with colored category icons and visible names and category text.
- Use a visible two-choice segmented **Radial | Force-directed** layout selector and a single **Filters** popover.
- Preserve the present viewport during expansion, even when the new nodes lie outside the visible area. The explicit **Fit graph** control reframes the visible scene. Show **+** and **−** controls on selected or hovered nodes when applicable.
- In Evidence, show the relationship, supporting excerpt and media by default. Keep technical provenance and history in disclosures, with competing findings identified when applicable.

## Scope

- Read-only exploration of current effective claims and their entities, and observed account-specific order. No embedding model, vector index or Index job is needed for M19. [P1-M18](milestone-18-visual-similarity-overview.md) adds photo similarity and associated graph acceptance checks after M19.
- Inspect exact cited text versions, metadata, video frame timestamps, producing job and attempt, claim history and competing findings. Support existing owner-controlled records when present.
- Open Traverse from the sidebar or from a selected photo or video. Select nodes and relationships, progressively expand and navigate within a bounded neighborhood, and open supporting media in Browse.
- Owner correction commands and their full publication lifecycle arrive in [P1-M20](milestone-20-owner-corrections-overview.md). Theme browsing arrives in [P1-M38](milestone-38-theme-browser-overview.md), historical-record filtering in [P1-M23](milestone-23-confirm-moves-and-copies-overview.md), and video similarity is deferred. Exploration uses saved local data and consumes zero metered units.

## Implementation sequence

1. Implement and validate the renderer-independent graph read contracts against schema 12.
2. Qualify the native Shapes and QuickQanava presentation candidates using the shared synthetic fixture.
3. Integrate the selected presentation, controller, evidence views and cross-links, then run milestone acceptance checks.

## Completion checklist

- [ ] Evaluate QuickQanava against native Qt Quick Shapes on the same synthetic graph. Compare layout, interaction, integration, licensing and measured performance, and record the selected renderer and qualify both requested layouts. Follow the [presentation research plan](milestone-19-graph-presentation-research.md#qualification-plan).

- [x] On disposable Neo4j, verify incoming and outgoing relations by type, including entity-subject claims, parallel edges, distinct same-named entities, and account-specific observed Next with gaps. Check canonical shared copies, effective and retired claims, provisional/owner-controlled status, and competing findings. Run the fixture against the existing library schema without M18 indexing.
- [ ] Verify stable cursor ordering, duplicate and cycle handling, node and relationship bounds, independent list and scene paging at capacity, partial page application and continuation after collapse, shared expansion ownership, independent retries, revision changes during paging or evidence reads, removed and merged focus nodes, and late replies from a previous library session.
- [ ] Verify evidence resolves the exact version and UTF-8 byte span of cited titles and descriptions, including multilingual and superseded text, candidate-claim and capture-date provenance, video title and observations and frame timestamps, supporting media, and producing job and attempt. Check missing provenance and owner-controlled fixture records.
- [ ] In the native macOS app with synthetic data, open Traverse directly and from Browse and Search. Select media, entities and relationships, expand within the graph bound, open a neighbor as focus, return to the previous focus and synchronize Graph view, Relationships and evidence. Check pan, zoom and fit at the minimum window size.
- [ ] Verify the [Traverse workspace](../ux-information-architecture.md#traverse-workspace) and [graph GUI specification](../ux-gui.md#exploring-the-graph) at 1500 × 900, including default and resized inspector widths, collapsed/default/maximum bottom pane heights, concise toolbar and viewport controls, screen-space graph actions, readable graph labels, filter popover, relationship groups, automatic inspector tab switching and independent tab scroll positions, pinned node header, colored category icons and evidence disclosures. Verify empty, loading, filtered, isolated, capacity and retry states.
- [ ] Verify both layout modes, remembered positions per mode, layout selection across restarts, fixed positions and unchanged viewport during ordinary expansion, manual dragging only in Force-directed mode and explicit rearrangement of manually moved nodes. Exercise expansion and collapse controls, double-click opening the right-hand details pane, readable relation labels, complete Back navigation scene restoration and initial Browse guidance after restart. Verify relationship and entity-category filters apply to both views, preserve the root, hide disconnected branches, restore their positions, count hidden branches toward capacity, remain active through refocus and restart, and page through matching high-degree relationships without losing eligible results.
- [ ] Follow **Show in Browse** from selected and supporting media, including videos and shared account copies. Verify the target is revealed and focused in capture order across all accounts, the date tree selection clears, and the Google Photos order account is set. Check Search state on return and feedback for missing targets.
- [ ] Verify waiting-for-analysis coverage and **Go to Analyze**, undescribed and analyzed-with-no-findings states, isolated nodes, empty library, loading and independent failed-read states. Confirm exploration uses no graph writes or AI calls and remains usable without any embedding schema or vector index.
- [ ] Record synthetic 100,000-item query timings, high-degree entity pagination and bounded graph layout/rendering performance for P1-M27. Use the initial response budget and bounds specified in the architecture.
- [ ] Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo). Record deferred keyboard navigation, accessibility and full-size live checks for P1-M64 under the owner-approved exemptions.

## Implementation and validation evidence

- 2026-12-19 — Initial worktree implementation includes typed canonical graph nodes and relation IDs, revision-bound claim and observed Next pages, compact node summaries, and Analyze coverage. The `db-graph` fixture passed against disposable schema 12, including entity-subject claims, parallel edges and account copies, missing focus, owner precedence, same-named entities, revision/session cursor invalidation, and continuation at the 24-relationship limit. The visible revision did not change during exploration. Report: `target/test-runs/run-1ogojyso/report.json`.
- `make test-quick` passed (167 passed, 49 ignored integration cases); report `target/test-runs/run-zophfdhr/report.json`. Documentation links, crate boundaries, formatting, and Clippy for `agr-domain` and `agr-library` passed.
- `make check` passed (348 automated tests passed, 63 ignored or deferred, zero failures), including all desktop and browser suites. Report: `target/test-runs/run-_70l4lgc/report.json`.
- Evidence queries, relation availability, filter-aware queries and cursors, scene expansion and selection, qualification of both layouts and the renderer, desktop integration, native verification and synthetic scale measurements remain pending. Keep M19 active until the remaining checklist has evidence.
