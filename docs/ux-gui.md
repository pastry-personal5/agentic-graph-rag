# GUI specification

Status: Active

This specification describes the dark-only macOS interface in Qt Quick. Milestone links identify planned workflows and their requirements. The [product behavior](product-behavior.md) defines what the app does, the [information architecture](ux-information-architecture.md) locates it in the interface, and the [UX glossary](ux-terms.md) defines component labels. The [canonical app actions](ux-actions.md) define shared command IDs, behavior and shortcut availability.

## Dark appearance

- Use a dark appearance throughout app-owned windows, controls, menus, dialogs, tooltips and empty states, even when macOS uses Light or Auto. Keep app-owned chrome around Google Photos dark. Preserve the appearance of photos and videos. macOS-managed surfaces and pages served by Google control their own appearance.
- Use neutral, dark surfaces that distinguish navigation, the media workspace and raised controls. Use the macOS system font and a clear hierarchy for headings, labels and secondary text. Reserve accent color for actions, focus and selection. Give selection and status a visible shape, icon or label so they remain clear without color.
- Use at least **4.5:1** contrast for readable text, including secondary labels and activity entries, and aim for **7:1** for small custom text. Check selected, focused and inactive states against the surfaces they actually use. Honor Increase Contrast, Reduce Transparency and Reduce Motion within the dark appearance. Use solid surfaces where blur reduces legibility, and update content without animated panning or zooming when Reduce Motion is on.

