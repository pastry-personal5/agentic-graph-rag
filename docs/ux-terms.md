# UX terms

Status: Active

This glossary defines component names, UI labels and conventions for identifiers for the [main window layout](ux-information-architecture.md#main-window-layout), the [destination layouts](ux-information-architecture.md#destination-layouts), and the [Settings window layout](ux-settings-information-architecture.md#settings-window-layout). The [canonical app actions](ux-actions.md) define the commands those components can invoke.

Use component names as ordinary nouns in prose. Use sentence case for new labels, preserving established labels and proper names such as **Import Photos** and **Google Photos**. Use the visible label as the accessible name. For an icon-only control, use the listed label for both its tooltip and accessible name. When a region needs an accessible name, describe what it contains, such as **Search results** for the list pane in photo search. Use an ellipsis for a command that needs more input before it takes effect.

## Main window and navigation

| Component | UI label | Lower camel case | Snake case | Meaning |
|-----------|----------|------------------|------------|---------|
| Main window | — | `mainWindow` | `main_window` | Primary application window. |
| Toolbar | — | `toolbar` | `toolbar` | Full-width row of controls shared by all destinations. |
| Google Photos button | Open Google Photos | `openGooglePhotosButton` | `open_google_photos_button` | Toolbar button that opens the embedded browser. |
| Google Photos browser | Google Photos | `googlePhotosBrowser` | `google_photos_browser` | Embedded browser for signing in, switching accounts and opening a starting item for a library update. |
| Close Google Photos button | Close Google Photos | `closeGooglePhotosButton` | `close_google_photos_button` | Closes the browser view and returns to the current destination. |
| Google Photos status | — | `googlePhotosStatus` | `google_photos_status` | Line above the page that names the signed-in account, the open item or the next step. [States](archive/phase-1/milestone-09-google-photos-browser-architecture.md#viewer-states) |
| Google Photos site | — | `googlePhotosSite` | `google_photos_site` | Current site host, or the host of a link that the app blocked. |
| Reload button | Reload | `reloadGooglePhotosButton` | `reload_google_photos_button` | Loads the current page again, including after the page stops working. |
| Navigation sidebar | — | `navigationSidebar` | `navigation_sidebar` | Collapsible left rail or labeled sidebar for switching destinations and opening Settings. |
| Toggle navigation sidebar | Collapse navigation sidebar / Expand navigation sidebar | `toggleNavigationSidebar` | `toggle_navigation_sidebar` | Switches between labeled navigation and an icon rail. |
| Search destination | Search | `searchDestination` | `search_destination` | Search saved library text, view similarity results, or ask questions. |
| Browse destination | Browse | `browseDestination` | `browse_destination` | Explore the library by capture time or Google Photos order. |
| Graph destination | Traverse | `graphDestination` | `graph_destination` | Explore graph data, inspect supporting evidence, and correct details on a selected item or claim. |
| Import destination | Import | `importDestination` | `import_destination` | View the import history or import an account's initial library from Google Takeout. |
| Library update destination | Update | `libraryUpdateDestination` | `library_update_destination` | Apply incremental changes from the signed-in Google Photos account. |
| Index destination | Index | `indexDestination` | `index_destination` | Index retained photo thumbnails for local visual similarity. |
| Analyze destination | Analyze | `analyzeDestination` | `analyze_destination` | Build graph triples from saved titles and descriptions. |
| Review destination | Review | `reviewDestination` | `review_destination` | Checks and automatically fixes graph triples. |
| Status destination | Status | `statusDestination` | `status_destination` | Account-level coverage and processing status. [P2-M19](phase-2/phase-2.md#p2-m19--status) |
| Status view bar | Status views | `statusViewBar` | `status_view_bar` | Bitmap buttons for Overall and Per-account. |
| Overall table | Overall | `statusOverallTable` | `status_overall_table` | Sortable account counts and unique-library summary. |
| Per-account cards | Per-account | `statusAccountCards` | `status_account_cards` | Coverage, source and eligible-work details. |
| Per-account library card | Library | `statusLibraryCard` | `status_library_card` | Local item counts, recorded Next transitions, source coverage and Takeout scans. |
| Status account selector | Account | `statusAccountSelector` | `status_account_selector` | Select an account by stable local ID. |
| Side bar | — | `sideBar` | `side_bar` | Optional fixed-width strip between the navigation sidebar and the list pane, such as the Browse view bar. |
| Side panel | — | `sidePanel` | `side_panel` | Optional resizable pane after the side bar, such as the capture date tree. |
| List pane | — | `listPane` | `list_pane` | Optional pane for the active destination's results, timeline or job history. |
| Content pane | — | `contentPane` | `content_pane` | Pane for the active destination's content or the embedded browser. |
| Settings button | Settings | `settingsButton` | `settings_button` | Gear button that opens the settings window. |

A dash indicates no prescribed label or identifier in that column. The lower camel case ID is the QML `objectName` when the control has one. Navigation sidebar buttons and bottom pane tabs use their [action ID](ux-actions.md#action-catalog) instead, such as `open_import` and `show_jobs`. Other IDs are naming conventions.

## Jobs

| Term | Meaning |
|------|---------|
| Job | A Takeout import, Index, analysis, review, label organization, or bulk removal that the owner starts and controls. |
| Update session | A foreground Google Photos slideshow run controlled through the browser bar. |
| Job queue | The order in which jobs run, one at a time. [Queue rules](product-behavior.md#jobs-and-the-job-queue) |
| Task | One unit of work inside a job, such as describing one photo. Use this term in code and architecture docs, not in the UI. |

Use American English in the UI, docs and identifiers. The destination and verb are **Analyze**. The noun is **analysis**, as in **Start analysis**.

## Settings

| Component | UI label | Lower camel case | Snake case | Meaning |
|-----------|----------|------------------|------------|---------|
| Settings window | Settings | `settingsWindow` | `settings_window` | Separate window for application preferences. |
| Settings sidebar | — | `settingsSidebar` | `settings_sidebar` | Left sidebar that lists settings categories. |
| Settings category | Varies by category | `settingsCategory` | `settings_category` | Selectable sidebar row with a bitmap icon and a text label. |
| Settings pane | Varies by category | `settingsPane` | `settings_pane` | Right pane that shows the selected category's heading and controls. |
| Settings card | Varies by group | `settingsCard` | `settings_card` | Optional titled group of related controls in the settings pane. |
| Import settings | Import | `importSettings` | `import_settings` | Category for Takeout capture-place lookups and Geoapify usage. |
| AI task settings | AI Task | `taskSettings` | `task_settings` | Category for the default call limit and task assignments. |
| AI backend settings | AI backends | `backendSettings` | `backend_settings` | Category for backend configuration, permissions, and throttling. |
| Task assignments section | Task assignments | `taskAssignments` | `task_assignments` | Cards assigning a saved backend and model to each AI task category. |
| Task assignment card | Task name | `taskAssignmentCard` | `task_assignment_card` | Individual card containing backend/model selection, reasoning effort and status. |
| Backend and model tree | AI Backend and Model | `backendModelTree` | `backend_model_tree` | Root, saved backend and model hierarchy. |
| Copy task assignment section | Copy task assignment | `copyTaskAssignment` | `copy_task_assignment` | Radio-selected source task and action to copy its backend and model to all tasks. |
| Web search settings | Web search | `webSettings` | `web_settings` | Category for the web search switch, the state of both services and their test. |
| Web search cache card | Cache | `webCache` | `web_cache` | Size and location of the saved web searches, and the action to clear them. |
| Keyboard shortcut settings | Keyboard Shortcuts | `shortcutSettings` | `shortcut_settings` | Views and changes the shortcuts of app actions. |
| Keyboard shortcuts table | — | `shortcutTable` | `shortcut_table` | One row per [app action](ux-actions.md#action-catalog), with original and current shortcuts. |
| Shortcut editor | — | `shortcutEditor` | `shortcut_editor` | Edits the current shortcut list for one action. |
| Remove shortcut button | Remove shortcut | `removeShortcutButton` | `remove_shortcut_button` | Bitmap minus button beside each current shortcut. Removes that shortcut alone. |
| Add shortcut button | Add shortcut | `addShortcutButton` | `add_shortcut_button` | Bitmap plus button immediately left of Reset. Starts recording another shortcut for the action. |
| Reset shortcut button | Reset to Factory Default | `resetShortcutButton` | `reset_shortcut_button` | Restores the action's full list of factory shortcuts. |
| Call limit settings | Default call limit | `callLimitSettings` | `call_limit_settings` | Control in AI Task for the default call limit of new jobs. |
| Original photos switch | Show original photos in Activity Details | `showOriginalPhotos` | — | Shows photos at full size instead of at most 2,180 pixels. On by default. |
| Capture-place lookup checkbox | Look up capture places | `lookUpCapturePlaces` | — | Sets the lookup policy for new Takeout imports. |
| Skip capture-place lookup action | Continue without capture places… | `continueWithoutCapturePlacesButton` | `continue_without_capture_places` | Offers to skip the pending and remaining lookups on a stopped Takeout job. |

## Bottom pane

| Component | UI label | Lower camel case | Snake case | Meaning |
|-----------|----------|------------------|------------|---------|
| Bottom pane | — | `bottomPane` | `bottom_pane` | Pane spanning the full main window width beneath the navigation sidebar and all visible workspace panes. |
| Bottom pane resize divider | Resize bottom pane | `bottomDivider` | `bottom_divider` | Horizontal divider above the tab strip that adjusts the height of the expanded bottom pane. |
| Activity tab | Activity | `activityTab` | `activity_tab` | Opens the chronological activity log. |
| Activity log | — | `activityLog` | `activity_log` | Scrollable history of messages from across the app. |
| Jobs tab | Jobs | `jobsTab` | `jobs_tab` | Shows running, queued and stopped jobs with their controls. |
| Problems tab | Problems | `problemsTab` | `problems_tab` | Shows unresolved failures and blocks. Its label includes a count when problems need attention. |
| Collapse bottom pane button | Collapse bottom pane | `collapseBottomPaneButton` | `collapse_bottom_pane_button` | Collapses the pane to its tab strip. |
| View progress button | View progress | `viewProgressButton` | `view_progress_button` | Opens the referenced job or update session in its destination. |

## Destination components

Use these names and labels in the [destination layouts](ux-information-architecture.md#destination-layouts).

| Component | UI label | Lower camel case | Snake case | Meaning |
|-----------|----------|------------------|------------|---------|
| Search view bar | Search views | `searchViewBar` | `search_view_bar` | Secondary vertical sidebar with the Basic Search and Ask icon buttons. |
| Photo search mode | Basic Search | `basicSearchMode` | `basic_search_mode` | Opens the saved-text and similarity results interface. The Find photos command also selects this view. |
| Question mode | Ask | `askMode` | `ask_mode` | Opens the chat for asking questions about the library. |
| Search field | Search photos | `searchField` | `search_field` | Input for a photo search query. |
| Question field | Ask a question | `questionField` | `question_field` | Multiline composer fixed below the chat transcript. |
| Ask media reference | — | `askMediaReference` | `ask_media_reference` | Optional selected photo or video attached to a question. |
| Ask transcript | — | `askTranscript` | `ask_transcript` | Scrollable messages, answers, and their evidence. |
| Reasoning disclosure | Reasoning | `askReasoning` | `ask_reasoning` | The current activity and a summary of the verified investigation for one reply. |
| Search results | Search results | `liveSearchResults` | `live_search_results` | Photos and videos that match the saved-text query. The synthetic preview uses `searchResults`. |
| Similar photos | Similar photos | `liveSearchResults` | `live_search_results` | The same list in similarity mode, with ranked photo results and index coverage. |
| Answer | Answer | `answer` | `answer` | Written response with citations to supporting evidence. |
| Supporting photos | Supporting photos | `supportingPhotos` | `supporting_photos` | Evidence for a question, available even when the app cannot provide a written answer. |
| Browse view bar | Browse views | `browseViewBar` | `browse_view_bar` | Bitmap buttons for capture time order, Google Photos order, themes, and **Removed items**. |
| Capture time view button | Browse by capture time | `browseByCaptureTime` | `browse_by_capture_time` | Shows the capture date tree and lists the selected nodes by capture time across accounts. |
| Google Photos order view button | Browse by Google Photos order | `browseByGooglePhotosOrder` | `browse_by_google_photos_order` | Lists one account's items in the sequence observed in Google Photos. |
| Theme view button | Browse by theme | `browseByTheme` | `browse_by_theme` | Shows **Themes** and lists the selected theme's items. |
| Theme list | Themes | `themeList` | `theme_list` | Side panel list of labels that at least two items share, with item counts. One theme can be selected. |
| Theme account selector | Account | `themeAccount` | `theme_account` | Limits theme counts and items to one account. |
| Theme kind selector | Kind | `themeKind` | `theme_kind` | Shows all labels, or only themes, activities or things. |
| Theme filter | Filter themes | `themeFilter` | `theme_filter` | Filters the theme list by name. |
| Theme search button | Search for this theme | `searchForTheme` | `search_for_theme` | Opens Basic Search with the theme's name and account. |
| Theme layout selector | Tree, Flat | `themeTree`, `themeFlat` | `theme_tree`, `theme_flat` | Shows themes under their concepts or as one list. The app remembers the choice. |
| Concept | The concept's name, such as Trees | `concept` | `concept` | An entry of the fixed concept list. It groups labels, and most concepts belong to a broader one. |
| Concept change button | Change concept… | `changeConcept` | `change_concept` | Opens the sheet that places the selected theme's labels, or a label that joined the selected concept's row, in another concept or in none. |
| Organize labels button | Organize… | `organizeLabels` | `organize_labels` | Opens **Organize labels** in Browse by theme. |
| Organize labels page | Organize labels | `conceptsSetup` | `concepts_setup` | Setup, progress and history of the job that places labels in concepts. |
| Capture date tree | Date groups | `captureDateTree` | `capture_date_tree` | Side panel with **All accounts**, each account, years, months, days and **Unknown capture time**, each with an item count. Several nodes can be selected. |
| Date group actions | Date group actions | `dateGroupsMoreButton` | `date_groups_more_button` | Opens the three-dot menu in the Date groups heading. |
| Remove date groups action | Remove selected from library… | `removeDateGroupsAction` | `remove_date_groups_action` | Opens bulk removal confirmation for the selected date groups. |
| Remove selected button | Remove selected from library… | `removeSelectedButton` | `remove_selected_button` | Opens bulk removal confirmation from the Google Photos order list header. |
| Thumbnail list | Timeline, Google Photos order | `browseTimeline` | `browse_timeline` | Single-column list of full-width thumbnails, each with one caption line. Several items can be selected. |
| More button | More | `browseMoreButton` | `browse_more_button` | Three-dot menu in the list pane header with **Select all**, **Clear selection** and **Remove selected from library…** |
| Timeline | Timeline | `timeline` | `timeline` | Ordered list of photos and videos in Browse. The thumbnail list shows it. |
| Search account selector | Account | `searchAccount` | `search_account` | Filters text or similarity results by account. |
| Item details | Item details | `itemDetails` | `item_details` | Preview, metadata, findings and actions for the selected photo or video. |
| Finding timestamps | Seen at | `browseFindingTimestamps` | `browse_finding_timestamps` | Secondary line below a video finding listing the elapsed times of the frames it cites. |
| Remove from library command | Remove from library… | `removeFromLibraryAction` | `remove_from_library_action` | Opens a confirmation before removing an item and its local analysis and corrections. |
| Remove job | Remove from library · *ranges* | `removeJob` | `remove_job` | Queued job that removes a confirmed, frozen set of items one at a time. |
| Removed items | Removed items | `removedItems` | `removed_items` | Items excluded from the local library after removal. |
| Allow reimport button | Allow reimport | `allowReimportButton` | `allow_reimport_button` | Makes a removed item eligible for a future import or update. |
| Graph view | Graph view | `graphView` | `graph_view` | Interactive view of graph nodes and relationships. |
| Graph details | Graph details | `graphDetails` | `graph_details` | Resizable inspector with a pinned node header and Relationships and Evidence tabs. |
| Graph details tabs | — | `graphDetailTabs` | `graph_detail_tabs` | Switch between Relationships and Evidence while retaining the selected node context. |
| Relationship list | Relationships | `graphRelationships` | `graph_relationships` | Keyboard-operable list of relationships for the selected node. |
| Graph toolbar | — | `graphToolbar` | `graph_toolbar` | Local Back, root title, layout, filters and rearrangement controls. |
| Graph back | Back | `graphBack` | `graph_back` | Restore the previous root and its scene. |
| Focus graph node | Focus here | `graphRefocus` | `graph_refocus` | Make the selected node the new root. |
| Graph viewport controls | — | `graphViewportControls` | `graph_viewport_controls` | Zoom percentage, zoom and Fit graph controls. |
| Fit graph | Fit graph | `fitGraph` | `fit_graph` | Frame the visible scene in the canvas. |
| Relationship evidence | Evidence | `graphEvidence` | `graph_evidence` | Evidence tab supplying the selected relationship, supporting media and provenance. |
| Graph layout selector | Layout | `graphLayoutSelector` | `graph_layout_selector` | Switch between Radial and Force-directed layouts. |
| Graph filters | Filters | `graphFilters` | `graph_filters` | Shared relationship-type and entity-category toggles. |
| Graph expansion | Expand | `graphExpand` | `graph_expand` | Expand a node from Graph view or Graph details. |
| Graph collapse | Collapse | `graphCollapse` | `graph_collapse` | Collapse expansions from a node while preserving shared relationships. |
| Graph rearrangement | Rearrange | `graphRearrange` | `graph_rearrange` | Recalculate the loaded scene in Force-directed mode. |
| Graph undo | Undo | `graphUndo` | `graph_undo` | Reopens the expansions that the last expansion closed to make room. |
| Graph item link | Show in Graph | `showInGraph` | `show_in_graph` | Bitmap link in Browse and Search that focuses the current photo or video in Traverse. |
| Browse item link | Show in Browse | `graphShowInBrowse` | `graph_show_in_browse` | Bitmap link in Graph details that focuses the selected or supporting photo or video in Browse. |
| Import view bar | — | `importViewBar` | `import_view_bar` | Bitmap buttons for switching between **Import Photos** and **Import History**. |
| Import setup | Import Photos | `importSetup` | `import_setup` | Selection of a source account and its Google Takeout export. |
| Reimport checkbox | Reimport previously removed photos | `reimportRemovedPhotos` | — | Lets the selected Takeout job import eligible photos removed before the job was accepted. |
| Import account field | Google account | `importAccountField` | `import_account_field` | Gmail name or full email address of the export's Google account, with prefix completion. |
| Recent accounts | Recent Accounts… | `recentImportAccounts` | `recent_import_accounts` | Button and dialog with an editable list of accounts from accepted imports in visible history. |
| Recent folders | Recent Folders… | `recentImportFolders` | `recent_import_folders` | Button and dialog with an editable list of checked extracted Takeout folder paths, saved across sessions. |
| Clear recent entries | Clear all | `recentImportAccountsClear`, `recentImportFoldersClear` | — | Clears the corresponding recent list after confirmation. |
| Selected export field | Selected Takeout export | `exportSummary` | `export_summary` | Read-only field showing the selected export or empty state. |
| Takeout export button | Choose Export… | `chooseTakeoutExportButton` | `choose_takeout_export_button` | Opens the system picker for one Takeout export as an extracted folder or archive parts. |
| Replace export button | Choose Export… | `replaceExportButton` | `replace_export_button` | Opens the same picker for a job that stopped because of its export. |
| Start import button | Start Import | `startImportButton` | `start_import_button` | Starts importing the selected export for its source account. |
| Library upgrade | Upgrade library | `libraryUpgrade` | `library_upgrade` | Backup instructions and confirmation shown in Import until the library has the current schema. |
| Choose backup button | Choose Backup… | `chooseBackupButton` | `choose_backup_button` | Opens the system picker for the dump made before the upgrade. |
| Upgrade library button | Upgrade Library | `upgradeLibraryButton` | `upgrade_library_button` | Upgrades the library after the owner confirms where the backup came from. |
| Import history | Import History | `importHistory` | `import_history` | Current and previous Takeout imports, listed with their source accounts. |
| Import progress | Import progress | `importProgress` | `import_progress` | Status, checkpoint, call usage and controls for the selected import. |
| Statistics button | Statistics | `importStatisticsButton` | `import_statistics_button` | Opens the Statistics window for the selected import. |
| Statistics window | Statistics | `statisticsWindow` | `statistics_window` | Counts, speeds, request sizes and the active AI backend of the selected import. |
| Activity Details button | Activity Details | `importActivityDetailsButton` | `import_activity_details_button` | Opens the Activity Details window for the item in Recent Activity. |
| Activity Details window | Activity Details | `activityDetailsWindow` | `activity_details_window` | One item of the selected import with its photo, metadata, timing, inference details and text. |
| Import duplicates | Duplicates | `importDuplicates` | `import_duplicates` | Items of a finished import that other accounts also hold. |
| Update setup | New update | `updateSetup` | `update_setup` | Source account and starting item for the next library update. |
| Slideshow interval field | Slideshow interval | `slideshowInterval` | `slideshow_interval` | Sets the minimum time per photo in seconds before starting the slideshow. |
| Start slideshow button | Start slideshow | `startSlideshowButton` | `start_slideshow_button` | Starts app-controlled playback from the open photo. |
| Pause slideshow button | Pause slideshow | `pauseSlideshowButton` | `pause_slideshow_button` | Pauses playback and ingestion. |
| Resume slideshow button | Resume slideshow | `resumeSlideshowButton` | `resume_slideshow_button` | Continues ingestion from the verified browser state. |
| Stop slideshow button | Stop slideshow | `stopSlideshowButton` | `stop_slideshow_button` | Ends playback and keeps saved photos. |
| Update view bar | Update views | `updateViewBar` | `update_view_bar` | Bitmap buttons for **New update** and **Update history**. |
| Update history | Update history | `updateHistory` | `update_history` | Current and previous library updates, listed with their source accounts. |
| Update progress | Update progress | `updateProgress` | `update_progress` | Status, checkpoint, call usage and controls for the selected update. |
| Index setup | New index | `indexSetup` | `index_setup` | Account scope and photo coverage for the next Index job. |
| Start indexing button | Start indexing | `startIndexingButton` | `start_indexing_button` | Adds an Index job for eligible photos to the queue. |
| Index history | Index history | `indexHistory` | `index_history` | Current and previous Index jobs. |
| Index progress | Index progress | `indexProgress` | `index_progress` | Photo counts, status and controls for the selected Index job. |
| Go to Index button | Go to Index | `goToIndexButton` | `go_to_index_button` | Opens Index from similarity coverage guidance. |
| Analysis setup | New analysis | `analysisSetup` | `analysis_setup` | Account and item choices for the next analysis job. |
| Waiting items option | Waiting items | `analysisWaitingItems` | `analysis_waiting_items` | Analyzes items that are new or whose description changed. |
| All items option | All items | `analysisAllItems` | `analysis_all_items` | Also analyzes completed items again. |
| Start analysis button | Start analysis | `startAnalysis` | `start_analysis` | Adds an analysis job for the selected items to the queue. |
| Go to Analyze button | Go to Analyze | `goToAnalyzeButton` | `go_to_analyze_button` | Opens Analyze from a message about items waiting for analysis. |
| Analyze view bar | Analyze views | `analysisViewBar` | `analysis_view_bar` | Bitmap buttons for **New analysis** and **Analysis history**. |
| Analysis history | Analysis history | `analysisHistory` | `analysis_history` | Current and previous analysis jobs. |
| Analysis progress | Analysis progress | `analysisProgress` | `analysis_progress` | Status, item counts, call usage and controls for the selected analysis job. |
| Review command | Review…, Review selected… | `reviewItemAction` | `review_item_action` | Opens Review setup with the item in Item details, or with every item selected in Browse or Search. |
| Review setup | New review | `reviewSetup` | `review_setup` | Item, account and capture date choices for the next review. |
| Selected items option | Selected items | `reviewSelectedItems` | `review_selected_items` | Reviews the items selected in Browse or Search. |
| Not reviewed option | Not reviewed | `reviewUnreviewedItems` | `review_unreviewed_items` | Reviews items whose current analysis has not been reviewed. |
| All analyzed items option | All analyzed items | `reviewAllItems` | `review_all_items` | Also reviews items again. |
| Choose by filter button | Choose by filter | `reviewChooseByFilter` | `review_choose_by_filter` | Replaces the selected items with the filters in Review setup. |
| Start review button | Start review | `startReview` | `start_review` | Adds a review job for the matching items to the queue. |
| Review history | Review history | `reviewHistory` | `review_history` | Current and previous reviews. |
| Review progress | Review progress | `reviewProgress` | `review_progress` | Status, item counts, fixes, call usage and controls for the selected review. |
| Review changes | Changes | `reviewChanges` | `review_changes` | Fixes made by a review, with before and after values, reasons and evidence. |
| Undo change button | Undo | `undoReviewChange` | `undo_review_change` | Reverses one review change and records that as the owner's decision. |
| Undo all changes button | Undo all changes… | `undoAllReviewChanges` | `undo_all_review_changes` | Opens a confirmation before reversing all remaining changes from a review. |
| View change button | View change | `browseViewChange`, `graphViewChange` | `browse_view_change`, `graph_view_change` | Opens the review change behind a finding in Browse or Traverse. |
| Job call limit field | Call limit | `callLimitField` | `call_limit_field` | Call limit for one job, shown in setup and while the job is queued or stopped. |
| Analyze when done checkbox | Analyze new items when done | `analyzeWhenDoneCheckbox` | `analyze_when_done_checkbox` | Adds an analysis job for the new items after an import or update is done. |
| Follow-up call limit field | Follow-up call limit | `followUpCallLimitField` | `follow_up_call_limit_field` | Call limit for the follow-up job, shown in setup when a follow-up checkbox is on. |
| Review when done checkbox | Review when done | `reviewWhenDoneCheckbox` | `review_when_done_checkbox` | Adds a review job for the analyzed items after an analysis is done. |
| Follow-up status | An analysis job was added for 3 items. | `followUpStatus` | `follow_up_status` | In a run's progress, the job it will add or has added, or that there was nothing to do. |
| View follow-up button | View progress | `viewFollowUpButton` | `view_follow_up_button` | Opens the job that this run added. |
| Follow-up origin | Added by an import | `originStatus` | `origin_status` | In an added job's progress, the kind of run that added it. |
| View origin button | View progress | `viewOriginButton` | `view_origin_button` | Opens the run that added this job. |
| Stop button | Stop | `stopButton` | `stop_button` | Stops the running job and keeps its checkpoint so it can be resumed. |
| Resume button | Resume | `resumeButton` | `resume_button` | Puts a stopped job at the front of the queue. |
| Cancel job button | Cancel job… | `cancelJobButton` | `cancel_job_button` | Opens a confirmation before ending the job permanently. Saved results stay. |
| Confirm moves and copies button | Confirm moves and copies… | `confirmMovesAndCopiesButton` | `confirm_moves_and_copies_button` | Opens the review from the progress of a finished import or update. |
| Transfer confirmation | Confirm moves and copies | `transferConfirmation` | `transfer_confirmation` | Reviews possible moves and copies between Google accounts and lists past decisions. |
| Transfer confirmation sheet | — | `transferConfirmationSheet` | `transfer_confirmation_sheet` | Records a batch of clear matches as moves or copies, or undoes a batch of decisions. |
| Historical record badge | Historical record | `historicalRecordBadge` | `historical_record_badge` | Label on an item that a confirmed move left behind in its old account. |
| Historical records notice | — | `historicalRecordsNotice` | `historical_records_notice` | Notice in each view while historical records are shown. |
