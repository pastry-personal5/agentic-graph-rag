# Development process

Status: Active

Work is organized into numbered phases and milestones.

## Structure and status

- A **phase** is a product increment with a goal and exit criteria. Its status is `Planned`, `Active`, `Done`, or `Closed`. Use `Closed` when the owner moves its outstanding work to the next phase.
- A **milestone** is a small, verifiable step that fits one reviewable change or short series. Numbering restarts per phase. Status: `Planned`, `Active`, `Done`, or `Dropped`.
- IDs use `P<phase>-M<milestone>` (for example, `P1-M2`).
- Keep one active phase and follow its milestones in order unless its plan says otherwise.
- Phase and milestone numbers may change. Update IDs, filenames, and links together. Mark a dropped milestone `Dropped` with a one-line reason.

## Definition of done

A milestone is done when:

1. Its completion checklist is checked with acceptance evidence.
2. The [required validation checks](contribution-guide.md#required-validation) pass. See the [owner-approved exemptions](product-behavior.md#owner-approved-constraints).
3. Affected docs and its phase-doc status are updated in the same change.

A phase is done when every milestone is `Done` or `Dropped` and its exit criteria hold.

When closing a phase with a handoff, record the outstanding exit criteria in the successor phase. Retain the original milestone IDs, handoff statuses, and links to the successor plans in the closed phase record. See the [archive rules](contribution-guide.md#document-lifecycle).

## Plan files

Create the roadmap when planning the first phase and a phase directory when planning each phase.

| File | Purpose |
|---|---|
| `docs/roadmap.md` | All phases with ID, title, status, and phase-doc link; the sole authority for the active phase. |
| `docs/phase-N/phase-N.md` | Phase goal, exit criteria, and brief milestone entries. |
| `docs/phase-N/milestone-NN-<theme>-overview.md` | Milestone goal, in/out scope, and completion checklist. |
| `docs/phase-N/milestone-NN-<theme>-architecture.md` | Affected modules, interfaces, approach, and sequencing. |
| `docs/phase-N/milestone-NN-<theme>-execution-plan.md`, `-research.md` | Optional. Stages with their checks and evidence, or background research. |
| `docs/phase-N/changelog.md` | Reverse-chronological decisions and plan changes not clear from commits. |

`N` is the phase number. `NN` is the zero-padded milestone number matching its ID; `<theme>` is kebab-case. Do not use a generic `phase.md` filename.

Keep phase-doc milestone entries short:

```markdown
# Phase 1: <title>

Status: Active
Goal: <one sentence>

## Exit criteria
- <observable outcome>

## Milestones

### P1-M1: <title>
Status: Done
Goal: <one sentence>
Plan: [overview](milestone-01-<theme>-overview.md), [architecture](milestone-01-<theme>-architecture.md)
Notes: <optional decisions or links>
```

Before implementation, create and link the milestone overview and architecture plan, add a verifiable completion checklist to the overview, and resolve any related [open decision](product-behavior.md#deferred-owner-decisions). Check an item only when its acceptance evidence exists.

Record departures from the architecture plan, milestone changes, and links to owner decisions in `changelog.md`:

```markdown
# Phase 1 changelog

Status: Active

## Entries

- 2026-09-28 — <who> — <what changed and why; optional link>
```

See the [contribution guide](contribution-guide.md#documentation) for documentation conventions and archiving.
