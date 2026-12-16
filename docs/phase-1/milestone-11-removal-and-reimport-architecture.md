# P1-M11 — Removal and Reimport Architecture

Status: Planned

Remove one shared media record and every account copy in a single graph transaction. Suppress known aliases across imports and updates, then reclaim private files once the removal is known to have committed.

## Removal and cleanup

1. Open a window-attached confirmation sheet for the single item shown in Browse. Bind the sheet internally to the current library ID, media ID and library revision. Identify the item by thumbnail and capture time or media kind and list the affected accounts. Explain that removal clears local information for all listed accounts, leaves their Google Photos items available and does not reach older backups. Use **Cancel** as the safe default. Reconfirm if the bound target or revision changed. Prevent duplicate submission while the command is pending.
2. Under the library write lock, check the command receipt first and then validate the target and revision. Create one removal group for the media and a unique set of account-scoped aliases for all committed copies. Include Takeout keys, viewer occurrence keys and viewer keys directly derivable from qualified Takeout IDs. Remove the media, copies, source mappings, observations, private issues and thumbnail references. Preserve other items, shared assets and aggregate job history. Record the removal result and bump the visible revision in the same transaction.
3. Remove every active, pending and retired edge incident to a removed viewer occurrence. Recompute positions on surviving endpoints and invalidate pending evidence that could fill the newly vacated incoming or outgoing slots without a fresh observation. Leave the surviving segments separate. A future step can establish adjacency only from its own consecutive observations or a still-current pending edge. Remove the deleted occurrences from any pending reconsideration work.
4. Clear item-specific display references and report results from import jobs and foreground update sessions. Keep replay keys, cursor values and aggregate counts. A stopped update may retain its minimum private remote start or checkpoint anchor so it can resume across the suppressed item. Clear the corresponding local occurrence or preview reference. Strip any item metadata and media IDs from receipts that only need to acknowledge an earlier commit.
5. After commit, invalidate Browse pages, selections, details, previews, Problems and open Duplicates or likely-copy reports. Drop in-flight responses scoped to the removed ID. Restore focus to a surviving nearby row or a timeline control. A repeated occurrence of that media cannot remain selected.

### Asset cleanup and recovery

