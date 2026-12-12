# AGENTS.md

Contributor and coding-agent instructions. `CLAUDE.md` imports this file. Start at the [documentation index](docs/README.md) and read the sections relevant to your task.

## Agent workflow

- Work on a clear task in the current milestone. Use the [roadmap](docs/roadmap.md) to find its plans and read the relevant design first.
- Follow the [development process](docs/development-process.md) and [required validation](docs/contribution-guide.md#required-validation). Leave checks without evidence unchecked and report blockers.
- Follow the [owner-approved constraints](docs/product-behavior.md#owner-approved-constraints) and resolve relevant [deferred decisions](docs/product-behavior.md#deferred-owner-decisions) with the owner before proceeding.

## Required Skill Usage

Read the relevant `SKILL.md` files before performing any of the following tasks, and use the listed skills. The [skill lockfile](skills-lock.json) records the upstream revisions. Vendored skills retain their upstream licenses.

| Task | Required skills |
| --- | --- |
| UI/UX design and redesign | [`qt-ui-design`](.agents/skills/qt-ui-design/SKILL.md) and [`apple-design`](.agents/skills/apple-design/SKILL.md) |
| QML implementation | [`qt-qml`](.agents/skills/qt-qml/SKILL.md) |
| QML code review | [`qt-qml-review`](.agents/skills/qt-qml-review/SKILL.md) |
| Rendering and animation optimization | [`qt-qml-profiler`](.agents/skills/qt-qml-profiler/SKILL.md) |
| UI testing | [`qt-qml-test`](.agents/skills/qt-qml-test/SKILL.md) and [`qt-qml-test-run`](.agents/skills/qt-qml-test-run/SKILL.md) |
| Visual verification on macOS | [`peekaboo`](.agents/skills/peekaboo/SKILL.md) |

## UI testing and visual verification with Peekaboo

After changing QML layouts, bindings, or UI state, follow the [GUI verification workflow](docs/contribution-guide.md#gui-verification-with-peekaboo).

## Documentation

Follow the [documentation conventions](docs/contribution-guide.md#documentation).

## Working efficiently

Use `rg` or `git grep`. Skip build output, lockfiles, the license text, and archived docs unless needed. Read only the dependency source you need. Keep edits targeted, inspect the diff stat first, and summarize results without raw logs.
