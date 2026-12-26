# Graph information architecture

Status: Active

Traverse is the graph exploration destination in the [main window](ux-information-architecture.md#main-window-layout). Its content pane contains the Graph view and the Graph details inspector. The [Graph GUI specification](ux-graph-gui.md) defines their controls and interaction behavior.

## Traverse workspace

Traverse lets the owner follow a photo or video through meaningful connections and inspect the source of each claim. The root stays identifiable while the selection changes. The workspace has two content regions: the exploratory canvas and the inspector for the selected node or relationship. The navigation sidebar, global toolbar and bottom pane retain their normal positions.

```text
┌────────────────────────────────────────────────────────────────────────────────────────┐
│ Shared main-window toolbar                                                             │
├────────────┬───────────────────────────────────────────────────────────────────────────┤
│ Navigation │ Back   Jeju sunrise   Radial   Force-directed   Filters                   │
│ sidebar    │ 24 items waiting for analysis                           Go to Analyze     │
│            ├─────────────────────────────────────────────┬─────────────────────────────┤
│ Search     │ Graph view                                  │ Graph details               │
│ Browse     │                                             │ Jeju sunrise                │
│ Traverse   │ [Root photo] ── Depicts ──▶ [Kayak]         │ Show in Browse   Expand     │
│ …          │                                             │ Relationships   [Evidence]  │
│            │ 2 nodes · 1 relationship − 100% + Fit graph │ Supporting excerpt          │
├────────────┴─────────────────────────────────────────────┴─────────────────────────────┤
│ Activity   Jobs   Problems                                                             │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

- At the 1500 × 900 minimum window width with the 112-point navigation sidebar, use a 400-point Graph details inspector by default, an 8-point resize divider and approximately 980 points of canvas width. Allow inspector widths from 340 to 480 points and restore the width with the saved main window layout.
- The local toolbar spans the canvas and inspector. It contains **Back**, the current root, **Radial**, **Force-directed**, **Filters**, and **Rearrange** in Force-directed mode. A status row below the toolbar shows closed expansions with **Undo**, analysis coverage or scene capacity when relevant. Keep zoom and fit in a small viewport control group at the lower trailing edge of the canvas. Reserve space around these controls and the lower leading scene status.
- Pin the compact selected-node summary and actions at the top of Graph details. Place **Relationships** and **Evidence** tabs below the shared header. The selected tab scrolls independently and restores its scroll position when revisited. Selecting a relationship opens Evidence automatically. Selecting a different node returns to Relationships. Preserve the selected relationship when the owner manually switches to Relationships.
- When the bottom pane grows, keep the toolbar, compact inspector header and the two tab labels visible. The canvas height shrinks and the inspector body scrolls independently. At the minimum window size with the bottom pane at its maximum allowed height, maintain the same two regions and the viewport controls. Elide the root title in the toolbar if needed and expose its full value on hover and through accessibility. Let inspector text wrap and rows grow.
- With an empty or unfocused library, use a centered guidance state in the content pane. The relevant route is Go to Import when empty or Go to Browse when a media focus is needed. The canvas area shows guidance, and the inspector waits for a selected node. Waiting-for-analysis coverage can appear whether or not a root has been supplied.

## Entry points and related destinations

| Entry point or action | Destination |
|-----------------------|-------------|
| **Traverse** in the navigation sidebar | Opens the graph workspace. When a media focus is needed, **Go to Browse** leads to the library. |
| **Show in Graph** in Browse or Search item details, including similar-photo results | Opens Traverse with that photo or video as the root. |
| **Focus here** in Graph details | Makes the selected node the root. **Back to previous root** restores the previous scene. |
| **Show in Browse** for a selected or supporting media item | Reveals that item in Browse's capture-time timeline. |
| **Go to Import**, **Go to Analyze**, or **Go to Index**, when shown | Opens the relevant destination to add media, populate findings, or index photos for similarity. |

## Graph details

The pinned header summarizes the selected media or entity and shows its available actions. With a media node selected, the header also offers **Show in Browse**.

| Tab | Content |
|-----|---------|
| **Relationships** | **Claims · Incoming**, **Claims · Outgoing**, **Observed Next · Incoming**, **Observed Next · Outgoing**, **Concepts · Incoming**, **Concepts · Outgoing**, and **Similar photos** for computed resemblance. Each relationship identifies the other endpoint. The shared **Filters** popover controls what appears here and on the canvas. |
| **Evidence** | The selected relationship and its supporting information. Claims show the effective finding, supporting excerpt and media, with disclosures for **Source context**, **Show provenance**, **Competing findings**, and **Claim history**. **Next** shows observed account order and its source. Similarity shows the score and input provenance. Coverage and indexing guidance appear in **Relationships**. Supporting media have their own **Show in Browse** links. |

[P1-M19 architecture](archive/phase-1/milestone-19-graph-exploration-architecture.md) · [P1-M18 Traverse integration](archive/phase-1/milestone-18-visual-similarity-architecture.md#traverse-integration)
