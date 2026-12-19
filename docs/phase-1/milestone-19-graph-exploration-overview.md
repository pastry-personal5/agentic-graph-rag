# P1-M19 — Graph Exploration

Status: Planned

Enable **Graph** so the owner can explore media, entities, relationships and their evidence interactively. Link Graph and Browse by item ID in both directions.

Plan: [Architecture](milestone-19-graph-exploration-architecture.md)

## Owner decisions

- Show photos and videos as nodes alongside other graph entities. Load a bounded set of nearby nodes and relationships as the owner explores, and pair the graph with a keyboard-operable **Relationships** list. [Search, Browse and Graph](../ux-gui.md#search-browse-and-graph)
- When items are waiting for analysis, show the count and offer **Go to Analyze**. An unanalyzed item's details say so instead of implying that nothing was found.
- Keep observed Next distinct from computed similarity. Show an owner correction as authoritative and conflicting AI findings separately. [Search, exploration and answers](../software-architecture.md#search-exploration-and-answers)
- Offer **Show in Graph** from Browse and Search details, and **Show in Browse** from Graph details, as bitmap icon links with tooltips and accessible names.

## Scope

Read-only exploration of effective claims, entities, observed order, computed photo similarity from P1-M18, and the supporting fields, frames, owner edits and competing findings. Editing arrives in P1-M20. Historical-record filtering arrives in P1-M23.

## Completion checklist

- [ ] On disposable Neo4j, page incoming and outgoing relations by type with stable cursors. Verify retired claims stay hidden, competing findings are grouped separately, Next and similarity remain distinct, and a revision change during paging reloads cleanly.
- [ ] Verify evidence inspection resolves the exact cited text span, video frame offset, owner input and producing task, including a superseded description version.
- [ ] In the macOS app with synthetic data, select media directly in the graph, expand neighbours within the node bound, and drive the same selection from the **Relationships** list by keyboard. Verify **Show in Graph** and **Show in Browse** focus the target, reveal it in capture time and set the Google Photos order account.
- [ ] Verify waiting-for-analysis, empty, loading and failed states. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo), including keyboard navigation of the graph pane.
