# P1-M13 — Recoverable AI Tasks and Call Limits

Status: In progress

Extend the shared queue with recoverable AI tasks and a durable per-job call allowance. Verify dispatch, accounting and late results with a deterministic provider and a controllable clock. No production task makes an AI call until P1-M14.

## Scope

- Add the call limit, its estimate and call usage to Import and Update library setup and job controls. Analyze and Review use the same contract when they are added.
- Persist tasks, attempts and their reservations. Route every metered call through one dispatch path. Use a deterministic provider, enabled only in tests, to exercise recovery before live model calls.
- Give P1-M14 and P1-M15 task leases, attempt settlement and the publication fence they build on. P1-M14 creates tasks during Import and Update library and runs the dispatch loop before a job finishes.

## Out of scope

- Live provider calls and enabling any production task. `ENABLED_TASKS` stays empty until [P1-M14](milestone-14-photo-titles-and-descriptions-overview.md).
- Web search adapters. The providers are a [deferred owner decision](../product-behavior.md#deferred-owner-decisions). A synthetic search verifies search accounting.
- Ask requests ([P1-M22](phase-1.md#p1-m22--ask)) and follow-up jobs ([P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs)), including the **Follow-up call limit** field.
- Domain publication of titles, descriptions or claims. This milestone provides only the fence that publication checks.

## Owner decisions

Recorded on 2026-12-17 in [AI processing](../product-behavior.md#ai-processing).

- Only calls to Codex and Claude Code backends are metered. Ollama native chat - Local and oMLX Chat Completions - Local calls consume no units.
- An attempt whose outcome is still unknown when the library reopens counts as used and returns no result. Its task may retry with a new reservation.
- Import and Update library setups show **Call limit** in this milestone. With no enabled task the estimate reads that no calls are needed.

## Implementation prerequisites

Use the [architecture plan](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [queue recovery](milestone-07-job-queue-and-import-controls-architecture.md), the [P1-M12 resolver](milestone-12-settings-and-ai-backends-architecture.md#task-assignments) and the [P1-M11 removal transaction](milestone-11-removal-and-reimport-architecture.md#removal-and-cleanup). Exercise the Update library path with deterministic viewer input when live access is unresolved.

## Completion checklist

- [ ] Setup shows the default limit, a zero estimate in production, and known and unknown estimates with the test task. A limit below the estimate warns without blocking. A job-only override and **Use default** work. Changing the Settings default affects only new jobs.
- [ ] A Codex or Claude Code attempt consumes one unit. An Ollama native chat - Local or oMLX Chat Completions - Local attempt, local work and reuse consume zero. A synthetic search consumes one even when free. Concurrent reservations stay within the allowance. At capacity the job finishes unmetered work and stops with the call limit reason.
- [ ] Stop, cancel, restart, duplicate replies, proven unsent attempts and uncertain or late outcomes settle each attempt exactly once. Obsolete results cannot pass the publication fence. A resumed job reuses an eligible late result without another reservation. Retries stop at three attempts per task and leave a Problem.
- [ ] Crash injection before reservation, after marking dispatching, after the reply and after commit recovers to the states in the [recovery table](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md#crash-recovery) when the app reopens the library. An uncertain metered attempt found then counts as used, and an unmetered one settles with no unit. A reconnect in the same process leaves both reserved.
- [ ] Dispatch checks the job's frozen profile with a fresh support report, and resolves a category that was waiting at setup again from current Settings. A task that cannot resolve waits with its P1-M12 wait reason, and a job with only waiting tasks stops with that reason.
- [ ] Removing an item with a leased or in-flight task invalidates the lease and purges reusable content. A later reply settles its attempt and recreates nothing.
- [ ] A limit increase on a queued or stopped job is saved. A limit below used plus reserved is rejected. **Resume** stays unavailable while a limit-stopped job has no capacity.
- [ ] Upgrading a populated schema 7 library with queued, stopped and finished jobs on disposable Neo4j keeps each job's kind, source, checkpoint, state and generation, with zero usage and no attempts.
- [ ] On the target Mac, **Call limit**, its error and **Use default** are visible in setup and in a stopped job, and call usage is visible in progress. The keyboard focus check is [deferred to P1-M64](phase-1.md#p1-m64--version-100-acceptance). Run the applicable [required validation](../contribution-guide.md#required-validation).
