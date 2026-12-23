# P2-M19 — Status architecture

Status: Done

Reuse canonical library items and current processing eligibility rules for a revision-bound Status dashboard. Integrate the two views with the desktop shell and account-scoped job setup routes. Deliver after P1-M20 so coverage reflects effective owner corrections and their invalidation rules.

[Overview and owner decisions](milestone-19-status-overview.md)

## Navigation and layout

Add `open_status` to the main-window action catalog, native menu and destination list in `qml/MainWindow.qml`. Place Status immediately above Settings, including in the collapsed navigation rail. Reuse the 44-point `WorkspaceViewBar` in the side bar with bitmap buttons for Overall and Per-account. Both views use the content pane with the list pane and side panel hidden. Open Overall on first entry and retain the last view within the same library session.

```text
Navigation    Status views    Content pane
──────────    ────────────    ─────────────────────────────────────────────
Search        [Overall]       Overall                 Updated just now [↻]
Browse        [Per-account]   Unique library  Total  Waiting  Described ...
Traverse                      ─────────────────────────────────────────────
Import                        Account ↑  Total  Waiting  Described ... Actions
Update                        account-a 12,400    4,000     11,800 ... [icons]
Index                         account-b  8,200    1,050      8,200 ... [icons]
Analyze
Review
Status
Settings
───────────────────────────────────────────────────────────────────────────
Activity / Jobs / Problems
```

Keep the unique library summary fixed outside the sortable account rows, with matching column headings and an explanation that shared items appear in multiple account rows. Default to Account ascending. Sort counts numerically (Indexed by indexed photo count), allow either direction, and use stable account ID as the final tie-breaker. Display the sort direction. Select or activate the account name to open Per-account for that stable ID. Activating a task button acts on its own row and leaves account detail navigation independent. Keep long account addresses readable through the existing account-label convention and access to the full address.

Per-account places the account selector above scrollable cards in this order: Library, Descriptions and places, Analysis, Indexing. Select the first account in table order if entering directly without a prior valid selection. Preserve the selected ID across reordering. If it disappears, select the next valid account and make the change visible. Show the same counts as Overall for the selected account and revision. Use a two-column card grid when space permits and stack cards at narrower content widths. Keep the selector and refresh status visible above the scrolling content.

Reuse the project's dark palette, system font, card surfaces, bitmap assets, and focus behavior. Align locale-formatted numbers on the right and keep table headings visible when scrolling. Allow horizontal scrolling when columns cannot fit, including the actions column. At the minimum 1500 × 900 logical-pixel main window size, keep both views usable with either bottom pane state and navigation width. Place each task's coverage, explanation and action together. Express coverage with counts and explicit denominators alongside bars. Provide textual loading, stale, unavailable, and zero-denominator states. Use existing button sizing, visible focus, accessible names including account and task, and tooltips. Follow the [GUI specification](../../ux-gui.md) and bundled HIG [Lists and tables](../../../.agents/skills/apple-design/references/hig/lists-and-tables.md), [Sidebars](../../../.agents/skills/apple-design/references/hig/sidebars.md) and [Loading](../../../.agents/skills/apple-design/references/hig/loading.md) guidance.

## Coverage contract

Use distinct `AGRMedia` IDs and `AGRCopy` membership by stable account ID. Count canonical current photos and videos once per account and once in the unique library scope. Include durable `AGRAccount` records with zero current items, including an account whose first import is in progress. Exclude removed items, suppression markers, and historical items. Use the same current-library visibility rule as Browse. An item with missing membership still belongs to the current unique library scope if retained as a visible item. Surface missing provenance as unknown. The unique library row is computed directly from media IDs, since account totals can overlap.

Derive these item flags from current effective data and input revisions.

| Field | Rule |
| --- | --- |
| Total | Current local photo or video in the scope. |
| Text complete | Effective nonblank title and description from current text or owner corrections, with current rendition and frame evidence for videos under the Describe/Analyze contracts. |
| Place settled | Effective nonblank owner or current resolved capture place, current verified absence or no-match outcome, or current explicit per-item skip. An outstanding required lookup with no effective place remains unresolved. |
| Described | Text complete and Place settled. |
| Analyzed | A successful current analysis of eligible current description evidence, including a successful empty result. Reuse the publication marker and invalidation rules. |
| Indexed | A photo with a current compatible embedding under the Index coverage predicate. |
| Waiting | Described is false, Analyzed is false, or the item is a photo and Indexed is false. Count each item once. |
| Fully processed | Total minus Waiting. A video needs Described and Analyzed only. |

