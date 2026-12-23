# P2-M19 — Status

Status: Done

Provide an account-level dashboard of local library coverage and remaining processing work. Add **Status** immediately above **Settings** in the navigation sidebar, with **Overall** and **Per-account** views in a narrow bitmap view bar.

Plan: [Architecture](milestone-19-status-architecture.md) · [Phase 2](../../phase-2/phase-2.md#p2-m19--status)

Continued from [P1-M40](../phase-1/phase-1.md#p1-m40--status).

## Owner decisions

The owner defined this milestone on 2026-12-20 and scheduled it after P1-M20.

- Use **Item** for a photo or video. Count both kinds together for Total, Waiting, Described and Analyzed. Indexing covers photos under the existing P1-M18 scope.
- **Total** counts items currently held in the local library. Combine the proposed Total and Imported columns, and show the Import and Update source breakdown in the account details.
- Count a shared item once in each account holding it. Show a separate unique library total across accounts.
- **Waiting** counts distinct items with any applicable processing stage unfinished. Show per-stage waiting counts in the account details.
- **Described** (A) requires a title and description, and a resolved, legitimately unavailable or intentionally skipped capture place.
- **Analyzed** (B) includes successful current analysis with zero supported triples. Show these items separately in the account details.
- **Indexed** (C) counts photos with current valid embeddings. Videos have no indexing requirement.
- Bitmap task buttons open existing account-scoped setup views and select waiting work where supported. The owner explicitly starts the job or update. For items missing descriptions or places, use Import and Update to revisit their sources.

- Record the photo and video file counts from each verified Google Takeout inventory before the first media batch. Status displays the latest recorded scan for each account, including when its import is still running or stopped. Preserve earlier scan counts on their import records. Count separate files, including repeated album copies, using recognized filename extensions within the existing Import scope. Show other file entries separately. The unique library counts continue to describe retained canonical items.

- Show the count of current effective Analyze triples and a separate web-search triple count in Overall and the Analysis card. Count distinct subject–predicate–object tuples for each retained item using the Analyze job's tuple identity. Exclude rejected, retired and owner-authored findings. Web-search triples are a subset of Analyze triples whose effective claims cite verified web evidence when P2-M21 delivers that provenance. Until then show an em dash or the planned state.

## Scope and prerequisites

Deliver after P1-M20, using the local library and the existing Import, Update, Analyze and Index workflows. Status reports committed coverage of retained items. It cannot determine the size of the remote Google Photos collection or establish that every remote item has been imported. Job history and active progress remain in the existing job views. Review coverage and automatic follow-up jobs belong to their later milestones.

## Overall

Show a sortable table with one row per account and a distinct **Unique library** summary row. Proposed column names and example values (illustrative):

| Account | Total | Waiting | Described | Analyzed | Analyze triples | Web triples | Indexed | Takeout photos | Takeout videos | Actions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| account-a | 12,400 | 4,000 | 11,800 | 9,100 | 42,000 | — | 8,900 / 12,000 | 13,000 | 450 | Import · Update · Analyze · Index |
| account-b | 8,200 | 1,050 | 8,200 | 7,500 | 35,000 | — | 7,600 / 8,000 | 8,500 | 250 | Import · Update · Analyze · Index |
| Unique library | 20,100 | 4,900 | 19,500 | 16,200 | 75,000 | — | 16,100 / 19,500 | — | — | |

The local coverage columns count items, with Indexed showing photos. Analyze triples and Web triples count distinct tuples attributed to current retained items. The web subset displays an em dash until P2-M21 delivers web evidence. The table scrolls horizontally when additional columns do not fit. Takeout columns count files in the latest scan for each account. Use an em dash for accounts with no recorded scan and in the unique library summary, since file counts from separate exports can overlap. Sort Takeout counts numerically, with unknown counts last. The unique library summary counts distinct canonical items across accounts and stays visible when sorting. Provide the photo denominator for indexing coverage in the table and the account cards. Use bitmap icons with account-specific tooltips for the action buttons. Activating the account name opens Per-account with that account selected. Default to account-name order and retain the selected sort while the dashboard refreshes. Show the time of the last successful coverage read and a Refresh control. Keep the bottom pane available for job activity and problems.

## Per-account

Place an account selector above the cards. Show the same counts calculated for the selected account, with these additional details:

- **Library** — Total, photo and video breakdown, Waiting, fully processed items, and distinct items sourced from Import only, Update only, both, or unknown. Include shared items in the account's counts. Show latest Takeout photo files, video files, other files, and scan date or a no-recorded-scan state.
- **Descriptions and places** — Described coverage, missing titles or descriptions, saved places, verified unavailable places, intentionally skipped places, unresolved lookup work and unverified historical outcome evidence, and Import and Update buttons.
- **Analysis** — Analyzed coverage, waiting items eligible for Analyze, waiting items requiring description evidence first, current analyzed items with zero supported triples, the current Analyze triple count, the web-search triple count (planned for P2-M21), and an Analyze button.
- **Indexing** — Indexed photos out of total photos, photos waiting for indexing, eligible photos and photos with unavailable or incompatible thumbnail metadata, and an Index button. Show when the account has no photos.

Use numeric counts and progress bars with explicit denominators. Show the distinct number of items waiting and explain that per-stage waiting counts can overlap. Coverage describes saved results. Eligible work describes what the current setup can process, so a pending place need not prevent Analyze and a photo can be indexed before it is described. Show active jobs, blockers, and **View progress** for the relevant job or update session. An empty account has zero counts, while unverified or unavailable counts have an explicit state. Use an em dash for percentages with a zero denominator.

## Acceptance fixture

Use a small library with at least the following five current canonical items, one shared across accounts. Give both accounts distinct source records for the shared photo. The fixture deliberately exercises independent stages and a successful zero-triple analysis.

| Item | Accounts | Described | Analyzed | Indexed |
| --- | --- | --- | --- | --- |
| Shared photo with settled place and zero-triple analysis | A, B | Yes | Yes | No |
| Photo with texts and pending place | A | No | Yes | Yes |
| Video without current frame evidence | A | No | No | — |
| Fully processed video | B | Yes | Yes | — |
| Photo without text | B | No | No | Yes |

Expected aggregate results at the same revision:

| Scope | Total | Waiting | Fully processed | Described | Analyzed | Indexed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A | 3 | 3 | 0 | 1 | 2 | 1 / 2 |
| B | 3 | 2 | 1 | 2 | 2 | 1 / 2 |
| Unique library | 5 | 4 | 1 | 2 | 3 | 2 / 3 |

The zero-triple subset includes the shared photo in each account and once in the unique library. Add fixtures covering empty accounts and source overlap, rejected claims, stale inputs, verified absent places, skipped places, unknown legacy outcomes, and unavailable thumbnails. Compare eligible counts with the existing job estimates before and after each committed change.

## Takeout inventory coverage

The first import pass already builds a verified inventory from the selected extracted folder or archive parts. Count file entries after sidecar association and existing Trash, Locked Folder and unsafe-entry exclusions, before media decoding or batch commits. Classify recognizable photo/video filename extensions case-insensitively and retain an other-file count for unrecognized entries. Damaged, oversized or duplicate media files within the import scope still count. The recorded total describes the selected files and can differ from retained items or from the remote library.

## Completion checklist

- [x] Verify Analyze triple totals for overlapping accounts, repeated claims with the same tuple, effective owner corrections, rejected and retired claims, and removed or historical items. Verify the pending web count, sortable Analyze column and account details. P2-M21 owns the numeric web count once web evidence ships.

- [x] Verify folder, multipart ZIP and TGZ counts, including repeated files, malformed media, unknown extensions, excluded folders and sidecars. Verify each verified start records photo and video counts before any media commit. Verify immutable replay/resume, a later scan replacing the displayed values, older unknown scan states, and Status sorting and account detail presentation.

- [x] Verify exact account and unique counts against the acceptance fixture, including overlap, media kinds, current-library visibility, source coverage and empty accounts. Check every count invariant and zero denominator.
- [x] Verify current effective texts and video evidence, settled/unavailable/skipped/unresolved places, current and zero-triple analysis, stale results, owner corrections, current embeddings, missing thumbnail metadata and video indexing exclusion. Match actionable counts to Analyze and Index eligibility independently of dashboard completion.
- [x] Verify skip persistence on disabled import lookup and Continue without capture places, enabled revisits, changed place inputs, source attachment and canonical merges, and upgrade/reopen with older ambiguous data. Confirm required resolution remains retryable after a blocked lookup.
- [x] Verify revision advancement and counts after partial commits, account creation, successful jobs, failures, stop, resume, cancel, source attachment, removal, reimport, merge and owner corrections. Exercise reads during committed changes, continuous changes that exhaust retries, delayed responses, reconnect and replaced library. Verify that a stale or unavailable read cannot display fabricated zero counts or act on a different library.
- [x] Verify Overall sorting by numeric values and account labels, pinned unique summary, account name navigation, selector and card count consistency, zero/empty/loading/stale states, focus and scroll retention on refresh, and layout at the minimum window size with the navigation and bottom panes expanded and collapsed.
- [x] Verify account-specific buttons, scope handoffs and waiting defaults, setup estimate parity, account disappearance, mismatched Google Photos browser account and imported-account prerequisites, pending start recovery and progress routing for multiple matching jobs. Confirm that navigation alone starts no job, update or account confirmation.
- [x] Measure the dashboard aggregate on deterministic synthetic libraries at representative subscales and approximately 100,000 photos with representative videos and account copies. Record query counts, timing and responsiveness during writes. Defer full-size live validation and the exempt keyboard/accessibility tests to P2-M28, following the owner-approved validation scope.
- [x] Run applicable [required validation](../../contribution-guide.md#required-validation), [Qt Quick checks](../../contribution-guide.md#qt-quick-validation), and short [Peekaboo checks](../../contribution-guide.md#gui-verification-with-peekaboo). Record the evidence, blocked checks, and explicitly deferred coverage.

## Implementation evidence

Development began against a P1-M20 snapshot and was integrated on the completed P1-M20 code. Status uses a domain snapshot, guarded aggregate library reads and the existing Browse worker's library session fence. The explicit skipped-place input is an optional media property. Historical items with insufficient evidence remain unresolved.

- **Database.** The exact overlap/estimate fixture passed, including a revision change between the guarded read and its fence, with report `target/test-runs/run-4h5xn0mo/report.json`. The receipt recovery (3), analysis (5), removal (3), and correction (3) scenarios passed in `target/test-runs/run-hmp28245/report.json`. Reimport of an unchanged existing account initially advanced the visible revision unnecessarily. The corrected Import and place suites passed all five scenarios in `target/test-runs/run-t73t6_so/report.json`. Index's vector rebuild scenario failed during the parallel run and passed in isolation in `target/test-runs/run-zedjm9yv/report.json`.
- **Scale.** The fixture holds 100,000 photos, 1,000 videos and 111,100 account memberships across five accounts. The guarded coverage read took 1,443 ms cold and 731 ms warm with two aggregate/metadata queries plus the revision fence. The reader runs on the background thread. Report `target/test-runs/run-aryl7rr5/report.json`.
- **GUI.** Peekaboo on the disposable synthetic library verified Overall and Per-account rendering at the minimum window width, account-row navigation and the selected-account Import Photos handoff. Classic capture provided the verified window screenshots. Both synthetic app instances and servers were closed. The second walkthrough after the pinned-summary layout change could not activate the inactive window. The subsequent Takeout-count walkthrough verified the updated Overall table with pinned summary and the Per-account card at the minimum window width. Live scale responsiveness remains unverified.
- **Automated.** `make check` passed the core, desktop Rust and Qt Quick suites, including the loopback browser, after leaving the managed sandbox for native permission and loopback service checks. Report `target/test-runs/run-8oe76icf/report.json`. The final focused Status/desktop/Update check passed in `target/test-runs/run-4h5xn0mo/report.json`. The target-account mismatch tests passed in the Update setup and all 22 loopback browser checks in `target/test-runs/run-7flv283r/report.json`. QML lint for the affected components passed after a successful desktop build. The initial sandbox-only run had capture-place accounting failures, which passed in the authorized validation environment.
- **Deferred.** Accessibility, keyboard navigation, and full-size live workflow verification follow the existing P2-M28 test exemptions.

### Takeout inventory count extension

- The folder and multipart ZIP/TGZ fixture counts repeated files, damaged media, uppercase extensions, other files and skips excluded folders and sidecars before decoding.
- `make test-focused SUITES=db-status,db-import,db-receipts` passed five disposable database scenarios. The import fixture verifies the counts and scan time at cursor zero, and a repeat export advances the visible revision for the new scan while its unchanged media batches preserve that revision. The Status fixture verifies newest recorded counts and unknown legacy accounts. Report `target/test-runs/run-8fvza_lf/report.json`.
- `make check` passed, including the additional inventory fixture and Status sorting assertions. Report `target/test-runs/run-0hffbnyv/report.json`. Build and affected QML lint passed.
- Native Peekaboo verified the Overall columns showing 7 photo files and 3 video files for the recorded account, em dashes for unknown scans, and the Per-account scan date and other-file count. The synthetic app and server were closed.

### Analyze triple counts

- The disposable Status fixture passed with shared items, duplicate claims, distinct entity subjects, owner-origin claims, rejected and retired findings, historical media, and removal during a guarded read. The same run measured 3,112 ms cold and 935 ms warm for 101,000 items and 111,100 account memberships. The scale fixture contains no claims. Report `target/test-runs/run-oi8se5wj/report.json`.
- The focused Status Qt Quick suite verified numeric ordering, the unique and per-account values, and the planned P2-M21 state. Report `target/test-runs/run-dpsao08g/report.json`.
- Formatting, Clippy, documentation, layer checks, and the core, desktop Rust, and non-browser Qt Quick suites passed in `make check`. The browser fixture's default ports were occupied. The browser suite passed all 22 checks using a temporary fixture with isolated ports. The desktop build and QML lint passed. Main check report `target/test-runs/run-wrk08qz_/report.json`.
- Native Peekaboo verified Overall and the Per-account Analysis card on a disposable library with a shared item and one effective Analyze triple. The unique library displayed one Analyze triple and a web-count em dash. The account card displayed one Analyze triple and **Planned (P2-M21)**. The synthetic app and Neo4j instance were closed.

### Closeout qualification

- The guarded coverage fixture checks eligibility against the Analyze and Index estimates before and after changes to description input, video rendition, thumbnail compatibility, and effective place. It also checks a legacy place without input evidence and three consecutive revision changes that exhaust the read's retry budget.
- Disposable place, correction, and reimport fixtures check explicit skips, blocked work and cancellation, transfer of a skip on a matching canonical merge, and coverage revisions through removal and reimport. Reopening a stopped import preserves the owner's skip decision. Resume keeps the visible revision until the next coverage change. The upgrade fixtures and coverage read verified compatibility with older records. Reports `target/test-runs/run-bla4gndj/report.json`, `target/test-runs/run-hpewk29i/report.json`, and `target/test-runs/run-dkr_47y9/report.json`.
- The desktop retains the last successful snapshot and timestamp through a transient refresh failure. A stale snapshot cannot launch setup, including during its retry. Qt Quick checks cover the pinned summary, numeric sorting, focus and both scroll offsets across refresh, loading and unavailable states, the empty library, account disappearance, preservation of another account's unconfirmed start, and exact job progress routing across simultaneous account and all-account jobs.
- Peekaboo verified both Status views at the 1,500 × 900 content size with the navigation and bottom panes open and collapsed. The unique summary stayed pinned during vertical scrolling. Activating an account row selected the matching Per-account cards. Manual refresh preserved the selection. A write to the disposable Neo4j library triggered a refresh while Status was open. All four task buttons opened setup for that same account without starting work. The post-commit Analyze and Index estimates each showed one eligible item, and Analyze selected **Waiting items**. The synthetic app and database were closed.
- macOS screen lock blocked the targeted native rerun for account disappearance. The final Qt Quick regression verifies the fallback selection and prevents setup from opening for the removed account.
- The five-account scale fixture contains 100,000 photos, 1,000 videos, 111,100 account memberships and 33,336 effective Analyze triples at full size. A guarded read uses two aggregate/metadata queries and two revision reads. Timing includes the guard. A commit marking an item historical inside the full-size read's revision fence forced one retry. The accepted snapshot excluded the newly historical item. The retried read took 1,858 ms, including the 38 ms write. Report `target/test-runs/run-bla4gndj/report.json`. [Scale acceptance plan](../../phase-2/milestone-27-scale-and-recovery-overview.md)

| Canonical items | Account memberships | First read | Repeat read |
| ---: | ---: | ---: | ---: |
| 10,000 | 11,000 | 868 ms | 136 ms |
| 50,000 | 55,000 | 418 ms | 418 ms |
| 101,000 | 111,100 | 816 ms | 797 ms |

`make check` passed 432 checks, including seven Status Qt Quick checks and the loopback browser suite. The disposable lifecycle run passed 26 Import, receipt, queue, Describe, Analyze, Index, capture-place, Update, and restart scenarios. Another seven correction and removal scenarios passed. The focused Status, upgrade, and synthetic scale suites passed. Reports `target/test-runs/run-0ert2dmx/report.json`, `target/test-runs/run-dkr_47y9/report.json`, `target/test-runs/run-hpewk29i/report.json`, and `target/test-runs/run-bla4gndj/report.json`. The desktop build and full QML lint passed. Other integration suites and live providers were outside the Status qualification.

### Closeout review

- A different-library response from any Browse request clears the Status snapshot and timestamp. An already queued revision check cannot make discarded coverage actionable. Analyze and Index setup recheck eligibility against the current snapshot.
- Per-account falls back to the first account in the current sort order if the selected account disappears. Job rows show their scope, current state and blocker reason. Progress opens the exact job if it is still in the queue.
- Peekaboo verified the unique summary, numeric Total sort, last successful update time, and all four Per-account cards at a 1,500 × 932 window size. The isolated fixture app and database were shut down. The Qt Quick regression covers account removal and the selection fallback.
