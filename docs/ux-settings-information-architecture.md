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
| **Import** | **Look up capture places** and **Show original photos in Activity Details**, followed by **Geoapify usage** and the next eligible lookup time. |
| **AI Task** | **Default call limit**, **Task assignments**, and **Copy task assignment**. The limit starts at 10,000 and accepts whole numbers from 1 to 10,000,000. Show an inline error for other input. Each job's setup can override the default. |
| **AI backends** | A table of configured backends, **Backend permissions**, and AI call pacing. |
| **Web search** | A switch for web search during Analyze, the state of Tavily and Wikipedia, a **Test** button, and a **Cache** card. The card shows the size, number and location of saved searches, with **Clear cache…**. [Settings and Analyze](archive/phase-2/milestone-21-web-research-architecture.md#settings-and-analyze) |
| **Keyboard Shortcuts** | The [shortcut table](#keyboard-shortcuts-layout) and its editor. |

## Import settings layout

**Look up capture places** defaults to on. A new Takeout job saves the setting and uses it again on resume. **Show original photos in Activity Details** also defaults to on and applies to an open window at once. Below them, **Geoapify usage** shows the app’s available credits out of 3,000 as a rolling 24-hour estimate and the next eligible lookup time when waiting and known. **View usage in Geoapify** opens MyProjects in the system browser. Use a text status when the retry time is unavailable. [P1-M34 quota display](archive/phase-1/milestone-34-photo-capture-place-architecture.md#quota-display)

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

The **Throttling** card sets the sleep interval after each Describe or Analyze call. It accepts **Auto** (half the call duration) or whole seconds from 0 to 3,600. The default 0 disables the pause. A change applies to a subsequent run. Below it, **Parallel requests** offers 1 to 4 calls at once, with 1 as the default, and says when a change applies. [AI processing](product-behavior.md#ai-processing)

## AI Task layout

Place the standalone **Default call limit** row above the two assignment sections. Show all task categories in workflow order, including Review. Dispatch becomes available when the workflow is implemented and qualified. Local photo indexing uses the DINOv2 model configured for Index. The web search controls belong in the planned **Web search** category.

### Task catalog

| Task | Workflow |
|------|----------|
| Generate photo title and description | Import and Update library, [P1-M14](archive/phase-1/phase-1.md#p1-m14--photo-titles-and-descriptions) |
| Generate video title and description | Takeout Import with an image-capable Codex, Ollama, or oMLX assignment under [P2-M5](phase-2/milestone-05-media-describe-architecture.md#video-request-support). [Update library](phase-2/milestone-26-live-video-descriptions-overview.md) follows after viewer rendition qualification. |
| Build graph triples from descriptions | Analyze, [P1-M15](archive/phase-1/phase-1.md#p1-m15--analyze) |
| Review graph triples | Review, [P2-M24](phase-2/phase-2.md#p2-m24--review) |
| Organize labels | Browse by theme, [P2-M7](phase-2/phase-2.md#p2-m7--shared-concepts) |
| Answer questions about the library | Ask, [P1-M22](archive/phase-1/phase-1.md#p1-m22--ask) |

### P2-M1 AI Task layout

[P2-M1](archive/phase-2/milestone-01-ai-task-settings-polish-overview.md) defines the card layout and copy action.

```text
AI Task
Default call limit  [ 10000 ]

Task assignments
┌─────────────────────────────────────────────────────────────────────────────────┐
│ Generate photo title and description                                            │
│                                                                                 │
│ AI Backend and Model                             Reasoning Effort               │
│ ┌─────────────────────────────────────────────┐  [ Medium                  ▾ ] │
│ │ ▾ AI backends                               │                                 │
│ │   ▾ Personal (Codex App Server - Remote)    │  Task status                    │
│ │     ● gpt-5.4                               │  Supported.                     │
│ │       gpt-5.4-mini                          │                                 │
│ │   ▸ Local (oMLX Chat Completions - Local)   │                                 │
│ │   ▸ Work (Claude Code print mode - Remote) │                                 │
│ └─────────────────────────────────────────────┘                                 │
└─────────────────────────────────────────────────────────────────────────────────┘
[ Generate video title and description card ]
[ Build graph triples from descriptions card ]
[ Review graph triples card ]
[ Organize labels card ]
[ Answer questions about the library card ]

Copy task assignment
[ Apply selected backend and model to all tasks ]
  ○  Generate photo title and description
  ○  Generate video title and description
  ●  Build graph triples from descriptions
  ○  Review graph triples
  ○  Organize labels
  ○  Answer questions about the library
```

The model names, backend aliases and effort in the example are illustrative. The actual tree reflects saved backends and discovered model lists.

**Task assignments.** Use a section heading followed by one full-width card per task. Each card begins with the canonical task name. Give about two-thirds of the inner content width to the tree, targeting at least 760 logical pixels at the minimum Settings window size. Place **Reasoning Effort** and **Task status** in a column on the right. Let long labels and status text wrap and grow vertically. Size tree rows to the available width, and provide vertical scrolling for long catalogs while keeping the Settings pane's outer scrolling available. Keep selection legible on the dark palette.

| Tree level | Content and interaction |
| --- | --- |
| 1 | **AI backends** root. Expanded by default and collapsible. |
| 2 | A saved backend's alias and connector type. Expand to see its models. Selecting the backend row changes the assigned backend under the existing rules. |
| 3 | Model name. Selecting a model chooses its backend and model together. A pinned model is shown as the backend's single model leaf. |

Use standard disclosure indicators, aligned indentation and a visible selected row. Expand the assigned model's ancestor nodes when a card is first shown. Keep expansion state independent for each card. Expose model-list loading or errors and keep saved selections visible when temporarily unavailable. The **Reasoning Effort** dropdown follows the selected model's supported options and shows the selected effort or a dash when it is unavailable. **Task status** uses the current readable task readiness reason.

[P2-M5](phase-2/milestone-05-media-describe-architecture.md#per-task-off-reasoning-effort) adds an **Off** choice at the top of the dropdown for models that support disabling thinking. Selecting Off disables thinking for requests from that task, and a supported positive effort enables thinking for the same task. Other task assignments stay independently selectable. Local assignments with inherited effort continue to follow the backend’s **Allow thinking** default. **Use backend default** restores this behavior after an explicit selection. The dropdown also supports a pinned model with advertised or verified controls and retains an explicit saved choice with a readiness reason if its support disappears. See the plan for provider-specific discovery limits and preference migration.

**Copy task assignment.** Place this section below the last task card. Put **Apply selected backend and model to all tasks** in the second row, directly beneath the heading, followed by a list with a radio button column and a task name column. Use one mutually exclusive radio group for all tasks. The action uses the saved pair from the currently selected source task and updates all cards together. Reasoning effort follows each destination's usual assignment rules. Disable the button until a source with a complete selectable pair is selected. The existing per-task status explains restrictions after copying. The [architecture](archive/phase-2/milestone-01-ai-task-settings-polish-architecture.md#copy-operation) defines atomic persistence and validation.

## Backend permissions layout

Use a single card with one row per Codex or Claude Code backend, in backend table order. Ollama and oMLX rows use the local inference connectors and have no file or command permission controls. Put this explanation below the card heading:

> **Read files** lets the backend read any file your macOS account can open, including files outside the library. **Run commands** lets it run programs as your account, which can change or delete files and use the network.

| Column | Content |
|--------|---------|
| **Backend** | The backend's alias and type. |
| **Read files** | A checkbox, off for a new backend. |
| **Run commands** | A checkbox, off for a new backend. Turning it on also turns on **Read files**. Turning off **Read files** also turns it off. |

Changing a backend's type or profile home turns off both permissions. A task that needs a permission its backend lacks shows the reason in its **Task assignments** card. Include the backend alias in each checkbox's accessible name.

## Keyboard Shortcuts layout

The table sits directly below the category heading and uses the available pane width. Keep the header visible while the rows scroll. Use these columns in order.

| Column | Content |
|--------|---------|
| **Action** | The action's canonical display name. When two actions share a name, such as **Undo**, add the context on a second line. |
| **Original** | Read-only list of factory shortcuts, or **None**. |
| **Current** | One active shortcut per line with a bitmap **Remove shortcut** button on its right. The cell grows vertically. An empty cell shows **None**. |
| **Explanation** | A brief description of what the action does. |
| **Add** | One bitmap **Add shortcut** button per action, including actions without shortcuts. |
| **Reset** | One **Reset to Factory Default** button per action, preferably a bitmap icon button. |

See the [UX glossary](ux-terms.md#settings) for component names and [product behavior](product-behavior.md#ai-processing) for what the settings control.