Keep dashboard completion and actionable job scope explicit. `analysis.rs::DESCRIBED` qualifies generated description evidence for Analyze, and `WAITING` selects unfinished analysis. Capture-place completion is an additional dashboard requirement. A photo with valid analysis evidence can be eligible for Analyze while its place remains unresolved. Owner-visible text alone may be insufficient for the current analysis input contract. Share the actual evidence eligibility, analyzed-description marker and invalidation logic, including P1-M20 corrections, with Analyze's estimate and frozen work set. Recheck parity against the delivered P1-M20 code before implementation since it is still active. An item can have a successful current analysis while Described is false because a place is pending. Count current effective triples separately for the zero-triple breakdown, including effective owner findings and excluding rejected or superseded claims. Count only analyzed items with zero current effective triples in that breakdown. A failed or stale analysis with no claims remains unfinished.

Reuse `similarity.rs::current_embedding` and its compatible-thumbnail and scope predicates. Indexed coverage is independent of Describe and Analyze. Split unindexed photos into eligible and unavailable under the existing Index estimate rules. A missing or incompatible thumbnail contributes to unavailable when the photo needs indexing. Database thumbnail metadata establishes estimate eligibility, and actual retained-file checks remain part of Index. Report this distinction in the card and avoid a filesystem scan for every dashboard refresh. Encoder availability is a setup prerequisite, separate from the counts. Show no photos as **No photos to index** with an unavailable percentage and zero counts.

Per-account count details follow these identities:

- Total = photos + videos = Waiting + fully processed.
- Described waiting = Total − Described. Analyzed waiting = Total − Analyzed. Index waiting = photos − Indexed. Their sum can exceed Waiting.
- Show missing text and unsettled place counts separately, with their possible overlap. Place breakdown uses mutually exclusive saved, unavailable (verified no GPS or no match), skipped, and unresolved outcomes. Within unresolved, distinguish known pending lookup from missing historical outcome evidence when available.
- Divide unfinished analysis into eligible for waiting-item Analyze and currently ineligible. Explain the prerequisite using the existing evidence rules. Show the zero-triple subset of Analyzed separately.
- Index waiting = eligible unindexed photos + unavailable unindexed photos. Described and Analyzed use Total as denominator, and Indexed uses photos. A zero denominator displays an em dash and an explanatory label instead of a percentage.

For the source breakdown, derive flags from account-scoped `AGRSource` records linked to each canonical item. Classify each account/item pair into Import only, Update only, both, or unknown. Reuse `coalesce(s.kind, 'takeout')` for legacy Takeout sources. Show unknown when neither recognized source kind is present. Count each item once per category, so the four source counts sum to that account's Total. These counts describe retained provenance and can differ from historical job totals after retries, merges, removal or reimport.

## Analyze and web-supported triples

For each retained item's current effective AI-origin claims, count distinct subject key, predicate, and value key, using the same tuple identity as Analyze's publication statistics. An absent entity subject denotes the owning media item. Sum the item counts once per account membership and once per unique library item. Exclude rejected, superseded, and owner-origin findings. Retiring or removing claims changes the current totals. Keep the existing zero-triple analyzed-item count independent of this metric. Derive counts in the guarded aggregate before expanding account memberships.

Expose the web-search triple count as an optional numeric value until P2-M21 implements web research. P2-M21 will count the subset of those Analyze tuples with at least one current effective published claim citing verified WebFinding evidence, deduplicating multiple web citations and claims for the same item and tuple. The web count then becomes numeric, including zero when no eligible web evidence exists. No provider, evidence schema or guessed web provenance is introduced in P2-M19.

Add numeric Analyze triples and Web triples columns after Analyzed, with missing web counts displayed as an em dash. The Analysis card shows the same counts and the planned P2-M21 state. Retain horizontal scrolling and the pinned unique library summary.

## Takeout inventory observations

Use the existing bounded verified Takeout inventory in `agr-takeout` and the import start path in `agr-workflows`. Count each eligible-scope file entry once, including album copies and media that later fail to decode. Exclude JSON sidecars, directory markers, unsafe entries, Trash and Locked Folder according to the existing Import policy. Classify recognized photo and video filename extensions case-insensitively, with all other candidate files reported separately. This requires no additional source pass or decoder invocation.

