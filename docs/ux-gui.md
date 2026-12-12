# GUI specification

Status: Active

This specification describes the planned dark-only macOS interface in Qt Quick. The [product behavior](product-behavior.md) defines what the app does, the [information architecture](ux-information-architecture.md) locates it in the interface, and the [UX glossary](ux-terms.md) defines component labels. The [canonical app actions](ux-actions.md) define shared command IDs, behavior and shortcut availability.

## Dark appearance

- Use a dark appearance throughout app-owned windows, controls, menus, dialogs, tooltips and empty states, even when macOS uses Light or Auto. Keep app-owned chrome around Google Photos dark. Preserve the appearance of photos and videos. macOS-managed surfaces and pages served by Google control their own appearance.
- Use neutral, dark surfaces that distinguish navigation, the media workspace and raised controls. Use the macOS system font and a clear hierarchy for headings, labels and secondary text. Reserve accent color for actions, focus and selection. Give selection and status a visible shape, icon or label so they remain clear without color.
- Use at least **4.5:1** contrast for readable text, including secondary labels and activity entries, and aim for **7:1** for small custom text. Check selected, focused and inactive states against the surfaces they actually use. Honor Increase Contrast, Reduce Transparency and Reduce Motion within the dark appearance. Use solid surfaces where blur reduces legibility, and update content without animated panning or zooming when Reduce Motion is on.

