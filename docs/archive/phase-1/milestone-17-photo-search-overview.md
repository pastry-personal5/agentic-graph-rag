# P1-M17 — Photo Search

Status: Done

Enable **Find photos** in the macOS app. Search local library items by saved text and account, including titles and descriptions as soon as Describe publishes them.

Plan: [Architecture](milestone-17-photo-search-architecture.md)

## Owner decisions

- Search current saved titles and descriptions, imported captions, saved place names, and effective Analyze findings. A place must be named in searchable text to match a place-name query.
- Match case-insensitively and include common English word forms such as `woman` and `women`. A label recorded as `五粮液` matches `Wuliangye` when that spelling is also saved in searchable text for the item. Search uses the saved spellings.
- Require every word in a multiword query. The words can appear in any order and in different fields. Rank by relevance, giving title matches the most weight. Break ties by newest capture date.
- Reuse the Browse bulk removal confirmation and queued removal for selected Search results.
- Measure text search on a synthetic library of approximately 100,000 items. Add an index in M17 if the existing schema cannot meet the response target.
- Proceed with M17 while the [M16 native acceptance rerun](../../phase-2/milestone-18-video-descriptions-and-evidence-overview.md#implementation-evidence) remains open.
- Compare `Wuliangye`, `Woman`, and `Tea` in the app and Google Photos. The app passes when the expected photo is reachable anywhere in the results for each query. Record Google Photos outcomes for comparison. On 2026-12-19 the owner deferred this comparison to [P1-M64](../../phase-2/phase-2.md#p2-m28--version-100-acceptance).

## Scope

Search includes photos and videos with matching saved text, including items without Analyze findings. Each canonical item appears once. **All accounts** is the default, with one-account filtering available beside the results. Search reads the local library and uses its existing previews. Visual similarity, Graph exploration, owner corrections, Ask, historical-record controls, and Review arrive in their [scheduled milestones](phase-1.md#milestones).

## Completion checklist

- [x] On disposable Neo4j, find items through each supported source of text. Cover an item before Analyze, one with an effective finding, and one with a superseded finding. Verify saved spellings, common word forms, multiword matching across fields, account filters, deduplication, and stable ranking across pages.
- [x] Verify a later Describe or Analyze publication becomes searchable without rebuilding the library. Check removal, item merges, and revision changes during paging. Confirm empty queries, no matches, and failed reads produce the corresponding states.
- [x] Walk through Search in the macOS app with synthetic data. Verify Command–F opens Search and focuses its field, then verify submission, account filtering, paging, selection, single and queued bulk removal, available photo actions, and reuse of private previews. Run applicable [required validation](../../contribution-guide.md#required-validation), [Qt Quick checks](../../contribution-guide.md#qt-quick-validation), and [Peekaboo checks](../../contribution-guide.md#gui-verification-with-peekaboo).
- [x] Measure first-page and continuation latency for selective, broad, and no-match queries on 100,000 synthetic items. Record the query plan and whether an index is needed.
- Owner comparison deferred to [P1-M64](../../phase-2/phase-2.md#p2-m28--version-100-acceptance) by owner decision. The three-query acceptance procedure remains below.

## Implementation evidence

- `make check` passed with 348 passed and 62 skipped in reports `run-ffrz3hx8` and `run-v2bsqe_c` (completion rerun). The applicable disposable suites passed 22 regressions in `run-bo8rnyd1`, and the expanded Search fixture passed in `run-hqax4gf6`. The desktop build and changed QML lint checks passed.

- The disposable `db-search` fixture covers generated text, owner titles, account-bound captions, current capture places, effective claims, canonical copies, and ranking through the final page, including undated results. It also verifies committed descriptions and findings, caption transfer through the production merge path, deletion through the production removal path, and rejection of a continuation after a visible revision change. The Browse, Describe, Analyze, capture-place, removal, and import disposable regressions also passed.
- On Neo4j Community 2026.11.0, the 100,000-item synthetic fixture (report `run-hvvv75p0`) measured warmed first pages at 0.74–0.97 seconds and warmed continuation pages at 0.72–0.96 seconds. The cold selective query took 1.48 seconds and returned one page. The cold two-word query took 1.16 seconds for its first page and 1.16 seconds for the continuation. The profiled query scans candidates and limits the projected response to 49 rows, including the lookahead. These fixtures use short synthetic descriptions. The existing schema met the one-second warm target.
- The Qt Quick suite verified the main-window Find photos route, query focus, draft and results retention, paging retry, and the shared bulk removal confirmation. On the disposable native app, Peekaboo verified that the Navigate menu registers **Find photos** with Command–F. The first window capture attempt was blocked by a locked macOS GUI session. The native rerun below completed the walkthrough.
- The native rerun on 2026-12-19 used Peekaboo and a fresh disposable Neo4j library. Command–F from Browse opened Search and focused the query field; Return submitted the synthetic Tea query. Load more appended the final page. Selecting the second account restricted the results to its one shared photo. Selecting that photo displayed its private JPEG in both the list and detail pane, the capture place, metadata, and the single removal action. Confirming removal refreshed the results and cleared the unavailable account filter. Command-click selected two other results and the shared confirmation displayed the correct count. The queued Remove job reached `done` and all three removed IDs were absent from the database and refreshed results. A combined title and finding query located the synthetic video, whose details displayed the effective finding and its 0:02 evidence timestamp. The fixture was supplemented with valid synthetic capture metadata and a private thumbnail for the native check.
- Accessibility, keyboard navigation and long-running live checks remain deferred to P1-M64 under the owner-approved test exemptions. Database and live-provider suites unrelated to the M17 search and affected shared paths were omitted.

### Review on 2026-12-19

- Result-page, item-detail, and library-poll failures now have independent retry state. Refreshing after a revision change discards mismatched item details and restores a surviving selected item when the earlier preview disappears. Closing the library clears the account filter, rows, and selection. The English inflection table covers additional common terms and prevents regular rules from recreating an exception as a different word.
- `make check` passed in `run-mzcxfhjz` (348 passed, 62 skipped). The expanded desktop, Search, and Browse suites passed in `run-u4ro_wj1` (62 passed, 13 skipped). Disposable Browse and removal scenarios passed in `run-85gowxjh` (4 regressions). The corrected Search and 100,000-item query-plan fixtures passed in `run-mxp07s7h` (2 regressions). The desktop build and changed QML lint checks passed. The initial sandboxed tests required native macOS boot-clock and media permissions, and passed on rerun with those permissions.
- Peekaboo verified the initial Search prompt, `lens` matching a synthetic title containing `lenses`, `len` returning no matches, and the broad `tea` query loading its final page on the rebuilt app with a disposable Neo4j library. The scripted Rust and Qt Quick regressions exercised simultaneous read failures and independent retries, stale detail rejection, and surviving selection restoration. Read failures were injected in the scripted regression.
- A separate timed rerun of the 100,000-item fixture with `--nocapture` measured warm first pages at 0.72–0.94 seconds and warm continuation pages at 0.71–0.93 seconds. The cold selective query took 1.39 seconds and the first two-word query and its continuation took 1.11 seconds each. Bounded projection passed and the existing schema continues to meet the one-second warm target.
- The P1-M64 exemptions remain in effect. Other provider and unrelated disposable database suites were outside the review's test scope.

## Google Photos comparison

Status: Deferred to P1-M64 by owner decision on 2026-12-19.

For each query, choose one expected item that is already in the local library. Use the same Google account in both apps and look through the results in each. Record whether the item appeared and, if it did, its position or page. Keep recognizable photo details and account names private.

| Query | Expected item in Find photos | Expected item in Google Photos |
|---|---|---|
| `Wuliangye` | Pending | Pending |
| `Woman` | Pending | Pending |
| `Tea` | Pending | Pending |
