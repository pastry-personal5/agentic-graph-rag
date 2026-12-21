# Basic Search information architecture

Status: Active

Basic Search is the existing saved-text and photo-similarity interface in the Search destination. P1-M22 names it **Basic Search** in the Search view bar. The [Basic Search GUI specification](ux-basic-search-gui.md) defines its controls and states.

## Entry points

- When P1-M22 adds the [Search view bar](ux-information-architecture.md#search-views), the first **Basic Search** visit opens its saved-text view. The **Find photos** command and Command–F explicitly return to the saved-text field.
- **Find similar photos** opens the similarity results state in Basic Search using the selected photo as its source. The owner can start from Browse or from a single photo in Basic Search.
- [Ask](ux-ask-information-architecture.md) is the other view in the Search destination. Basic Search keeps its query, account choice, selected items and scroll position while Ask is open.

## Workspace

```text
Search → Basic Search
├── List pane
│   ├── Account scope and result status
│   ├── Ranked media results
│   └── Load more or retry
└── Content pane
    ├── Search photos field and Search button
    ├── Item actions and selection state
    └── Selected item
        ├── Photo preview or video poster
        └── Title, Findings, Captured on, Shows and Other metadata
```

Saved-text results use the current canonical media record. Matching uses saved titles, descriptions, permitted imported captions, current capture-place labels, and effective findings. The account selector limits eligible copies and imported captions. One result represents each matching canonical item. [M17 search contract](archive/phase-1/milestone-17-photo-search-architecture.md#search-contract)

## Similar photos

Similarity uses the same list and content panes. The list contains the account filter, indexing coverage and ranked photos. The content pane identifies the source photo and offers **Back to search** above the selected result's details. Selecting a result changes the preview while the source stays fixed. Returning restores the text query, matching results and previous selection where they remain valid. [M18 similarity design](archive/phase-1/milestone-18-visual-similarity-architecture.md)

**Show in Graph** opens the selected item's graph in Traverse. The list and detail panes preserve their state on return when the items remain available. [Traverse workspace](ux-graph-information-architecture.md#traverse-workspace)
