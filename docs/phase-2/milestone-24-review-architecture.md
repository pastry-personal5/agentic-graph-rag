# P2-M24 — Review Architecture

Status: Planned

Extend the queued AI workflow with a typed Review task and versioned change history. Publish validated fixes, review state and evidence atomically, and let owner undo decisions use the same write boundary.

[Overview](milestone-24-review-overview.md) · [Execution plan](milestone-24-review-execution-plan.md) · [Review and repair contract](../software-architecture.md#review-and-repair)

## Responsibilities

| Owner | Proposed responsibility |
| --- | --- |
| `agr-domain` | Review scope, ordered item work set, claim verdicts, typed changes, evidence requirements, revision and undo eligibility rules. Add Review to job kind and payload. |
| `agr-library` | Scope queries, task planning, immutable changes and observations, effective slot projection, entity redirects, undo receipts and cleanup in a new Review module. Extend analysis and job persistence. |
| `agr-workflows` | Review runner alongside Analyze, input gathering, validated proposals, accounting and stale-input retry. Register the runner and source readiness in `runner.rs`. |
| `agr-ai`, `agr-media` | Reuse backend qualification, execution, prompt loading and verified image preparation. Extend input shapes only where video-frame qualification requires it. |
| `agr-desktop` | Extend job controller, worker, history and selection routing. Present Review setup, progress and Changes with existing shared components and canonical actions. |

## Work selection and task execution

Resolve account copies and effective capture date using the existing library readers. Exclude historical records with P2-M22's [shared visibility rule](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md#visibility), whatever the filter shows. Unknown capture dates match only when neither date bound is set. Explicit selection uses canonical IDs and deduplicates shared items. Distinguish the total selected from the analyzed and waiting counts. An item is reviewed when its last successful review references the current completed analysis, even if it has no effective claims.

The queue freezes the ordered eligible IDs when the job first runs via the existing task-planning path. Store the analysis ID with each item and use the existing `Task::ReviewTriples` assignment, task lease, profile configuration and call allowance. Recheck membership, description and analysis currency before preparing inputs and before publication. Skip removed or now-unanalyzed items and leave them eligible for a later review. If an input changes during a check, replan that item once against its current eligible state, then report a stale-input Problem if it changes again.

Gather the effective claims and durable slots, current owner decisions, prior undo decisions, description and source versions, bounded nearby photo evidence and saved web evidence. Obtain a suitable retained image or reacquire the verified original when necessary through the existing source ports. For videos obtain the verified frames at the saved offsets. Retain the relevant frame and digest references using P2-M18 evidence. A missing or inadequate image fails that item without publishing. No new web search is dispatched.

Store versioned Review prompts and input metadata under `assets/prompts/`. Require the model to return a verdict for each supplied claim, optional typed additions and merge proposals, reasons and evidence references. Every new image observation has the originating task, input digest and video offset if applicable. Use the existing execution service and accounting for all requests, including retries or per-frame calls. Qualify the exact supported image shape and model. Keep untrusted source text and model output within existing backend permission and evidence boundaries.

## Validation and publication

| Verdict | Proposed write |
| --- | --- |
| Keep | Record successful review coverage of the existing version. |
| Correct | Append a replacement version in the same slot with evidence and a review hold. |
| Remove | Append a review suppression for the slot and retain its prior version in history. |
| Add | Create a durable slot and version with validated typed subject, predicate and object. |
| Uncertain | Record uncertainty and its reason while retaining the finding. Record any effective state change in Changes so it can be undone. |
| Merge | Retire an eligible same-kind entity with a redirect and exact list of moved claim occurrences. |
| Disagreement with owner | Preserve the authoritative slot and retain the competing evidence separately. |

Validate every supplied ID against the bounded input, every typed value against the existing predicate contract and every evidence reference against a current source. Reject contradictory operations in a response. Repair malformed or incomplete verdicts within the existing bounded attempt policy and job allowance. Require a complete validated check to mark an item reviewed. Record invalid output as a Problem when repair fails.

### Person identity

The owner approved Review independently identifying people and confirming identity findings on 2026-12-20. Use discernible identifiers and corroborating distinguishing details from verified visual inputs and saved evidence. Apply at least the existing Analyze requirements for cross-photo identity, including independently supported identity details for each linked item. An image may support a new observation during Review, unlike Analyze's saved-text input. Persist that observation and its source rather than trusting a bare model assertion.

Only confirm an identity when the cited evidence supports it. Retain provisional or generic-person findings when the evidence is insufficient. Reject proposed person-entity merges and honor any owner separation or conflicting authoritative identity. A confirmation or new identity claim is a versioned review change with evidence and undo support. Test common names, visually similar people, contradictory evidence, and unsupported recognition alongside successful corroboration.

### Atomic commit and merge rules

Use the existing library writer, lease and generation fencing. Recheck each target's current claim version, entity revision, input signature, owner decisions and applicable undo locks under the write lock. Commit valid fixes, observations, change history, the reviewed analysis ID, counts, task settlement and retrieval invalidation together. A replay returns the recorded receipt or settled state. An unrelated change in another item does not invalidate a valid response.

Merge only same-kind activities, events, places and things when independent evidence supports identity and owner decisions permit it. Choose a deterministic survivor, prefer an authoritative name, record both entity versions and each moved claim, and count unique affected media even outside the review set. Inspect the fan-out before mutation. Bound the accepted merge size so a single item commit is atomic. If the bound is exceeded, retain a reason for the unresolved proposal. Qualify the bound with representative high-degree fixtures.

Store immutable before/after versions, job and task IDs, reason, evidence, affected canonical IDs and an ordering key for each fix. Index history by job and commit order. Add only the schema definitions required on top of the schema in use after P2-M22 and preserve existing IDs. Use the existing visible revision path to refresh Browse findings, Search, Traverse, themes and answers.

## Review holds and undo

A review hold applies while the verified media revision and generated description revision remain current. A new successful Analyze run replaces unheld AI findings and resets reviewed status, while keeping held fixes and recording competing findings. Changed media or description releases the hold. Owner corrections and undone-change decisions take precedence regardless of the hold.

Undo one change using a command key, expected resulting version and current target state. Recheck eligibility under the writer lock and persist a receipt and an authoritative owner decision against the affected slot or entity pair. Restore a previous value through a new version so provenance remains inspectable. An undo of an addition suppresses that slot. An undo of removal restores the prior effective version. Undo of a merge restores the retired entity and moves back only recorded occurrences that still belong to the merge and have no newer edit. Claims added after the merge stay with the survivor. Keep newer changes and explain why undo is unavailable when the resulting version has been superseded.

For **Undo all changes…**, capture a bounded operation over the job's committed change IDs in reverse commit order. Only offer it in the allowed inactive job states. Recheck state and each change at commit, prevent concurrent resume during the operation, and persist progress and skipped reasons so an interrupted undo can continue safely. Undo consumes no AI calls and uses the shared writer outside the AI queue.

Extend M11 and M20 cleanup to delete item-owned Review changes and private supporting evidence on removal. Retain independently supported shared facts. On a viewer-to-canonical merge, preserve valid review decisions and history according to M20's collision policy and fence obsolete IDs. Reimport after removal begins without the removed item's review history.

## Desktop integration

Follow [Review GUI](../ux-gui.md#reviewing-the-graph) and the existing Analyze pane pattern. Use a view bar for New review and Review history. Browse and Search **Review…** open setup with a snapshot of selected IDs and the explicit Start review action. Route Activity, Jobs and Problems entries to the correct Review progress. Show determinate progress, current item, checked triples, fix counts, owner corrections kept, failed items, call usage and a time estimate once sufficient data exists.

Page Changes by kind and stable commit order, preserve selection and reading position as new items commit, and expose before/after values, reason, evidence links and merge impact count. Show current undo eligibility and explain skipped results. Confirm whole-review undo using **Keep changes** as the safe default. Reuse P2-M23 action registration and M20 evidence links, including **View change** in Traverse. Follow the project-local HIG guidance for undo feedback, sheets and progress indicators.
