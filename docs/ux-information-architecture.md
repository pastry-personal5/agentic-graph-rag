# UX information architecture

Status: Active

This document describes how the main window contains navigation, content and messages. The [UX glossary](ux-terms.md) defines the component names and labels. The [GUI specification](ux-gui.md#main-window-layout) defines how they behave.

## Main window layout

```text
Main window
├── Toolbar (full width)
│   └── Open Google Photos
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
│   │   ├── Status
│   │   └── Settings button (opens the Settings window)
│   ├── Side bar (optional, such as the Browse view bar)
│   │   └── Search view bar (P1-M22, when Search is selected)
│   │       ├── Basic Search
│   │       └── Ask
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

The saved main window layout includes the windowed frame, list widths by destination, navigation sidebar state, bottom pane state, and Traverse presentation preferences. The **Settings** button opens a separate window described in the [Settings information architecture](ux-settings-information-architecture.md).

## Destination layouts

The table describes the current workspace. Planned layouts are marked and link to their milestones.

| Destination or mode | List pane | Content pane |
|---------------------|-----------|--------------|
| Search · Basic Search | Search results and filters | Query field, item actions and selected-media details. [Basic Search workspace](ux-basic-search-information-architecture.md#workspace) |
| Search · Basic Search · Similar photos | Ranked photo results, account filter and coverage | Source photo and return action above the shared photo detail layout. |
| Search · Ask ([planned](archive/phase-1/phase-1.md#p1-m22--ask)) | Hidden | Account scope, chat transcript, evidence and fixed composer. [Ask workspace](ux-ask-information-architecture.md#navigation-and-workspace) |
| Browse · Capture time | Side bar: Browse view bar. Side panel: **Date groups** with a removal action in its three-dot menu. List pane: **Timeline** of the selected nodes, with the selected count and **More** in its header. | Details for the selected photo or video. |
| Browse · Google Photos order | Side bar: Browse view bar. List pane: account selector, remove selected button, **More** and the thumbnail list. | Details for the selected photo or video. |
| Browse · Theme | Side bar: Browse view bar. Side panel: **Themes** as a tree or a flat list, with account, kind, name filter and item counts. List pane: the selected theme's items, **Search for this theme** and **Change concept…**. | **Organize labels** while it is open. Otherwise actions for several selected items, then details for the selected photo or video. |
| Browse · Removed items | Side bar: Browse view bar. List pane: hidden. | Removed items with **Allow reimport**. |
| Traverse | Hidden | A media-centered Graph view with a local toolbar and viewport controls, beside one resizable Graph details inspector with **Relationships** and **Evidence** tabs. [Traverse workspace](ux-graph-information-architecture.md#traverse-workspace) |
| Import · Import Photos | Side bar: Import view bar. List pane: hidden. | **Google account** with a full-width entry field and **Recent Accounts…**, **Takeout export** with **Recent Folders…**, **Import options**, and **AI call budget** cards, followed by **Start Import**. The recent buttons open overlay dialogs. |
| Import · Import History | Side bar: Import view bar. List pane: import history. | Details and progress for the selected import, with **Statistics** and **Activity Details** in separate windows. |
| Update · New update | Side bar: Update view bar. List pane: hidden. | Update setup and access to Google Photos. |
| Update · Update history | Side bar: Update view bar. List pane: update history. | Progress for the selected update. |
| Index | Index history | Index setup, coverage or progress for a selected Index job. |
| Analyze · New analysis | Side bar: Analyze view bar. List pane: hidden. | Analysis setup. |
| Analyze · Analysis history | Side bar: Analyze view bar. List pane: analysis history. | Progress for the selected analysis. |
| Review · New review | Side bar: Review view bar. List pane: hidden. | Review setup. |
| Review · Review history | Side bar: Review view bar. List pane: review history. | Progress and changes for the selected review. |
| Status · Overall ([P2-M19](phase-2/phase-2.md#p2-m19--status)) | Side bar: Status view bar. List pane: hidden. | Account coverage table with unique library summary, latest Takeout photo/video counts and bitmap task setup shortcuts. |
| Status · Per-account ([P2-M19](phase-2/phase-2.md#p2-m19--status)) | Side bar: Status view bar. List pane: hidden. | Account selector above library (including Takeout scan counts), description and place, analysis, and indexing cards. |

Search and Google Photos order have account selectors. **Date groups** provides account and date selection in Browse by capture time, and **Themes** has its own account selector. One **Show historical records** command in the **View** menu applies to every view. The Browse view bar chooses the timeline's order or opens **Themes** or **Removed items**, where **Allow reimport** makes an item eligible for a future import or update.

Item details show the preview, title, source accounts, metadata, description, and findings as available. The toolbar offers **Find similar photos** for photos, **Show in Graph**, and **Remove from library…**. Browse item details use a toolbar with bitmap icons and text, followed by cards for the media preview, findings, capture information, what the item shows, and other metadata. **Show in Graph** opens the same item in Traverse.

## Search views

P1-M22 places the Search view bar immediately after the main navigation sidebar. It contains **Basic Search** and **Ask**, in that order. Basic Search opens on the first visit. The Search destination remembers the active view for the open library, and each view keeps its own state when switched out.

| View | Information architecture | GUI |
| --- | --- | --- |
| Basic Search | [Basic Search information architecture](ux-basic-search-information-architecture.md) | [Basic Search GUI](ux-basic-search-gui.md) |
| Ask | [Ask information architecture](ux-ask-information-architecture.md) | [Ask GUI](ux-ask-gui.md) |

## Traverse workspace

See the [Graph information architecture](ux-graph-information-architecture.md) for the workspace layout, graph details and navigation between destinations.

## Other destination details

Import setup places the account and export fields in separate cards, each with an information button. **Choose Export…** sits beside the read-only export field. Update setup uses the open item in the Google Photos browser and shows its source account. Import and update progress show the checkpoint, items added, descriptions written, call usage and available controls. The **Confirm moves and copies** view opens from the progress of a finished import or update. It holds the source and destination accounts, **To review** and **Decided** lists, and a way back to the job. Import setup places **Call limit** and its estimate in the **AI call budget** card above **Start Import**.

Index setup places the account choice and photo coverage above **Start indexing**. Index history and progress reuse the shared job controls.

Analysis setup places the **Account** choice above the **Items** options and shows the matching item count beside **Start analysis**. Analysis progress shows items analyzed, triples published, failed items, call usage and available controls.

Review setup places the **Items**, **Account** and capture date choices above the matching item count and **Start review**. It also opens from selected items in Browse or Search. Review progress shows the items reviewed, counts for each kind of fix, call usage and available controls above the **Changes** list. Each change links to its item and evidence.

From **Activity** or **Jobs** in the bottom pane, **View progress** opens the referenced job in its destination with that job selected. Queue jobs share [job controls](ux-gui.md#job-controls). A stopped update session opens its saved item in the browser for resuming.

The Google Photos browser replaces the content pane and temporarily takes the list pane's space. The navigation selection remains visible. Closing the browser returns to the previous destination and restores its selection and scroll position. Choosing a different destination closes the browser and opens that destination. The browser retains its session and open item while hidden.