Persist the photo, video, and other counts, time of the scan and visible library revision as optional properties of the immutable `AGRImport` session at start, atomically with its account and source fingerprint. Advance the visible revision because a new scan appears in Status even if this export's files are already represented in the library. Replaying an accepted start or resuming its checkpoint retains the original inventory record. Existing sessions without count properties remain unknown. Show the latest recorded scan per account ordered by its committed inventory revision. Keep historical scan records when visible Import History entries are hidden. Include the scan in the account snapshot under the same revision fence. Show file counts separately from the local canonical item counts, with no unique-library aggregate across exports.

## Capture-place outcomes and compatibility

The current writers bind `place_input` and save `capture_place_revision` on verified absence or a settled lookup in `crates/library/src/places.rs`. Import's **Continue without capture places** marks the job and deletes pending place work. Turning off lookups for a job can also bypass planning. Neither path reliably records a per-item skipped outcome. A matching nonempty item/input revision is required to recognize a verified historical outcome. Current settings, job completion, null place text and absence of pending work alone cannot establish historical completion.

Make the owner-approved skipped-place count implementable by persisting an explicit outcome bound to the current item and place input, using the existing library writer and versioned schema conventions. Record disabled-on-entry skips for verified items as they commit and Continue-without-place skips for the affected current pending items in the same transaction that settles the job decision. Subsequent batches use the recorded job preference. Preserve effective saved places and verified unavailable outcomes. Keep provider failure, interruption and unattempted work unresolved. Apply the existing input-binding priority, merge and removal rules to the new outcome. A new place input invalidates an earlier skip. An enabled revisit can plan lookup again according to existing retry policy, and a newly settled outcome supersedes the skip. Preserve the current no-match retry policy and distinguish a pending required retry from an already settled unavailable outcome. Record changes to the coverage-visible state in the library revision.

Use the same rules for eligible Update work. A missing provider configuration or unavailable service is a blocker unless the existing workflow records an explicit owner choice to skip. Never synthesize an owner choice from a disabled runtime dependency. Backfill only outcomes with verifiable current item/input evidence. Leave older ambiguous items unresolved with a clear explanation that their place completion could not be verified. Include upgrade and reopen fixtures if new persisted fields require a schema change.

## Library and desktop interfaces

- Add a focused Qt-free coverage read in `agr-library` (for example `status.rs`) with typed counts and account IDs in the existing domain/library boundary. Return one snapshot containing the unique summary, ordered account summaries and detail breakdowns. Keep the DTO numeric and independent of localized display strings. Reuse existing query fragments in `analysis.rs`, `similarity.rs`, `browse.rs` and corrections. Factor shared predicates when needed to prevent eligibility drift without weakening existing callers.
- Aggregate per-item flags before expanding distinct account membership, using existence checks for sources, claims and embeddings. Obtain one row per account plus the unique library aggregate and zero-item accounts in a bounded number of guarded reads, independent of account count. Avoid per-item DTOs, one query per account, optional-join fan-out, or transferring individual claims or embeddings to the desktop. Handle empty aggregate sums as zero and validate count invariants.
- Use the existing `Browse::query` database/library/schema guard and `Browse::consistent` revision fencing or an equivalent guarded reader. `consistent` can return a final observed value with different `started` and `observed` revisions after its retries. Accept a complete snapshot only when those revisions agree and the binding and request generation remain current. Reject a result older than a revision already observed by the controller. Clear data on library identity change. Do not hold the shared write lock while computing dashboard counts.
- Audit all coverage-affecting writes for atomic visible revision advancement. In particular, account creation in `imports.rs::start_import` and skip settlement in `places.rs::skip_import_places` currently need attention because their changes can become visible to Status independently of media creation. Verify source attachment to an already-held item, updated import prerequisites, place binding/retry/outcome, Describe/Analyze/Index publications and invalidation, canonical merge, removal, reimport and M20 corrections. Count only committed library changes. Job-only transitions update the job presentation separately.
- Add a background reader/controller following `browse_worker.rs` and `browse_controller.rs` lifecycle and binding patterns. Refresh on entry, on committed revision changes while visible and on explicit Refresh. Reuse the existing revision polling/notifications and bound the work to one in-flight snapshot and one coalesced pending refresh. Avoid full aggregation on unchanged polls, repeated selection changes or sorting. Job/session progress uses the existing queue state and account scope rather than forcing count queries on each progress update.
- Model loading, ready, refreshing, stale and unavailable states explicitly. During initial load show a progress indicator and no fabricated zeros. On a same-library refresh or failure retain the last internally consistent snapshot with its last-successful time and a visible updating or stale label. Offer retry. Empty-library and empty-account states are successful reads. With no accounts, Overall shows the zero library summary and an invitation to open Import Photos. Per-account shows the empty state without an invalid selector or cards belonging to another account. Invalidate displayed data and pending routes on disconnect, replaced database, or changed library binding. Preserve view, sort, selected account, scroll position and focus when refreshing rows; apply results atomically across both views.

