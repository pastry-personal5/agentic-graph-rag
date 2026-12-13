# P1-M13 — Recoverable AI Tasks and Call Limits Architecture

Status: Planned

Add bounded task leasing and durable call accounting to the shared queue. Keep attempt settlement independent of result publication so a provider can return after a job has stopped.

## Task and attempt state

- Extend the [core queue](../../crates/agentic-graph-rag-core/src/jobs/mod.rs) with typed tasks, wait reasons, leases with expected input revisions, and a saved limit per job. Persist queue, task and attempt changes through the [Neo4j job adapter](../../src/local_library/jobs.rs). Add durable identities and bounded lookups through the [backed-up upgrade flow](../software-architecture.md#writes-and-recovery). Migrate existing jobs with no attempts and zero usage, preserving the job kind, source binding, checkpoint, state and generation. Resolve a missing limit from saved preferences before the job can first create metered work, then persist it.
- Under the library write lock, lease work to the running generation and reserve allowance against a unique attempt ID. Persist the dispatching state before issuing a request outside the transaction. Disable automatic transport retries that would bypass accounting. Release a proven unsent attempt, settle a confirmed submission once, and keep an uncertain submission reserved across restarts. Recover receipts before retrying a storage write. Retry a provider call only when its previous outcome permits it, with a new reservation for a new charged attempt. [Per-job accounting](../software-architecture.md#per-job-accounting)
- Stop and cancel invalidate publication leases. Late replies can settle the original attempt regardless of queue state. On Stop, a valid late result may be reused after checking the new lease and current revisions. On Cancel, discard result content and retain only the information required to settle. At capacity finish ready unmetered work, then stop if metered work is still held. Reconcile durable attempts when reopening the library before allowing resume. [Dispatch and publication](../software-architecture.md#dispatch-and-publication-are-separate-operations)
- When a task refers to an item, make it removable through the [P1-M11 transaction](milestone-11-removal-and-reimport-architecture.md#removal-and-cleanup). Removal invalidates its lease and purges any reusable content. A reply arriving afterward can settle the call without recreating the task's evidence.

## Setup and verification

1. Return the minimum estimate from the eligible item count and expected metered calls. Report unavailable inputs as an unknown estimate and do no dispatch or reservation during setup. Copy the default or override into the new job atomically. Limit edits and Resume use current used and reserved counts, including settlements that arrive while editing.
2. Extend the existing [job controller](../../src/job_controller.rs) and [job controls](../../qml/JobControls.qml) to deliver estimates, allowance and wait reasons. Keep calculations and eligibility in the core. Use the existing setup and job history for Import and Update library, with the same contract for later screens. [Job controls](../ux-gui.md#job-controls)
3. Verify crash windows before reservation, before and after marking dispatching, after reply and after commit. Use a deterministic provider and a controllable clock for retries, ambiguous submissions and concurrent reservations. Reopen a disposable library to verify persisted behavior. Qualify real connector billing semantics before using that connector for metered work.
