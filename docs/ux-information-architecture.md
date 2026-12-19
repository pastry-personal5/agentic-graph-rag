# UX information architecture

Status: Active

This document describes how the main window contains navigation, content and messages. The [UX glossary](ux-terms.md) defines the component names and labels. The [GUI specification](ux-gui.md#main-window-layout) defines how they behave.

## Main window layout

```text
Main window
├── Toolbar (full width)
│   └── Google Photos button
├── Middle row
│   ├── Navigation sidebar
│   │   ├── Search
│   │   ├── Browse
│   │   ├── Traverse
│   │   ├── Import
│   │   ├── Update
│   │   ├── Index
│   │   ├── Analyze
│   │   ├── Review
│   │   └── Settings button (opens the Settings window)
│   ├── Side bar (optional, such as the Browse view bar)
│   ├── Side panel (optional, such as the capture date tree)
│   ├── List pane (optional)
│   └── Content pane
└── Bottom pane (full window width, below the entire middle row)
    ├── Bottom pane resize divider (top edge, visible when expanded)
    ├── Activity (chronological log)
    ├── Jobs (running, queued and stopped jobs)
    └── Problems (unresolved failures and blocks)
```

The middle row contains the navigation sidebar, optional side bar, optional side panel, optional list pane and content pane from left to right. The side panel has its own divider, and the content pane keeps at least 520 points. The [bottom pane](ux-gui.md#bottom-pane) sits at the bottom of the main window, beneath the entire middle row. Both the expanded pane and the collapsed tab strip span the full window width. A horizontal divider at the top of the expanded pane adjusts its height and the height available to the middle row. The toolbar, navigation sidebar and bottom pane stay available across destinations. The navigation sidebar toggles between the labeled view and an icon rail. Where a list pane is present, its divider lets the owner redistribute space between the list and content. Otherwise the content pane fills the available space beside the navigation sidebar.

The **Settings** button opens a separate window described in the [Settings information architecture](ux-settings-information-architecture.md).

## Destination layouts

Find photos, Browse, Import, Update and Analyze are implemented. Index, visual similarity, Ask, Traverse, Review and historical-record controls are planned.

| Destination or mode | List pane | Content pane |
|---------------------|-----------|--------------|
| Search · Find photos | Search results and filters | Search mode control, search field and photo actions above a two-column view. The photo is on the left. The title, Findings, Metadata and any confirmed move history form a vertical column on the right. |
| Search · Similar photos | Ranked photo results, account filter and coverage | Source photo and return action above the shared photo detail layout. |
| Search · Ask | Hidden | Search mode control, question field and filters above the answer and supporting photos. Citations open the relevant photo and evidence. |
| Browse · Capture time | Side bar: Browse view bar. Side panel: **Date groups** with a removal action in its three-dot menu. List pane: **Timeline** of the selected nodes, with the selected count and **More** in its header. | Details for the selected photo or video. |
| Browse · Google Photos order | Side bar: Browse view bar. List pane: account selector, remove selected button, **More** and the thumbnail list. | Details for the selected photo or video. |
| Browse · Removed items | Side bar: Browse view bar. List pane: hidden. | Removed items with **Allow reimport**. |
| Traverse | Hidden | A photo-centered Graph view with a local toolbar and viewport controls, beside one resizable Graph details inspector with Relationships and Evidence tabs. [Traverse workspace](#traverse-workspace) |
| Import · Import Photos | Side bar: Import view bar. List pane: hidden. | **Google account**, **Takeout export**, **Import options**, and **AI call budget** cards, followed by **Start Import**. |
| Import · Import History | Side bar: Import view bar. List pane: import history. | Details and progress for the selected import. |
| Update · New update | Side bar: Update view bar. List pane: hidden. | Update setup and access to Google Photos. |
| Update · Update history | Side bar: Update view bar. List pane: update history. | Progress for the selected update. |
| Index | Index history | Index setup, coverage or progress for a selected Index job. |
| Analyze · New analysis | Side bar: Analyze view bar. List pane: hidden. | Analysis setup. |
| Analyze · Analysis history | Side bar: Analyze view bar. List pane: analysis history. | Progress for the selected analysis. |
| Review | Review history | Review setup, or progress and changes for the selected review. |

Filters near the photo search results, question field and timeline let the owner select an account and include historical records. The Browse view bar chooses the timeline's order or opens **Removed items**, where **Allow reimport** makes an item eligible for a future import or update.

Item details show the preview, title, source account, metadata, description, findings and any confirmed move history. Actions let the owner find similar photos, correct supported fields and remove the item. Graph details show the selected node or relationship, supporting evidence and available corrections. Both views identify owner corrections and conflicting AI findings. Browse item details use a toolbar with bitmap icons and text, followed by cards for the media preview, findings, capture information, what the item shows, and other metadata. **Show in Graph** opens the same item in Traverse. Graph details group the selected node, relationships and evidence into cards with **Show in Browse** for media nodes and supporting items.

## Traverse workspace

Traverse lets the owner follow a photo or video through meaningful connections and inspect the source of each claim. The root stays identifiable while the selection changes. The workspace has two content regions: the exploratory canvas and the selected item's inspector. The navigation sidebar, global toolbar and bottom pane retain their normal positions.

```text
┌────────────────────────────────────────────────────────────────────────────────────────────────────────────┐
│ Shared main-window toolbar                                                                                 │
├────────────┬────────────────────────────────────────────────────────────────┬──────────────────────────────┤
│ Search     │ ‹  Root: Jeju sunrise  [Radial / Force-directed] [Filters]     │ Graph details                │
│ Browse     │ 24 items waiting for analysis    Go to Analyze                 │ [preview] Jeju sunrise  ↗    │
│ Traverse   │                                                                │ Photo · Dec 18               │
│ Import     │                     [Jeju trip]                                │ Expand   Collapse            │
│ Update     │                          ↑                                     │                              │
│ Index      │                     Taken during                               │ Relationships │ [Evidence]   │
│ Analyze    │                                                                │ Depicts · kayak              │
│ Review     │  [Previous] ─────▶ [ROOT PHOTO] ──Next────▶ [Photo]            │ AI finding                   │
│            │                          │  +  −                               │ Supporting excerpt           │
│            │                        Depicts                                 │                              │
│            │                          ↓                                     │   “...a kayak...”            │
│            │                       [Kayak]                                  │   [preview] Source photo  ↗  │
│            │                                                                │   Source context  ›          │
│            │ 5 nodes · 4 relationships             −  100%  +  Fit          │   Provenance  ›              │
├────────────┴────────────────────────────────────────────────────────────────┴──────────────────────────────┤
│ Activity   Jobs   Problems                                                                                 │
└────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

With the bottom pane at its maximum height, the same controls remain in place:

```text
┌─────────────────────────────────────────────────┬─────────────────────────────┐
│ ‹ Root title…   Radial / Force   Filters        │ Graph details               │
│ Waiting analysis · Go to Analyze                │ Selected node / actions     │
│           [entity]    [photo]                   │ Relationships │ [Evidence] │
│                        /                        │ Selected relationship       │
│                  [ROOT]                         │ Supporting excerpt …        │
│ Scene status             − 100% + Fit           │                      scroll │
└─────────────────────────────────────────────────┴─────────────────────────────┘
                          Expanded global bottom pane
```

- At the 1500 × 900 minimum window width with the 112-point navigation sidebar, use a 400-point Graph details inspector by default, a 10-point shared-style resize divider and approximately 978 points of canvas width. Allow inspector width from 340 to 480 points and preserve at least 640 points of canvas where the shell permits. Restore the divider width using the existing layout settings. These are initial design dimensions to verify in the native app.
- Place the local graph toolbar above the canvas, with Back and the current root on the leading side and Layout and Filters on the trailing side. Place Rearrange beside the layout selector when Force-directed is selected. Keep zoom and fit in a small viewport control group at the lower trailing edge of the canvas. Reserve space around these controls and the lower leading scene status.
- Pin the compact selected-node summary and actions at the top of Graph details. Below this shared header, place a two-tab control: **Relationships** (direction-based groups) and **Evidence** (selected relationship, supporting excerpt and media, with source context, provenance, competing findings and history disclosures). The selected tab scrolls independently and restores its scroll position when revisited. Selecting a relationship opens Evidence automatically. Selecting a different node returns to Relationships. Preserve the selected relationship when the owner manually switches to Relationships.
- When the bottom pane grows, keep the toolbar, compact inspector header and the two tab labels visible. The canvas height shrinks and the inspector body scrolls independently. At the minimum window size with the bottom pane at its maximum allowed height, maintain the same two regions and the viewport controls. Elide the root title in the toolbar if needed and expose its full value on hover and through accessibility. Let inspector text wrap and rows grow.
- With an empty or unfocused library, use a centered guidance state in the content pane. The relevant route is Go to Import when empty or Go to Browse when a media focus is needed. Mount the canvas and inspector once a root is supplied. Surface waiting-for-analysis coverage here as well as in the focused workspace.

[Traverse GUI specification](ux-gui.md#exploring-the-graph) · [P1-M19 architecture](phase-1/milestone-19-graph-exploration-architecture.md)

## Other destination details

Import setup places the account and export fields in separate cards, each with an information button. **Choose Export…** sits beside the read-only export field. Update setup uses the open item in the Google Photos browser and shows its source account. Import and update progress show the checkpoint, items added, descriptions written, call usage and available controls. **Confirm moves and copies** opens from the job that found possible transfers. Import setup places **Call limit** and its estimate in the **AI call budget** card above **Start Import**.

Index setup places the account choice and photo coverage above **Start indexing**. Index history and progress reuse the shared job controls.

Analysis setup places the **Account** choice above the **Items** options and shows the matching item count beside **Start analysis**. Analysis progress shows items analyzed, triples published, failed items, call usage and available controls.

Review setup places the **Items**, **Account** and capture date choices above the matching item count and **Start review**. It also opens from selected items in Browse or Search. Review progress shows the items reviewed, counts for each kind of fix, call usage and available controls above the **Changes** list. Each change links to its item and evidence.

From **Activity** or **Jobs** in the bottom pane, **View progress** opens the referenced job in its destination with that job selected. The [job controls](ux-gui.md#job-controls) are the same in the bottom pane and in each destination.

The Google Photos browser replaces the content pane and temporarily takes the list pane's space. The navigation selection remains visible. Closing the browser returns to the previous destination and restores its selection and scroll position. Choosing a different destination closes the browser and opens that destination. The browser retains its session and open item while hidden.
