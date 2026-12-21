# P1-M13 — Recoverable AI Tasks and Call Limits

Status: Done

Extend the shared queue with recoverable AI tasks and a durable per-job call allowance. Verify dispatch, accounting and late results with a deterministic provider and a controllable clock. No production task makes an AI call until P1-M14.

## Scope

- Add the call limit, its estimate and call usage to Import and Update library setup and job controls. Analyze and Review use the same contract when they are added.
- Persist tasks, attempts and their reservations. Route every metered call through one dispatch path. Use a deterministic provider, enabled only in tests, to exercise recovery before live model calls.
- Give P1-M14 and P1-M15 task leases, attempt settlement and the publication fence they build on. P1-M14 creates tasks during Import and Update library and runs the dispatch loop before a job finishes.

## Out of scope

- Live provider calls and enabling any production task. `ENABLED_TASKS` stays empty until [P1-M14](milestone-14-photo-titles-and-descriptions-overview.md).
- Web search adapters. The providers are a [deferred owner decision](../../product-behavior.md#deferred-owner-decisions). A synthetic search verifies search accounting.
- Ask requests ([P1-M22](phase-1.md#p1-m22--ask)) and follow-up jobs ([P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs)), including the **Follow-up call limit** field.
- Domain publication of titles, descriptions or claims. This milestone provides only the fence that publication checks.

## Owner decisions

Recorded on 2026-12-17 in [AI processing](../../product-behavior.md#ai-processing).

- Only calls to Codex and Claude Code backends are metered. Ollama native chat - Local and oMLX Chat Completions - Local calls consume no units.
- An attempt whose outcome is still unknown when the library reopens counts as used and returns no result. Its task may retry with a new reservation.
- Import and Update library setups show **Call limit** in this milestone. With no enabled task the estimate reads that no calls are needed.

## Implementation prerequisites

Use the [architecture plan](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [queue recovery](milestone-07-job-queue-and-import-controls-architecture.md), the [P1-M12 resolver](milestone-12-settings-and-ai-backends-architecture.md#task-assignments) and the [P1-M11 removal transaction](milestone-11-removal-and-reimport-architecture.md#removal-and-cleanup). Exercise the Update library path with deterministic viewer input when live access is unresolved.

## Completion checklist

- [x] Setup shows the default limit, a zero estimate in production, and known and unknown estimates with the test task. A limit below the estimate warns without blocking. A job-only override and **Use default** work. Changing the Settings default affects only new jobs.
- [x] A Codex or Claude Code attempt consumes one unit. An Ollama native chat - Local or oMLX Chat Completions - Local attempt, local work and reuse consume zero. A synthetic search consumes one even when free. Concurrent reservations stay within the allowance. At capacity the job finishes unmetered work and stops with the call limit reason.
- [x] Stop, cancel, restart, duplicate replies, proven unsent attempts and uncertain or late outcomes settle each attempt exactly once. Obsolete results cannot pass the publication fence. A resumed job reuses an eligible late result without another reservation. Retries stop at three attempts per task and leave a Problem.
- [x] Crash injection before reservation, after marking dispatching, after the reply and after commit recovers to the states in the [recovery table](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md#crash-recovery) when the app reopens the library. An uncertain metered attempt found then counts as used, and an unmetered one settles with no unit. A reconnect in the same process leaves both reserved.
- [x] Dispatch checks the job's frozen profile with a fresh support report, and resolves a category that was waiting at setup again from current Settings. A task that cannot resolve waits with its P1-M12 wait reason, and a job with only waiting tasks stops with that reason.
- [x] Removing an item with a leased or in-flight task invalidates the lease and purges reusable content. A later reply settles its attempt and recreates nothing.
- [x] A limit increase on a queued or stopped job is saved. A limit below used plus reserved is rejected. **Resume** stays unavailable while a limit-stopped job has no capacity.
- [x] Upgrading a populated schema 7 library with queued, stopped and finished jobs on disposable Neo4j keeps each job's kind, source, checkpoint, state and generation, with zero usage and no attempts.
- [x] On the target Mac, **Call limit**, its error and **Use default** are visible in setup and in a stopped job, and call usage is visible in progress. The keyboard focus check is [deferred to P1-M64](../../phase-2/phase-2.md#p2-m28--version-100-acceptance). Run the applicable [required validation](../../contribution-guide.md#required-validation).

## Acceptance evidence

Recorded on 2026-12-17.

- **Live check (item 9).** The app ran from `target/debug` with `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` set to a fresh disposable instance's settings, and initialized an empty library. Peekaboo used background clicks and typing, and a Space key to select a destination. The first attempt was blocked because the macOS session was locked.
  - **Import setup** showed **Call limit** 10000 and "No AI calls are needed. No AI task runs in this job yet." Typing `0` showed "Enter a whole number from 1 to 10,000,000.", **Use default** appeared, and **Start import** stayed disabled. Typing `25` cleared the error. **Use default** restored 10000 and hid itself.
  - **A stopped job.** A synthetic import job stopped at its limit (2 of 2) was seeded through Cypher and loaded by **Recheck**. Jobs listed it with the call limit reason. Its progress view showed the reason, "2 of 2 calls used", **Call limit**, **Use default**, a disabled **Save limit** and a disabled **Resume**. Typing `1` showed "Enter at least 2, the calls already used and reserved." Saving `3` showed "2 of 3 calls used", enabled **Resume** in the view and in Jobs, and Neo4j then held `calls_limit` 3 with the job still stopped.
  - **Update library.** With Google Photos open and not signed in, the **Start slideshow** bar showed the interval, **Call limit** 10000 and the estimate wrapped below it, with **Start slideshow** still in the bar. That field's width is capped at 340 points for this.
  - **Fix found live.** **Save limit** sat a few points above the field row. It is now centered on that row like **Use default**, which was not checked again on screen.
  - The keyboard focus check is deferred to P1-M64. The app and the disposable instance were stopped after the check.
- **Live check of an unconfirmed start.** Recorded later on 2026-12-17 on a fresh disposable instance, with a one-photo synthetic export and the owner's approval for foreground input. Neo4j was frozen with `SIGSTOP` and **Start import** pressed with limit 25. The setup then showed 25 with "The limit can’t change until this start is confirmed.", hid **Use default**, and refused typing. After the request timed out, the library page appeared. Thawing Neo4j and choosing **Retry** brought back the same locked 25. Pressing **Start import** again saved exactly one job with `calls_limit` 25, and its progress showed "0 of 25 calls used".

- **Setup (item 1).** `tst_ImportJobs.qml` `test_setupCallLimitWarnsAndUsesTheDefault` shows the default 10,000, the zero estimate text, a known estimate of 120 that warns without blocking a limit of 25, an unknown estimate, a refused `0`, and **Use default**. `tst_SlideshowBar.qml` checks the same field on Update library's **Start slideshow** bar. The controller test reads `callLimit` 10,000 and `estimate` 0 from setup, refuses `0`, and starts the job with limit 25. `Job::new` saves the limit with the job, so a later Settings change cannot reach it. `the_estimate_is_zero_without_metered_categories_and_unknown_without_items` covers known and unknown estimates with an enabled metered category.
- **Accounting (item 2).** Core tests in `jobs/tasks_tests.rs` use a deterministic provider and a recording clock. `remote_calls_and_searches_consume_units_and_local_calls_do_not` covers Codex, Ollama, oMLX and a free search. `concurrent_reservations_stay_within_the_limit_and_local_work_finishes` holds two metered calls in flight at once on a limit of 3. The job stops with `CallLimit` after its unmetered tasks finish, with 3 used and 3 tasks waiting. Its first run found a real bug: a worker held the work queue's lock for its whole call, so the two workers took turns. The fix releases the lock before each call.
- **Settlement, fence and retries (item 3).** Core tests cover a repeated settlement, a late reply after Stop that is reused without a reservation or a send, and a late reply after Cancel that keeps only its settlement. They also cover an obsolete result that fails the fence when its item changes or is removed. A retry run does one unsent attempt and two failed ones, backs off 1 then 2 seconds on the injected clock, and fails the task with a Problem count. On disposable Neo4j, `disposable_neo4j_runs_the_job_queue` repeats capacity, reuse and Cancel through the adapter.
- **Crash recovery (item 4).** The same Neo4j scenario leaves one task at each crash point and then reopens. It shows 1 used and 2 reserved after a same-process reconnect, and 3 used and 0 reserved after the app reopens. The two uncertain attempts become `used_without_result`, and the committed result is kept. On resume, three calls are sent and the fourth task reuses its kept result. A crash is simulated by not making the next write before reopening, not by ending the process. `an_uncertain_attempt_counts_as_used_on_reopen` covers the unmetered case.
- **Dispatch profile (item 5).** `dispatch_checks_the_frozen_profile_or_resolves_a_waiting_category` and `waiting_tasks_stop_the_job_with_their_reason_and_resolve_at_each_dispatch` cover these rules. Production does not call this path yet: P1-M14 freezes profiles at setup and runs dispatch in its runners.
- **Removal (item 6).** `disposable_neo4j_removes_shared_items` removes an item while one of its attempts is still being sent. The task fails and its reusable content is purged. The late reply settles as used with no result, the fence rejects it, and no task is created again.
- **Limit edits (item 7).** Core and Neo4j tests refuse a limit below used plus reserved, refuse **Resume** at the limit, save a higher limit, and then resume. `test_aStoppedJobAtItsLimitTakesAHigherLimit` shows "2 of 2 calls used", the reason, a disabled **Resume**, and the refused value. It then sends `setLimit limited 0 3`.
- **Upgrade (item 8).** `disposable_neo4j_upgrades_a_previous_library` with `AGR_FIXTURE_FROM=7-populated` upgrades queued, stopped import, stopped update and finished jobs. Every node property is unchanged, each job keeps its state, generation and checkpoint with `Calls::default()`, and no task or attempt exists. The fixture builder now gives a schema 7 library its `suppression_revision`, which real version 7 libraries have.
- **Setup reads.** Job setup reads the default limit from the preferences Settings last loaded or saved, so it opens no SQLite file on the GUI thread.
- **Neo4j runs.** On fresh instances: the job queue, removal, both schema 7 and schema 6 upgrades, planned initialization, and imports all passed. The other fixture tests are not affected by this milestone.
