# P1-M13 — Recoverable AI Tasks and Call Limits Architecture

Status: In progress

Add tasks, leases and durable call accounting to the shared queue. Keep attempt settlement independent of result publication, so a provider can reply after its job has stopped. Owner decisions are in the [overview](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md#owner-decisions).

## Task and attempt state

- Extend the [core queue](../../crates/agentic-graph-rag-core/src/jobs/mod.rs) with a typed task per item and AI task category, the job's saved limit and its used and reserved counts. A task is `ready`, `leased`, `waiting` with a P1-M12 `WaitReason` or the call limit, `done` or `failed`. Its key is `job|item|category`. Add `Reason::CallLimit` and `Reason::Wait(WaitReason)` for a stopped job, stored as `call_limit` and `wait:<code>` so they cannot collide with source or update codes. Persist queue, task and attempt changes through the [Neo4j job adapter](../../src/local_library/jobs.rs).
- A lease records the job generation and the task's expected input revision, the item's content digest. It has no wall-clock expiry: the generation advances whenever the job leaves `running`, which fences every older lease. One app process runs the queue, so no other worker can hold a lease.
- An attempt is `dispatching`, `settled` or `released`. A metered `dispatching` attempt holds the reservation. A settled attempt is `used` or `used_without_result`, and a used one may hold a validated result. Each attempt has a unique ID, `<task key>#<number>`, and belongs to one task and job. Settlement is keyed by the attempt ID, so a second settlement returns the first.
- Add a `metered` flag to `KindSpec` in the [AI core](../../crates/agentic-graph-rag-core/src/ai.rs): true for Codex and Claude Code, false for Ollama native chat - Local and oMLX Chat Completions - Local. An unmetered attempt still records an attempt, with no reservation. A search attempt is always metered.
- Under the library write lock, lease ready work to the running generation and, for a metered call, reserve one unit only if used plus reserved is below the limit. Commit the reservation and the `dispatching` attempt together before the request is sent. Disable transport retries that bypass accounting. Release a proven unsent attempt. Settle a confirmed submission once. A call blocks its worker, so an uncertain submission stays reserved while the call can still return. A call that ends without a known outcome settles as `used_without_result`. Recover receipts before retrying a storage write.
- Every model call and search goes through one `attempt` path: reserve, send, then release or settle. Retry a provider call only when the previous outcome permits it, with a new attempt and reservation. Stop at three attempts per task, charged or not, so an unmetered backend cannot retry forever. Back off on the injected clock between attempts, then fail the item and show it in Problems.
- Check the profile frozen at setup with a fresh support report at each dispatch, so later Settings edits do not change a job. A category that was waiting at setup resolves again from current Settings with [`resolve`](../../crates/agentic-graph-rag-core/src/ai.rs), and the job freezes the result. A failed check leaves the task waiting with its reason. A provider worker pool runs a small fixed number of requests at once, two in the tests, so that concurrent reservations are exercised.

## Stop, cancel, removal and reopen

- Stop and cancel advance the generation. A late reply settles its original attempt in any job state. After Stop, keep a valid result with its attempt. A resumed task can reuse it after a new lease and a check of current input revisions, with no reservation. After Cancel, discard the result content and keep only the settlement.
- At capacity, finish ready unmetered tasks, then stop with `Reason::CallLimit` if metered tasks still wait. When only waiting tasks remain, stop with their wait reason.
- When a task refers to an item, include it in the [P1-M11 transaction](milestone-11-removal-and-reimport-architecture.md#removal-and-cleanup). Removal fails the task, fences its lease and purges any held result. A later reply settles the attempt without recreating evidence.
- Expose the publication fence that P1-M14 and P1-M15 call under the write lock: the lease generation is current, the job is not canceled, the item exists and the input revisions match. A failed check rejects the result as stale and leaves its settlement unchanged.

### Crash recovery

Recovery runs when the app first opens the library, before **Resume** is offered or any task is leased. A reconnect in the same process leaves `dispatching` attempts reserved, because their calls can still return. An unmetered `dispatching` attempt settles as `used_without_result` with no unit.

| Crash point | State after reopen |
|---|---|
| Before the reservation commits | The task is ready. Nothing is counted. |
| After `dispatching`, before reply | Settle as `used_without_result` if metered. The task may retry under the retry bound. |
| After the reply, before the result commit | Same as above. The reply was not durable. |
| After the result commit | The attempt is settled and the result is kept for reuse or publication. |

## Schema version 8

Add task and attempt nodes, a unique constraint on the attempt ID and on the task key, and indexes for a job's tasks by state and a task's attempts. Run it through the [backed-up upgrade flow](../software-architecture.md#writes-and-recovery). Existing jobs get no tasks or attempts and zero counts, and keep their kind, source binding, checkpoint, state and generation. A job with no saved limit takes the saved default from preferences, or `DEFAULT_CALL_LIMIT` when the [preferences store](milestone-31-sqlite-preferences-architecture.md) is unreadable or newer, before its first metered task, and persists it.

## Setup and controls

1. Compute the estimate in the core from the eligible item count and the minimum metered calls per item for the job's enabled categories. With no enabled metered category the estimate is zero. Report missing inputs as an unknown estimate. Setup reserves and dispatches nothing. Create the job and its limit in one transaction. [P1-M14](milestone-14-photo-titles-and-descriptions-architecture.md#existing-contracts) adds the frozen profile of each enabled category to that transaction.
2. Extend the [job controller](../../src/job_controller.rs) and [job controls](../../qml/JobControls.qml) with the estimate, the limit field, **Use default**, call usage and wait reasons. Validate a limit with the P1-M12 `call_limit` parser. Check limit edits and **Resume** against used plus reserved under the write lock, so settlements that arrive during an edit count. Keep calculations and eligibility in the core. [Job controls](../ux-gui.md#job-controls)
3. Add a deterministic provider. Tests pass their own enabled list to `resolve` and the estimate instead of a test-only task, so Settings gains no row and `ENABLED_TASKS` stays empty. Drive retries, ambiguous submissions, late replies and concurrent reservations with it and the injected clock. Reopen a disposable library to verify persisted state. Qualify a real connector's billing semantics before P1-M14 uses it for metered work.

## Sequencing

1. Core types, transitions and the estimate, with unit tests.
2. Schema version 8, the adapter, and recovery, verified with crash injection and a populated upgrade.
3. Dispatch, settlement and the publication fence with the deterministic provider.
4. Removal integration.
5. Controller and QML controls, Qt Quick tests, then the target Mac check.
