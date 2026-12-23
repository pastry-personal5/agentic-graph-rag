# P2-M22 — Confirm Moves and Copies Architecture

Status: Done

Find possible transfers on demand, store only the owner's decisions, and derive which account copies are historical from those decisions. This design follows the [owner decisions](milestone-22-confirm-moves-and-copies-overview.md#owner-decisions).

## Current behavior this builds on

| Fact | Consequence |
| --- | --- |
| Byte-identical files share one `AGRMedia` with an `AGRCopy` for each account. [P1-M28](../phase-1/milestone-28-one-record-per-photo-architecture.md#effects-on-later-milestones) says to record their movement on the copies. | Two records never share an original digest, so a digest lookup finds no pairs. |
| Several accounts can hold one record. | Marking the whole record historical would also hide it from accounts that still have it. Track the state on each copy. |
| Search, similarity, Traverse, Ask, Status, Analyze setup, Index and corrections already skip `m.historical`. Nothing sets it outside tests. | Extend the existing rule. These readers cannot show historical records yet. |
| Capture order, the date tree, Google Photos order and the duplicate reports have no such test. | Add it to the rows, counts and selections together. |
| [Likely copies](../../../crates/library/src/duplicates.rs) in Update progress matches filename, kind, dimensions and capture minute across accounts through indexed keys. | Reuse the keys. The query omits pairs whose original digests differ, returns only one side, and covers updates only. |
| `rendition_digest` comes from either the stored download or a smaller preview, and nothing records which. | Equal values prove the same bytes. Different values prove nothing. |
| Import commits before Index creates photo vectors. | Similarity is often missing when a review opens. |
| [Canonical merge](../../../crates/library/src/imports.rs) recreates copies and deletes the retired record. | Decisions and historical state must be carried over explicitly. |
| Removal already keeps a thumbnail that another record uses. | No new asset work. |

## Matches

Compute matches when the owner opens the review, as **Likely copies** does today, and store none. Stored pairs would go stale after a merge, removal or metadata change and would miss vectors added later. Decided pairs drop out of the query, so an interrupted batch needs no resume state. The [movement contract](../../software-architecture.md#bulk-movement-between-accounts) follows this design.

Start from the items of one finished import, selected by account and export as **Duplicates** does, or from the items visited by one update session. The job's account is the initial destination and **All other accounts** the initial source. The owner can narrow the source or swap the two, because the destination may have been imported first.

For each item, look for copies in the opposite accounts in two ways:

1. The existing `match_utc` and `match_local` keys.
2. The same kind and capture minute, through the existing `agr_copy_capture` index. The index holds each record's effective time, so it only finds candidates. A corrected capture time can cause a miss. Items without a comparable instant can match only by the keys. Sources imported before the keys existed gain them when the same export is imported again.

Return a historical copy too, together with the active move that hides it, so a competing or returning transfer can be reviewed. Read at most eight matches per item and say when there are more. Neither lookup needs a new index.

### Match groups

Two capture times agree when they fall in the same second, or in the same minute when either comes from the Google Photos viewer, which [reports whole minutes](../../../src/viewer-details.js).

| Evidence | Group |
| --- | --- |
| Both accounts hold the same record | Clear. Labeled **Identical file**. |
| Same filename, kind, dimensions and capture minute | Clear |
| Same filename, kind, capture time and aspect ratio, at another size | Clear |
| Same filename, kind and capture time, with another aspect ratio | Review individually |
| Same kind, capture time and aspect ratio with different filenames, when neither item has a filename match | Review individually |
| Any listed pair whose stored bytes are equal, by original or rendition digest | Clear. Unequal digests prove nothing. |
| Capture time, similarity or filename alone | Not listed |

A pair is clear only when each side is the other's sole match across all accounts and neither has a conflicting decision. Narrowing the source account hides other matches from the list and does not make a pair clear. Every other pair is reviewed individually, including several plausible matches, a destination with competing sources, a source that already moved, and a move back to an earlier account.

Take filename, dimensions and time from a single source on each side, as the [viewer matching rules](../phase-1/milestone-10-update-library-architecture.md#match-viewer-items) require. Show similarity as supporting evidence and use it to order several matches. [`DISPLAY_CUTOFF`](../../../crates/domain/src/similarity.rs) was chosen for browsing and cannot confirm identity, so it never makes a pair clear. Show **Not indexed** when either vector is missing. Compare duration for videos. State that filenames match without showing them.

### Measurement gate

A bulk transfer can put tens of thousands of items in one job, and grouping needs both sides of each pair. Before building the interface, add a `transfers-scale` suite with 100,000 items in two accounts, 50,000 transferred items, bursts and shared capture seconds. Record cold and warm times for the first page, a later page, the total, and freezing every clear pair, with query plans and response sizes. Propose a warm p95 of at most one second for a page. Load the total separately so it never delays the rows.

If the target is missed, store the pairs for a job in the next schema version, with cleanup on merge and removal. Get owner approval before taking that path.

`transfers-scale` measured on-demand matches on 2026-12-23, on an Apple M5 Max with 128 GB of memory and a disposable Neo4j. A page is 48 items with their matches, rows and similarity scores. The first page also reads the job and the IDs of its first 12,000 items. Its photos have vectors, and the planner's statistics are as old as they are right after a large import. Cold means that the query caches were cleared.

| Read | Cold | Warm p50 | Warm p95 | Worst |
| --- | --- | --- | --- | --- |
| First page | 1.41 s | 101 ms | 131 ms | 145 ms |
| Later page | 615 ms | 31 ms | 38 ms | 51 ms |
| One step of the total (500 items) | — | 76 ms | 82 ms | 458 ms |
| Total and every clear pair (50,000 items) | — | 8.1 s in all | — | — |
| IDs of the other 38,000 items | — | 230 ms in all | — | — |

| Statement | Database hits | Response |
| --- | --- | --- |
| 12,000 item IDs | 312,006 | 444,021 bytes |
| Copies for 48 items | 5,738 | 28,629 bytes |
| Copies for 500 items | 46,979 | 220,201 bytes |

On 2026-12-23 the owner approved the target of a warm p95 of at most one second for a page, with matches found on demand. Every plan seeks an index, and the suite fails if one scans a label. The total is counted in steps of 500 items after the rows appear, and other Browse reads run between the steps.

## Decisions

Add an `AGRTransfer` record for each decision:

| Field | Content |
| --- | --- |
| `key` | Unique. Derived from the command key and the pair. |
| `kind` | `move`, `copy` or `distinct` (**Not a match**). |
| Source, destination | Media ID and account ID on each side. Both sides name the same media ID for an identical file. |
| `evidence` | The compared values, the match group and the originating job. |
| `decided_ms`, `ended_ms` | When the owner decided, and when an undo or a later move ended it. |

Index the source and destination media IDs. Add the constraint and indexes in the next schema version. P2-M20 or P2-M21 may take a version first, so choose the number when starting. Absent records mean everything is current, so the upgrade needs no backfill. Extend `db-upgrade`.

### Confirming

1. Opening the confirmation sheet freezes the pairs in memory, each with a digest of its compared values. **Confirm all clear matches** freezes every clear pair for the chosen accounts, loaded or not. The sheet states the count, the accounts, the effect, and how many sources have owner corrections, because those stay on the historical record.
2. The Browse worker, which already applies corrections, commits the pairs in chunks of at most 200. Each chunk follows [`correct`](../../../crates/library/src/corrections.rs): take the library lock, check the receipt, recheck, write, advance the visible revision and commit with a receipt.
3. The recheck requires both copies to exist, the source copy to be current, the compared values to match the digest, and no newer decision on the pair. Skip a pair that fails and report it. An individual decision may name a historical source. It ends that source's active move in the same transaction, so each copy has at most one active move out of it. The library revision is unsuitable for this check because a running import changes it constantly.
4. The same worker serves Browse, Search and Status reads, so queue one chunk at a time and let reads and **Stop** run between chunks. Show progress. After a stop, crash or restart, undecided pairs are still in the list. No job kind is added.

### Historical state

One function recomputes both flags from the active decisions for the affected media IDs:

- `AGRCopy.historical` is true while an active move names that record and account as its source.
- `AGRMedia.historical` is true when the record has copies and all of them are historical.

Existing tests of `m.historical` therefore stay correct for all accounts. Call the function in the same transaction from every path that can change the answer:

| Event | Effect |
| --- | --- |
| Move | End any active move out of the destination copy, then recompute both sides. The destination is always current afterward. |
| Copy, **Not a match** | Record the decision. State is unchanged. |
| Undo | Set `ended_ms` and recompute. The source becomes current and the pair returns to the list. An earlier move that this one ended stays ended, so undoing a move back leaves both copies current. |
| Import or update adds a copy | Recompute. A third account that imports the same file makes the record current there. |
| Known item reimported from an old export | The copy already exists, so its state is unchanged. |
| Canonical merge | Point decisions at the kept record before the old one is deleted, drop any that now name one record and one account on both sides, and recompute. The destination can merge into its own source, which turns the pair into an identical file. |
| Removal | Delete decisions that name the item, then recompute the other side. A source hidden by the deleted decision becomes current, and the removal sheet says so. |

A later update that visits the source leaves the decision in place. Derive **Seen again in** from an update receipt for that viewer item in a session created after `decided_ms`.

## Visibility

Put the rule in one shared query fragment with a `$historical` parameter and use it in every reader. An item is visible when the parameter is set or, for one account, that account's copy is current, or, for all accounts, the record is current.

| Reader | Change |
| --- | --- |
| Search, similarity, Traverse, Ask | Replace the fixed test. Add the copy test where an account is selected, including `scope_match` and the similarity fallback. Observed Next links in Traverse belong to one account, so test that account's copy at both ends. |
| Themes ([P2-M20](../../phase-2/milestone-20-theme-browser-architecture.md)) | Apply the rule to theme counts and items. |
| Capture order | Apply it inside the index scan, before `LIMIT`, so pages stay full. The timeline scans records across all accounts and applies the selected account nodes through `in_nodes`, so that test must match a visible copy for an account node and a visible record for **All accounts**. Otherwise a moved identical file would stay listed under its old account while the tree stops counting it. `seek`, `base` and `in_filter` share the test. |
| Date tree | Count visible copies for each account node and visible records for **All accounts**. |
| Google Photos order | See below. |
| Show in Browse, item details | A link to a hidden record opens its details with the badge and offers to show historical records. |
| Duplicates, likely copies | Skip historical copies. |
| Status, Analyze, Index, and Review in [P2-M24](../../phase-2/milestone-24-review-architecture.md) | Always exclude historical records. Add the copy test for account scope. |

**Selections decide what gets removed.** `count`, `base`, `resolve`, `date_counts`, `viewer_count` and `viewer_resolve` must use the same rule and parameter as the visible rows. Capture order resolves **Select all** in the database, so filtering only the rows would let a bulk removal delete historical records the owner never saw. `resolve` also adds explicitly selected IDs without checking any filter, so hiding historical records must drop them from the selection. Bind the parameter to the removal request.

Bind it to page cursors and the similarity snapshot, and restart from page one when it changes. Add it to Ask's `Scope`, which is already part of the answer cache key, because changing the filter leaves the library revision alone. A question keeps the value it was asked with.

**Gaps in Google Photos order.** A chain read covers at most 48 links and then continues with the next chain. Dropping hidden rows from that result could skip the visible remainder. Return hidden occurrences as position-only entries, advance the cursor over them, keep reading until the page has visible rows or the chain ends, and collapse each run into one gap row. Leave `AGR_NEXT` links unchanged.

### Effects on analysis

- Analyze reads descriptions of photos taken within an hour as supporting evidence. A source and its destination share a capture time, so one photo would support itself. Exclude historical records from that query. A confirmed copy keeps both records current and can still do this. That limitation remains.
- `analysis::current` has no historical test, so work queued before a move would still spend a call. Add the test there, so the item is skipped. Index already rechecks its scope. A Describe task already queued by the source account's own import finishes.
- Ask drops a finding when any photo it cites is outside the visible scope. A move can therefore hide a finding on a current photo that cites the source. The destination is the likeliest case, because the source is its nearest neighbor in time. Turning the filter on restores the finding, and analyzing the photo again replaces the evidence.

## Desktop

Follow the project-local [qt-ui-design](../../../.agents/skills/qt-ui-design/SKILL.md), [apple-design](../../../.agents/skills/apple-design/SKILL.md) and [qt-qml](../../../.agents/skills/qt-qml/SKILL.md) skills.

```text
Import or Update progress → Confirm moves and copies…
├── From [All other accounts] · To [this account] · Swap
├── To review · Decided
├── 4,812 clear matches            [Confirm all clear matches…]
├── Pairs: source and destination previews side by side
│   ├── Capture time, dimensions, accounts, why they match
│   └── Move · Copy · Not a match
└── Back to progress
```

- **Confirm all clear matches…** and a selection of clear pairs open one sheet that offers **Move** or **Copy**, with **Cancel** as the default button. Pairs outside the clear group have only their own buttons and join no batch.
- **Decided** lists decisions newest first and offers **Undo** for one row, a selection or all decisions in the current account filter, through the same frozen batch path.
- Returning to the job restores the filters, selection and scroll position.
- Title the menu command **Show historical records** or **Hide historical records** to match the current state, as macOS does for View menu items.
- Item details show **Historical record**, **Moved to** or **Moved from** with the account and date, a link to the other record, and **Undo**. When only one account's copy is historical, name that account.
- Rename the **Confirmed copies** heading in Update progress to **Identical items**. It lists shared records, which the owner has not confirmed as copies.

| State | Show |
| --- | --- |
| Loading, or total pending | Rows as they arrive, then the total. The window stays usable. |
| No matches | “No possible moves or copies found.” |
| No other imported account | “There is no other imported account to compare.” |
| Some pairs changed | How many were recorded and skipped. Skipped pairs return to the list. |
| Read or commit failed | Keep the rows and offer **Try again**. |
| Library read-only or upgrade pending | Disable the decision buttons and say why. |

### Affected modules

| Module | Change |
| --- | --- |
| New `crates/domain/src/transfers.rs`, `lib.rs` | Pair, match group, decision and command types, with grouping tests. |
| New `crates/library/src/transfers.rs`, `transfers/decisions.rs`, `lib.rs` | Match reads, decisions, undo and the historical-state function. |
| `crates/domain/src/library.rs`, `crates/library/src/neo4j/schema.rs` | Schema version, constraint and indexes. |
| `crates/library/src/` `imports.rs`, `updates.rs`, `removal.rs` | Recompute, merge and cleanup. |
| `crates/library/src/` `browse.rs`, `viewer_browse.rs`, `search.rs`, `similarity.rs`, `ask.rs`, `graph.rs`, `graph/evidence.rs`, `status.rs`, `analysis.rs`, `duplicates.rs` | The shared visibility rule. |
| `crates/domain/src/ask.rs`, `browse.rs` | The filter value in scopes and cursors. |
| `src/browse_worker.rs`, `src/browse_controller.rs`, `src/browse_controller/`, `src/graph_controller.rs`, `src/ask_controller.rs` | Review actions, chunked commits and the shared filter value. The review lives in `src/browse_controller/transfers.rs`. |
| New `qml/TransferConfirmation.qml`, `TransferPair.qml`, `TransferSide.qml`, `TransferDecision.qml`, `TransferConfirmationSheet.qml` | The review, its rows and its confirmation. |
| New `qml/HistoricalBadge.qml` | The **Historical record** label in every view. |
| `qml/ImportProgress.qml`, `UpdateProgress.qml`, `ImportDuplicates.qml`, `BrowseDetails.qml`, `BrowseRow.qml`, `BrowsePanes.qml`, `SearchContent.qml`, `GraphInspector.qml`, `AskCitation.qml`, `AskTurn.qml`, `MainWindow.qml`, `MainMenu.qml`, `RemoveItemSheet.qml`, `BulkRemovalSheet.qml` | Entry points, badge, history, gap rows, filter command and removal notice. |
| `scripts/test_suites.py` | `db-transfers`, `transfers-scale` and the new QML path. |

## Related milestones

- **P2-M20** is not built yet. On 2026-12-23 the owner moved the Themes part of the visibility rule and its checks there.
- **P2-M23** registers `confirm_moves_and_copies`, `confirm_clear_transfers`, `undo_transfer` and `show_historical_records` from the [action catalog](../../ux-actions.md#action-catalog).
- **P2-M24** uses the shared visibility rule and never reviews historical records.
- **P2-M27** includes transfer decisions and both historical flags in its corpus and restore comparison.

## Delivery order

1. Add the visibility rule, both flags and their readers with the flags set by fixtures. Cover selection and bulk removal first.
2. Add match reads and `db-transfers`, run the measurement gate and record the choice.
3. Add the schema version, decisions, undo, and the import, merge and removal hooks.
4. Add worker and controller actions with tests for stale pairs, stop and replay.
5. Add the QML review, sheet, details, gap rows and filter command, with Qt Quick tests.
6. Run the native walkthrough and required validation, and update the documentation.

## Validation

Use synthetic data only, with three accounts: a source, a destination, and one that shares a record with the source. Cover every [match group](#match-groups), both import orders, a partial source pass, a chain of moves, a move back, a destination that merges into its source, removal of either side, and a hidden run longer than 48 links. Change the library between freezing and committing, and lose a commit reply.

Run `db-transfers`, `transfers-scale`, `db-browse`, `db-search`, `db-index`, `db-graph`, `db-ask`, `db-status`, `db-analysis`, `db-import`, `db-update`, `db-removal`, `db-upgrade` and the changed desktop suites. Finish with `make check`.

## Documentation

The [product behavior](../../product-behavior.md#bulk-movement-between-accounts), [software architecture](../../software-architecture.md#bulk-movement-between-accounts), [information architecture](../../ux-information-architecture.md#other-destination-details), [GUI specification](../../ux-gui.md#importing-and-updating-the-library), [graph GUI](../../ux-graph-gui.md#browse-and-graph-links), [UX terms](../../ux-terms.md#destination-components) and [action catalog](../../ux-actions.md#action-catalog) describe this workflow. The [user guide](../../user-guide.md#moves-and-copies-between-accounts) explains how to use it, and the [test suite table](../../contribution-guide.md#test-data) lists its suites.
