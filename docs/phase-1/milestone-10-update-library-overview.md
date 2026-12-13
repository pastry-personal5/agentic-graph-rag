# P1-M10 — Update Library

Status: Planned

Queue an incremental update from a verified Google Photos account and starting item. Reconcile the visited range and let the owner browse each account's observed Google Photos order.

## Scope

- Show the verified account, starting preview and initial Takeout prerequisite in Update library. Use the shared queue for job controls, history and recovery.
- Reconcile account-local media and metadata, retain bounded thumbnails, and commit observed Next relationships with replay-safe checkpoints.
- Add Google Photos order to Browse for one account at a time. Show disconnected chains, gaps and items without verified positions. Later [milestones](phase-1.md#milestones) deliver removal, AI descriptions and cross-account transfer confirmation.

## Implementation prerequisites

Use the [job queue](milestone-07-job-queue-and-import-controls-overview.md), [Browse](milestone-08-browse-by-capture-time-overview.md) and [viewer](milestone-09-google-photos-browser-overview.md) contracts. The [architecture plan](milestone-10-update-library-architecture.md#live-viewer-qualification) records the unresolved live-access question and the work that can be verified using fixtures.

## Completion checklist

- [ ] Verify setup with a missing initial import, no open item, the wrong account and an eligible item. Queue from one item, navigate elsewhere, and verify the job reopens its recorded starting item when claimed.
- [ ] Reconcile existing mappings, a uniquely corroborated match, ambiguous matches and new items across two accounts. Verify retained provenance, bounded thumbnails, capture-time placement and account isolation.
- [ ] Verify repeated steps, lost commit replies, stop and restart, lost sign-in, account switch during Next and an unrecoverable checkpoint. Verify stale responses cannot write or advance progress.
- [ ] Exercise changed adjacency, a pending link caused by a prior chain, a repeated destination, verified end, and an inconclusive end. Displaced items remain in the library and unvisited records stay intact.
- [ ] Browse a paged chain, gaps, disconnected segments and unverified items. Switch account and order while an item is selected and verify both orders and correct focus.
- [ ] Upgrade a populated disposable library and verify existing Import history and stopped job recovery. Exercise an Import and Update library in the same queue and confirm only one job runs at a time.
- [ ] Record the live-access outcome. Where permitted, complete a target-Mac pass with the owner and verify it against the browser's main timeline. Record any blocked live checks explicitly. Run the [required Cargo, Qt Quick and Peekaboo checks](../contribution-guide.md#required-validation).
