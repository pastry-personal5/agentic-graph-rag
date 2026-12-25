# P2-M24 — Review Architecture

Status: Active

Add a queued Review job that checks each analyzed item against its saved imagery and evidence. Every fix is a new claim version in an existing slot, so publication, later analyses and undo use the write paths that owner corrections already use.

[Overview](milestone-24-review-overview.md) · [Execution plan](milestone-24-review-execution-plan.md) · [Review and repair contract](../software-architecture.md#review-and-repair)

## Starting point

This is what the code did before this milestone, and why Review needed each change below.

| Fact | Consequence |
| --- | --- |
| Originals are transient. The library keeps one [512-pixel thumbnail](../../crates/domain/src/media.rs) per item, and an `AGRVideoFrame` holds an offset without pixels. | A queued job has no port that returns an original or a sampled frame. See [Imagery](#imagery). |
| [`Shape::Image`](../../crates/domain/src/ai/task.rs) sends one image per request. | A video needs one request per frame and a rule that combines the verdicts. |
| A [slot](../../crates/domain/src/evidence.rs) is a hash of the predicate, kind, subject and the primary passages cited. Only a date has a fixed slot. | A repeat analysis that quotes another passage gets another slot. |
| [`slots::reconcile`](../../crates/library/src/corrections/slots.rs) maps such findings back to owner slots only. | Without a change, a review fix is bypassed by the next analysis. |
| [Publication](../../crates/library/src/analysis.rs) already keeps `origin: 'review'` claims while their `description` and `source_revision` match the item, and clears `reviewed_analysis_task` and `review_task`. | Review writes those properties and reuses this hold. |
| Events and places always get their own value node per claim. Activities, things and themes share a node only with corroboration. | Redirecting one node to another does not hold when an analysis creates new nodes. |
| The dispatcher, `publish_traced`, `fail_task`, `task_profile` and work planning have branches for `BuildTriples` only. | Review needs its own branch in each. |
| Citation readers accept a fixed list of fields and require the exact saved text. | A review observation is dropped by Ask and shown without context in Traverse until they are extended. |

## Imagery

The [owner chose saved previews](milestone-24-review-overview.md#owner-decisions) on 2026-12-23.

| Item | Image source |
| --- | --- |
| Photo from any source | The retained thumbnail, verified with the existing `verified_thumbnail`. |
| Video described after this milestone | A 512-pixel preview of every sampled frame, saved when Describe samples the video. |
| Video described earlier | Previews restored when the same export is imported again, alongside the existing thumbnail repair. Resample with the recorded recipe and require each frame digest to match. |
| Thumbnail or previews missing | No request. The item fails with a Problem that says how to restore the image, and stays not reviewed. |

- Store frame previews as private content-addressed files with the thumbnail recipe. Write them in `sample_videos`, where the pixels are still available, and keep each digest on the frame task. Publication copies it to the `AGRVideoFrame`, which canonical merge and removal already carry. The next library open deletes previews whose pair never published. Asset repair, orphan cleanup and removal cover them. The repository has no backup manifest to extend: the offline dump holds the digests, and the owner copies the asset folder.
- `Task::ReviewTriples` declares JPEG input, so the thumbnail is sent as saved.
- A small image can show that something is present more reliably than that it is absent. Tell the model the pixel size. Do not accept a removal or correction whose only reason is that small text, a face or a fine detail cannot be seen. Record **uncertain** instead.

## Work selection

Add `Payload::Review` with one of two scopes:

- **Filter:** optional account, not reviewed or all analyzed, optional From and To days, and the time zone used by setup.
- **Selected:** canonical media IDs, deduplicated. Persist them as work rows when the job is added, as Remove does, so a loaded job carries no list. P2-M25 also supplies an expected analysis task with each ID.

An item is eligible when it is visible under P2-M22's [rule](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md#visibility), described, and its `analyzed_description_id` is current. It is reviewed when `reviewed_analysis_task` equals `analysis_task`, including when it has no claims. Date bounds use the day expression that [Browse](../../crates/library/src/browse.rs) uses for its date tree. An item without a day matches only when both bounds are empty.

One count query returns the items chosen, eligible, waiting for analysis, without imagery, and with an unknown date, plus the minimum number of calls. That minimum is one per photo and one per saved frame for a video.

Freeze an `AGRReviewWork` row per item with its position, analysis task, description and media revision on the first run, as `freeze` does for Analyze. Compare the complete scope when a start request is repeated with the same ID.

Recheck eligibility and the frozen revisions before preparing a request and before publication:

| Change since freezing | Result |
| --- | --- |
| Removed, historical or waiting for analysis | Skip. |
| Newer completed analysis, filter or owner selection | Plan the item once more against it. If it changes again, fail with a Problem. |
| Other findings or evidence under the same analysis, such as a merge from another item, an owner edit or a changed neighbor | Plan the item again, at most three times, then fail with a Problem. |
| Newer completed analysis, P2-M25 scope | Skip. The scope names an exact analysis. |

## Checking an item

**Inputs.** Read the effective claims, slots held by the owner, their reasons, the saved title and description, allowed metadata, saved web findings and up to three nearby descriptions, with Analyze's size limits. Exclude historical neighbors. Give every claim, entity and evidence field a request-local handle. A request lists at most 64 findings. Any beyond that stay unchecked, although the item counts as reviewed. Analyze saves at most 24 for an item, so only many owner additions could reach the limit. The input signature covers all of them, the image digest, the prompt and schema versions and the profile.

**Requests.** A photo uses one request. A video uses a parent task with one child per saved frame, using the existing `frame_key`. Each request carries one image and all of the item's claims. Attempts, the call limit, Stop and Resume work as they do for Describe frames. Publish nothing until every frame has a valid reply. Add a `Call::Review` variant and treat an unknown outcome as spent, as the other image calls do.

**Reply.** Require a short description of what the image shows, one answer per supplied claim, and optional additions and merges, each with a reason and evidence. Reject the reply when a claim is missing or repeated, a handle is unknown, or two operations contradict each other. Repair within the existing three attempts per task. After the last one, a verdict whose evidence still fails is left uncertain, an invalid merge is left out, and the others count. Keep the prompt in `assets/prompts/review_claims.yaml`.

### Verdicts

A model answers each claim with one of the verdicts below or, for a video frame, **not shown**. That answer means the frame says nothing about the claim. It is not a contradiction and is never written.

| Verdict | Write | Shown as |
| --- | --- | --- |
| Keep | Review coverage only. | Not a change |
| Correct | A replacement version in the same slot. | **Corrected** |
| Remove | A version in the same slot with `rejected: true`. | **Removed** |
| Add | A new slot and version. | **Added** |
| Merge | Replacement versions that point at the surviving entity. | **Merged** |
| Uncertain | The same value with `provisional: true`. No write when it is already provisional. | **Marked uncertain** |
| Confirm identity | The same value with `provisional: false`. | **Identity confirmed** |
| Disagrees with the owner | A competing finding linked to the owner's claim. | Counted under owner corrections kept |

### Combining video frames

For a claim that cites frame observations, Rust combines the replies in this order:

1. **Keep** when any frame supports the claim, or every frame answers not shown.
2. **Correct** when at least one frame it cites gives a corrected value and all corrected values agree.
3. **Remove** when every frame it cites contradicts it.
4. **Uncertain** otherwise, including when corrected values differ.

A claim that rests only on a date, place metadata or a web finding, such as `captured_on`, is judged against that saved evidence. Keep it unless a reply cites saved evidence against it. The same rule applies to photos. An addition needs one supporting frame. A merge needs one proposal and no frame that contradicts it.

### Evidence rules

- Save what the model saw as an `AGRGeneratedText` of kind `review_observation`, linked to its item with `AGR_TEXT_OF` and to its video frame with `AGR_OBSERVES`. Existing merge and removal statements then move and delete it. Exclude it from the current title and description.
- Extend the existing [validator](../../crates/domain/src/evidence.rs) with a `review_observation` field. A corrected or added value must appear literally in a cited passage, use an allowed predicate and kind, and follow the date, place and event-link rules.
- Correct or remove a place or event only when the reply also cites the photo's title or a nearby description. A capture date changes only on another saved date. Anything less leaves it **uncertain**. A merge quotes the observation, and for a place or event one of those texts too.
- A value that the owner rejected, replaced or undid on an item, or that an earlier review removed there, cannot return as a correction, an addition or the survivor of a merge.
- The observation and the proposal come from the same model, so a matching quote proves consistency and not truth. The image checks in stage 1 measure accuracy.

### Person identity

Follow the [owner decision](milestone-24-review-overview.md#owner-decisions) of 2026-12-20. A request holds one image, so Review compares the person in that image with *saved* evidence for the other photos.

- A named person needs the same name or distinctive identifier and a separate distinguishing detail, independently supported for each linked item. This is Analyze's rule, with the new observation accepted as support for the reviewed item.
- Confirming clears `provisional` only when the observation of this item's image supports both details.
- One quoted sentence of the observation must contain both the name and the detail, apart from each other. Rust checks this, because a name on a shop sign beside someone with the right detail identifies nobody. The prompt asks for text on a person and text on anything else in separate sentences. Rust can't tell whether a sentence that names both is about one person, so the prompt guards that case. [Stage 11 evidence](milestone-24-review-execution-plan.md#stage-11-evidence)
- Similar appearance, a common name or the model's own recognition is not evidence. Keep the finding provisional or use generic people.
- Reject every merge of people, and any identity the owner has separated or corrected.

## Publication

Publish one item in one writer transaction: recheck the lease, the signature and each target version, then write the claim versions, observation, change records, `reviewed_analysis_task`, `review_task`, counts, task receipt and visible revision. A replay returns the receipt.

Each new version has `origin: 'review'`, the job, attempt, model and prompt version, the `description` and `source_revision` of the claim's own item, its citations, and `AGR_SUPERSEDES` to the version it replaces. Write a removal with the prior value node, as an owner rejection does.

**Event locations.** A `took_place_at` claim has an event value as its subject. When an event is corrected or merged, point its location claims on that item at the new value. When it is removed, remove them too. Record all of them in one change so undo restores them together.

### Merges

Merge by replacing claims, without redirecting nodes. For each effective claim that uses the retired value as its object or subject, publish a version in the same slot that uses the surviving value. Each version belongs to the item of the claim it replaces. It carries that item's description and media revision and keeps that claim's citations, so its hold depends on its own item. Do not cite the reviewed item from it, because a change to that item would then retire the merge elsewhere. Keep the evidence for the merge on the change record.

- Accept only two activities, events, places or things of the same kind, with evidence beyond a matching name. Reject people, themes and dates, two values the owner named differently, a pair the owner separated, and a pair whose merge was undone, in either direction.
- Owner claims are never moved. The value with owner claims or an owner-given name survives. Reject the merge when both have them. Otherwise keep the value with more effective claims, then the lower key.
- Count the affected items before writing and store the number for display. Reject a merge above 200 claims and record why. `db-review` commits merges of 151 claims and refuses one of 201.
- A photo analyzed for the first time after a merge can link to the retired value again when it is a shared concept. The next review can merge it. An alias table for new items is out of scope.

### Change records

Store an `AGRReviewChange` for each fix: job, item, kind, a sequence number for the job, the pairs of prior and new claim IDs, the two entity keys and evidence of a merge, the items whose text the change cites, reason, affected item count and undo state. Other values and evidence stay on the claims. Index changes by job and sequence, and by item. Schema 17 added these records, and existing ones needed no backfill.

## Later analyses

Extend `slots::reconcile` and the `AGR_UNRESOLVED_WITH` statement to review claims whose hold is current. Owner claims still win.

| New finding | Result |
| --- | --- |
| Same passage as a corrected or removed claim | Same slot. A different value is stored as competing. |
| Overlapping or shifted passage | Unresolved against the fix, and not effective. |
| Same value as an added claim | Matches the addition, so no duplicate appears. |
| Same value from a passage that does not overlap | A new occurrence, published normally. A later review can remove it. Owner rejections work this way today. |

**New event locations.** Publication links a new `took_place_at` finding to the event value from the same reply, even when that event's slot is held by a fix. Point it at the fix's value when the event was corrected or merged, and store it as not effective when the event was removed. Apply this to review fixes only. Leave the behavior for owner corrections as it is.

**Held locations.** Each analysis gives an event a new value. When a fix holds only the location, link it to the event of the same name in the new analysis. Do the same for a location that undoing a review restored.

The hold ends when the item's description or media revision changes. A fix that cites a neighbor also ends when that neighbor's description changes, because `invalidate` retires every claim that is not the owner's. The item then waits for analysis. Evaluate the hold before reconciling so an expired fix cannot capture a finding.

## Undo

Undo writes an owner claim through the code that applies [owner corrections](../../crates/library/src/corrections.rs). Later analyses and reviews then respect it without another rule.

| Change | Undo writes |
| --- | --- |
| Corrected, Removed, Marked uncertain, Identity confirmed | An owner version with the prior value node and its prior `provisional` value. |
| Added | An owner rejection. |
| Merged | For each moved claim that is still current, an owner version pointing at its original value. Leave `separated` unset, because it would make the same event name compete with itself after each analysis. The undone change record blocks a repeat merge. |

- Undo needs the change's resulting claim to be effective still. Otherwise show why: a newer correction, review or analysis replaced it, or the item was removed. A merge can be partly undone, and reports both numbers. Claims that joined the survivor later stay there.
- Use the command key for the receipt and check the claim ID, not `owner_revision`. Increase `owner_revision` so an open **Correct details** form becomes stale.
- Add an `undo_review` edit kind and label the claim **Restored by you** instead of a value the owner typed.
- **Undo all changes…** is offered for Stopped, Done, Failed and Canceled jobs. Commit newest first in chunks of at most 200 claims on the Browse worker, each with a receipt, as P2-M22 does. Block **Resume** while it runs. After an interruption, the remaining changes are still listed and the owner can run it again.

## Removal and canonical merge

- **Removal.** Delete the item's work, observations, changes and review claims. In a merge that also affected other items, delete only this item's pairs. A change to another item that cites the removed one stays, without its quotes and reason. Exchange history drops every Review call that sent the removed item's text, and a waiting review continues without it. Keep the job's totals. Extend the event cascades in `invalidate` and `purge` from `ai` to include `review`.
- **Canonical merge.** Transfer owner decisions, including undos, with the existing code. Move its unfinished review work to the kept record as the [owner decided for AI tasks](../product-behavior.md#owner-approved-constraints), drop work the kept record already has without a Problem, and fence old leases and frame tasks. Moved work rechecks eligibility, so it is skipped when the kept record is waiting for analysis. Keep undone merge records that protect other items. Drop the retired record's review fixes with its AI claims, because its analysis is not transferred either. The kept record keeps its own fixes and state. Job totals stay, and the dropped changes leave the list.

## Reader changes

| Reader | Change |
| --- | --- |
| `status.rs` | Count effective `ai` and `review` triples. A corrected triple would otherwise leave the total. Apply the same rule to P2-M21's web count. |
| `browse.rs`, `BrowseDetails.qml` | Findings include rejected claims, and only owner claims are labeled. A finding removed by Review would look current. Label it **Removed by review** and link to the change. |
| `graph/evidence.rs` | Include review removals in the rejected decisions, return the change ID for **View change**, and resolve `review_observation` with its frame time. |
| `ask.rs` | Resolve `review_observation` in both the scope test and the citation read. |
| `corrections.rs` | The owner can replace a review removal, as with an owner rejection. |
| Search, Traverse links, Themes, and their concept views from P2-M7 | No change. They read effective claims that are not rejected. |

## Affected modules

| Module | Change |
| --- | --- |
| New `crates/domain/src/review.rs`; `evidence.rs`, `prompts.rs`, `ai/task.rs`, `jobs/mod.rs`, `jobs/tasks.rs` | Scope, reply validation, frame combination, `Kind::Review`, `Call::Review`, progress by kind, and `ENABLED_TASKS`. |
| New `crates/library/src/review.rs` with `review/publish.rs` and `review/changes.rs`, and `previews.rs`; `jobs.rs`, `tasks.rs`, `analysis.rs`, `corrections.rs`, `corrections/slots.rs`, `describe.rs`, `imports.rs`, `removal.rs`, `writable.rs`, `neo4j/schema.rs` | Work rows, publication, changes, undo, holds, frame previews and cleanup. |
| New `crates/workflows/src/review.rs`; `runner.rs`, `describe.rs`, `import/runner.rs` | Runner, image loading and preview backfill. |
| `crates/ai/src/execution.rs`, `backends.rs`; new `assets/prompts/review_claims.yaml` | Request shape and profile snapshot. |
| New `src/job_controller/review.rs`; `job_controller.rs`, `job_worker.rs`, `browse_worker.rs`, `library_update.rs`, `settings_controller.rs`, `build.rs` | Job kind, history, changes, undo and removal of the “workflow is not available yet” notice. |
| New `qml/Review*.qml`; `MainWindow.qml`, `JobText.qml`, `JobCalls.qml`, `JobControls.qml`, `BrowseDetails.qml`, `GraphEvidence.qml`, Search selection actions | Destination, progress, changes and links. |
| `scripts/test_suites.py` | `db-review` and `qml-review`. |

No new crate or dependency is needed.

## Desktop

Follow [Reviewing the graph](../ux-gui.md#reviewing-the-graph) and reuse the Analyze panes.

- **Setup** shows the counts above, the estimated calls, and separate reasons for an empty library, nothing analyzed, everything reviewed and no imagery. **Review…** passes a snapshot of the selected IDs.
- **Changes** pages by job and sequence, newest first, 100 rows at a time. Keep the selected row and scroll position by change ID as rows arrive. Show an undo that is no longer possible as text.
- **Undo all changes…** opens a window-attached sheet with **Keep changes** as the default button, then shows progress and both totals.
- Register `new_review`, `start_review`, `review_items` and `undo_review` from the [action catalog](../ux-actions.md#action-catalog) in P2-M23's registry, along with `undo_review_change` and `view_review_change`.

## Related milestones

- **P2-M7** reads the same effective claims for its concept views. A label that a fix introduces has no concept until the Concepts job places it.
- **P2-M21** supplies saved web findings. An item without any is reviewed with local evidence.
- **P2-M22** supplies the visibility rule and the pattern for chunked commits.
- **P2-M25** enrolls the selected scope with an expected analysis task for each item. That scope is delivered and tested, so P2-M25 can start while this milestone is open.
- **P2-M26** uses the same sampling path, so live videos gain frame previews. A queued job could not fetch those videos again.
- **P2-M27** includes review changes, frame previews and merge fan-out in its corpus and restore comparison. Two lookups read every change record because no index covers them: removing or merging an item, and checking whether a merge was undone. Measure both, and a bulk removal, with a large change history.