[Apple HIG: Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode) · [Color](https://developer.apple.com/design/human-interface-guidelines/color) · [Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)

## Main window layout

- Use a standard macOS title bar, window controls and menu bar. Set the minimum main and settings window size to **1500 × 900 logical pixels**. Let the main window resize above that minimum and enter full screen. Let the owner resize the list pane where present, keep the content pane usable, and remember the divider position when returning to a destination.
- Keep the full-width toolbar for shared actions. Give **Open Google Photos** a visible text label and a bitmap icon that stays legible on dark surfaces. Keep destination-specific controls close to their content.
- In the navigation sidebar, pair each icon with a visible label in this order: **Search**, **Browse**, **Graph**, **Import**, **Update library**. Mark the selected destination and distinguish it from the control that has keyboard focus. Keep the **Settings** gear at the bottom as a shortcut to the same settings window available from the app menu.
- Anchor the [bottom pane](#bottom-pane) to the bottom edge of the main window. It spans from the window's left interior edge to its right interior edge, beneath the navigation sidebar, optional list pane and content pane. The expanded pane and collapsed tab strip both span that width.

[Main window layout](ux-information-architecture.md#main-window-layout) · [Apple HIG: Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos) · [Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars) · [Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars)

## Bottom pane

From left to right, show **Activity**, **Progress**, and **Problems**. The pane starts collapsed with its tabs visible. Selecting a tab expands the pane if needed. **Collapse bottom pane** returns it to the tab strip and moves focus to the selected tab if the collapse hides the focused control. Preserve the selected tab and each tab's scroll position when the owner changes destinations. Background updates leave the current tab, destination, selection and focus in place.

Place a slim, full-width horizontal resize divider along the top edge of the expanded bottom pane, above the tab strip. Use a subtle line with a wider grab area, a vertical resize cursor on hover, and a clear highlight during hover, drag and keyboard focus. Dragging up makes the pane taller, and dragging down makes it shorter. Keep enough height for the tabs and their content and for the workspace above. Remember the last expanded height when the pane collapses and restore it within the available space when the pane reopens.

Give the divider the accessible name **Resize bottom pane** and expose its current size. With the divider focused, Up Arrow increases the height and Down Arrow decreases it. The divider is available while the pane is expanded.

| Tab | Content |
|-----|---------|
| **Activity** | Chronological log of import, library update and analysis messages. Include a timestamp and a readable severity label. Append new entries at the bottom and preserve the reader's position while they review earlier entries. If an entry refers to a run, offer **View progress**. |
| **Progress** | Current and paused imports, library updates and analysis, including analysis that continues after a run is stopped. Show the source account, current stage and status. Show a percentage only when the total is known. **View progress** opens the corresponding run for its checkpoint, call usage and controls. |
| **Problems** | Unresolved failures and blocks that require attention. Show what happened, the affected run or item when known, and the next available action. When everything is clear, show “No unresolved problems.” |

Keep a short status summary visible in the collapsed strip. Include the number of unresolved problems in the **Problems** tab's visible and accessible label when the count is nonzero. Let the owner move between tabs with the arrow keys and reach the selected tab's content with Tab. Apply the same dark appearance and focus treatment as the rest of the window.

## Keyboard and accessibility

- Expose app commands in the macOS menu bar and show their current shortcuts there. The [action catalog](ux-actions.md#action-catalog) defines factory shortcuts, including Command–F for **Find photos** in the main window and Command–Comma for **Open Settings**. Keep standard editing commands available in editable fields.
- With macOS Keyboard Navigation enabled, let Tab and Shift–Tab move through visible controls in reading order, arrow keys move within lists, and Space or Return activate controls as appropriate. Keep focus visible and distinct from selection, including when the selected row is in an inactive pane. Restore focus to the invoking control after dismissing a temporary view, or to a stable control in the same region if the original control is gone.
- Give interactive controls and custom graph items accessible names, roles, values, and states as applicable. Expose the same actions to VoiceOver and the keyboard as to the pointer. Explain meaningful graph shapes and links in text. Announce meaningful state changes, such as a run that paused and needs input, without announcing every log entry or moving focus.

[Apple HIG: Keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards) · [Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection/) · [VoiceOver](https://developer.apple.com/design/human-interface-guidelines/voiceover)

## Search, Browse and Graph

- In **Search**, keep the **Find photos** and **Ask** modes together above the active field. Use the visible field labels **Search photos** and **Ask a question**. Return submits the focused query. Retain each mode's input and results when switching modes. Distinguish an empty library, no matches, work in progress and a failed request. Place the next available action next to the relevant message.
- In **Find photos**, place **Find similar photos**, **Show in Graph**, **Correct details…** and **Remove from library…** above the selected photo. Show the full image on the left. Stack the title, **Findings** and **Metadata** in a tall column to its right, followed by any confirmed move history. Omit the generic **Photo** badge. Keep **Historical record** visible when applicable.
- In **Ask**, attach citations to the claims they support. Opening a citation shows the relevant photo and evidence. Returning to the answer restores the reader's position and focus. When only supporting photos are available, show them with a short explanation of why there is no written answer.
- In **Browse**, offer **Capture date and time** across all accounts or within one account and **Google Photos order** for a single account. Preserve selection by item ID when the item remains in the current view. If it falls outside the view, explain why and clear its details so actions apply only to a visible selection. Show unknown capture times, unverified positions and gaps in the relevant view. [Timeline rules](product-behavior.md#import-and-timeline-order)
- Keep account and historical-record filters near the photo search results, question field and timeline. Show the active filter values. Keep historical records hidden by default. Give the photo or video the most space. In Browse and citation previews, place source account, metadata, findings and confirmed move history below or beside it. In Browse **Findings**, show the saved description and let the owner expand the saved script when one is available. [Generated media text](software-architecture.md#generated-media-text)
- In **Graph**, show photos and videos as nodes alongside other graph entities. Select media directly in **Graph view** and load a bounded set of nearby nodes and relationships as the owner explores. Pair the graph with a keyboard-operable **Relationships** list for the selected node. Selecting a relationship in either view updates the same details and evidence. Identify the owner's correction as authoritative and show conflicting AI findings separately.
- In Browse item details, offer a **Show in Graph** bitmap icon link that opens Graph focused on the same photo or video. In Graph details, offer a **Show in Browse** bitmap icon link for the selected media node or each supporting item. Resolve both links by item ID. Scroll the target node or timeline row into view and focus it. In Browse, adjust the account and historical-record filters as needed to reveal the item. Give each icon a tooltip and an accessible name that identifies both the destination and the item. Support keyboard activation.
- Label removal **Remove from library…**. Confirm it in a window-attached sheet with a removal button and a safe default that cancels. Explain that removal clears local analysis and corrections while leaving the item in Google Photos. In **Removed items**, explain that **Allow reimport** makes the item eligible for a future import or update. [Removal rules](product-behavior.md#import-and-timeline-order)

[Apple HIG: Search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields) · [Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts) · [Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets)

## Importing and updating the library

- In **Import**, provide a **Google account** text field for the source email address. Under **Takeout export**, use **Choose File…** to open the macOS system file picker for one export archive. Show the selected filename and let the owner open the picker again to replace it. Cancelling the picker keeps the previous selection. Enable **Start import** when the account and export are both valid. Place missing prerequisites beside the action and explain how to resolve them.
- In **Update library**, show the signed-in account and a preview of the open starting item before enabling **Start update**. Require an initial Takeout import for the account.
- Use **Open Google Photos** for sign-in, switching accounts and opening a starting item in the main Google Photos timeline. Keep the embedded browser session and open item when the owner returns to the app. Provide a visible **Close Google Photos** action. When the account is unclear, ask for confirmation before the run. If the account changes mid-run, pause and explain which account is required. [Viewer research](archive/research/p1-m1/google-photos.md#what-worked-in-bu) · [Update rules](product-behavior.md#import-and-timeline-order)
- Show the source account and checkpoint in progress views and the source account in both histories. Report source and analysis progress with text labels. Use a determinate indicator when the total is known. Otherwise show ongoing work and counts without a percentage. When paused or blocked, explain the reason and the action that can resume work.
- Offer **Pause**, **Resume** and **Stop** where applicable. Explain the effect of **Stop** beside the controls. After the owner selects it, analysis of committed items can continue within the original call allowance unless paused separately. Keep call usage visible and distinguish allowance exhaustion from a failed run.
- In transfer review, show the source and destination accounts and the evidence for each possible move or copy before confirmation. Let the owner review clear matches in batches and ambiguous matches individually. Returning to the run restores its selection. [Moves and copies between accounts](product-behavior.md#bulk-movement-between-accounts)

[Apple HIG: Progress indicators](https://developer.apple.com/design/human-interface-guidelines/progress-indicators)

## Settings

- Open or raise a single, separate **Settings** window from the main window's Settings button or the macOS app menu. Put the [settings sidebar and settings pane](ux-settings-information-architecture.md#settings-window-layout) side by side, with the sidebar on the left.
- List **General**, **AI backends**, **Web search**, and **Keyboard Shortcuts** in that order. Pair each category label with a simple bitmap icon. Use consistent icon sizes and visual weight, and keep the icons crisp on Retina displays and legible on dark, selected, and inactive rows.
- Highlight the selected category with a visible row shape and distinguish it from keyboard focus. Let arrow keys move between categories and Tab reach the active category's controls. Use the visible labels as the VoiceOver names and expose the selected state. Show the selected category's label as the heading in the settings pane. Restore the selection when the owner reopens Settings.
- Use a settings card when related controls benefit from a shared heading and boundary. For example, the AI task selectors and the action that applies one backend to all three can share a card. Keep standalone controls such as **Call limit** as plain rows.
- Let the owner choose a backend for each of the three AI tasks and apply a single backend to all three in one action. Send task data to the selected backend without a further prompt. Keep backend modes that can read files or run commands off by default and explain the implications next to their controls. [AI processing](product-behavior.md#ai-processing)
- Let the owner configure text and visual web search providers independently and set the shared call limit that applies to each import or update run. Actual usage and paused tasks appear in the selected run's progress view. [Call accounting](product-behavior.md#ai-processing)

[Apple HIG: Settings](https://developer.apple.com/design/human-interface-guidelines/settings) · [Menus](https://developer.apple.com/design/human-interface-guidelines/menus)

### Keyboard Shortcuts

- Show one row per [app action](ux-actions.md#action-catalog) in the [keyboard shortcuts table](ux-settings-information-architecture.md#keyboard-shortcuts-layout). Use compact 11 pt system text by default. Honor larger text settings and let rows grow to fit. Keep text legible on dark surfaces and give buttons enough room for clear pointer targets and focus indicators.
- Use macOS key notation in **Original** and **Current** and expose spoken key names to VoiceOver. Show one shortcut per line in **Current**. Place a bitmap minus button beside each shortcut. **Remove shortcut** immediately removes only that binding and returns focus to **Current**. Show **None** without a minus button for an empty list.
- Place a bitmap plus button in **Add**, immediately left of **Reset**. **Add shortcut** opens the editor in recording mode and preserves existing shortcuts. Activating a shortcut in **Current** opens the editor at its **Replace** button. Activating **None** opens the editor at **Add shortcut**.
- Give the plus and minus buttons tooltips and accessible names that identify the action. Include the spoken key combination in each remove button's accessible name.
- Let the owner add, replace, or remove individual shortcuts in the editor. Capture chords only while recording a shortcut and suspend app shortcut dispatch during capture. Use Escape to cancel capture. Apply the whole edited list together and return focus to the **Current** cell. Cancel discards unapplied edits.
- Reject duplicate shortcuts within a row, shortcuts reserved by macOS or by standard editing and navigation, and bindings that collide with another action in an overlapping context. Name the conflicting action or reserved binding and keep the active shortcuts in place until the owner resolves the conflict. Use the same check when resetting a row.
- Prefer a Retina-ready bitmap reset icon. Use **Reset to Factory Default** as the tooltip and include the action name in the accessible button name. Disable the button when the row already uses factory defaults. A successful reset restores every factory shortcut for that action, including an empty list, and returns focus to its **Current** cell.
- Update the table, shortcut dispatch, and menu shortcut labels when an edit or reset succeeds. Persist custom bindings between launches. Let the owner navigate rows, edit shortcuts, and reset a row with the keyboard and VoiceOver.

## Qt Quick guidance

Use Qt Quick Controls for standard buttons, fields, menus and progress controls. Share the dark palette across windows and popups. Check which colors the chosen controls style applies, including active, inactive and disabled states. Use a split view for the resizable panes. Give custom QML items accessibility semantics and use focus scopes to restore focus as panes and temporary views change. [Qt palette](https://doc.qt.io/qt-6/qml-qtquick-palette.html) · [SplitView](https://doc.qt.io/qt-6/qml-qtquick-controls-splitview.html) · [QML accessibility](https://doc.qt.io/qt-6/qml-qtquick-accessible.html) · [Keyboard focus](https://doc.qt.io/qt-6/qtquick-input-focus.html)

## GUI acceptance checks

Verify these interactions on the target Mac as each feature becomes available.

| Scenario | Expected result |
|----------|-----------------|
| Switch macOS between Light, Dark and Auto. Open Settings, a popup and a removal sheet. | App-owned surfaces remain dark. Text, selection and focus meet the contrast requirements. |
| Enable Increase Contrast, Reduce Transparency and Reduce Motion. | The UI remains legible and the same tasks work without decorative motion. |
| Navigate by keyboard and VoiceOver through Search, Browse, Graph and Settings. | Labels, roles, selection and focus are clear. Graph evidence and citations can be opened and the trigger regains focus on return. |
| Switch Settings categories with the pointer and keyboard, then reopen the window. | The left sidebar keeps labeled bitmap icons visible. The right pane shows the selected category's heading and controls, and reopening restores the selection. Related controls may share a card. **Call limit** appears as a plain row under **General**. |
| In **Keyboard Shortcuts**, use **Add** twice on one action, remove the first shortcut, then remove the last. Try a conflict, reopen the app and reset the row. | One row grows to show both shortcuts on separate lines. Each minus removes only its own shortcut. **None** persists. Conflicts leave active shortcuts intact. Reset restores the read-only **Original** list. Menus and dispatch follow **Current**. |
| Use **Keyboard Shortcuts** with larger text, the keyboard, and VoiceOver. | The table fits larger text without clipping. Each Add, Remove and Reset button identifies its action. Each Remove button also identifies its shortcut. |
| In **Find photos**, select different results, include historical records and resize the list pane. | The actions stay above the photo. Findings and Metadata stay stacked on the right at supported window sizes. The photo, title, findings and metadata follow selection. Only historical items show a record badge. |
| Open Graph with multiple media nodes. Select a photo or video and follow its **Show in Browse** bitmap link. Use **Show in Graph** in Browse to return. | Both links select and focus the same item in the destination. A historical item or one from another account is revealed by adjusting the Browse filters. Both links work by keyboard and identify the item to VoiceOver. |
| In **Import**, type the Google account, choose a Takeout export, then reopen and cancel the system file picker. | The account field accepts text and the picker accepts one export archive. The selected filename survives cancellation. **Start import** becomes available once both inputs are valid. |
| Resize the panes, open and close Google Photos, then return to the previous work. | The selected item and scroll position are preserved, and only visible controls receive keyboard focus. |
| Browse during an import, then pause, stop or exhaust the call allowance. | **Activity** records the changes. **Progress** reflects active or paused work, including analysis that continues after stopping. **Problems** surfaces unresolved blocks with the next available action. The current destination and focus stay in place. |
| Switch bottom pane tabs, collapse the pane and reopen it from another destination. | The three tabs remain reachable by keyboard. Each tab restores its scroll position, and focus stays on a visible control when the pane collapses. |
| Resize the main window with the bottom pane expanded and collapsed. | The pane stays at the bottom and spans the full window width beneath every column, whether or not the list pane is visible. |
| Drag the divider up and down, resize it with the arrow keys, then collapse and reopen the pane. | The pane changes height and stays full width. The divider gives visible hover and focus feedback, both regions remain usable, and reopening restores the last expanded height within the available space. |
| Remove a photo and select **Allow reimport**. | The removal sheet explains the local consequences. The item is eligible for the next import or update and its prior corrections are gone. |
