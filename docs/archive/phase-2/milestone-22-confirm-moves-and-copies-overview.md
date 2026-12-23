# P2-M22 — Confirm Moves and Copies

Status: Done

Let the owner confirm, in batches, which photos and videos were moved or copied between Google accounts. Keep both accounts' history, and hide the source of a move by default.

Plan: [Architecture](milestone-22-confirm-moves-and-copies-architecture.md) · [Phase 2](../../phase-2/phase-2.md#p2-m22--confirm-moves-and-copies)

Continued from [P1-M23](../phase-1/phase-1.md#p1-m23--confirm-moves-and-copies).

## Owner decisions

These rules come from [product behavior](../../product-behavior.md#bulk-movement-between-accounts):

- An import or update for the destination account can surface likely matches from another account for batch review. Both accounts keep their source metadata.
- A match, or an item missing from a partial source pass, never confirms a transfer by itself. Only the owner does.
- A confirmed move makes the source historical and preserves its metadata and edit history. A confirmed copy keeps both current.
- Browse, Search and answers hide historical records by default, including in counts. A filter shows them, labeled **Historical record**.
- Google Photos order for each account continues to come from that account's viewer observations.

On 2026-12-23 the owner approved these decisions for cases the rules left open:

1. **Identical files.** Let the owner confirm byte-identical files too, although both accounts share one record. A move applies to the source account's copy only. The item leaves that account's views and stays current in every other account that holds it.
2. **Undo.** Offer **Undo** for one decision or a selection. It makes the source current again and keeps the earlier decision in the history.
3. **Filter placement.** Add one **Show historical records** command in a new **View** menu. It is off at each launch, applies to every view, and shows a notice while it is on.
4. **Removing the destination.** Removal deletes the movement records that name the item. Make the hidden source current again and say so in the removal confirmation.
5. **Source seen again.** When a later update finds the item still in its old account, keep the owner's decision and show **Seen again in** that account with **Undo** beside it. Importing the same old export again is not a new sighting.

The same day the owner approved on-demand matches with a [page target](milestone-22-confirm-moves-and-copies-architecture.md#measurement-gate) of one second at the warm p95, and moved the Themes part of this milestone to [P2-M20](../../phase-2/milestone-20-theme-browser-overview.md), which is not built yet.

## Scope

**In scope**

- Possible matches for the items of a finished import or update, found on demand and paged, with source and destination account choices that can be swapped.
- Batch confirmation of clear matches as moves or copies, individual review of the rest, **Not a match**, and undo.
- Historical state for each account's copy, and one visibility rule used by Browse in both orders, the date tree, Search, similarity, Traverse and Ask.
- Movement history in item details.

**Out of scope**

- Changes in Google Photos. The app only records movement that already happened there.
- New AI calls. Matching reads saved metadata and any existing photo vectors, and consumes zero metered units.
- Copying titles, findings, corrections or vectors from the source to the destination. They stay on the record they describe, and the destination links back to it.
- Merging two records that are not identical.
- Matches within one account.

## Completion checklist

Before implementation:

- [x] Record the owner's answer to each open decision here, in product behavior and in the changelog, and revise the architecture to match.

Before building the interface:

- [x] Record match-list timings on a synthetic 100,000-item, two-account library, the owner's approval of the latency target, and the choice between on-demand and stored matches. [Measurement gate](milestone-22-confirm-moves-and-copies-architecture.md#measurement-gate)

Acceptance:

- [x] On disposable Neo4j, verify each [match group](milestone-22-confirm-moves-and-copies-architecture.md#match-groups): identical, recompressed, resized, cropped and renamed items, videos, items without a comparable capture time, bursts, several plausible matches, and unindexed photos. Weak evidence alone never appears as a clear match.
- [x] Verify batch moves and copies: only the pairs frozen by the confirmation sheet are recorded, a pair that changed is skipped and reported, a replayed chunk adds no history, and an interrupted batch leaves the remaining pairs in the list.
- [x] Verify that a move hides the item only in its source account when another account still holds the same record, that the date tree count and its timeline agree for that account, that a chain of moves and a move back each leave one current location, and that undo makes the source current again.
- [x] Verify that **Select all**, range selection, explicit selection and bulk removal never include a hidden historical record, including after the filter is turned off.
- [x] Verify the filter off and on across capture order, the date tree, Google Photos order, Search, similarity, Traverse and Ask, including counts, cursors and cached answers. A run of hidden records longer than one page shows one gap and the rest of the chain.
- [x] Verify that Status, Analyze and Index exclude historical records whatever the filter shows, and that Analyze work queued before a move is skipped without a call.
- [x] Verify canonical merge, reimport, a third account importing the same file, a later sighting, and removal of either side. Verify the schema upgrade with backup.
- [x] In Qt Quick, verify loading, no matches, partial counts, stale pairs, progress, failure with retry, undo, and Cancel as the default button.
- [x] In the native app with synthetic two-account data, verify the review from Import and Update progress, both account directions, batch and individual decisions, movement history and the filter with [Peekaboo](../../contribution-guide.md#gui-verification-with-peekaboo). The owner approved the results on 2026-12-24. [Peekaboo walkthrough](#peekaboo-walkthrough)
- [x] Record `make check` and the [listed suites](milestone-22-confirm-moves-and-copies-architecture.md#validation) under the [required validation](../../contribution-guide.md#required-validation).
- [x] Update the [affected documentation](milestone-22-confirm-moves-and-copies-architecture.md#documentation) in the same change.

## Implementation evidence

Recorded on 2026-12-23 on branch `p2-m22-confirm-moves-and-copies`, based on `c373c23`, with synthetic data only.

- **Matches.** `db-transfers` covers every match group on disposable Neo4j, from both sides: identical, recompressed, resized, cropped and renamed items, equal stored bytes, a viewer time, a corrected time, a shared record with two possible sources, a twelve-shot burst, a source that was only partly read, videos of equal and different lengths, and items with only a local time. Weak evidence never came back as clear. Unit tests in `crates/domain/src/transfers.rs` cover the same rules without a database. Finding matches reads no vectors, so an unindexed photo gives the same matches.
- **Decisions.** The same suite freezes a batch, changes one pair, fails once before the commit and loses one commit reply. It recorded four pairs, skipped one and added no history on replay. It also covers a chain of moves, a move back, undo, a later sighting, a merge of both sides, removal of either side, and a third account. `db-import` covers the reimport and third-account rules through a real import. Controller tests cover chunks, stop and retry.
- **Visibility.** `db-browse` hides runs of 90 and 4 slides in one account. Capture order, the date tree, selections and Google Photos order agree with the filter off and on, each run shows one gap, an item hidden after it was selected leaves the selection, and a range across both runs counts and resolves only what the view shows. A desktop test confirms that changing the filter clears a bulk selection. `db-search`, `db-index`, `db-graph`, `db-ask`, `db-status` and `db-analysis` cover their readers. Analyze skipped work queued before a move without a call.
- **Upgrade.** `db-upgrade` upgrades a populated schema 15 library to schema 16 through an offline backup.
- **Speed.** `transfers-scale` measured a warm p95 of 132 ms for the first page and 37 ms for a later page on the final code. [Measurement gate](milestone-22-confirm-moves-and-copies-architecture.md#measurement-gate)
- **Validation.** `make check` passed with 496 tests, 0 failures and 82 skips (`target/test-runs/run-9d2p4uwx/report.json`). The 17 database suites passed with 35 scenarios (`run-0txi949_`), and `db-transfers` and `db-upgrade` passed again after the video and local-time cases were added (`run-358vwlzj`), as did `db-browse` after the range case was added (`run-q1su3988`). The scale run is `run-2ochcnqs`. After the walkthrough fixes on 2026-12-24, `make check` passed again with the same counts (`run-v2aj24zw`), and so did `db-browse` (`run-p2_g9qql`). The other database suites were not repeated, because the fixes only touch how Browse reloads and reveals an item.

### Peekaboo walkthrough

Peekaboo 4.9.11 operated the unmodified app on 2026-12-23 and 2026-12-24, with a disposable library and two synthetic accounts of 13 items each. This replaces an earlier walkthrough that used a test driver inside a temporary copy of the app.

- **Setup.** The app created the library and imported both Takeout folders with the local oMLX model. Both imports ended **Done**, 13 of 13 entries each, with no metered calls. The library held 25 records, because one file was identical in both accounts.
- **Review from Import progress.** It listed 11 items with matches, 7 of them clear, and **Swap** reversed the accounts. **Not a match**, **Move** and **Copy** each updated the counts and the database. In the batch sheet **Cancel** had the focus, and Return recorded nothing. A selection of two was then recorded as copies, and **Confirm all clear matches…** recorded five moves.
- **Decided.** All 10 decisions were listed. **Undo** worked for one decision, for a selection and for all of them, and kept the history.
- **Review from Update progress.** It opened for the other account, **Swap** reversed it, an old photo with two possible matches showed both, and the 7 clear matches were recorded as moves.
- **Filter.** With 7 active moves, the tree counted 19 items in all accounts, 13 in the new one and 6 in the old one. **View > Show historical records** raised that to 25, 13 and 13 with the notice, and its title became **Hide historical records**. The identical file stayed visible and named the account it had left. Search hid and showed the same records. A restart kept the decisions and turned the filter off.
- **Item details.** The movement history listed the active move with **Undo** and the ended ones without it. **Open other item** opened the hidden record with its explanation and **Show historical records**. **Undo** there made the record current, and the old account went from 6 to 7. The removal confirmation said that one historical record would become current again, and was cancelled.
- **Fixes.** The walkthrough found two defects. Hiding historical records while one was open reported that the item was no longer in the library. **Show historical records** in item details left the old counts in the date tree. A regression test failed before each fix. Both cases and **Undo** in item details passed in the rebuilt app. The other checks ran on the build before the fixes.
- **Limits.** The finished update session was added to the disposable database, because a real one needs a Google sign-in. The backend preferences and recent folders were prepared in advance. Traverse, Ask, similarity and Google Photos order were not part of this walkthrough. The suites above cover their filter.
- **Deferred to P2-M28.** Accessibility, keyboard navigation and long-running live checks, under the owner-approved exemptions.
