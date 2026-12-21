# Settings information architecture

Status: Active

The Settings window has a category sidebar on the left and a settings pane on the right. The [GUI specification](ux-gui.md#settings) defines category navigation, bitmap icons, and when to use cards.

## Settings window layout

```text
Settings window
├── Settings sidebar (left)
│   ├── Import
│   ├── AI Task
│   ├── AI backends
│   ├── Web search
│   └── Keyboard Shortcuts
└── Settings pane (right)
    ├── Selected category heading
    └── Category content
```

The sidebar stays visible as the owner switches categories. The settings pane shows one category at a time and scrolls when its contents exceed the available height. Settings retains the selected category when reopened during the same app session and opens to **Import** on a fresh launch.

| Category | Controls in the settings pane |
|----------|------------------------------|
| **Import** | **Look up capture places**, followed by **Geoapify usage** and the next eligible lookup time. |
| **AI Task** | **Default call limit** and **Task assignments**. The limit starts at 10,000 and accepts whole numbers from 1 to 10,000,000. Show an inline error for other input. Each job's setup can override the default. |
| **AI backends** | A table of configured backends, **Backend permissions**, and AI call pacing. |
| **Web search** | Placeholder for independent text and visual provider controls in [P2-M21](phase-2/phase-2.md#p2-m21--web-research). |
| **Keyboard Shortcuts** | Placeholder for the shortcut table and editor in [P2-M23](phase-2/phase-2.md#p2-m23--keyboard-shortcuts). |

## Import settings layout

**Look up capture places** defaults to on. A new Takeout job saves the setting and uses it again on resume. Below it, **Geoapify usage** shows the app’s available credits out of 3,000 as a rolling 24-hour estimate and the next eligible lookup time when waiting and known. **View usage in Geoapify** opens MyProjects in the system browser. Use a text status when the retry time is unavailable. [P1-M34 quota display](archive/phase-1/milestone-34-photo-capture-place-architecture.md#quota-display)

## AI backends layout

Put **Add Backend** above the table with a bitmap plus icon and a visible label. Follow it with one row per backend. Place the **Backend permissions** and **Throttling** cards below the backend table. Each row contains the following fields and actions.

| Column | Content |
|--------|---------|
| **Type** | A 300-pixel selector for **Codex App Server - Remote**, **Claude Code print mode - Remote**, **Ollama native chat - Local**, or **oMLX Chat Completions - Local**, in that order. Its column header has the same width. The types and their behavior come from the core type table. |
| **Alias** | An editable name of 1 to 32 ASCII letters, digits, underscores (`_`), or hyphens (`-`), unique among backends regardless of letter case. Show an inline message for invalid input. |
| **Profile Home** | For Codex, show an editable folder path, with `~/.codex` as the placeholder, with a bitmap folder button on its right. **Choose Folder…** opens the native macOS folder picker. Choosing a folder fills the field. Canceling preserves its contents. Leave the cell empty for the other types. |
| **Test Backend** | A text button on saved rows. It sends one short prompt to the backend and shows below the row whether it answered or why it failed. |
| **Remove** | A bitmap minus button with the tooltip **Remove Backend**. Include the alias in the button's accessible name when available. |
| **More** | On saved Ollama and oMLX rows, a ⋯ button with the tooltip **More**. Its menu has **Settings…**, which opens that type's own sheet with **Host**, **Port**, and **Allow thinking**, and **Restore Defaults**, **Cancel**, and **Save** buttons. The host must be on this Mac. Use a loopback IP address such as `127.0.0.1` for oMLX. The defaults are port `8186` for Ollama and `8196` for oMLX, with thinking off. An invalid entry shows its message under the field and keeps the sheet open. Leave the cell empty for the other types. [P1-M30 plan](archive/phase-1/milestone-30-ollama-local-settings-overview.md) · [P1-M32 plan](archive/phase-1/milestone-32-ai-connectors-and-settings-polish-overview.md) |

All oMLX rows share one key. The app reads `OMLX_API_KEY` or the private global configuration and keeps the key out of Settings. [Backend configuration](user-guide.md#ai-backends)

Move focus to the new row's **Type** selector after adding it. When the folder picker closes, return focus to **Choose Folder…**. Let the profile path column take the remaining width and keep the full path accessible in the text field. [P1-M12 plan](archive/phase-1/milestone-12-settings-and-ai-backends-overview.md)

The **Throttling** card sets the sleep interval after each Describe or Analyze call. It accepts **Auto** (half the call duration) or whole seconds from 0 to 3,600. The default 0 disables the pause. A change applies to a subsequent run. [AI processing](product-behavior.md#ai-processing)

## AI Task layout

Place **Default call limit** above **Task assignments**. Use a single card containing a full-width table with one row per AI task category. Keep the column order stable, let long labels wrap, and use the settings pane's scroll area. Put the text button **Apply backend to all tasks…** in the card header.

| Column | Content |
|--------|---------|
| **Task** | A read-only task name. Show assignment errors in the same row. |
| **AI Backend** | A selector for saved backend items, labeled by alias and type. Show **Choose backend** for an unassigned task. |
| **Model** | For Codex, Ollama, and oMLX, a selector populated from the models the selected backend lists. If the list is unavailable, keep the saved model and show why. For Claude Code, show the model its profile pins. |
| **Reasoning Effort** | For Codex, a selector with the efforts supported by the selected model. Show a dash when the model has no effort setting or the backend's model is pinned. |

Choosing a different backend clears that row's model and effort selections. Changing a Codex model keeps the selected effort if the new model supports it. Otherwise prompt for an effort when the model offers one. Keep unavailable saved choices visible with a reason and let the owner replace them in the row. Include the task name and column label in each selector's accessible name.

**Apply backend to all tasks…** lets the owner choose a saved backend item and confirm the assignment to all rows. Rows already using that item keep their model and effort selections. Each changed Codex row prompts for its own choices. Show failures or unsupported task capabilities on the affected rows.

The table shows the task catalog in workflow order, including the planned Review and Ask tasks. Dispatch becomes available when the workflow is implemented and qualified. Local photo indexing uses the DINOv2 model configured for Index. Web providers belong in the planned **Web search** category.

| Task | Workflow |
|------|----------|
| Generate photo title and description | Import and Update library, [P1-M14](archive/phase-1/phase-1.md#p1-m14--photo-titles-and-descriptions) |
| Generate video title and description | Takeout Import with an oMLX image model in [P2-M18](phase-2/phase-2.md#p2-m18--video-descriptions-and-evidence). [Update library](phase-2/milestone-26-live-video-descriptions-overview.md) follows after viewer rendition qualification. |
| Build graph triples from descriptions | Analyze, [P1-M15](archive/phase-1/phase-1.md#p1-m15--analyze) |
| Review graph triples | Review, [P2-M24](phase-2/phase-2.md#p2-m24--review) |
| Answer questions about the library | Ask, [P1-M22](archive/phase-1/phase-1.md#p1-m22--ask) |

## Backend permissions layout

Use a single card with one row per Codex or Claude Code backend, in backend table order. Ollama and oMLX rows use the local inference connectors and have no file or command permission controls. Put this explanation below the card heading:

> **Read files** lets the backend read any file your macOS account can open, including files outside the library. **Run commands** lets it run programs as your account, which can change or delete files and use the network.

| Column | Content |
|--------|---------|
| **Backend** | The backend's alias and type. |
| **Read files** | A checkbox, off for a new backend. |
| **Run commands** | A checkbox, off for a new backend. Turning it on also turns on **Read files**. Turning off **Read files** also turns it off. |

Changing a backend's type or profile home turns off both permissions. A task that needs a permission its backend lacks shows the reason in its **Task assignments** row. Include the backend alias in each checkbox's accessible name.

## Keyboard Shortcuts layout

This is the [P2-M23 design](phase-2/phase-2.md#p2-m23--keyboard-shortcuts). The table sits directly below the category heading and uses the available pane width. Keep the header visible while the rows scroll. Use these columns in order.

| Column | Content |
|--------|---------|
| **Action** | The action's canonical display name. |
| **Original** | Read-only list of factory shortcuts, or **None**. |
| **Current** | One active shortcut per line with a bitmap **Remove shortcut** button on its right. The cell grows vertically. An empty cell shows **None**. |
| **Explanation** | A brief description of what the action does. |
| **Add** | One bitmap **Add shortcut** button per action, including actions without shortcuts. |
| **Reset** | One **Reset to Factory Default** button per action, preferably a bitmap icon button. |

See the [UX glossary](ux-terms.md#settings) for component names and [product behavior](product-behavior.md#ai-processing) for what the settings control.
