# P1-M11 — Removal and Reimport

Status: Planned

Remove a shared item, every account copy and its private evidence from the local library. Suppress later observations that match its known source keys until the owner chooses Allow reimport.

[Owner test checklist](owner-test-checklist.md#3-remove-a-photo-and-allow-it-back)

## Scope

- Add **Remove from library…** to Browse item details with a confirmation sheet. Add **Removed items** with **Allow reimport**.
- Remove the item's local data across all accounts and both Browse orders, preserve shared assets still in use, and leave a gap in observed Google Photos order.
- Apply the same account-scoped suppression to Takeout import and viewer updates. Extend cleanup when later milestones add generated text, vectors, claims, movement records and review history.

## Implementation prerequisites

Resume after [P1-M29 Refactoring](milestone-29-refactoring-overview.md). Use its shared write, asset recovery and test boundaries with the schema version 6 upgrade baseline and fixture viewer from [P1-M10](milestone-10-update-library-overview.md). Removal verification can proceed with the fixture when live updates remain blocked. Use the [architecture plan](milestone-11-removal-and-reimport-architecture.md), the [local removal contract](../software-architecture.md#writes-and-recovery) and the [Browse confirmation requirements](../ux-gui.md#search-browse-and-graph). Use disposable libraries for destructive tests. Obtain owner approval before testing removal on real library data.

## Completion checklist

- [ ] Dismiss and confirm removal with the pointer on the target Mac. Verify the safe default and focus recovery, updated Browse details, and a readable explanation of affected accounts, local data, older backups and Google Photos.
- [ ] Remove a photo and video with multiple source keys and accounts, including two viewer occurrences that share one media record. Verify metadata, observations, thumbnails and item-specific diagnostics are cleared. Preserve unrelated media and shared assets. In each affected account, removing B from A → B → C leaves a gap. A pending link cannot restore the old path.
- [ ] Reimport the same Takeout keys and replay viewer observations of a marked item. Verify suppression across known aliases in all affected accounts, isolation for unrelated accounts and progress past suppressed items without a new media record or bridging edge. Resume a stopped update whose checkpoint item was removed. Verify the visible limit for an item with an unknown source key.
- [ ] Simulate both commit orders with ingestion, Allow reimport during prepared work, lost commit replies and a crash before asset cleanup. Verify old work cannot revive the retired record and cleanup safely retries after restart.
- [ ] Verify fresh schema 7 initialization and a populated schema 6 upgrade, including interrupted publication, on disposable Neo4j. Confirm existing items remain browsable and both ingestion paths honor markers after reopening.
- [ ] Choose Allow reimport, then observe the source in a new import or update. Verify it receives a fresh media ID and starts with fresh local evidence. Replay the old Allow reimport command after a second removal and verify the second group survives.
- [ ] Run the [required Cargo, Qt Quick and Peekaboo checks](../contribution-guide.md#required-validation).

## Acceptance evidence so far

- A disposable Neo4j fixture removed two records with a conflicting viewer ID, starting with the viewer record. Allowing reimport of the Takeout record left the original viewer marker in place.
- The desktop controller checks verified that removal clears the viewer preview and that late responses cannot restore a removed path or duplicate row. The Qt Quick suite passed 71 tests with one P1-M64 skip, including a removal that completes while Import is open.
- Disposable Neo4j tests passed for all-account removal of a shared video with repeated viewer occurrences, replay and lost replies, unlinking active and pending edges, recovering removal markers after reopen, and protecting and reclaiming shared thumbnails. The fixtures also passed for suppression of known Takeout and viewer keys and for Allow reimport.
- The update fixture resumed a stopped job from the remote item after removing its local checkpoint occurrence. It advanced and finished without drawing a link across the removal gap.
- A populated schema 6 upgrade preserved its viewer occurrence and recovered after schema publication. The Qt Quick suite passed 65 tests with one documented accessibility deferral, including targeted confirmation, Cancel, and Allow reimport with a stub controller.
- Peekaboo found the synthetic app window. The macOS GUI session was locked, which prevented screenshot capture and actionable window inspection. Live pointer and visual acceptance remain unchecked.
- On December 14, the owner run used a disposable library with two completed Takeout imports. Peekaboo opened the confirmation sheet, verified its local-data, Google Photos and backup wording, and clicked **Cancel**. **Item details** still showed the photo. Confirming removal removed one photo and its source binding, preserved the other bindings, and showed an entry in **Removed items**.
- Repeating that account's import reported one suppressed photo and left its source binding absent. After **Allow reimport**, another repeat import reported one added item with zero suppressed. The original source key pointed to a fresh media ID and its removal marker was gone. The two exports contained no byte-identical shared photos, so the owner run did not exercise all-account removal or an order gap.
