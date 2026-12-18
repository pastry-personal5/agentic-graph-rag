# GUI specification

Status: Active

This specification describes the planned dark-only macOS interface in Qt Quick. The [product behavior](product-behavior.md) defines what the app does, the [information architecture](ux-information-architecture.md) locates it in the interface, and the [UX glossary](ux-terms.md) defines component labels. The [canonical app actions](ux-actions.md) define shared command IDs, behavior and shortcut availability.

## Dark appearance

- Use a dark appearance throughout app-owned windows, controls, menus, dialogs, tooltips and empty states, even when macOS uses Light or Auto. Keep app-owned chrome around Google Photos dark. Preserve the appearance of photos and videos. macOS-managed surfaces and pages served by Google control their own appearance.
- Use neutral, dark surfaces that distinguish navigation, the media workspace and raised controls. Use the macOS system font and a clear hierarchy for headings, labels and secondary text. Reserve accent color for actions, focus and selection. Give selection and status a visible shape, icon or label so they remain clear without color.
- Use at least **4.5:1** contrast for readable text, including secondary labels and activity entries, and aim for **7:1** for small custom text. Check selected, focused and inactive states against the surfaces they actually use. Honor Increase Contrast, Reduce Transparency and Reduce Motion within the dark appearance. Use solid surfaces where blur reduces legibility, and update content without animated panning or zooming when Reduce Motion is on.

