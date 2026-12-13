# P1-M13 — Recoverable AI Tasks and Call Limits

Status: Planned

Extend the shared queue with recoverable AI tasks and a durable per-job call allowance. Verify dispatch, accounting and result publication with deterministic providers and a controllable clock.

## Scope

- Add estimates, limit overrides and usage to Import and Update library job controls. Give Analyze and Review the same contract when they are added.
- Persist task leases and attempt state. Count paid AI dispatches and searches through the shared accounting path. Use deterministic responses to exercise recovery before live model calls are introduced.
- Photo description and graph publication use this machinery in P1-M14 and P1-M15. Separate Ask requests and follow-up jobs are delivered in [P1-M22](phase-1.md#p1-m22--ask) and [P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs), respectively.

## Implementation prerequisites

Use the [architecture plan](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [queue recovery](milestone-07-job-queue-and-import-controls-architecture.md), and [P1-M12 settings](milestone-12-settings-and-ai-backends-overview.md). Exercise the Update library path with deterministic viewer input when live access is unresolved.

## Completion checklist

- [ ] Verify zero, known and unknown estimates, a below-estimate warning, a job-only override, and **Use default**. Changing the Settings default affects only new jobs.
- [ ] Verify that paid attempts consume one unit, free local work and reuse consume zero, and a synthetic search consumes one even when free. Concurrent reservations stay within the allowance. At capacity, finish unmetered work and stop with the limit reason.
- [ ] Exercise stop, cancel, restart, duplicates, proven unsent attempts, and uncertain or late outcomes. Verify settlement is idempotent and obsolete results cannot publish. A resumed job can reuse an eligible late result without paying again.
- [ ] Verify a limit increase on a queued or stopped job, reject a limit below used plus reserved, and keep Resume unavailable when a limit-stopped job has no capacity.
- [ ] Verify the populated-library upgrade and preexisting queue recovery on disposable Neo4j. Exercise keyboard focus and usage display on the target Mac and run the applicable [required validation](../contribution-guide.md#required-validation).
