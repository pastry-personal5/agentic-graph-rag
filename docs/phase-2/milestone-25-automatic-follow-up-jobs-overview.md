# P2-M25 — Automatic Follow-up Jobs

Status: Planned

Offer a separately metered Analyze job after Import or Update and a Review job after Analyze. The owner opts in during setup, and a successfully completed run creates at most one follow-up for its own eligible results.

[Architecture](milestone-25-automatic-follow-up-jobs-architecture.md) · [Execution plan](milestone-25-automatic-follow-up-jobs-execution-plan.md) · [Phase 2](phase-2.md#p2-m25--automatic-follow-up-jobs)

Continued from [P1-M26](../archive/phase-1/phase-1.md#p1-m26--automatic-follow-up-jobs).

## Scope

- Add **Analyze new items when done** to Import and Update and **Review when done** to Analyze, all off by default.
- Show a separate **Follow-up call limit**, initialized from Settings, with estimate and warning using the existing call-limit conventions.
- Enroll only canonical items successfully described or analyzed by the parent run. Deduplicate shared account copies and check current eligibility before dispatch.
- Create the child at the end of the normal queue atomically with successful parent completion. A stopped, canceled or failed parent cannot enroll a child. A stopped parent can resume and finish.
- Keep parent and child progress linked, with independent history, accounting, profiles, and ordinary job controls. An automatically created child has no additional follow-up.
- Build on M13 accounting, the M37 workflow boundaries and P2-M24 exact-item Review scope.

## Completion checklist

- [ ] All three setups show optional follow-up controls, the separate limit, and correct estimates or unknown-estimate explanations.
- [ ] A successful parent creates one child with precisely the committed eligible item IDs and provenance. Empty work creates no child.
- [ ] Parent completion and child enrollment are recoverable across interruption and lost replies, including foreground Update and initial start retries.
- [ ] Stopped, failed and canceled runs create no child, and a resumed parent that reaches Done creates at most one.
- [ ] Automatically created Analyze and Review jobs use independent budgets, normal queue order, frozen eligible sets and recoverable work. Automatic chaining stops after one child.
- [ ] Removal, canonical merge, new analysis or description revisions and history visibility changes do not silently expand the child scope or resurrect removed media.
- [ ] Quit and restart preserve the existing explicit-resume rule.
- [ ] Parent and child progress/history explain the relationship and any skipped work. Record applicable automated, disposable and short native checks.
