# P2-M1 — AI Task Settings Polish

Status: Done

Polish **Settings → AI Task** with individual task cards, a wide backend and model tree, and a shortcut for applying one task's backend and model to every task.

[Architecture](milestone-01-ai-task-settings-polish-architecture.md) · [Phase 2](../../phase-2/phase-2.md#p2-m1--ai-task-settings-polish) · [Settings layout](../../ux-settings-information-architecture.md#p2-m1-ai-task-layout)

## Owner decisions

On 2026-12-21, the owner requested two assignment sections in **AI Task**.

- **Task assignments** contains one card per available AI task. Each card has an **AI Backend and Model** tree with three levels (root, saved AI backend, model), a **Reasoning Effort** dropdown and a read-only information field.
- **Copy task assignment** lists every available task in two columns (radio button and task name). A single source task can be selected. The button on the second row applies its backend and model to every task in the section above.

## Scope

- Keep **Default call limit** as a standalone row above the two sections. Retain all five current task categories in workflow order, including Review.
- Use full-width cards with the tree taking most of the card's horizontal space. Use the existing dark Settings styling, system typography, disclosure controls and vertical pane scrolling.
- Provide **Task status** text for the existing reasons, including model discovery, missing assignments, unsupported task capabilities and required permissions.
- Replace the current backend-only bulk dialog with **Apply selected backend and model to all tasks**. Reuse the existing per-task reasoning effort selection and backend/model change rules. The shortcut copies the backend and model only.
- Keep assignments in the existing SQLite preferences store. Continue using the current task readiness checks and model discovery.

## Completion checklist

- [x] At the minimum 1500 × 900 Settings size, each task has a separate card. The three-level tree has ample width for backend aliases and model labels, and all cards and shortcut rows can be reached by scrolling.
- [x] Expanding and collapsing branches preserves the saved assignment. Selecting a model updates the correct backend and model in the corresponding card, including models with identical names on different backends and Claude Code's pinned model.
- [x] Reasoning Effort shows the selected model's supported options and the current value. Task status explains incomplete, loading, unsupported, and unavailable selections. Existing saved selections remain visible when discovery fails.
- [x] The shortcut lists every task with a mutually exclusive radio button and task name. Selecting a radio button alone makes no preference changes. Pressing the button copies the selected task's backend and model to all cards, including tasks that subsequently report unsupported capabilities.
- [x] Copying leaves effort governed by each destination's existing rules. Incomplete source selections cannot be applied. Failed saves preserve all previous assignments, and a successful bulk change survives restart.
- [x] Default call limit and existing backend settings and dispatch behavior continue to work. Record focused domain, preference, controller and Qt Quick tests, required aggregate validation, and a short native Peekaboo walkthrough under the [milestone test scope](../../contribution-guide.md#test-scope-by-milestone).

## Acceptance evidence

- Native Peekaboo walkthrough on 2026-12-21 used the rebuilt app with an isolated SQLite settings directory, two scripted Codex backends with identical model IDs, and a Claude Code backend with its pinned model. At the 1500 × 900 content size, the outline's visible inner width was 803 logical pixels. At 1700 × 900 it was 944. Long model labels, individual card boundaries, the outer scrollbar and all five radio rows remained visible and usable.
- Expanding Research in the photo card left Personal's Luna selected. Selecting Research's Luna moved the selection to that backend and applied its High default effort. Selecting the photo task radio showed Research and its model beside the enabled copy button, while Review and Ask remained unassigned. Applying the copy updated all cards. Video displayed the independent oMLX qualification requirement. A read-only SQLite query confirmed all five assignments used Research and Luna, with call limit 10,000. Relaunching the app restored the selected paths, High effort and video capability message.
- Controller tests cover saved-catalog discovery for unassigned backends, identical model IDs on different backends, stale backend revisions and incomplete sources, destination effort preservation and defaults, pinned models, successful SQLite round trips and restoration on a refused save. The Settings Qt Quick suite covers independent tree expansion, model selection, unavailable saved selections, reasoning effort display, radio selection and copying a pinned model.
- The final `make check` passed, including formatting, Clippy, documentation links, boundary checks and all 15 automated suites (439 passed, 76 skipped). Report: `target/test-runs/run-g2woni4r/report.json`. The final modified Settings QML files passed `qmllint` individually. The all-file lint invocation crashed in `qml/JobText.qml`, which also crashed when linted independently. The remaining 91 files passed individual lint. The initial sandboxed Geoapify clock and media failures passed when validation ran with native macOS access.
- Disposable Neo4j and live provider suites were outside the scope of this Settings change. Keyboard navigation and accessibility tests retain their existing P2-M28 exemptions. [Test scope by milestone](../../contribution-guide.md#test-scope-by-milestone)
