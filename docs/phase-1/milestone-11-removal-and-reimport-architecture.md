# P1-M11 — Removal and Reimport Architecture

Status: Planned

Retire one media item and record its known source keys in the same graph transaction. Handle unreferenced files through the private asset store after the removal commits.

## Removal and cleanup

1. Capture the selected media ID, library identity and expected revision in the Browse confirmation sheet. Use **Cancel** as the safe default. The removal action explains that it clears local information and leaves the item in Google Photos. Revalidate the bound target and revision at confirmation, and ask for a fresh confirmation if the target changed.
2. Under the library write lock, verify the revision and write a replay receipt. Create one marker group for the removal with unique account-scoped source keys for every committed alias. Retain only the source account, keys and identifiers required to manage suppression and replay. Remove the media record, source observations, thumbnail references, item-specific progress references and private diagnostics. Keep aggregate job history. Audit receipt and issue payloads for item evidence and redact that evidence while retaining enough information to resolve committed requests.
3. Remove the item's active and pending viewer links and invalidate work tied to that media ID. Preserve a gap at each surviving boundary without joining its neighbors. Bump the visible revision and notify Browse after commit. Discard obsolete detail and preview replies. Move focus to a surviving nearby row or timeline control if the selected row was removed.
4. Resolve an uncertain commit before touching assets. Under the existing filesystem-before-graph lock order, verify that an asset has no surviving references and reclaim it. Clearing in-process preview caches follows the removal invalidation. Use reopen recovery to retry interrupted cleanup. Backups from earlier revisions may still contain the item. Extend this transaction and cleanup contract as new private data classes are added. [Writes and recovery](../software-architecture.md#writes-and-recovery)

## Suppression and Allow reimport

- Check markers under the library lock before either ingestion path creates or reuses media. A matching Takeout key advances the inventory cursor with a suppressed result. A matching viewer key advances the verified observation checkpoint while creating neither media nor adjacency for that item. Keep the observed anchor key separate from the last visible media ID so the next accepted item starts across a gap. An exact replay returns the existing receipt.
- Scope suppression to known keys in the source account, including linked Takeout and viewer aliases. A key that was never linked, such as a viewer ID or entry in a different export, may be unrecognizable. Explain that limit in Removed items. A filename, capture time or digest alone cannot identify another key to suppress.
- Page Removed items by marker group and show the source account and available source kinds without restoring purged metadata or previews. **Allow reimport** clears all keys for that group atomically. Resolve replay by command identity and recheck the group so an outdated command cannot clear a newer removal. A future import or update can then assign a new media ID. Work that refers to the old ID or an obsolete marker revision stays stale after reimport.
- Verify both commit orderings when removal races with ingestion. A removal after a batch or step sees every alias already committed. Ingestion committing after removal sees the markers and current media revision. Exercise the same rule against deterministic viewer fixtures even if live viewer acceptance remains blocked.

## Delivery and handoffs

1. Add marker and receipt storage through the backed-up upgrade flow. Verify indexed account-scoped key lookup and replay on a populated disposable library before wiring either ingestion path.
2. Deliver the removal transaction and asset recovery, then marker checks for both ingestion paths, then the Browse confirmation and Removed items controls. Verify the same receipt and revision rules through the GUI and adapter boundaries.
3. Carry the removal contract into [P1-M13 task recovery](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [P1-M14 generated text](milestone-14-photo-titles-and-descriptions-architecture.md), and [P1-M15 claim publication](milestone-15-analyze-architecture.md). Extend deletion coverage when each milestone introduces new item-specific records or reusable results. Retain call settlement data without retaining removed evidence.
