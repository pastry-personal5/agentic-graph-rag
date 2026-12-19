# P1-M19 — Graph Exploration

Status: Planned

Enable **Traverse** so the owner can explore photos, videos, entities, relationships and their supporting evidence interactively. Link Browse and Search to Traverse by canonical media ID, and link Traverse back to Browse.

Plan: [Architecture](milestone-19-graph-exploration-architecture.md) · [Graph presentation research](milestone-19-graph-presentation-research.md)

## Owner decisions

- Show photos and videos as nodes alongside other graph entities. Load a bounded set of nearby nodes and relationships as the owner explores, and pair the graph with a keyboard-operable **Relationships** list. [Search, Browse and Graph](../ux-gui.md#search-browse-and-graph)
- When items are waiting for analysis, show the count and offer **Go to Analyze**. An unanalyzed item's details explain its analysis state.
- Deliver M19 before M18. M19 completes Traverse using existing claims and observed Next. M18 adds computed photo similarity to Traverse.
- Keep observed Next distinct from computed similarity when M18 adds it. Show an owner correction as authoritative and conflicting AI findings separately. [Search, exploration and answers](../software-architecture.md#search-exploration-and-answers)
- Offer **Show in Graph** from Browse and Search details, and **Show in Browse** from Graph details, as bitmap icon links with tooltips and accessible names.

## Scope

- Read-only exploration of current effective claims and their entities, and observed account-specific order. No embedding model, vector index or Index job is needed for M19. [P1-M18](milestone-18-visual-similarity-overview.md) adds photo similarity and associated graph acceptance checks after M19.
- Inspect exact cited text versions, metadata, video frame timestamps, producing job and attempt, claim history and competing findings. Support existing owner-controlled records when present.
- Open Traverse from the sidebar or from a selected photo or video. Select nodes and relationships, progressively expand and navigate within a bounded neighborhood, and open supporting media in Browse.
- Owner correction commands and their full publication lifecycle arrive in [P1-M20](milestone-20-owner-corrections-overview.md). Theme browsing arrives in [P1-M38](milestone-38-theme-browser-overview.md), historical-record filtering in [P1-M23](milestone-23-confirm-moves-and-copies-overview.md), and video similarity is deferred. Exploration uses saved local data and consumes zero metered units.

## Completion checklist

- [ ] Evaluate QuickQanava against native Qt Quick Shapes on the same synthetic graph. Compare layout, interaction, integration, licensing and measured performance, and record the selected renderer and layout. Follow the [presentation research plan](milestone-19-graph-presentation-research.md#qualification-plan).

- [ ] On disposable Neo4j, verify incoming and outgoing relations by type, including entity-subject claims, parallel edges, distinct same-named entities, and account-specific observed Next with gaps. Check canonical shared copies, effective and retired claims, provisional/owner-controlled status, and competing findings. Run the fixture against the existing library schema without M18 indexing.
- [ ] Verify stable cursor ordering, duplicate and cycle handling, node and relationship bounds, independent retries, revision changes during paging or evidence reads, removed and merged focus nodes, and late replies from a previous library session.
- [ ] Verify evidence resolves the exact version and UTF-8 byte span of cited titles and descriptions, including multilingual and superseded text, capture-date provenance, video observations and frame timestamps, supporting media, and producing job and attempt. Check missing provenance and owner-controlled fixture records.
- [ ] In the native macOS app with synthetic data, open Traverse directly and from Browse and Search. Select media, entities and relationships, expand within the graph bound, open a neighbor as focus, return to the previous focus and synchronize Graph view, Relationships and evidence. Check pan, zoom and fit at the minimum window size.
- [ ] Follow **Show in Browse** from selected and supporting media, including videos and shared account copies. Verify the target is revealed and focused in capture order across all accounts, the date tree selection clears, and the Google Photos order account is set. Check Search state on return and feedback for missing targets.
- [ ] Verify waiting-for-analysis coverage and **Go to Analyze**, undescribed and analyzed-with-no-findings states, isolated nodes, empty library, loading and independent failed-read states. Confirm exploration uses no graph writes or AI calls and remains usable without any embedding schema or vector index.
- [ ] Record synthetic 100,000-item query timings, high-degree entity pagination and bounded graph layout/rendering performance for P1-M27. Use the initial response budget and bounds specified in the architecture.
- [ ] Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo). Record deferred keyboard navigation, accessibility and full-size live checks for P1-M64 under the owner-approved exemptions.