[Apple HIG: Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode) · [Color](https://developer.apple.com/design/human-interface-guidelines/color) · [Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)

## Main window layout

- Use a standard macOS title bar, window controls and menu bar. Set the minimum main and settings window size to **1500 × 900 logical pixels**. Let the main window resize above that minimum and enter full screen. Let the owner resize the list pane where present, keep the content pane usable, and remember the divider position when returning to a destination. Restore the window size and position and each destination's list pane width in the next session, and keep the position only while its screen is connected.
- Keep the full-width toolbar for shared actions. Give **Open Google Photos** a visible text label and a bitmap icon that stays legible on dark surfaces. Keep destination-specific controls close to their content.
- In the navigation sidebar, pair each icon with a visible label in this order: **Search**, **Browse**, **Graph**, **Import history**, **Update library**, **Analyze**, **Review**. Mark the selected destination and distinguish it from the control that has keyboard focus. Keep the **Settings** gear at the bottom as a shortcut to the same settings window available from the app menu.
- Anchor the [bottom pane](#bottom-pane) to the bottom edge of the main window. It spans from the window's left interior edge to its right interior edge, beneath the navigation sidebar, optional list pane and content pane. The expanded pane and collapsed tab strip both span that width.

[Main window layout](ux-information-architecture.md#main-window-layout) · [Apple HIG: Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos) · [Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars) · [Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars)

## Bottom pane

From left to right, show **Activity**, **Jobs**, and **Problems**. The pane starts collapsed with its tabs visible. Selecting a tab expands the pane if needed. **Collapse bottom pane** returns it to the tab strip and moves focus to the selected tab if the collapse hides the focused control. Preserve the selected tab and each tab's scroll position when the owner changes destinations. Background updates leave the current tab, destination, selection and focus in place.

Place a slim, full-width horizontal resize divider along the top edge of the expanded bottom pane, above the tab strip. Use a subtle line with a wider grab area, a vertical resize cursor on hover, and a clear highlight during hover, drag and keyboard focus. Dragging up makes the pane taller, and dragging down makes it shorter. Keep enough height for the tabs and their content and for the workspace above. Remember the last expanded height when the pane collapses and restore it within the available space when the pane reopens. Save the height as the distance from the window bottom, and restore it with the expanded state and selected tab in the next session.

Give the divider the accessible name **Resize bottom pane** and expose its current size. With the divider focused, Up Arrow increases the height and Down Arrow decreases it. The divider is available while the pane is expanded.

| Tab | Content |
|-----|---------|
| **Activity** | Chronological log of import, library update, analysis and review messages. Include a timestamp and a readable severity label. Append new entries at the bottom and preserve the reader's position while they review earlier entries. If an entry refers to a job or update session, offer **View progress**. |
| **Jobs** | The running job first, then queued jobs in order with their position, then stopped jobs with the reason. Show the job kind, account scope and status, with **Stop**, **Resume** and **Cancel job…** as available. Show a percentage only when the total is known. **View progress** opens the job for its checkpoint, call usage and controls. Finished jobs move to their destination's history. |
| **Problems** | Unresolved failures and blocks that require attention. Show what happened, the affected job, update session or item when known, and the next available action. A newer finished import for an account clears the problems of its older finished imports. When everything is clear, show “No unresolved problems.” |

Keep a short status summary visible in the collapsed strip. Include the number of unresolved problems in the **Problems** tab's visible and accessible label when the count is nonzero. Let the owner move between tabs with the arrow keys and reach the selected tab's content with Tab. Apply the same dark appearance and focus treatment as the rest of the window.

## Keyboard and accessibility

VoiceOver support and verification are out of scope under the [project accessibility decision](product-behavior.md#owner-approved-constraints). Other accessibility tests are [deferred to P1-M64](contribution-guide.md#test-scope-by-milestone). The requirements below still apply.

- Expose app commands in the macOS menu bar and show their current shortcuts there. The [action catalog](ux-actions.md#action-catalog) defines factory shortcuts, including Command–F for **Find photos** when search is available and Command–Comma for **Open Settings**. **Open Search** selects the destination independently of query availability. Keep standard editing commands available in editable fields.
- With macOS Keyboard Navigation enabled, let Tab and Shift–Tab move through visible controls in reading order, arrow keys move within lists, and Space or Return activate controls as appropriate. Keep focus visible and distinct from selection, including when the selected row is in an inactive pane. Restore focus to the invoking control after dismissing a temporary view, or to a stable control in the same region if the original control is gone.
- Give interactive controls and custom graph items accessible names, roles, values, and states as applicable. Expose the same actions to the keyboard as to the pointer. Explain meaningful graph shapes and links in text. Show meaningful state changes, such as a job that stopped and needs input, while preserving focus.

[Apple HIG: Keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards) · [Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection/)

## Search, Browse and Graph

- In **Search**, keep the **Find photos** and **Ask** modes together above the active field. Use the visible field labels **Search photos** and **Ask a question**. Return submits the focused query. Retain each mode's input and results when switching modes. Distinguish an empty library, no matches, work in progress and a failed request. Place the next available action next to the relevant message.
- In **Find photos**, place **Find similar photos**, **Show in Graph**, **Correct details…**, **Review…** and **Remove from library…** above the selected photo. Show the full image on the left. Stack the title, **Findings** and **Metadata** in a tall column to its right, followed by any confirmed move history. Omit the generic **Photo** badge. Keep **Historical record** visible when applicable.
- In the **Search results** and **Timeline** lists, let the owner select several items with Command-click, Shift-click and Shift–Up or Down Arrow. Command–A selects all items in the focused list, and Escape returns to one item. With several selected, replace the item details with the number selected, **Review…** and **Clear selection**.
- In **Ask**, attach citations to the claims they support. Opening a citation shows the relevant photo and evidence. Returning to the answer restores the reader's position and focus. When only supporting photos are available, show them with a short explanation of why there is no written answer.
- Never show a library item's filename or source path. Name an item by its generated title once it has one, and show the description in its details. Until then, use its capture time, or **Photo** or **Video** when the time is unknown.
- In **Browse**, offer **Capture date and time** across all accounts or within one account and **Google Photos order** for a single account. Preserve selection by item ID when the item remains in the current view. If it falls outside the view, explain why and clear its details so actions apply only to a visible selection. Show unknown capture times, unverified positions and gaps in the relevant view. [Timeline rules](product-behavior.md#import-and-timeline-order)
- Keep account and historical-record filters near the photo search results, question field and timeline. Show the active filter values. Keep historical records hidden by default. Give the photo or video the most space. In Browse and citation previews, place every source account, metadata, findings and confirmed move history below or beside it. In Browse **Findings**, show the saved title and description and let the owner expand the saved script when one is available. [Generated media text](software-architecture.md#generated-media-text)
- In **Graph**, show photos and videos as nodes alongside other graph entities. When items are waiting for analysis, show how many and offer **Go to Analyze**. Give an unanalyzed item's details the same message instead of implying that nothing was found. Select media directly in **Graph view** and load a bounded set of nearby nodes and relationships as the owner explores. Pair the graph with a keyboard-operable **Relationships** list for the selected node. Selecting a relationship in either view updates the same details and evidence. Identify the owner's correction as authoritative and show conflicting AI findings separately.
- In Browse item details, offer a **Show in Graph** bitmap icon link that opens Graph focused on the same photo or video. In Graph details, offer a **Show in Browse** bitmap icon link for the selected media node or each supporting item. Resolve both links by item ID. Scroll the target node or timeline row into view and focus it. In Browse, adjust the account and historical-record filters as needed to reveal the item. Give each icon a tooltip and an accessible name that identifies both the destination and the item. Support keyboard activation.
- Label removal **Remove from library…**. Confirm it in a window-attached sheet with a removal button and a safe default that cancels. Explain that removal clears local analysis and corrections while leaving the item in Google Photos. In **Removed items**, explain that **Allow reimport** makes the item eligible for a future import or update. [Removal rules](product-behavior.md#import-and-timeline-order)

[Apple HIG: Search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields) · [Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts) · [Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets)

## Importing and updating the library

- In **New import**, provide a **Google account** text field for the source email address. Under **Takeout export**, use **Choose Export…** to open the macOS system picker. Accept an extracted folder or the ZIP or TGZ archive parts for one export. Show the selected folder or filename, or the number of selected parts with their names available. Let the owner reopen the picker to replace the selection. Canceling the picker keeps the previous selection. Enable **Start import** when the account and export are both valid. Place missing prerequisites beside the action and explain how to resolve them.
- In **Import history**, show a bitmap trash button on every row. Confirm deletion with the account and timestamp, and explain that imported media stays in the library. Unfinished imports remain available through **Jobs**.
- In **Update library**, show the signed-in account and a preview of the open starting item and offer **Open Google Photos**. Require an initial Takeout import for the account before enabling **Start slideshow** in the browser bar.
- In the Google Photos browser bar, show **Start slideshow**, **Pause slideshow** or **Resume slideshow**, and **Stop slideshow** as applicable. Before Start, show **Slideshow interval** in seconds with a factory default of 15. Show the chosen interval, playback or download state, and processed count during the session. If a photo cannot be downloaded, show the reason and offer Resume when the owner can retry. Keep the controls reachable during foreground playback. Show slideshow progress and history in **Update library**.
- Use **Open Google Photos** for sign-in, switching accounts and opening a starting item in the main Google Photos timeline. Keep the embedded browser session and open item when the owner returns to the app. Provide a visible **Close Google Photos** action. When the account is unclear, ask for confirmation before starting the session. If the account changes during playback, stop the session and explain which account is required. [Viewer research](archive/research/p1-m1/google-photos.md#what-worked-in-bu) · [Update rules](product-behavior.md#import-and-timeline-order)
- Show the source account and checkpoint in progress views and the source account in both histories. Report items added and descriptions written separately with text labels. When the job is done, show how many items are waiting for analysis and offer **Go to Analyze**.
- In the progress view of a finished import, show **Duplicates**: how many of its items other accounts also hold, then each item with its preview, capture time and every account. Mark items whose accounts recorded different dates or captions. Say when there is nothing to list or no other account to compare. Never show a filename.
- In **Confirm moves and copies**, show the source and destination accounts and the evidence for each possible move or copy before confirmation. Let the owner confirm clear matches in batches and ambiguous matches individually. Returning to the job restores its selection. [Moves and copies between accounts](product-behavior.md#bulk-movement-between-accounts)

[Apple HIG: Progress indicators](https://developer.apple.com/design/human-interface-guidelines/progress-indicators)

## Analyzing the library

- In **Analyze**, show **New analysis** with an **Account** choice and two **Items** options, **Waiting items** and **All items**. Default to waiting items across all accounts. Show the item count for the current choices beside **Start analysis**.
- For **All items**, explain beside the option that completed items are analyzed again and use more AI calls, and that owner corrections are kept. Say that review fixes are kept while the photo or video and its description are unchanged.
- Disable **Start analysis** when no items match. Say whether the library is empty, descriptions are missing or everything is already analyzed, and offer the relevant next step.
- Show analysis history in the list pane. The progress view shows the account scope, item choice, items analyzed out of the total, triples published, failed items and call usage. Label the count as an estimate until a queued job starts and fixes its list.

[AI processing](product-behavior.md#ai-processing)

## Reviewing the graph

- In **Review**, show **New review** with an **Items** choice of **Not reviewed** or **All analyzed items**, an **Account** choice and optional **From** and **To** capture dates. Default to items not reviewed across all accounts. Show the matching count beside **Start review**.
- **Review…** in Browse or Search opens the same setup with **Selected items** chosen and hides the account and date filters. Show the count, and offer **Choose by filter** to return to the filters. The review starts only from **Start review**.
- State beside **Start review** that fixes are applied automatically, owner corrections are kept and every change can be undone. Mention that the review backend receives the images.
- When chosen items are waiting for analysis, show how many are left out and offer **Go to Analyze**. When nothing matches, disable **Start review** and give the reason.
- The progress view shows items reviewed out of the total with a determinate indicator, the item being checked, triples checked, counts for each kind of fix, owner corrections kept, failed items and call usage. Once enough items have finished, add an estimate of the time remaining and label it as an estimate.
- List **Changes** below the progress as they are saved. Each row shows the fix as text, the item, the values before and after, and the reason, with actions to open the evidence and **Undo**. Let the owner filter by kind of fix. Page long lists and keep the reader's position as new rows arrive.
- **Undo** acts immediately on one change, marks it **Undone** and keeps focus on its row. For a merge, show how many items it affects. When a change can no longer be undone, replace the button with the reason.
- **Undo all changes…** is available once the job is stopped or finished. Confirm it in a window-attached sheet with **Keep changes** as the safe default. Afterward, report how many changes were undone and how many were kept because newer edits replaced them.
- Show review history in the list pane with each job's state and number of changes. In **Graph** details, identify a value fixed by a review and offer **View change**.

[Review](product-behavior.md#review) · [Review and repair](software-architecture.md#review-and-repair)

## Job controls

Apply these queue controls to import, analyze and review jobs. [States and queue rules](product-behavior.md#jobs-and-the-job-queue)

- Show the state as text on every job: **Queued**, **Running**, **Stopped**, **Done**, **Failed** or **Canceled**. Add the position to a queued job, such as “Queued · 2nd”.
- In every setup, place a **Call limit** field filled with the default above the Start button. Beside it, show the estimated calls, such as “At least 120 calls”, or explain why there is no estimate yet. Warn without blocking when the limit is below the estimate. Offer **Use default** after the owner changes it.
- For the planned P1-M26 follow-up, place the checkbox below the call limit. It reads **Analyze new items when done** in Import and Update library and **Review when done** in Analyze, and is off by default. A foreground update can launch the separate Analyze job when it finishes and the option is enabled. When it is on, show a **Follow-up call limit** field below it, filled with the default, with the same estimate and warning as **Call limit**. Explain that the follow-up is a separate job. In the originating progress view, show the planned follow-up. In the follow-up, name the job or session it came from.
- When another job is running, keep the Start button available and explain beside it that the new job will join the queue.
- Offer only the controls valid for the current state. Include the job kind and account in each control's accessible name, since several jobs can show the same buttons. **Stop** and **Resume** act immediately. Explain beside **Stop** that the job can be resumed and the next queued job will run.
- **Cancel job…** opens a window-attached sheet with **Keep job** as the safe default and **Cancel job** as the confirming button. Explain that the job cannot be resumed and that saved results stay in the library.
- For a stopped job, show the reason and what resolves it. Keep **Resume** disabled until the cause is resolved. After a call limit, show an editable **Call limit** for the job beside its call usage, and enable **Resume** once the value is above the calls used and reserved. The same field is available while a job is queued.
- Keep call usage visible and distinguish a reached call limit from a failed job. Use a determinate indicator when the total is known. Otherwise show ongoing work and counts without a percentage.
- For P1-M34, show **Stopped** when Geoapify blocks a required photo place lookup in Import or Update library. Show the reason, what was saved, and **Resume** when the app can retry. Include the next eligible lookup time when known. Keep this status separate from the job's AI call usage. [P1-M34 stop and resume](phase-1/milestone-34-photo-capture-place-architecture.md#automatic-stop-and-resume)
- Keep focus on the job when its state changes. If the focused control disappears, move focus to the next available control for that job.

[Apple HIG: Progress indicators](https://developer.apple.com/design/human-interface-guidelines/progress-indicators)

## Settings

- Open or raise a single, separate **Settings** window from the main window's Settings button or the macOS app menu. Put the [settings sidebar and settings pane](ux-settings-information-architecture.md#settings-window-layout) side by side, with the sidebar on the left.
- List **General**, **AI backends**, **Web search**, and **Keyboard Shortcuts** in that order. Pair each category label with a simple bitmap icon. Use consistent icon sizes and visual weight, and keep the icons crisp on Retina displays and legible on dark, selected, and inactive rows.
- Highlight the selected category with a visible row shape and distinguish it from keyboard focus. Let arrow keys move between categories and Tab reach the active category's controls. Use the visible labels as the accessible names and expose the selected state. Show the selected category's label as the heading in the settings pane. Restore the selection when the owner reopens Settings.
- Use a settings card when related controls benefit from a shared heading and boundary. Use the **Task assignments** card for the AI assignment table and its bulk assignment action. Keep standalone controls such as **Call limit** as plain rows.
- Use simple, single-color bitmap icons for familiar [backend table actions](ux-settings-information-architecture.md#ai-backends-layout). Match the existing Settings icons in scale and visual weight. Supply standard and Retina PNGs. Place the bitmap inside the standard button with a clear pointer target, visible focus, and consistent hover, pressed, and disabled states on dark surfaces. Give each icon-only button a tooltip and an accessible name that identifies its action and row. Use visible text for actions whose scope needs explanation, such as **Apply backend to all tasks…**.
- Let the owner choose a saved backend item for each [AI task category](ux-settings-information-architecture.md#task-assignments) and apply a single backend to all tasks in one action. Show model and reasoning effort selectors for Codex assignments when supported. Send task data to the selected backend without a further prompt. Keep backend modes that can read files or run commands off by default and explain the implications next to their controls. [AI processing](product-behavior.md#ai-processing)
- Let the owner configure text and visual web search providers independently and set the default **Call limit** for new jobs. Actual usage and waiting tasks appear in the selected job's progress view. [Call accounting](product-behavior.md#ai-processing)

[Apple HIG: Settings](https://developer.apple.com/design/human-interface-guidelines/settings) · [Menus](https://developer.apple.com/design/human-interface-guidelines/menus)

### Keyboard Shortcuts

- Show one row per [app action](ux-actions.md#action-catalog) in the [keyboard shortcuts table](ux-settings-information-architecture.md#keyboard-shortcuts-layout). Use compact 11 pt system text by default. Honor larger text settings and let rows grow to fit. Keep text legible on dark surfaces and give buttons enough room for clear pointer targets and focus indicators.
- Use macOS key notation in **Original** and **Current**. Show one shortcut per line in **Current**. Place a bitmap minus button beside each shortcut. **Remove shortcut** immediately removes only that binding and returns focus to **Current**. Show **None** without a minus button for an empty list.
- Place a bitmap plus button in **Add**, immediately left of **Reset**. **Add shortcut** opens the editor in recording mode and preserves existing shortcuts. Activating a shortcut in **Current** opens the editor at its **Replace** button. Activating **None** opens the editor at **Add shortcut**.
- Give the plus and minus buttons tooltips and accessible names that identify the action. Include the key combination in words in each remove button's accessible name.
- Let the owner add, replace, or remove individual shortcuts in the editor. Capture chords only while recording a shortcut and suspend app shortcut dispatch during capture. Use Escape to cancel capture. Apply the whole edited list together and return focus to the **Current** cell. Cancel discards unapplied edits.
- Reject duplicate shortcuts within a row, shortcuts reserved by macOS or by standard editing and navigation, and bindings that collide with another action in an overlapping context. Name the conflicting action or reserved binding and keep the active shortcuts in place until the owner resolves the conflict. Use the same check when resetting a row.
- Prefer a Retina-ready bitmap reset icon. Use **Reset to Factory Default** as the tooltip and include the action name in the accessible button name. Disable the button when the row already uses factory defaults. A successful reset restores every factory shortcut for that action, including an empty list, and returns focus to its **Current** cell.
- Update the table, shortcut dispatch, and menu shortcut labels when an edit or reset succeeds. Persist custom bindings between launches. Let the owner navigate rows, edit shortcuts, and reset a row with the keyboard.

## Qt Quick guidance

Use Qt Quick Controls for standard buttons, fields, menus and progress controls. Share the dark palette across windows and popups. Check which colors the chosen controls style applies, including active, inactive and disabled states. Use a split view for the resizable panes. Give custom QML items accessibility semantics and use focus scopes to restore focus as panes and temporary views change. [Qt palette](https://doc.qt.io/qt-6/qml-qtquick-palette.html) · [SplitView](https://doc.qt.io/qt-6/qml-qtquick-controls-splitview.html) · [QML accessibility](https://doc.qt.io/qt-6/qml-qtquick-accessible.html) · [Keyboard focus](https://doc.qt.io/qt-6/qtquick-input-focus.html)

## GUI acceptance checks

Verify these interactions on the target Mac as each feature becomes available. Leave the [accessibility and keyboard navigation checks](contribution-guide.md#test-scope-by-milestone) among them for P1-M64.

| Scenario | Expected result |
|----------|-----------------|
| Switch macOS between Light, Dark and Auto. Open Settings, a popup and a removal sheet. | App-owned surfaces remain dark. Text, selection and focus meet the contrast requirements. |
| Enable Increase Contrast, Reduce Transparency and Reduce Motion. | The UI remains legible and the same tasks work without decorative motion. |
| Navigate by keyboard through Search, Browse, Graph and Settings. | Labels, roles, selection and focus are clear. Graph evidence and citations can be opened and the trigger regains focus on return. |
| Switch Settings categories with the pointer and keyboard, then reopen the window. | The left sidebar keeps labeled bitmap icons visible. The right pane shows the selected category's heading and controls, and reopening restores the selection. Related controls may share a card. **Call limit** appears as a plain row under **General**. |
| In **Keyboard Shortcuts**, use **Add** twice on one action, remove the first shortcut, then remove the last. Try a conflict, reopen the app and reset the row. | One row grows to show both shortcuts on separate lines. Each minus removes only its own shortcut. **None** persists. Conflicts leave active shortcuts intact. Reset restores the read-only **Original** list. Menus and dispatch follow **Current**. |
| Use **Keyboard Shortcuts** with larger text and the keyboard. | The table fits larger text without clipping. Each Add, Remove and Reset button identifies its action. Each Remove button also identifies its shortcut. |
| In **Find photos**, select different results, include historical records and resize the list pane. | The actions stay above the photo. Findings and Metadata stay stacked on the right at supported window sizes. The photo, title, findings and metadata follow selection. Only historical items show a record badge. |
| Open Graph with multiple media nodes. Select a photo or video and follow its **Show in Browse** bitmap link. Use **Show in Graph** in Browse to return. | Both links select and focus the same item in the destination. A historical item or one from another account is revealed by adjusting the Browse filters. Both links work by keyboard and identify the item in their accessible names. |
| In **New import**, type the Google account, choose a Takeout export, then reopen and cancel the system picker. Repeat with an extracted folder and a multipart archive export. | The account field accepts text. The selected folder or parts survive cancellation. **Start import** becomes available once both inputs are valid. |
| Resize the panes, open and close Google Photos, then return to the previous work. | The selected item and scroll position are preserved, and only visible controls receive keyboard focus. |
| Browse during an import, then stop, resume or exhaust the call allowance. | **Activity** records the changes. **Jobs** shows the current state and reason. **Problems** surfaces unresolved blocks with the next available action. The current destination and focus stay in place. |
| Start an import, then start an analysis while it runs. Stop the import and resume it. | The analysis shows **Queued** and starts when the import stops. The resumed import waits for the running analysis, goes ahead of any other queued job and continues from its checkpoint. Only one job shows **Running** at any time. |
| Cancel a queued, a running and a stopped job, dismissing the sheet once. | Dismissing the sheet changes nothing. Confirming ends the job, offers no **Resume** and keeps saved items, descriptions and triples. |
| Import items, then open Graph and Analyze. Run **Waiting items**, then choose **All items**. | Imported items have a title and description and no AI triples until analyzed. The waiting count falls to zero. **All items** explains the repeat AI use, and corrected values and review fixes survive it. |
| Change **Call limit** in setup for one job, then change the default in Settings. | The job keeps its own limit. New setups show the new default. A job that stops at its limit can resume after its own limit is raised. |
| Start an import with **Analyze new items when done** and a changed **Follow-up call limit**. Repeat, stopping the import partway. | When the import is done, an analysis of only its new items joins the end of the queue, uses that limit and names the import. The stopped import starts nothing until it is resumed and done. |
| Select several photos in Browse with the pointer, then with the keyboard, and choose **Review…**. | The same items are selected either way and the interface shows the count. Review opens with **Selected items** and the matching count. Items waiting for analysis are reported and left out. |
| Run a review, browse elsewhere, then return. | Progress and the change list have advanced without moving focus or scroll position. Each change shows its before and after values, reason and evidence. Owner corrections are unchanged. |
| Undo one change, correct another value by hand, then use **Undo all changes…**. | Each undo restores the earlier value in Graph. The hand-corrected value is kept and reported. A later review of the same items does not repeat the undone changes. |
| Quit with one job running and another queued, then reopen. | Both show **Stopped** because the app closed. No job runs until the owner resumes or starts one. |
| Switch bottom pane tabs, collapse the pane and reopen it from another destination. | The three tabs remain reachable by keyboard. Each tab restores its scroll position, and focus stays on a visible control when the pane collapses. |
| Resize the main window with the bottom pane expanded and collapsed. | The pane stays at the bottom and spans the full window width beneath every column, whether or not the list pane is visible. |
| Drag the divider up and down, resize it with the arrow keys, then collapse and reopen the pane. | The pane changes height and stays full width. The divider gives visible hover and focus feedback, both regions remain usable, and reopening restores the last expanded height within the available space. |
| Resize and move the window, resize the list pane and the bottom pane, select a bottom pane tab, then quit and reopen the app. | The window, list pane widths, bottom pane height, state and tab come back as they were. Tab titles are vertically centered in the strip. |
| Remove a photo and select **Allow reimport**. | The removal sheet explains the local consequences. The item is eligible for the next import or update and its prior corrections are gone. |
