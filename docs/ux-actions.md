# Canonical app actions

Status: Active

This catalog defines app command IDs, display names, target contexts, explanations, and factory shortcuts. The current app provides Command–F for **Find photos** and Command–Comma for **Settings**. The owner can change them in [Settings](ux-gui.md#keyboard-shortcuts). `crates/domain/src/shortcuts.rs` holds the same list, and a test compares the two.

## Action rules

- A canonical action is one command with one stable ID. A menu item, toolbar button, and shortcut that invoke the same command use that ID and share its availability checks and any required confirmation. For example, the Settings gear and the app menu entry both invoke `open_settings`. Component labels and identifiers come from the [UX glossary](ux-terms.md).
- In the shortcut editor, **Original** shows the read-only list shipped with the app. **Current** shows the effective list. Each can contain zero, one, or several shortcuts. Start with the factory list and store changes by action ID, including an empty list if the owner clears all factory shortcuts. Applying the factory list or resetting removes the override.
- Standard macOS commands, text-editing bindings, and control navigation keep their native behavior. Tab navigation, arrow-key movement, Escape to dismiss a temporary view, and Return to submit a focused field belong to the control that handles them.
- When adding an app action, define its ID, name, context, explanation, and factory list here. The action remains in the catalog even when its feature is unavailable in the current view.

## Context and availability

**App** actions are available while the app is active, subject to modal and editing rules. **Main window** actions require the main window to be active. A context that names a destination, pane, or setup requires that part of the main window to be visible and available for interaction. For example, **Collapse bottom pane** requires the pane to be expanded, and **Close Google Photos** requires the browser to be open.

Resolve the target from the current view when invoking an action. **View progress** opens the job or update session referenced by the current entry. Item actions use the item shown in Item details or selected in Removed items. The Job menu uses the job selected in Import History, Index history, Analysis history, Review history, or Update history. Foreground updates resume from the saved item in the browser. **Review…** uses every item selected in the list, or the item shown in Item details. **Start Import** and **Start slideshow** have their own [setup prerequisites](ux-gui.md#importing-and-updating-the-library), as do [Index](ux-gui.md#indexing-photos), [Analyze](ux-gui.md#analyzing-the-library), and [Review](ux-gui.md#reviewing-the-graph). **Cancel job…** opens the same [confirmation sheet](ux-gui.md#job-controls) from every entry point. **Remove from library…** opens the same [confirmation sheet](ux-gui.md#search-browse-and-graph) from every entry point. **Remove selected from library…** uses the selected **Date groups** nodes from the header's **Date group actions** menu, the Browse list selection from the header or **More** menu, or the Search selection from the toolbar above the preview area. It opens the same sheet with a count from every entry point.

The native menu places graph commands under **Navigate → Graph**. **Show in Graph** uses the active Browse or Search item. Graph controls require Traverse, and each action checks the state it needs. For example, **Back to previous root** needs a previous scene, and **Focus here** needs a selected node other than the root. Node controls and supporting media links supply their own target. [Graph links](ux-graph-gui.md#browse-and-graph-links)

A shortcut for an action that repeats on every row, such as **Undo** or **View change**, uses the current row of the list that has keyboard focus. Clicking a row makes it current. Without a current row, the shortcut does nothing. On the **Evidence** tab in Traverse, **View change** and **Correct details…** use the selected relationship and need no focus. **Remove selected from library…** applies to the date groups only while the date tree has keyboard focus.

Shortcut contexts overlap when the same window and view satisfy both actions' context requirements. For example, **Open Settings** overlaps **Find photos** in the main window, and **Show Activity** overlaps item actions while Item details is visible. Check overlap independently of temporary availability. **Stop** and **Resume** share a context even though each requires a different job state. Apply the [same conflict checks](ux-gui.md#keyboard-shortcuts) when editing or resetting a binding.

## Action catalog

**None** means no factory shortcut is specified. The explanations supply the text for the **Explanation** column.

| Action | ID | Context | Original | Explanation |
|--------|----|---------|----------------------------|-------------|
| Open Settings | `open_settings` | App | ⌘, | Open or raise the Settings window. |
| Open Search | `open_search` | Main window | None | Open the Search destination. |
| Find photos | `find_photos` | Main window | ⌘F | Open Basic Search in the Search destination and focus the search field. |
| Ask a question | `ask_a_question` | Main window | None | Open the Ask view in the Search destination and focus the chat composer. |
| Ask about this item | `ask_about_item` | Basic Search item details | None | Open Ask with the selected photo or video as a visible composer reference, subject to the Ask account scope. [P1-M22](archive/phase-1/phase-1.md#p1-m22--ask) |
| Open Browse | `open_browse` | Main window | None | Open the library timeline. |
| Open Traverse | `open_graph` | Main window | None | Open the graph destination. |
| Show in Graph | `show_in_graph` | Item details | None | Focus the selected photo or video in Traverse. |
| Show in Browse | `show_in_browse` | Graph details | None | Reveal the selected or explicitly invoked supporting media in Browse. |
| Back to previous root | `graph_back` | Traverse | None | Restore the previous graph scene. |
| Focus here | `graph_refocus` | Traverse | None | Make the selected node the root. |
| Expand | `graph_expand` | Traverse | None | Expand the selected or explicitly invoked node across enabled relationship groups. |
| Collapse | `graph_collapse` | Traverse | None | Collapse that node's expansions while retaining shared branches. |
| Rearrange | `graph_rearrange` | Traverse | None | Recalculate the current force-directed layout. |
| Reopen closed expansions | `graph_undo` | Traverse | None | Restore the graph from before the last expansion, if that expansion closed others. |
| Zoom in | `graph_zoom_in` | Traverse | None | Enlarge the graph view. |
| Zoom out | `graph_zoom_out` | Traverse | None | Reduce the graph view scale. |
| Fit graph | `graph_fit` | Traverse | None | Frame the visible graph in the canvas. |
| Graph filters | `graph_filters` | Traverse | None | Open the shared relationship and entity-category filters. |
| Radial layout | `graph_layout_radial` | Traverse | None | Switch to the Radial layout. |
| Force-directed layout | `graph_layout_force_directed` | Traverse | None | Switch to the Force-directed layout. |
| Open Import | `open_import` | Main window | None | Open the Takeout import destination. |
| Open Update | `open_update_library` | Main window | None | Open the library update destination. |
| Open Index | `open_index` | Main window | None | Open the photo indexing destination. |
| Open Analyze | `open_analyze` | Main window | None | Open the analysis destination. |
| Open Review | `open_review` | Main window | None | Open Review. |
| Open Status | `open_status` | Main window | None | Open the account coverage dashboard. [P2-M19](phase-2/phase-2.md#p2-m19--status) |
| Open Google Photos | `open_google_photos` | Main window | None | Open the embedded Google Photos browser. |
| Open Item | `open_update_item` | Update progress | None | Open the stopped update’s last saved item, or its starting item if no step was saved, in the embedded browser. |
| Close Google Photos | `close_google_photos` | Google Photos browser | None | Return to the previous destination while retaining the browser session. |
| Show Activity | `show_activity` | Main window | None | Expand the bottom pane and show the activity log. |
| Show Jobs | `show_jobs` | Main window | None | Expand the bottom pane and show running, queued and stopped jobs. |
| Show Problems | `show_problems` | Main window | None | Expand the bottom pane and show unresolved problems. |
| Collapse bottom pane | `collapse_bottom_pane` | Expanded bottom pane | None | Collapse the bottom pane to its tab strip. |
| Resolve corrections… | `resolve_correction_merge` | Problems | None | Choose which owner corrections an interrupted import will carry into the merged record. |
| View progress | `view_progress` | Activity, Jobs or Problems entry | None | Open the referenced job or update session in its destination. |
| Find similar photos | `find_similar_photos` | Item details | None | Search for photos similar to the single selected photo, with indexing guidance when its vector is unavailable. |
| Correct details… | `correct_details` | Item details or Graph details for a media item or claim | None | Open the correction sheet for one photo or video and its findings. [P1-M20](archive/phase-1/milestone-20-owner-corrections-overview.md) |
| Review… | `review_items` | Item details or multiple selection | None | Open the review setup with the selected items. |
| View change | `view_review_change` | Finding in Item details or Graph details | None | Open the review change behind a finding. |
| Remove from library… | `remove_from_library` | Item details | None | Open the confirmation sheet for removing the selected item from the local library. |
| Remove selected from library… | `remove_selected_from_library` | Browse or Search selection | None | Open the confirmation sheet for removing items from the selected date groups or list results in one job. |
| Browse by theme | `browse_by_theme` | Browse | None | Show the themes and the items of the selected theme. |
| Search for this theme | `search_for_theme` | Browse by theme | None | Open Basic Search with the theme's name and account. |
| Change concept… | `change_concept` | Browse by theme | None | Choose the concept of the selected theme's labels, or none. For a concept, move a label that joined its row. |
| Organize… | `organize_labels` | Browse by theme | None | Open the setup, progress and history of the job that places labels in concepts. |
| Start organizing labels | `start_concepts` | Browse by theme | None | Start placing the waiting labels or all labels. |
| Open Removed items | `open_removed_items` | Browse | None | Show the items removed from the local library. |
| Allow reimport | `allow_reimport` | Removed items | None | Make the selected removed item eligible for a future import or update. |
| New import | `new_import` | Import | None | Open the setup for a Takeout import. |
| Start Import | `start_import` | Import Photos | None | Start importing the selected Takeout export for its source account using the reimport choice from setup. |
| Continue without capture places… | `continue_without_capture_places` | Import progress | None | Confirm skipping pending and remaining capture-place lookups and requeue the stopped import. |
| New update | `new_update` | Update | None | Open the setup for a library update. |
| Start slideshow | `start_update` | Google Photos browser | None | Start app-controlled playback and save the open starting photo first. |
| Pause slideshow | `pause_update` | Running foreground update | None | Pause playback and settle any operation already dispatched. |
| Resume slideshow | `resume_update` | Paused or stopped update in the Google Photos browser | None | Recheck the account and visible slide before continuing ingestion. |
| New index | `new_index` | Index | None | Open the setup for a photo indexing job. |
| Start indexing | `start_indexing` | Index setup | None | Start indexing eligible photos in the chosen account scope. |
| New analysis | `new_analysis` | Analyze | None | Open the setup for an analysis. |
| Start analysis | `start_analysis` | Analysis setup | None | Start analyzing the selected items. |
| New review | `new_review` | Review | None | Open the setup for a review. |
| Start review | `start_review` | Review setup | None | Start reviewing the matching items. |
| Undo | `undo_review_change` | Review change | None | Reverse one change and record that as the owner's decision. |
| Undo all changes… | `undo_review` | Selected review | None | Open the confirmation sheet for undoing the review's changes. |
| Stop slideshow | `stop_update` | Active foreground update | None | Stop playback and keep the committed photos. |
| Stop | `stop_job` | Selected job | None | Stop the running job so it can be resumed later. |
| Choose Export… | `replace_export` | Job stopped by an export problem | None | Choose the export again for the stopped job. |
| Resume | `resume_job` | Selected job | None | Put the stopped job at the front of the queue. |
| Cancel job… | `cancel_job` | Selected job | None | Open the confirmation sheet for ending the job permanently. |
| Confirm moves and copies | `confirm_moves_and_copies` | Finished import or update | None | Open the possible moves and copies for the job's items. [P2-M22](phase-2/phase-2.md#p2-m22--confirm-moves-and-copies) |
| Confirm all clear matches… | `confirm_clear_transfers` | Confirm moves and copies | None | Open the confirmation sheet for recording every clear match as a move or a copy. |
| Undo | `undo_transfer` | Item details or decided moves and copies | None | Undo the selected decisions and make their sources current again. |
| Show historical records | `show_historical_records` | Main window | None | Show or hide records that confirmed moves left behind, in every view. |