[Apple HIG: Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode) · [Color](https://developer.apple.com/design/human-interface-guidelines/color) · [Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)

## Main window layout

- Use a standard macOS title bar, window controls and menu bar. Set the minimum main and settings window size to **1500 × 900 logical pixels**. Let the main window resize above that minimum and enter full screen. Let the owner resize the list pane where present, keep the content pane usable, and remember the divider position when returning to a destination. Restore the window size and position and each destination's list pane width in the next session, and keep the position only while its screen is connected.
- Keep the full-width toolbar for shared actions. Give **Open Google Photos** a visible text label and a bitmap icon that stays legible on dark surfaces. Keep destination-specific controls close to their content.
- In the expanded 112-point navigation sidebar, pair each icon with a visible label in this order: **Search**, **Browse**, **Traverse**, **Import**, **Update**, **Index**, **Analyze**, **Review**, **Status**. Mark the selected destination and distinguish it from the control that has keyboard focus. Keep the **Settings** gear at the bottom as a shortcut to the same settings window available from the app menu. Put a bitmap collapse/expand button at the top right. Collapse to a 52-point icon rail with destination tooltips, retaining selection and availability. Animate the transition briefly unless Reduce Motion is on, and restore the expanded or collapsed state between sessions.
- Anchor the [bottom pane](#bottom-pane) to the bottom edge of the main window. It spans from the window's left interior edge to its right interior edge, beneath the navigation sidebar, optional list pane and content pane. The expanded pane and collapsed tab strip both span that width.

[Main window layout](ux-information-architecture.md#main-window-layout) · [Apple HIG: Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos) · [Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars) · [Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars)

The Status destination sits immediately above Settings. Its side bar has bitmap buttons for **Overall** and **Per-account**. Overall shows a sortable table of account coverage, current Analyze and planned web-search triple counts, the latest recorded Takeout photo and video file counts, and a unique library summary. Per-account shows an account selector with Library, Descriptions and places, Analysis, and Indexing cards. The Library card includes the Takeout scan time and counts. Missing scan records display an em dash. Both views offer account-scoped bitmap task setup shortcuts with accessible names and tooltips. [P2-M19](phase-2/milestone-19-status-overview.md)

## Bottom pane

From left to right, show **Activity**, **Jobs**, and **Problems**. The pane starts collapsed with its tabs visible. Selecting a tab expands the pane if needed. **Collapse bottom pane** returns it to the tab strip and moves focus to the selected tab if the collapse hides the focused control. Preserve the selected tab and each tab's scroll position when the owner changes destinations. Background updates leave the current tab, destination, selection and focus in place.

Place a slim, full-width horizontal resize divider along the top edge of the expanded bottom pane, above the tab strip. Use a subtle line with a wider grab area, a vertical resize cursor on hover, and a clear highlight during hover, drag and keyboard focus. Dragging up makes the pane taller, and dragging down makes it shorter. Keep enough height for the tabs and their content and for the workspace above. Remember the last expanded height when the pane collapses and restore it within the available space when the pane reopens. Save the height as the distance from the window bottom, and restore it with the expanded state and selected tab in the next session.

Give the divider the accessible name **Resize bottom pane** and expose its current size. With the divider focused, Up Arrow increases the height and Down Arrow decreases it. The divider is available while the pane is expanded.

| Tab | Content |
|-----|---------|
| **Activity** | Chronological log of import, library update, analysis and review messages. Use compact rows with a timestamp, a readable severity label, and a message that wraps as needed. Append new entries at the bottom and preserve the reader's position while they review earlier entries. If an entry refers to a job or update session, offer a compact **View progress** button. |
| **Jobs** | The running job first, then queued jobs in order with their position, then stopped jobs with the reason. Show the job kind, account scope and status, with **Stop**, **Resume** and **Cancel job…** as available. Show a percentage only when the total is known. **View progress** opens the job for its checkpoint, call usage and controls. Finished jobs move to their destination's history. |
| **Problems** | Unresolved failures and blocks that require attention. Show what happened, the affected job, update session or item when known, and the next available action. A newer finished import for an account clears the problems of its older finished imports. When everything is clear, show “No unresolved problems.” |

Keep a short status summary visible in the collapsed strip. Include the number of unresolved problems in the **Problems** tab's visible and accessible label when the count is nonzero. Let the owner move between tabs with the arrow keys and reach the selected tab's content with Tab. Apply the same dark appearance and focus treatment as the rest of the window.

## Keyboard and accessibility

VoiceOver support and verification are out of scope under the [project accessibility decision](product-behavior.md#owner-approved-constraints). Other accessibility tests are [deferred to P2-M28](contribution-guide.md#test-scope-by-milestone). The requirements below still apply.

- The macOS menu bar provides navigation, graph commands, job controls, and standard editing commands. Command–F invokes **Find photos** when search is available, and Command–Comma opens **Settings**. **Open Search** selects the destination independently of query availability. [Action catalog](ux-actions.md#action-catalog)
- With macOS Keyboard Navigation enabled, let Tab and Shift–Tab move through visible controls in reading order, arrow keys move within lists, and Space or Return activate controls as appropriate. Keep focus visible and distinct from selection, including when the selected row is in an inactive pane. Restore focus to the invoking control after dismissing a temporary view, or to a stable control in the same region if the original control is gone.
- Give interactive controls accessible names, roles, values, and states as applicable. Expose the same actions to the keyboard as to the pointer. Show meaningful state changes, such as a job that stopped and needs input, while preserving focus.

[Apple HIG: Keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards) · [Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection/)

## Search, Browse and Graph

For P1-M22, put **Basic Search** and **Ask** in the 44-point vertical Search view bar next to the navigation sidebar. Use a magnifying-glass bitmap for Basic Search and a matching conversation bubble for Ask at standard and Retina sizes. Give each button its label as a tooltip and accessible name, and distinguish the selected view from keyboard focus.

| View | Information architecture | GUI |
| --- | --- | --- |
| Basic Search | [Basic Search information architecture](ux-basic-search-information-architecture.md) | [Basic Search GUI](ux-basic-search-gui.md) |
| Ask | [Ask information architecture](ux-ask-information-architecture.md) | [Ask GUI](ux-ask-gui.md) |

- Place **Find similar photos** for photos, **Show in Graph**, and **Remove from library…** above the selected item in Basic Search and Browse as available. Both show **Findings**, **Captured on**, **Shows**, and **Other metadata** as applicable. Browse stacks the preview and details.
- In the Browse **Timeline**, let the owner select several items with Command-click, Shift-click and Shift–Up or Down Arrow. Command–A selects all matching items in the current view. With several selected, show the count and place **Clear selection** and **Remove selected from library…** in the list header’s **More** menu.
- Never show a library item's filename or source path. Name an item by its generated title once it has one, and show the description in its details. Until then, use its capture time, or **Photo** or **Video** when the time is unknown.
- In **Browse**, show the [Browse view bar](ux-terms.md#destination-components) right of the navigation sidebar with **Browse by capture time**, **Browse by Google Photos order**, and **Removed items**. Give each icon its label as tooltip and accessible name, and mark the current view.
- In capture time, show the capture date tree between the view bar and the list pane, 160 to 320 points wide and 200 by default. Its **All accounts** root holds every item once, followed by a node for each account. Each holds years, months and days, newest first, and **Unknown capture time**, each with its item count. Date each item by its local capture time, or by its capture instant in the Mac's time zone. Disclosure triangles open and close nodes, and Option-click opens or closes every node inside. Click selects one node, Command-click adds or removes one, and Shift-click or Shift–arrow keys select the visible range. The list pane shows the union of the selected nodes, newest first, without duplicates. Title the tree **Date groups** and the chronological list **Timeline**. Place a bitmap three-dot button in the date tree header with **Remove selected from library…** in its menu.
- In Google Photos order, put the account selector, the **Remove selected from library…** icon and the list in the list pane.
- Show the list pane as a single column of thumbnails at full pane width, each with one caption line: the capture time, then the title when there is one. Mark selected items with a fill and checkmark. Use a separate focus ring. Report whole-view selection while the total is being counted. Put the selected count and the three-dot **More** menu in the list header, with **Select all**, **Clear selection** and **Remove selected from library…**
- Preserve selection by item ID when the item remains in the current view. If it falls outside the view, explain why and clear its details so actions apply only to a visible selection. Show unknown capture times, unverified positions and gaps in the relevant view. [Timeline rules](product-behavior.md#import-and-timeline-order)
- Show the title in Browse’s preview card and show the source accounts in **Other metadata**. Present map credits as small gray text with bitmap buttons that confirm the destination before opening the website. [P2-M22 Confirm Moves and Copies](phase-2/phase-2.md#p2-m22--confirm-moves-and-copies) adds move history and the **Historical record** badge and filter. Historical records are hidden by default.
- In Browse, show the supporting elapsed timestamps next to each video finding backed by frames from that video. [P2-M18 Browse design](phase-2/milestone-18-video-descriptions-and-evidence-architecture.md#browse-and-validation-order)
- Use bitmap icons with text in the item toolbar. [Browse and graph links](ux-graph-gui.md#browse-and-graph-links)
- Confirm a bulk removal in the same sheet. State the item count and the selected ranges, and how many items also have copies in other accounts. Make **Cancel** the default. Confirming queues a **Remove** job, which shows its progress in **Jobs** with **Stop**, **Resume** and **Cancel**. When a job with committed removals finishes, stops, is canceled, or fails, Browse and any open **Removed items** list refresh automatically. [Bulk removal](archive/phase-1/milestone-35-browse-layout-and-bulk-removal-overview.md)
- Label removal **Remove from library…**. Confirm it in a window-attached sheet with a removal button and a safe default that cancels. Explain that removal clears local analysis and corrections while leaving the item in Google Photos. In **Removed items**, explain that **Allow reimport** makes the item eligible for a future import or update. [Removal rules](product-behavior.md#import-and-timeline-order)

[Apple HIG: Search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields) · [Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts) · [Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets)

- Place **Correct details…** in Browse and Search item actions and in Traverse details for a media node or claim. Use a shared window-attached form with Cancel as the default. Preserve the draft when the save outcome is uncertain and offer reload when a target is stale. [P1-M20](archive/phase-1/milestone-20-owner-corrections-overview.md)

## Exploring the graph

See the [Graph GUI specification](ux-graph-gui.md) for Traverse controls, navigation, evidence and acceptance checks.

## Importing and updating the library

- In **Import Photos**, provide a **Google account** text field accepting a Gmail name or full email address. Offer **Recent accounts** beside it and show a muted inline completion for a matching prefix. Tab or Right Arrow accepts the displayed suggestion. Preserve ordinary text editing when no completion is available. Show Gmail names without the suffix in app-owned account labels and keep the full address for matching. Under **Takeout export**, use **Choose Export…** to open the macOS system picker. Accept an extracted folder or the ZIP or TGZ archive parts for one export. Keep a read-only export field visible, with an empty state before selection. Show the selected folder or filename, or the number of selected parts with their names available. Let the owner reopen the picker to replace the selection. Canceling the picker keeps the previous selection. Enable **Start Import** when the account and export are both valid. Show inline field validation and concise help overlays from bitmap information buttons next to the account and export headings.
- In **Import**, put **Import Photos** and **Import History** in a bitmap view bar next to the navigation sidebar. **Import Photos** groups the account, export, reimport option and call controls in the **Google account**, **Takeout export**, **Import options** and **AI call budget** cards. Show the call estimate and explain which calls are metered in the budget card. Place the highlighted **Start Import** action below the cards. **Import History** shows the history list and the selected job’s progress. Opening an import from **Jobs** or starting an import takes you to **Import History**.
- In **Import History**, show a bitmap trash button on every row. Confirm deletion with the account and timestamp, and explain that imported media stays in the library. Unfinished imports remain available through **Jobs**.
- In **Update**, use the view bar to switch between **New update** and **Update history**. In setup, show the signed-in account and a preview of the open starting item and offer **Open Google Photos**. Require an initial Takeout import for the account before enabling **Start slideshow** in the browser bar.
- In the Google Photos browser bar, show **Start slideshow**, **Pause slideshow** or **Resume slideshow**, and **Stop slideshow** as applicable. Before Start, show **Slideshow interval** in seconds with a factory default of 15. Show the chosen interval, playback or download state, and processed count during the session. If a photo cannot be downloaded, show the reason and offer Resume when the owner can retry. Keep the controls reachable during foreground playback. Show slideshow progress and history in **Update**.
- Use **Open Google Photos** for sign-in, switching accounts and opening a starting item in the main Google Photos timeline. Keep the embedded browser session and open item when the owner returns to the app. Provide a visible **Close Google Photos** action. When the account is unclear, ask for confirmation before starting the session. If the account changes during playback, stop the session and explain which account is required. [Viewer research](archive/research/p1-m1/google-photos.md#what-worked-in-bu) · [Update rules](product-behavior.md#import-and-timeline-order)
- Show the source account and checkpoint in progress views and the source account in both histories. Report items added and descriptions written separately with text labels. When the job is done, show how many items are waiting for analysis and offer **Go to Analyze**.
- In the progress view of a finished import, show **Duplicates**: how many of its items other accounts also hold, then each item with its preview, capture time and every account. Mark items whose accounts recorded different dates or captions. Say when there is nothing to list or no other account to compare. Never show a filename.
- For [P2-M22](phase-2/phase-2.md#p2-m22--confirm-moves-and-copies), in **Confirm moves and copies**, show the source and destination accounts and the evidence for each possible move or copy before confirmation. Let the owner confirm clear matches in batches and ambiguous matches individually. Returning to the job restores its selection. [Moves and copies between accounts](product-behavior.md#bulk-movement-between-accounts)

[Apple HIG: Progress indicators](https://developer.apple.com/design/human-interface-guidelines/progress-indicators)

## Indexing photos

- In **Index**, show **New index** with an account choice, defaulting to All accounts. Show indexed photos, photos waiting for indexing, and photos with unavailable thumbnails. Place **Start indexing** beside the eligible count. Disable it if there is no work or the qualified encoder is unavailable and show the reason.
- Show **Index history** in the list pane, with **New index** to return from progress to setup. Progress shows account scope, indexed, skipped and failed counts, total and remaining time estimate when known, with the shared job controls. Indexing has zero metered call usage. **View progress** opens the referenced job.
- From a single photo in Browse or Search, **Find similar photos** opens Search with its ranked similarity list and the source thumbnail and title or capture time. Reuse account filtering, paging, selection and photo actions. Show **Back to search** and restore the previous text query, selection and scroll position subject to the current library revision. For an unindexed source, show the reason and **Go to Index**. Display coverage as indexed photos out of all photos in scope and distinguish no qualifying matches after an exact search, an approximate search that retrieved no matches, partial coverage, an index being built, an unavailable vector index, and read failures. Indicate when the bounded result list may omit further matches.

See [visual similarity in Traverse](ux-graph-gui.md#visual-similarity) for graph controls and details.

[P1-M18 architecture](archive/phase-1/milestone-18-visual-similarity-architecture.md)

## Analyzing the library

- In **Analyze**, use the view bar to switch between **New analysis** and **Analysis history**. Group **New analysis** into **Scope**, **AI calls**, and **Ready to start** cards. Scope has an **Account** choice and two **Items** options, **Waiting items** and **All items**. Default to waiting items across all accounts. Show the item count for the current choices beside **Start analysis**.
- For **All items**, explain beside the option that completed items are analyzed again and use more AI calls, and that owner corrections are kept. Say that review fixes are kept while the photo or video and its description are unchanged.
- Disable **Start analysis** when no items match. Say whether the library is empty, descriptions are missing or everything is already analyzed, and offer the relevant next step.
- Show analyses in the history list pane. The selected job uses **Overview**, **Progress** or **Results**, and **AI calls** cards. Show the account scope, item choice, items analyzed out of the total, triples published, failed items and call usage. Label the count as an estimate until a queued job starts and fixes its list.
- Show item failures in a bounded, scrollable **Problems** card. Each row shows the item, a short reason, and **View details**. Open a read-only dialog for that item with the recorded cause or an explanation that the older run did not record one. Return focus to the row when the dialog closes.

[AI processing](product-behavior.md#ai-processing)

## Reviewing the graph

The **Review** destination currently shows a placeholder. The requirements below apply to [P2-M24](phase-2/phase-2.md#p2-m24--review).

- In **Review**, show **New review** with an **Items** choice of **Not reviewed** or **All analyzed items**, an **Account** choice and optional **From** and **To** capture dates. Default to items not reviewed across all accounts. Show the matching count beside **Start review**.
- **Review…** in Browse or Search opens the same setup with **Selected items** chosen and hides the account and date filters. Show the count, and offer **Choose by filter** to return to the filters. The review starts only from **Start review**.
- State beside **Start review** that fixes are applied automatically, owner corrections are kept and every change can be undone. Mention that the review backend receives the images.
- When chosen items are waiting for analysis, show how many are left out and offer **Go to Analyze**. When nothing matches, disable **Start review** and give the reason.
- The progress view shows items reviewed out of the total with a determinate indicator, the item being checked, triples checked, counts for each kind of fix, owner corrections kept, failed items and call usage. Once enough items have finished, add an estimate of the time remaining and label it as an estimate.
- List **Changes** below the progress as they are saved. Each row shows the fix as text, the item, the values before and after, and the reason, with actions to open the evidence and **Undo**. Let the owner filter by kind of fix. Page long lists and keep the reader's position as new rows arrive.
- **Undo** acts immediately on one change, marks it **Undone** and keeps focus on its row. For a merge, show how many items it affects. When a change can no longer be undone, replace the button with the reason.
- **Undo all changes…** is available once the job is stopped or finished. Confirm it in a window-attached sheet with **Keep changes** as the safe default. Afterward, report how many changes were undone and how many were kept because newer edits replaced them.
- Show review history in the list pane with each job's state and number of changes. [Review findings in Graph details](ux-graph-gui.md#filters-and-graph-details)

[Review](product-behavior.md#review) · [Review and repair](software-architecture.md#review-and-repair)

## Job controls

Apply the shared queue controls to Takeout imports, Index, Analyze, bulk removal, and planned Review jobs. Google Photos updates run as foreground sessions with separate slideshow controls. [States and queue rules](product-behavior.md#jobs-and-the-job-queue)

- Show the state as text on every job: **Queued**, **Running**, **Stopped**, **Done**, **Failed** or **Canceled**. Add the position to a queued job, such as “Queued · 2nd”.
- In Takeout Import and Analyze setup, and in the browser bar before starting an update, place a **Call limit** field filled with the default above the Start button. Beside it, show the estimated calls, such as “At least 120 calls”, or explain why there is no estimate yet. Warn without blocking when the limit is below the estimate. Offer **Use default** after the owner changes it.
- For the planned P2-M25 follow-up, place the checkbox below the call limit. It reads **Analyze new items when done** in Import and Update library and **Review when done** in Analyze, and is off by default. A foreground update can launch the separate Analyze job when it finishes and the option is enabled. When it is on, show a **Follow-up call limit** field below it, filled with the default, with the same estimate and warning as **Call limit**. Explain that the follow-up is a separate job. In the originating progress view, show the planned follow-up. In the follow-up, name the job or session it came from.
- When another job is running, keep the Start button available and explain beside it that the new job will join the queue.
- Offer only the controls valid for the current state. Include the job kind and account in each control's accessible name, since several jobs can show the same buttons. **Stop** and **Resume** act immediately. Explain beside **Stop** that the job can be resumed and the next queued job will run.
- **Cancel job…** opens a window-attached sheet with **Keep job** as the safe default and **Cancel job** as the confirming button. Explain that the job cannot be resumed and that saved results stay in the library.
- For a stopped job, show the reason and what resolves it. Keep **Resume** disabled until the cause is resolved. After a call limit, show an editable **Call limit** for the job beside its call usage, and enable **Resume** once the value is above the calls used and reserved. The same field is available while a job is queued.
- Keep call usage visible and distinguish a reached call limit from a failed job. Use a determinate indicator when the total is known. Otherwise show ongoing work and counts without a percentage.
- Show **Stopped** when Geoapify blocks a required capture-place lookup in Import or Update library. Show the reason, what was saved, and **Resume** when the app can retry. Include the next eligible lookup time when known. Keep this status separate from the job's AI call usage. [P1-M34 stop and resume](archive/phase-1/milestone-34-photo-capture-place-architecture.md#automatic-stop-and-resume)
- In the stopped Takeout job's progress view, offer **Continue without capture places…**. The confirmation defaults to **Stop and resume later**. Confirming skips pending and remaining lookups for that import and keeps saved places and descriptions.
- Keep focus on the job when its state changes. If the focused control disappears, move focus to the next available control for that job.

[Apple HIG: Progress indicators](https://developer.apple.com/design/human-interface-guidelines/progress-indicators)

## Settings

- Open or raise a single, separate **Settings** window from the main window's Settings button or the macOS app menu. Put the [settings sidebar and settings pane](ux-settings-information-architecture.md#settings-window-layout) side by side, with the sidebar on the left.
- List **Import**, **AI Task**, **AI backends**, **Web search**, and **Keyboard Shortcuts** in that order. Pair each category label with a simple bitmap icon. Use consistent icon sizes and visual weight, and keep the icons crisp on Retina displays and legible on dark, selected, and inactive rows.
- Highlight the selected category with a visible row shape and distinguish it from keyboard focus. Let arrow keys move between categories and Tab reach the active category's controls. Use the visible labels as the accessible names and expose the selected state. Show the selected category's label as the heading in the settings pane. Restore the selection when the owner reopens Settings within the same app session.
- Use a settings card when related controls benefit from a shared heading and boundary. Use an individual card for each AI task and a separate card for the bulk assignment action. Keep standalone controls such as **Default call limit** as plain rows.
- Use simple, single-color bitmap icons for familiar [backend table actions](ux-settings-information-architecture.md#ai-backends-layout). Match the existing Settings icons in scale and visual weight. Supply standard and Retina PNGs. Place the bitmap inside the standard button with a clear pointer target, visible focus, and consistent hover, pressed, and disabled states on dark surfaces. Give each icon-only button a tooltip and an accessible name that identifies its action and row. Use visible text for actions whose scope needs explanation, such as **Apply selected backend and model to all tasks**.
- Let the owner choose a saved backend item for each [AI task category](ux-settings-information-architecture.md#ai-task-layout) and apply a selected backend and model to all tasks in one action. Show a reasoning effort dropdown when supported. Send task data to the selected backend without a further prompt. Keep backend modes that can read files or run commands off by default and explain the implications next to their controls. [AI processing](product-behavior.md#ai-processing)
- [P2-M1](phase-2/milestone-01-ai-task-settings-polish-overview.md) defines two assignment sections. **Task assignments** uses one full-width card per task with a wide three-level **AI Backend and Model** outline, a **Reasoning Effort** dropdown and **Task status** text. **Copy task assignment** uses a radio group of task names and a button to apply the selected task's backend and model to every task. Keep disclosure, selection and focus visually distinct, and give the tree enough room for long model names. Follow the [target Settings layout](ux-settings-information-architecture.md#p2-m1-ai-task-layout).
- Put **Default call limit** in **AI Task**. The selected job’s progress view shows actual usage. **Web search** currently shows a placeholder. Independent text and visual provider controls are planned for [P2-M21](phase-2/phase-2.md#p2-m21--web-research). [Call accounting](product-behavior.md#ai-processing)

[Apple HIG: Settings](https://developer.apple.com/design/human-interface-guidelines/settings) · [Menus](https://developer.apple.com/design/human-interface-guidelines/menus)

### Keyboard Shortcuts

The category currently shows a placeholder. The editor and custom shortcuts below are the [P2-M23 design](phase-2/phase-2.md#p2-m23--keyboard-shortcuts).

- Show one row per [app action](ux-actions.md#action-catalog) in the [keyboard shortcuts table](ux-settings-information-architecture.md#keyboard-shortcuts-layout). Use compact 11 pt system text by default. Honor larger text settings and let rows grow to fit. Keep text legible on dark surfaces and give buttons enough room for clear pointer targets and focus indicators.
- Use macOS key notation in **Original** and **Current**. Show one shortcut per line in **Current**. Place a bitmap minus button beside each shortcut. **Remove shortcut** immediately removes only that binding and returns focus to **Current**. Show **None** without a minus button for an empty list.
- Place a bitmap plus button in **Add**, immediately left of **Reset**. **Add shortcut** opens the editor in recording mode and preserves existing shortcuts. Activating a shortcut in **Current** opens the editor at its **Replace** button. Activating **None** opens the editor at **Add shortcut**.
- Give the plus and minus buttons tooltips and accessible names that identify the action. Include the key combination in words in each remove button's accessible name.
- Let the owner add, replace, or remove individual shortcuts in the editor. Capture chords only while recording a shortcut and suspend app shortcut dispatch during capture. Use Escape to cancel capture. Apply the whole edited list together and return focus to the **Current** cell. Cancel discards unapplied edits.
- Reject duplicate shortcuts within a row, shortcuts reserved by macOS or by standard editing and navigation, and bindings that collide with another action in an overlapping context. Name the conflicting action or reserved binding and keep the active shortcuts in place until the owner resolves the conflict. Use the same check when resetting a row.
- Prefer a Retina-ready bitmap reset icon. Use **Reset to Factory Default** as the tooltip and include the action name in the accessible button name. Disable the button when the row already uses factory defaults. A successful reset restores every factory shortcut for that action, including an empty list, and returns focus to its **Current** cell.
- Update the table, shortcut dispatch, and menu shortcut labels when an edit or reset succeeds. Persist custom bindings between launches. Let the owner navigate rows, edit shortcuts, and reset a row with the keyboard.

## Qt Quick guidance

Use Qt Quick Controls for standard buttons, fields, menus and progress controls. Share the dark palette across windows and popups. Check which colors the chosen controls style applies, including active, inactive and disabled states. Use the shared pane and divider patterns for resizable layouts. Give custom QML items accessibility semantics and use focus scopes to restore focus as panes and temporary views change. [Qt palette](https://doc.qt.io/qt-6/qml-qtquick-palette.html) · [QML accessibility](https://doc.qt.io/qt-6/qml-qtquick-accessible.html) · [Keyboard focus](https://doc.qt.io/qt-6/qtquick-input-focus.html)

## GUI acceptance checks

Verify these interactions on the target Mac as each feature becomes available. See the [Graph GUI acceptance checks](ux-graph-gui.md#graph-gui-acceptance-checks) for Traverse scenarios. Checks for the shortcut editor, Review, and automatic follow-up jobs apply when their milestones deliver them. Leave the [accessibility and keyboard navigation checks](contribution-guide.md#test-scope-by-milestone) for P2-M28.

| Scenario | Expected result |
|----------|-----------------|
| Switch macOS between Light, Dark and Auto. Open Settings, a popup and a removal sheet. | App-owned surfaces remain dark. Text, selection and focus meet the contrast requirements. |
| Enable Increase Contrast, Reduce Transparency and Reduce Motion. | The UI remains legible and the same tasks work without decorative motion. |
| Navigate by keyboard through Search, Browse and Settings. | Labels, roles, selection and focus are clear. Citations can be opened and the trigger regains focus on return. |
| Switch Settings categories with the pointer and keyboard, then reopen the window. | The left sidebar keeps labeled bitmap icons visible. The right pane shows the selected category's heading and controls, and reopening restores the selection. Related controls may share a card. **Default call limit** appears as a plain row above **Task assignments** in **AI Task**. |
| In **Keyboard Shortcuts**, use **Add** twice on one action, remove the first shortcut, then remove the last. Try a conflict, reopen the app and reset the row. | One row grows to show both shortcuts on separate lines. Each minus removes only its own shortcut. **None** persists. Conflicts leave active shortcuts intact. Reset restores the read-only **Original** list. Menus and dispatch follow **Current**. |
| Use **Keyboard Shortcuts** with larger text and the keyboard. | The table fits larger text without clipping. Each Add, Remove and Reset button identifies its action. Each Remove button also identifies its shortcut. |
| In **Search**, select different results, load another page, and resize the list pane. | The actions stay above the preview. At wide sizes the detail cards sit to the right of the preview, and at narrow sizes they stack below it. The preview, title, findings, and metadata follow selection. |
| With multiple pages of Search results, select all before loading another page. Compare with selecting all in the Browse timeline. | Search selects the loaded results. Browse selects all matching items and shows a pending count while it resolves the total. Both views show a count before confirming bulk removal. |
| In **Import Photos**, type the Google account, choose a Takeout export, then reopen and cancel the system picker. Repeat with an extracted folder and a multipart archive export. | The account field accepts text. The selected folder or parts survive cancellation. **Start Import** becomes available once both inputs are valid. |
| Resize the panes, open and close Google Photos, then return to the previous work. | The selected item and scroll position are preserved, and only visible controls receive keyboard focus. |
| Browse during an import, then stop, resume or exhaust the call allowance. | **Activity** records the changes. **Jobs** shows the current state and reason. **Problems** surfaces unresolved blocks with the next available action. The current destination and focus stay in place. |
| Start an import, then start an analysis while it runs. Stop the import and resume it. | The analysis shows **Queued** and starts when the import stops. The resumed import waits for the running analysis, goes ahead of any other queued job and continues from its checkpoint. Only one job shows **Running** at any time. |
| Cancel a queued, a running and a stopped job, dismissing the sheet once. | Dismissing the sheet changes nothing. Confirming ends the job, offers no **Resume** and keeps saved items, descriptions and triples. |
| Import items, then open Traverse and Analyze. Run **Waiting items**, then choose **All items**. | Imported items have a title and description and no AI triples until analyzed. The waiting count falls to zero. **All items** explains the repeat AI use, and corrected values and review fixes survive it. |
| Change **Call limit** in setup for one job, then change the default in Settings. | The job keeps its own limit. New setups show the new default. A job that stops at its limit can resume after its own limit is raised. |
| Start an import with **Analyze new items when done** and a changed **Follow-up call limit**. Repeat, stopping the import partway. | When the import is done, an analysis of only its new items joins the end of the queue, uses that limit and names the import. The stopped import starts nothing until it is resumed and done. |
| Select several photos in Browse with the pointer, then with the keyboard, and choose **Review…**. | The same items are selected either way and the interface shows the count. Review opens with **Selected items** and the matching count. Items waiting for analysis are reported and left out. |
| Run a review, browse elsewhere, then return. | Progress and the change list have advanced without moving focus or scroll position. Each change shows its before and after values, reason and evidence. Owner corrections are unchanged. |
| Undo one change, correct another value by hand, then use **Undo all changes…**. | Each undo restores the earlier value in Traverse. The hand-corrected value is kept and reported. A later review of the same items does not repeat the undone changes. |
| Quit with one job running and another queued, then reopen. | Both show **Stopped** because the app closed. No job runs until the owner resumes or starts one. |
| Switch bottom pane tabs, collapse the pane and reopen it from another destination. | The three tabs remain reachable by keyboard. Each tab restores its scroll position, and focus stays on a visible control when the pane collapses. |
| Resize the main window with the bottom pane expanded and collapsed. | The pane stays at the bottom and spans the full window width beneath every column, whether or not the list pane is visible. |
| Drag the divider up and down, resize it with the arrow keys, then collapse and reopen the pane. | The pane changes height and stays full width. The divider gives visible hover and focus feedback, both regions remain usable, and reopening restores the last expanded height within the available space. |
| Resize and move the window, resize the list pane and the bottom pane, select a bottom pane tab, then quit and reopen the app. | The window, list pane widths, bottom pane height, state and tab come back as they were. Tab titles are vertically centered in the strip. |
| Remove a photo and select **Allow reimport**. | The removal sheet explains the local consequences. The item is eligible for the next import or update and its prior corrections are gone. |
