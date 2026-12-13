# P1-M11 — Removal and Reimport

Status: Planned

Remove an item and its private evidence from the local library. Suppress later observations that match its known source keys until the owner chooses Allow reimport.

## Scope

- Add **Remove from library…** to Browse item details with a confirmation sheet. Add **Removed items** with **Allow reimport**.
- Remove the item's existing local data and both orders' references, preserve shared assets still in use, and leave a gap in observed Google Photos order.
- Apply the same account-scoped suppression to Takeout import and viewer updates. Extend cleanup when later milestones add generated text, vectors, claims, movement records and review history.

## Implementation prerequisites

Use the [architecture plan](milestone-11-removal-and-reimport-architecture.md), the [local removal contract](../software-architecture.md#writes-and-recovery) and the [Browse confirmation requirements](../ux-gui.md#search-browse-and-graph). Use disposable libraries for destructive tests. Obtain owner approval before testing removal on real library data.

## Completion checklist

- [ ] Dismiss and confirm removal with pointer and keyboard on the target Mac. Verify the safe default and focus recovery, updated Browse details, and a readable explanation of the effect on local data and Google Photos.
- [ ] Remove a photo and video with multiple known source keys. Verify metadata, observations, thumbnails and item-specific diagnostics are cleared. Preserve unrelated media and shared assets. For A → B → C, removing B leaves a gap.
- [ ] Reimport the same Takeout keys and replay viewer observations of a marked item. Verify account isolation, progress past a suppressed item, and no new media record or bridging edge. Verify the visible limit for an item with an unknown source key.
- [ ] Simulate removal during prepared work, a lost commit reply and a crash before asset cleanup. Verify old work cannot revive the retired record and cleanup safely retries after restart.
- [ ] Verify fresh initialization and a populated-library upgrade on disposable Neo4j. Confirm existing items remain browsable and both ingestion paths honor markers after reopening.
- [ ] Choose Allow reimport, then observe the source in a new import or update. Verify it receives a fresh media ID and starts with fresh local evidence. Run the [required Cargo, Qt Quick and Peekaboo checks](../contribution-guide.md#required-validation).