Resolve uncertain commits by command receipt before deleting any files. Follow the existing filesystem-before-graph lock order. Check current references before deleting candidate thumbnail files so cache keys shared by surviving media stay usable. Keep file paths and digests out of the removal marker. Use `Writable::recover` to sweep orphaned thumbnails and staging on reopen after interruption. Recheck the target ID and current source under the writer lock before a thumbnail repair attaches output. Remove cached previews and reject late repair results for retired IDs. Backup coverage follows the [local write and recovery contract](../software-architecture.md#writes-and-recovery).

## Suppression and Allow reimport

Use the same key derivation on both write paths. A Takeout alias is its existing source key. A viewer alias is its account-scoped [viewer source key](milestone-10-update-library-architecture.md#media-account-copies-and-viewer-occurrences). A qualified Takeout viewer ID supplies an additional viewer alias for either path to check. Create that alias at removal only when the account’s committed mappings for the ID agree on the target media. If a qualified ID has conflicting bindings, suppress the item’s actual keys and leave the conflicting mapping intact. Keep digests and approximate metadata matches out of marker lookup. A source that was never linked and cannot be derived from a qualified ID, such as an entry in a different export, can escape suppression. Explain this limit in Removed items.

| Input | On a matching marker |
| --- | --- |
| Takeout inventory entry | Advance the batch cursor and suppressed count without creating or reusing media, attaching provenance, or emitting an item issue. |
| Verified viewer occurrence | Advance the step and private viewer anchor, count it as suppressed and clear the checkpoint's visible endpoint. Write no occurrence, thumbnail reference or edge. A later accepted item starts on the other side of the gap. Retire a stale successor from the preceding surviving occurrence when it contradicts the newly observed gap. A verified end on a suppressed anchor cannot retire another occurrence's edges. |

- Check receipts, then the job or session generation and checkpoint, then markers under the graph lock before matching, repair or reuse. Skip publication for suppressed work. If the existing publication order has already staged a file, discard it or let orphan recovery reclaim it. Suppression advances progress without a failed-item count and never satisfies the initial import's usable-item prerequisite on its own. Read missing suppressed counters as zero in earlier jobs and receipts.
- Give the library a suppression revision and increment it in every removal or Allow reimport transaction. Stamp prepared imports, update steps and repair requests before reading their source. If the revision changed, entries with matching markers can commit as suppressed. Reacquire any unmarked input against the current revision before committing its batch or step. For repairs of retired media, drop the work. Exact replay returns the committed receipt before these checks and cannot recreate evidence or adjust counters.
- Page **Removed items** by removal time and group ID. Show the affected accounts and source kinds. **Allow reimport** clears every alias in the selected group and commits a command receipt. Bind the command to that group and library. A repeated or outdated command cannot clear a group created by a later removal. A future observation can create a fresh media ID or reuse a current record under the ordinary matching rules if an unmarked alias already added it. The retired ID and evidence stay deleted. Allow reimport does not rewind jobs or replay past observations.
- Test both commit orders for removal versus an ingestion batch or step. Removal after ingestion sees and marks all newly committed aliases. Ingestion after removal sees the markers and cannot infer a match from retired media. Also race Allow reimport against prepared work and simulate a lost response to each command.

## Schema version 7

Add a removal group with an immutable unique ID and an index for list paging by removal time and group ID. Add a marker for each scoped alias with a unique indexed key and a reference to its group. Keep only the account, source kind, key and minimum group and command identifiers. Initialize the suppression revision to zero without rewriting existing media or import inventories. Reuse `AGRReceipt` for idempotency, with command keys distinct from import and update receipts. Extend the library's label and definition checks for the new records. Upgrade a populated version 6 library through the backed-up upgrade flow and exercise interruption before and after publication.

## Affected modules

| Area | Change |
| --- | --- |
| Core import, update and Browse contracts | Add suppression outcomes and typed removal and Allow reimport commands and receipts. |
| `src/local_library` | Add removal and marker queries, schema definitions and cleanup. Extend import commits, thumbnail repair, update commits and report queries to use current mappings. |
| `src/browse_worker.rs`, `src/browse_controller.rs`, `src/browse_images.rs` | Dispatch commands off the Qt thread, page Removed items and invalidate queries and preview replies after commit. |
| `qml/BrowseDetails.qml` and Browse actions | Add the shared confirmation sheet and Removed items view. Use the current target and action availability from the controller. |

## Delivery and handoffs

Resume after [P1-M29](milestone-29-refactoring-architecture.md#implementation-sequence). Use its transaction, receipt recovery and asset helpers inside the removal and Allow reimport operations. Use its focused fixture and component test setup to verify the existing implementation and complete the outstanding acceptance checks.

1. Add schema 7, indexed marker lookup and removal and reimport receipts. Exercise fresh initialization and upgrades on disposable Neo4j.
2. Deliver the all-account removal transaction and asset recovery. Add adapter tests for shared thumbnails, occurrence gaps, stale previews, command replay and lost replies.
3. Wire suppression into Takeout commits, update steps and thumbnail repair. Cover both writer orderings against deterministic viewer fixtures even when live updates remain blocked. Keep source absence separate from suppression in progress.
4. Wire the Browse confirmation sheet and Removed items using the existing [item actions](../ux-actions.md#action-catalog). Cover dismiss, confirm, errors, focus recovery and Allow reimport in Qt Quick and short Peekaboo checks.
5. Extend the transaction and stale-work checks as [P1-M13 task recovery](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [P1-M14 generated text](milestone-14-photo-titles-and-descriptions-architecture.md), and [P1-M15 claim publication](milestone-15-analyze-architecture.md) add private evidence. Retain call settlement data without retaining removed evidence.
