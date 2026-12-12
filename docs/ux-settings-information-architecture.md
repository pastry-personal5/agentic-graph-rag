# Settings information architecture

Status: Active

The Settings window has a category sidebar on the left and a settings pane on the right. The [GUI specification](ux-gui.md#settings) defines category navigation, bitmap icons, and when to use cards.

## Settings window layout

```text
Settings window
├── Settings sidebar (left)
│   ├── General
│   ├── AI backends
│   ├── Web search
│   └── Keyboard Shortcuts
└── Settings pane (right)
    ├── Selected category heading
    └── Category content (settings controls or the keyboard shortcuts table)
```

The sidebar stays visible as the owner switches categories. The settings pane shows one category at a time and scrolls when its contents exceed the available height.

| Category | Controls in the settings pane |
|----------|------------------------------|
| **General** | **Call limit**, the default allowance for new jobs. Each job's setup can change it for that job. |
| **AI backends** | A backend selector for each AI task, the action to apply one backend to all four tasks, and backend permission controls. |
| **Web search** | Independent provider controls for text and visual web searches. |
| **Keyboard Shortcuts** | A table for viewing, editing, and resetting shortcuts, with one row per [app action](ux-actions.md#action-catalog). |

## Keyboard Shortcuts layout

The keyboard shortcuts table sits directly below the category heading and uses the available pane width. Keep the header visible while the rows scroll. Use these columns in order.

| Column | Content |
|--------|---------|
| **Action** | The action's canonical display name. |
| **Original** | Read-only list of factory shortcuts, or **None**. |
| **Current** | One active shortcut per line with a bitmap **Remove shortcut** button on its right. The cell grows vertically. An empty cell shows **None**. |
| **Explanation** | A brief description of what the action does. |
| **Add** | One bitmap **Add shortcut** button per action, including actions without shortcuts. |
| **Reset** | One **Reset to Factory Default** button per action, preferably a bitmap icon button. |

See the [UX glossary](ux-terms.md#settings) for component names and [product behavior](product-behavior.md#ai-processing) for what the settings control.
