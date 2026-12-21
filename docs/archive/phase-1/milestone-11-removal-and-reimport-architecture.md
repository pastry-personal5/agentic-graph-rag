# P1-M11 — Removal and Reimport Architecture

Status: Planned

Remove one shared media record and every account copy in a single graph transaction. Suppress known aliases across imports and updates, then reclaim private files once the removal is known to have committed.

[Execution plan](milestone-11-removal-and-reimport-execution-plan.md)

## Removal and cleanup

1. Open a window-attached confirmation sheet for the single item shown in Browse. Bind the sheet internally to the current library ID, media ID and library revision. Identify the item by thumbnail and capture time or media kind and list the affected accounts. Explain that removal clears local information for all listed accounts, leaves their Google Photos items available and does not reach older backups. Use **Cancel** as the safe default. Reconfirm if the bound target or revision changed. Prevent duplicate submission while the command is pending.
2. Under the library write lock, check the command receipt first and then validate the target and revision. Create one removal group for the media and a unique set of account-scoped aliases for all committed copies. Include Takeout keys, viewer occurrence keys and viewer keys directly derivable from qualified Takeout IDs. Remove the media, copies, source mappings, observations, private issues and thumbnail references. Preserve other items, shared assets and aggregate job history. Record the removal result and bump the visible revision in the same transaction.
3. Remove every active, pending and retired edge incident to a removed viewer occurrence. Recompute positions on surviving endpoints and invalidate pending evidence that could fill the newly vacated incoming or outgoing slots without a fresh observation. Leave the surviving segments separate. A future step can establish adjacency only from its own consecutive observations or a still-current pending edge. Remove the deleted occurrences from any pending reconsideration work.
4. Clear item-linked issues and local occurrence references from job and session checkpoints and receipts. Job history keeps replay keys, cursor values and aggregate counts. A resumable update keeps its private remote start or checkpoint anchor. Reports derived from current bindings must drop the item on refresh. Audit other persisted item references as part of the transaction and retain only what the existing replay or resume contracts require.
5. After commit, invalidate Browse pages, selections, details, previews, Problems and open Duplicates or likely-copy reports. Drop in-flight responses scoped to the removed ID. Restore focus to a surviving nearby row or a timeline control. A repeated occurrence of that media cannot remain selected.

### Asset cleanup and recovery