## Task routing

Extend existing setup/progress routes in `qml/MainWindow.qml` and job/controller interfaces with an explicit optional account target. Enable setup from a successful snapshot at the latest known revision, and clear the snapshot and timestamp as soon as any Browse read detects a different library. Resolve the target and its eligibility against the current snapshot before applying the handoff. Keep account IDs stable and use validated account addresses for Import's text field. Re-estimate in the destination, bind each estimate reply to the selected scope and wait for confirmation through the normal setup controls. If the account has disappeared or is absent from a setup's eligible-account list, explain that and keep the requested scope invalid until explicitly changed. Avoid silently falling back to All accounts or an unrelated account.

| Bitmap button | Destination and scope |
| --- | --- |
| Import | Import Photos with the selected account filled in. The owner chooses the export and import options. |
| Update | Update · New update with the target account displayed. Respect the completed-import prerequisite and require a verified or explicitly confirmed browser account and an eligible starting photo. |
| Analyze | Analyze · New analysis, selected account, Waiting items. Respect evidence eligibility and AI call budget. |
| Index | Index · New index, selected account, waiting eligible photos. Respect encoder and thumbnail availability. |
| View progress | Existing job or update-session progress route using the exact job ID. |

`showImport`, `showIndex`, `showAnalysis` and the Update view routing currently open/reset setup state in different ways. Apply the account context when the destination component is ready, including when it was already open. Cover initial selection, estimate requests, delayed replies and existing drafts. Preserve unconfirmed start requests and their immutable account, scope and limit. When a conflicting pending start exists, surface its retry/progress path rather than overwriting it. Navigation starts no work and performs no account confirmation.

Update setup currently derives its account from the viewer. Carry the intended account through the setup/browser handoff so an already-open different-account photo cannot become the starting item accidentally. Display both the requested and open account when they differ and guide the owner to switch accounts. Keep viewer document verification, explicit confirmation for unclear accounts, imported-account eligibility, foreground writer availability and explicit slideshow start/resume checks in the existing workflow. Clear the target on deliberate departure or explicit selection of another account.

Keep source-maintenance shortcuts available when all known items are processed. For a new account with no completed import, the Update shortcut can open setup to explain the prerequisite. Analyze and Index reflect eligible work, with visible reasons when none is actionable or counts are stale. List matching active, queued and stopped jobs with the shared job labels for kind, scope, status and blocker reason. Resolve each progress link by exact job ID against the current queue. Review coverage can extend Status when P2-M24 delivers Review.

## Delivery sequence

1. Reconcile the count and eligibility contract with delivered P1-M20 writes. Establish persisted capture-place outcomes, upgrade policy and visible revision coverage before relying on the aggregate.
2. Implement the aggregate reader and typed snapshot. Verify deterministic disposable database fixtures and exact parity with the existing Analyze and Index estimates. Register a focused `db-status` suite (proposed ID) in `scripts/test_suites.py` and its affected paths.
3. Implement the revision-bound desktop controller, menu and destination, Overall table and Per-account cards. Register QML components and bitmap resources in `build.rs`, reuse existing shell components, and register component identifiers in the UX glossary. Add focused Qt Quick coverage for the new views and shell behaviors.
4. Implement account-scoped setup handoffs and progress routing. Verify against delayed/failed estimates, transferred account membership, mismatched browser account and pending starts.
5. Measure deterministic aggregate reads at representative subscales and the approximately 100,000-photo target with representative videos, multiple accounts and overlapping membership. Report fixture distribution, query count, cold/warm elapsed time and behavior during committed writes. Inspect query plans for fan-out and ensure refresh runs off the UI thread without blocking navigation. Use measured baselines to propose a latency budget under [P2-M27](../../phase-2/milestone-27-scale-and-recovery-architecture.md). Full-size live workflow and accessibility/keyboard verification follow the [owner-approved P2-M28 deferrals](../../contribution-guide.md#test-scope-by-milestone).
6. Run applicable `make test-quick`, focused desktop and database suites, `make check`, build and QML lint, and short native Peekaboo walkthroughs. Record private suite reports, actual measurements, and explicitly blocked or deferred checks in the overview before milestone closeout.
