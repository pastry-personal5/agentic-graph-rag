# P1-M20 — Owner Corrections

Status: Done

Use **Correct details…** to correct a photo or video's metadata and graph claims. Use owner values in ordinary library reads and keep conflicting AI findings available with their supporting evidence.

Plan: [Architecture](milestone-20-owner-corrections-architecture.md)

## Owner decisions

- Owner corrections remain authoritative on subsequent runs. Show conflicting AI findings separately. [AI processing](../../product-behavior.md#ai-processing)
- An owner replacement or rejection controls its claim slot across reruns. Hold a new occurrence unresolved when it could refer to the corrected object. [Analysis and publication](../../software-architecture.md#analysis-and-publication)
- Display the owner title, then the generated title, then capture time in order of preference. A capture-time correction can change chronological placement. Google Photos order follows verified viewer observations. [Generated media text](../../software-architecture.md#generated-media-text) · [Independent library orders](../../software-architecture.md#independent-library-orders)

## Scope

- Correct the title, description, capture time and place on a single canonical photo or video. Apply the correction across that item's account copies. Preserve the source observations and generated evidence for inspection.
- Replace, reject or add typed claims. Rename an entity or separate an occurrence from a shared entity when the owner disagrees with its grouping. Bind these edits to stable entity, claim and media IDs.
- Open the same sheet from Browse, Search and Traverse. Show effective values and owner decisions in **Findings** and Traverse. Saving a correction uses zero metered units.
- Remove item-owned corrections when removing the item. **Allow reimport** makes the source eligible to create a fresh item.
- P1-M38 Theme Browser and P1-M22 Ask will consume the effective data and revisions defined here. P1-M25 delivers Review and its undo workflow. [Milestone order](phase-1.md#milestones)

## Entity edits and merge decisions

- The owner approved shared rename and occurrence-specific separation on 2026-12-20. The sheet shows how many items use an entity before renaming it.
- The owner requested a dedicated picker on 2026-12-20. A conflicting import keeps both records and stops at the last committed batch. Open **Resolve corrections…** in **Problems**, choose the surviving value for each conflict, save, and resume the import. The merge retains the correction history.

## Review follow-up

- Keep unresolved evidence available after a finding is edited again or corresponding decisions merge.
- Save merge choices across rollback even when the surviving record will be created by the retried batch.
- Check a new event-place finding against the event that remains effective after the save. Reloading a stale correction sheet clears the entire draft, including the new finding editor.

## Completion checklist

- [x] Verify typed validation, all-or-nothing saves, stale edit rejection, concurrent saves to the same target, and idempotent replay after a lost commit response. Verify that a replay creates one decision history and advances the visible revision once.
- [x] Exercise photo and video field corrections with disposable Neo4j. Check effective text and place queries, account scoping, capture-time placement and stable media selection. Cover the separate Describe, place lookup, source update and observed order paths with their regression suites.
- [x] Replace, reject and add claims. Verify immutable owner evidence, version history, effective graph links and the rejected slot's suppression. Rename and separate entities with linked items and a same-named unrelated entity.
- [x] Rerun Analyze with **All items**. Check agreement, repeated disagreement and empty output in the disposable library. Exercise distinguishable and ambiguous occurrences with changed citation offsets. Check that ordinary reads use effective claims and that competing and rejected findings stay available in evidence.
- [x] Exercise correction before and after Analyze dispatch. Verify that still-valid output respects the latest owner decision and that changed task inputs fence stale output. Confirm that the dispatched attempt settles and counts once in both cases.
- [x] Verify revision-bound Search, Traverse and similarity pages refresh after a correction. Confirm the existing vector scores stay valid with identical pixels and encoder. Record the dependency contract for later theme and answer consumers.
- [x] Verify upgrade from schema 13 with backup and interrupted upgrade recovery. Exercise canonical merge, item removal and Allow reimport, including preservation of unrelated shared entities and evidence.
- [x] Open **Correct details…** from Browse, Search and Traverse on macOS. Cover validation, stale drafts, save retry and evidence states with the [required validation](../../contribution-guide.md#required-validation), [Qt Quick checks](../../contribution-guide.md#qt-quick-validation) and [Peekaboo walkthrough](../../contribution-guide.md#gui-verification-with-peekaboo).

## Validation evidence

- `make check` passed with 390 automated tests passing, plus Rust formatting, Clippy, module boundaries, and documentation links. Built QML lint passed. Report: `target/test-runs/run-bhyd5wpt/report.json`.
- The affected disposable Browse, Describe, Analyze, capture place, Update, Import, and removal suites passed. The focused rerun also passed the corrections, Search, Traverse, and Index suites. Reports: `target/test-runs/run-xccxuaeq/` and `target/test-runs/run-8ginjs1r/report.json`.
- The final `db-corrections,db-index` run passed all four cases. It covers literal agreement, an empty Analyze rerun, the two correction races, transaction rollback and replay, merge choice, and a real title correction that expires a similarity continuation while preserving the score. Report: `target/test-runs/run-4m4vcbht/report.json`.
- The macOS walkthrough used a synthetic library. Search saved a title correction and kept the selected item. Traverse opened the selected claim's sheet, canceled without a write, and showed an authoritative finding with its competing AI value. Browse reported an invalid date beside its field, then saved a valid offset-bearing date and refreshed the capture timeline.
- The native Problems picker displayed both records' choices, rejected a stale selection, and closed after saving a current selection. The disposable merge scenario also verified that the next merge used the saved choice, carried compatible fields and claim history, and retired the source.
- The populated schema 13 fixture passed the offline backup, interrupted upgrade, and retry to schema 14. Report log: `target/test-runs/run-1x0h5bv0/db-upgrade.log`.
- The review follow-up passed `make check` with 391 automated tests and built QML lint. All 18 affected disposable cases passed across corrections, Import, Analyze, removal, Browse, Search, Traverse, and queue suites. Reports `target/test-runs/run-mupuq07m/report.json` and `target/test-runs/run-zw6ppi7x/report.json`.
- The follow-up macOS walkthrough used Peekaboo and a disposable video to verify that a stale save retains the draft and that **Reload details** restores the current title. The Qt Quick regression verified that the same reload clears the new finding editor.