Hold the filesystem lock across the graph reference check, commit or receipt settlement, and any unlink. This keeps another writer from adding a reference between the check and deletion. Resolve uncertain commits by command receipt before deleting files. Keep file paths and digests out of removal groups and markers. A failed unlink after commit leaves an orphan for the existing reopen recovery to reclaim. Use `Writable::recover` to sweep orphaned thumbnails and staging after interruption. Verify the target ID, source binding and suppression state under the writer lock before a repair attaches output. Invalidate cached previews and discard late repair or preview results for retired IDs. [Local write and recovery contract](../../software-architecture.md#writes-and-recovery)

## Suppression and Allow reimport

A Takeout alias is its existing source key. A viewer alias is its account-scoped [viewer source key](milestone-10-update-library-architecture.md#media-account-copies-and-viewer-occurrences). A qualified Takeout viewer ID can derive the same viewer alias. At removal, derive that alias only when the account's committed mappings for the ID agree on the target media. An existing marker stays with its original group when viewer bindings conflict. If a later Takeout job reimports a photo and the owner removes it again, its eligible markers move to the later group under [P1-M36](milestone-36-gui-and-import-pipeline-polish-architecture.md#reimport-previously-removed-photos). If bindings conflict, record the removed item's own keys and preserve the surviving bindings. Keep digests and approximate metadata matches out of marker lookup. Explain in **Removed items** that an observation with neither a known key nor a derivable alias can escape suppression.

| Input | On a matching marker |
| --- | --- |
| Takeout inventory entry | Check the exact Takeout key and the viewer alias from a qualified ID carried independently of the decode outcome. If the exact key already binds to a surviving record, a conflicting derived marker alone leaves that binding eligible under ordinary matching rules. An exact marker always suppresses. A suppressed entry advances the batch cursor and suppressed count without creating or reusing media, attaching provenance, or emitting an item issue. Standalone inventory notices keep ordinary handling. |
| Verified viewer occurrence | Advance the step and private viewer anchor, count it as suppressed and clear the checkpoint's visible endpoint. Write no occurrence, thumbnail reference or edge. A later accepted item starts on the other side of the gap. Retire a stale successor from the preceding surviving occurrence when it contradicts the newly observed gap. A verified end on a suppressed anchor cannot retire another occurrence's edges. |

- Under the graph lock, check the receipt first, then the current job or session generation and checkpoint, then markers before matching, repair or reuse. Suppression advances progress without a failed-item count or any asset publication. Discard staged files or let orphan recovery reclaim them. A suppressed entry contributes zero usable items to the initial import prerequisite. Read missing suppressed counters as zero in earlier jobs and receipts.
- Check the scoped viewer marker after verifying the slide's account and identity and before acquiring details or downloading media. Represent suppression-only preparation explicitly and require a current marker under the writer lock. If Allow reimport cleared it, reverify and reacquire the same slide under the current suppression revision and require the stored-photo download for an eligible photo. If item acquisition fails while removal is in flight, settle as suppressed only if the slide is still verified and the transaction finds a current marker. Preserve the original failure when that fallback finds no marker. Cancellation, account changes and uncertain viewer identity follow the existing P1-M10 stop rules. [Viewer requests](milestone-10-update-library-architecture.md#viewer-requests)
- Increment the suppression revision in every removal or Allow reimport transaction. Stamp prepared batches, steps and repairs before source acquisition. After a revision change, a fully marked batch or step can settle as suppressed. A batch with any unmarked entries must retry from the same cursor under the current revision before advancing any counters. A replay returns the existing receipt without publishing new evidence or incrementing counters again. Retired media repairs are discarded.
- Page **Removed items** by removal time and group ID in descending order. Show time, affected accounts and source kinds using only the retained group and marker data. **Allow reimport** clears the selected group's markers and group record in the same transaction as its receipt. Bind the command to the immutable group and library so a repeated or outdated command cannot clear a later group. The next observation follows ordinary matching rules and gets a fresh ID if no current record matches. Previous evidence stays deleted and jobs keep their checkpoints.

## Schema version 7

Use the existing `AGRRemoval` group with its immutable unique ID, removal time and affected account IDs. Page by the existing time and ID index. `AGRRemovalMarker` stores a unique scoped key, account ID, source kind and group link. Reuse the existing `AGRReceipt` formats for removal and Allow reimport, with command keys distinct from ingestion receipts and bound to their original targets. Fresh libraries and schema 6 upgrades initialize the suppression revision to zero. An existing schema 7 library keeps its revision, groups, markers and receipts on reopen, including when legacy queued updates migrate to foreground sessions.

## Affected modules

| Area | Change |
| --- | --- |
| Core import, update and Browse contracts | Keep the typed removal and Allow reimport commands and receipts. Check markers before `read` and `download` in `update.rs`, and add an explicit suppression-only step. |
| `src/takeout_import/mod.rs` | Carry the qualified viewer ID independently of the decode outcome. |
| `src/local_library/removal.rs`, `writes.rs`, `writable.rs` | Remove and Allow reimport, scoped marker lookup, shared revisions, thumbnail unlink and orphan recovery. |
| `src/local_library/imports.rs`, `updates.rs`, `sessions.rs` | Apply aliases in `commit_batch`, order receipt and marker checks before image preparation in `UpdateStore::commit`, revalidate repairs, and keep foreground session anchors. |
| `src/browse_worker.rs`, `src/browse_controller.rs`, `src/browse_images.rs` | Dispatch commands off the Qt thread, page Removed items and invalidate queries and preview replies after commit. Keep a confirmed Allow reimport if the follow-up revision read fails. |
| `qml/RemoveItemSheet.qml`, `qml/RemovedItems.qml`, `qml/BrowseDetails.qml`, `qml/MainWindow.qml` | Finish the existing confirmation sheet and Removed items view. Use the current target and action availability from the controller. `MainWindow` refreshes reports on `removalCommitted`. |

## Delivery and handoffs

Start from the [P1-M29 handoff](milestone-29-refactoring-overview.md#p1-m11-handoff), which maps the writer, receipt, asset and fixture entry points. Map each acceptance case to an existing assertion or a gap before changing behavior. Preserve schema 7 data and command bindings.

1. Verify the existing removal transaction and asset recovery across the M29 handoff. Trace the receipts, reference checks, pending edges and report queries from the write through reopen and Browse refresh.
2. Close the ingestion gaps in the baseline. Takeout commit currently checks its exact key only. Foreground playback currently reads the slide and requires the stored-photo download before it reaches the writer's marker check. The viewer writer also prepares the image before checking receipts and markers. Add the scoped alias lookup and the verified-slide suppression path, then test both at the normal Import and foreground Update library entry points. [Takeout commit](../../../crates/library/src/imports.rs) · [Viewer acquisition](../../../crates/domain/src/update.rs) · [Viewer writer](../../../crates/library/src/updates.rs)
3. Verify the existing Browse sheet and Removed items with automated Qt Quick and controller tests. Cover stale targets, in-flight responses, current-destination focus recovery and the explanation of known and derivable keys. Use disposable data for applicable implementer-run native GUI checks. [Item actions](../../ux-actions.md#action-catalog)
4. Carry the transaction boundary and late-result checks into [P1-M13 task recovery](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [P1-M14 generated text](milestone-14-photo-titles-and-descriptions-architecture.md), and [P1-M15 claim publication](milestone-15-analyze-architecture.md) as those milestones add private evidence. Retain only the accounting data needed to settle calls involving removed media.

## Validation

Use the post-M29 selectors for the [disposable Neo4j fixtures](../../contribution-guide.md#test-data), Qt Quick components and shell. Control commit order with fixture gates and injected failures so each assertion has a known writer and checkpoint state.

| Case | Required result |
| --- | --- |
| Ingestion commits first | Removal sees every newly committed alias and occurrence, including a second account copy attached during preparation. A stale confirmation requires a new one against the updated revision. |
| Removal commits first | Marked inputs settle once as suppressed. Unmarked entries in a stale mixed batch require fresh preparation. Old pending link evidence and late repairs leave the gap and retired ID untouched. |
| Allow reimport crosses prepared work | A stale snapshot that skipped acquisition retries the source under the current revision. After a fresh observation and second removal, replaying the original Allow command preserves the later group. |
| Foreground encounters a marked slide | Verify account and slide, advance the private anchor, count one suppressed step, and save no local occurrence or media bytes. Resume a stopped session from that remote anchor. A verified end on a suppressed anchor leaves unrelated links intact. |
| Upgrade or lost reply | Verify schema 6 recovery around publication, existing schema 7 reopen, stable receipt settlement with no duplicate progress, and shared-thumbnail preservation plus orphan cleanup. |

Run the required project checks, affected disposable fixtures, and Qt Quick tests. Owner-run tests are exempt for M11. Record applicable implementer-run Peekaboo results separately and leave blocked checks unchecked with their reasons. [Required validation](../../contribution-guide.md#required-validation) · [Native GUI verification](../../contribution-guide.md#gui-verification-with-peekaboo) · [Completion checklist](milestone-11-removal-and-reimport-overview.md#completion-checklist)
