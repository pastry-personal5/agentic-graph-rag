# AGENTS.md

Contributor and coding-agent instructions. `CLAUDE.md` imports this file. Start at the [documentation index](docs/README.md) and read the sections relevant to your task.

## Agent workflow

- Work on a clear task in the current milestone. Use the [roadmap](docs/roadmap.md) to find its plans and read the relevant design first.
- Follow the [development process](docs/development-process.md) and [required validation](docs/contribution-guide.md#required-validation). Leave checks without evidence unchecked and report blockers.
- Follow the [owner-approved constraints](docs/product-behavior.md#owner-approved-constraints) and resolve relevant [deferred decisions](docs/product-behavior.md#deferred-owner-decisions) with the owner before proceeding.
- Follow the [commit message rules](docs/contribution-guide.md#commit-messages). Describe what changed, and keep phase and milestone numbers out of the scope and title.

## Required Skill Usage

Read the project-local `SKILL.md` files for the task before starting. The [skill lockfile](skills-lock.json) records the installed upstream revisions. For Apple design, use the [repository copy](.agents/skills/apple-design/SKILL.md) and its bundled [HIG references](.agents/skills/apple-design/references/hig-lookup.md) as the project reference. An agent may also list the upstream plugin entry as `apple-design:apple-design`.

| Task | Required skills |
| --- | --- |
| New UI/UX or a redesign | [`qt-ui-design`](.agents/skills/qt-ui-design/SKILL.md) and [`apple-design`](.agents/skills/apple-design/SKILL.md) for macOS conventions and accessibility |
| Styling an existing screen against the project prototype | [`qt-ui-design`](.agents/skills/qt-ui-design/SKILL.md) and the [archived prototype](docs/archive/prototypes/README.md). Consult [`apple-design`](.agents/skills/apple-design/SKILL.md) when the change affects macOS conventions or accessibility. |
| QML implementation | [`qt-qml`](.agents/skills/qt-qml/SKILL.md) |
| QML code review | [`qt-qml-review`](.agents/skills/qt-qml-review/SKILL.md) |
| Rendering and animation optimization | [`qt-qml-profiler`](.agents/skills/qt-qml-profiler/SKILL.md) |
| Writing or updating Qt Quick tests | [`qt-qml-test`](.agents/skills/qt-qml-test/SKILL.md) |
| Visual verification on macOS | [`peekaboo`](.agents/skills/peekaboo/SKILL.md) |

Run existing Qt Quick tests using the [project validation commands](docs/contribution-guide.md#qt-quick-validation). Use [`qt-qml-test-run`](.agents/skills/qt-qml-test-run/SKILL.md) for runner troubleshooting or test reports. The project uses Cargo and CXX-Qt with direct `qmltestrunner` execution.

## UI testing and visual verification with Peekaboo

After changing QML layouts, bindings, or UI state, follow the [GUI verification workflow](docs/contribution-guide.md#gui-verification-with-peekaboo):

- Run `make test-focused SUITES=native` first and look at its screenshots.
- For anything the suites don't cover, use the helper in `scripts/test_native.py` and follow the [rules for manual checks](docs/contribution-guide.md#checks-the-suites-dont-cover). Don't write new launch, wait or retry commands.
- If a check needs the real mouse or keyboard, ask the owner right away with one short yes or no question that covers all such checks. Don't use `--foreground` without a yes, and don't skip the check without asking.
- Report `blocked` and `failed` results as they are. Don't rerun a failure until it passes.

## Documentation

Follow the [documentation conventions](docs/contribution-guide.md#documentation).

Edit files under `docs/archive/` only when a necessary correction cannot be made in active documentation. Exclude archived documents from broken-link checks. [Document lifecycle](docs/contribution-guide.md#document-lifecycle)

## Working efficiently

Use `make test-list` to find suite IDs and their prerequisites. Start with `make test-quick`, use `make test-focused SUITES=...` for the changed module, or `make test-changed` for path-based selection. Set `EXCLUDE=...` to omit unrelated suites explicitly. Successful runs print compact counts and save a private detailed report and logs under `target/test-runs/`. Read only the failing suite's log when needed. Run `make check` and the applicable integration/live suites for completion, and record partial or blocked coverage under the [validation rules](docs/contribution-guide.md#required-validation).

Use `rg` or `git grep`. Skip build output, lockfiles, the license text, and archived docs unless needed. Read only the dependency source you need. Keep edits targeted, inspect the diff stat first, and summarize results without raw logs.
