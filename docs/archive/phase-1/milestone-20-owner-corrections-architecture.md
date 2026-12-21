# P1-M20 — Owner Corrections Architecture

Status: Done

Extend the library writer with a recoverable owner edit command. Project its effective values through existing readers and reconcile new Analyze findings with persistent claim slots.

## Runtime boundaries and correction command

- Define the command and validation in `agr-domain`. Implement writes, receipts, effective reads and schema work in `agr-library`. Keep task settlement in the existing `agr-workflows` Analyze path and selection, draft and async save handling in `agr-desktop`. [Runtime boundaries](../../software-architecture.md#runtime-boundaries)
- Submit the verified library identity, canonical media ID, command key, and the revisions of the targets displayed in the sheet. For an existing claim, include its durable slot and expected current version. For an entity edit, include the entity ID and expected revision of the affected entity or occurrence. Send a batch of typed field and claim changes for an atomic save. Validate supported predicates, value types, dates, target ownership and the full batch in Rust.
- Take the library write lock before checking receipts or target state. Replay the receipt for the same command key and payload, and reject reuse with different inputs. Check target revisions and membership before mutating. Reject missing, removed, merged or stale targets with enough state for the UI to reload. An unrelated commit elsewhere in the library can proceed independently.
- Store immutable owner input with its target, operation, typed value and time. Update current pointers, effective projections and affected revisions with the receipt in a single transaction. Publish refresh notifications after commit. Retry an uncertain save using the original command key and payload. [Writes and recovery](../../software-architecture.md#writes-and-recovery)

## Metadata and effective reads

| Field | Effective value and persistence |
| --- | --- |
| Title | Owner title, generated title, then capture time for display. Reuse the existing owner-title projection. |
| Description | Owner description before generated text for display and text matching. Keep the generated versions and video timestamps addressable by their original evidence IDs. |
| Capture time | Store the supplied precision and explicit offset when provided. Keep a local time without an established offset in the existing noncomparable group. Update indexed capture order for the media and its account copies together. |
| Place | Owner place before the current resolved capture place. Keep the supplied label distinct from source GPS and provider data. Show coordinates, precision and attribution only for the source that supplied them. |

Share the effective projection across Browse, Search and Traverse. Search ranks effective title and description and matches effective place and claims alongside the scoped imported captions it already supports. Reissue affected query pages and preserve selection by canonical ID when it remains visible. Refresh graph evidence against the committed revision. A corrected date affects chronological placement. Viewer adjacency still comes from verified account observations.

## Claim slots and Analyze

- Reuse the current claim graph and history links. Replace appends an owner claim version in the same durable slot. Reject appends a current owner decision that suppresses the slot and appears in correction details without emitting an effective relationship. Add makes an owner-controlled slot with its own ID. Store owner evidence and predecessor links in the same commit as each version change.
- Distinguish persistent slot identity from the extraction key. The existing Analyze key uses predicate and kind with subject and primary citation offsets for most claims. A rerun can move those offsets or change generated text versions. Match exact compatible anchors within the same source version first. Across versions, require a unique supported occurrence match using the media, predicate, subject identity and distinguishing evidence. Use stable entity IDs for identity. If the occurrence could match an owner-controlled slot and a distinct occurrence cannot be established, retain it as unresolved. Exercise two occurrences with the same object label and changed citation offsets.
- Classify a validated AI candidate under the write lock using the latest owner decision. Agreement adds no competing value. For a disagreement in a controlled slot, group by slot and normalized typed value or entity ID and retain each distinct supporting observation. An empty or partial rerun keeps owner-controlled slots. Publish independently supported claims normally. Expose disagreements and unresolved occurrences through their evidence views. Keep them out of effective text, graph, theme and answer reads.
- Keep saved unresolved evidence reachable through the current decision when the owner edits the same slot again. Carry disagreements forward when they still disagree with the current value. Validate new event-place findings against the effective event after applying existing finding edits in the same save.
- Keep Analyze extraction on the existing generated text, video evidence and source metadata contract. Owner-edited title and description are display and retrieval inputs. Capture-time and claim edits can still change the nearby evidence selected for Analyze. Before publication, compare the saved request's actual input signature and lease. If those inputs still match, route valid findings against the current owner decisions even when the edit occurred during the call. When inputs changed, discard the stale output and leave the item eligible for a later Analyze run. Settle a dispatched attempt once under the existing accounting rules. [Analyze publication](milestone-15-analyze-architecture.md#publication-and-invalidation) · [Recoverable AI tasks](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md)

## Entity edits, merge and removal

- Rename by appending an authoritative display-name version on the entity ID. Retain the prior names and evidence in history. Separate by creating a distinct entity and appending an owner-controlled claim version for the selected occurrence that points to it. Persist the separation so automatic grouping cannot silently rejoin the occurrence. The writer checks the affected IDs and revisions and refreshes dependent items.
- Extend the viewer-to-canonical merge path before its existing analysis cleanup runs. Transfer owner field versions, decisions and the evidence and predecessors needed to resolve their history. Preserve distinct occurrences, coalesce compatible decisions, and check for conflicting owner decisions before retiring either ID. For conflicting changes, roll the import batch back to its checkpoint and save a pending conflict keyed to the import and record pair. The picker binds its choices to the current versions. Retry reads those choices under the writer lock and stops again if either record changed. Fence drafts and callbacks for a retired ID.
- When the merge would create its canonical record in the rolled-back batch, identify the proposed survivor by its verified Takeout digest and bind the choice to the existing records that contributed to it. Carry unresolved findings and their citations onto the survivor and link them to the current decision when compatible slots coalesce. Canceling the import discards its pending merge choices.
- Extend removal within the same transaction to purge item-owned field edits, claim history, decisions, receipts containing private edit data, and associated findings and evidence. Preserve evidence supported independently by surviving items and preserve shared entities. Remove any private support that names the removed item from a shared entity's name history. Retain spent-attempt accounting and existing suppression keys. Replays against the deleted media ID fail, and reimport creates a fresh item. [Removal and reimport](milestone-11-removal-and-reimport-architecture.md)

## Invalidation and upgrade

- In the correction transaction, invalidate affected effective text and graph projections and advance the visible revision used by Search, Traverse and similarity snapshots. Fence tasks whose actual inputs changed. Recompute applicable results from current evidence. Reuse pixel-only vectors when the retained thumbnail input and encoder profile still match.
- P1-M38 and P1-M22 will bind themes and answers to the effective version IDs and relevant query revision. P1-M25 will check the current owner decision at Review commit. Keep this milestone's invalidation contract on the existing write path.
- Base the additive migration on schema 13. Back up and pause writes under the existing upgrade protocol. Preserve generated text, claim and media IDs, account copies and embeddings. Existing records without edits read through the default fallbacks. Preserve any existing owner origins and rejection flags used by readers. Verify restart and retry with interrupted upgrade fixtures. [Writes and recovery](../../software-architecture.md#writes-and-recovery)

## Desktop delivery

- Register one [Correct details… action](../../ux-actions.md#action-catalog). Open the window-attached sheet from the Browse and Search item toolbar and from Traverse details for a media node or the media that owns the selected claim. For a claim, focus its row. Resolve ambiguous targets through an explicit media selection.
- Show the target item and current source, then the metadata fields and editable findings. Keep Cancel as the safe default. Enable **Save corrections** when the draft has valid changes. Validate beside the field. Keep the draft and show a retry state while the save outcome is uncertain. If the target changed, show the current state before the owner can resubmit. On success, refresh the initiating view and restore focus to the invoking control or its nearest surviving equivalent.
- Open **Resolve corrections…** from the stopped import in **Problems**. The dedicated sheet lists both values for each conflict and saves the selected side for the next resume.
- Use the existing **Owner correction · authoritative** label, **Competing findings** and **Claim history** disclosures. Show a rejected decision in the owning item's findings so its evidence remains reachable after the relationship disappears. Reuse the current bounded evidence paging and app sheet styling. [Main GUI](../../ux-gui.md#search-browse-and-graph) · [Traverse evidence](../../ux-graph-information-architecture.md)

## Delivery and validation

1. Add the typed contract, schema upgrade, receipt-backed writer and effective metadata projections. Prove capture placement, concurrency and replay on disposable data.
2. Add slot reconciliation, competition, and the merge and removal hooks. Exercise scripted Analyze publication in both race orders with real saved evidence. Run the approved entity and merge cases.
3. Wire the shared sheet and existing read surfaces. Verify refresh and errors with the Browse, Search and Traverse Qt Quick suites and short Peekaboo walkthroughs.
4. Run `make check` and the affected disposable suites selected from `make test-list`, including upgrade, import merge, removal, analysis, Browse, Search, Traverse and Index. Include relevant Describe, place and Update fixtures for precedence. Record reports and native evidence against the [completion checklist](milestone-20-owner-corrections-overview.md#completion-checklist).
