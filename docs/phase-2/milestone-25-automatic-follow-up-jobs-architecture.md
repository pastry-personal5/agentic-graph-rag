# P2-M25 — Automatic Follow-up Jobs Architecture

Status: Planned

Persist follow-up intent with the parent and enroll a single ordinary child from committed results in the parent's final transaction. Reuse the queue, accounting and exact-item task contracts for Analyze and Review.

[Overview](milestone-25-automatic-follow-up-jobs-overview.md) · [Execution plan](milestone-25-automatic-follow-up-jobs-execution-plan.md)

## Contracts and ownership

| Owner | Proposed change |
| --- | --- |
| `agr-domain` | Extend Import, Update and Analyze payloads with a typed optional follow-up and limit. Add an exact-result scope for Analyze and Review and parent provenance for child jobs. Validate allowed parent/child pairs and limits at request acceptance. |
| `agr-library` | Extend `jobs.rs`, `imports.rs`, `updates.rs`, `analysis.rs` and task persistence with result provenance and transactional enrollment. |
| `agr-workflows` | Reuse existing runners and exact-scope work planning. Wake queue scheduling after enrollment and recover pending notifications from durable state. |
| `agr-desktop` | Extend Import, Update and Analyze setup, controller requests, progress and history. Reuse call-limit editors and job routing. |

Freeze the checkbox and limit with the parent request, including the existing unconfirmed-start retry behavior. A disabled option serializes as absent. Old jobs and update sessions without follow-up fields have no follow-up. Resolve the child's task assignment using the normal job profile policy and existing backend permissions. Parent and child counters remain independent. A missing child assignment uses the ordinary wait and resume UI.

## Committed result membership

Use durable task receipts or equivalent per-result provenance from the parent, with canonical media ID and exact committed description or analysis revision. Capture membership as part of successful publication, including results from earlier checkpoints of a resumed run.

| Parent | Child | Membership |
| --- | --- | --- |
| Import | Analyze | Items whose description pair was successfully published by this import. |
| Foreground Update | Analyze | Items whose description pair was successfully published during this update session. |
| Analyze | Review | Items whose analysis was successfully published by this analysis job. |

A newly imported item without a description, unchanged observations without a new Describe result, failed tasks and prior unrelated results do not qualify. An already known item newly described by this parent can qualify. An item committed before Stop and subsequently resumed belongs to the same parent. A Done run with some item-level failures can still enroll its successful results.

Handle canonical merges using the existing task movement and M20 decision rules. Deduplicate canonical results with consistent revision lineage. At enrollment select only still-current eligible results. At the child's first run and each task start, recheck the recorded result revision and eligibility against the current library. Skip removed, superseded or already completed items with an appropriate result reason. Never substitute an unrelated current version or fall back to account-wide waiting items.

## Transactional enrollment

Extend the successful completion paths in `agr-library`. Import and foreground Update already use the shared `jobs::finish` operation in their final transaction, and Analyze has `finish_analysis`. Keep enrollment in the final durable transition for each feature.

1. Verify the parent generation, successful completion preconditions and saved follow-up intent under the writer lock.
2. Resolve the parent's current eligible committed results. When there are none, persist a skipped enrollment outcome.
3. Allocate the child using the existing request identity and queue-order mechanism, with a unique enrollment key derived from the parent ID. Persist the exact scope or a durable reference to its result members without serializing an unbounded ID list into a UI request. Store the parent ID and kind, limit, initial counters and absent follow-up intent.
4. Commit child creation, scope membership, enrollment outcome and parent Done together. If commit fails, both remain retryable. If the reply is lost, re-read the saved outcome and recover the same child identity.

Store an immutable terminal enrollment outcome even if visible history is later removed. Replaying completion cannot create a second job. A stale callback after Stop or Cancel fails the existing generation check. Maintain insertion at the back of the queue relative to other accepted work. Queue notifications are delivery hints and may be repeated. After commit, reload job state via the existing queue/controller path so a foreground Update can launch its enrolled Analyze job when the writer becomes available. On application restart queued children become stopped with the ordinary restart policy. Resume puts a stopped child at the front of the queue.

## User interface

Use the existing [follow-up GUI specification](../ux-gui.md#importing-and-updating-the-library). Place the optional checkbox below Call limit and reveal the follow-up limit and estimate only while enabled. Explain that a separate job receives the results of this run. Where parent output count is unknown, display an unknown estimate. Where known, calculate from estimated eligible items and minimum metered cost of the assigned child task, using the existing call-limit help and bounds.

Show planned follow-up, enrollment outcome and linked job after completion, including the reason for an empty enrollment. Show origin in the child's setup summary and progress, and use the existing View progress command. Automatically created children retain normal controls but omit another follow-up option. Keep the displayed parent provenance when import history is hidden.

## Migration and recovery

Append a compatible graph-schema migration after schema 19, which [P2-M7](milestone-07-shared-concepts-architecture.md#saved-data) takes. Existing records retain the previous behavior because absent options are disabled. Add uniqueness and lookup definitions for enrollment and per-parent result membership as required by the chosen representation. Keep result membership bounded in queries and pages. Extend removal to clear private item-scoped provenance and retain only the non-private enrollment outcome needed for replay. Include a backup/restore case in the P2-M27 handoff with an enrolled but unrun child and a partially settled child.
