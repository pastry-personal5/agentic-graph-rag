# Basic Search GUI

Status: Active

This specification covers the existing saved-text search and similar-photo interfaces. See the [Basic Search information architecture](ux-basic-search-information-architecture.md) for entry points and pane structure.

## Saved-text search

- Place **Search photos** and the **Search** button above the item toolbar in the content pane. Return submits the query. Put the account selector and result status above the list.
- Show an initial prompt, empty library, no matches, invalid input, pending work and failed reads as distinct states. Use **Load more** for paging and **Retry** for recoverable errors. A retry for the selected item's details stays separate from a failed results read.
- Show the retained photo preview or video poster on the left and the title and detail cards on the right when the detail body is at least 560 logical points wide. Stack those regions at narrower widths. Follow the shared [item detail and removal rules](ux-gui.md#search-browse-and-graph).
- Place **Find similar photos** for a single photo, **Show in Graph**, **Correct details…**, and **Remove from library…** above the selected item as available. Use the shared item-toolbar and confirmation controls. P1-M22 adds **Ask about this item** for a single photo or video, opening the Ask composer with the selected item as an explicit reference. [Ask workspace](ux-ask-information-architecture.md#navigation-and-workspace)
- Support multiple selections with Command-click, Shift-click and Shift–Up or Down Arrow. Command–A selects loaded results. Show the selection count and expose **Clear selection**, **Review selected…** and **Remove selected from library…** above the preview. Preserve selection by canonical item ID when the result stays visible.

## Similar photos

- Show the source thumbnail or capture time with **Back to search** above the shared detail layout. Show indexing coverage and the account filter above the ranked results. Keep the source in place when selecting other photos in the results.
- Distinguish an unindexed source, unavailable index, an index that is populating, partial coverage, no similar photos, and a failed read. Offer **Go to Index** when indexing the source could help.
- Use the same paging, selection, details, and removal controls as saved-text search. **Back to search** restores the prior query and selection. Command–F returns to the text field. [M18 desktop delivery](archive/phase-1/milestone-18-visual-similarity-architecture.md)

## Acceptance walkthrough

- [ ] Submit a text query, change account, load another page, and select a photo or video. Confirm the status, rows and preview follow the current query and selection.
- [ ] Resize the content pane across the layout threshold. Confirm the preview and cards switch between side by side and stacked and that actions stay above the preview.
- [ ] Select all with unloaded pages remaining. Confirm the action applies to the loaded results and that the selection count is shown before removal.
- [ ] Open similarity, change the selected result, and return to the saved-text view. Confirm the source remains fixed during similarity and the previous query, selection and scroll position return.
- [ ] When the P1-M22 Search view bar is present, switch to Ask and back and confirm Basic Search restores its state. [Validation scope](contribution-guide.md#test-scope-by-milestone)
