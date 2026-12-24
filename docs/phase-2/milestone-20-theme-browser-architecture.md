# P2-M20 — Theme Browser Architecture

Status: Active

Compute themes on demand from effective findings and show them as a third way to browse. This design follows the [owner decisions](milestone-20-theme-browser-overview.md#owner-decisions).

## Current behavior this builds on

| Fact | Consequence |
| --- | --- |
| [Publication](../../crates/library/src/analysis.rs) shares an `AGRClaimValue` node only when a second item corroborates an activity, thing or theme. Every other finding gets its own node. | One label can span hundreds of nodes. Group by label. A node key identifies one theme only by accident. |
| A finding's value is copied from the item's text in its original language and word form. | “garden” and “gardens” arrive as different labels. |
| A rejection is an owner claim with `effective: true` and `rejected: true`. | Check both flags. |
| Analyze never sets `provisional` on activities, things and themes. [Review](milestone-24-review-architecture.md) sets it when it marks a finding uncertain. | The flag can now mark a theme finding as doubtful. The finding [still counts](milestone-20-theme-browser-overview.md#owner-decisions). |
| Events are never shared between items by Analyze. | Grouping events by name would invent outings. |
| Every guarded Browse read binds `$historical`, and `visible` in [browse.rs](../../crates/library/src/browse.rs) is the one [visibility rule](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md#visibility). `Browse::epoch` combines the session with that setting. | Theme reads call `visible`, on the record for **All accounts** and on the copy for one account, and bind their snapshots to `epoch`. |
| A Review merge gives every claim on the retired value a new version on the surviving value, up to 200 claims. | One merge can move several items to another theme, as a shared rename does. |
| `restart_search` clears the rows at once and restores only what the first page returns. Search calls it on the first poll after a revision change, every 1.5 seconds, and also when item details arrive from a newer revision. | Theme mode needs its own [refresh](#states-and-refresh) on every one of these paths, to keep its rows, scroll position and pace. |
| `Browse::consistent` repeats a read up to three times while the library changes. | A slow theme read must run once and be discarded if the revision moved, as similarity does. |
| In search mode, `read_failed` ignores every lane except Window, Details and Poll. An `Unavailable` failure, which similarity returns for a missed deadline, also asks the app to check its database connection. | Record a failed theme list explicitly, and treat a missed deadline as a slow read. |
| Every published analysis, review, import and correction advances the visible library revision. | Refresh must be paced during a running job. |

## Theme membership

An item belongs to a theme when all of these hold:

- The item is a current photo or video and has a copy in the selected account, or in any account for **All accounts**. Without **Show historical records**, a historical copy doesn't count.
- One of its claims is effective and not rejected.
- The claim's predicate and type are `has_theme`/`theme`, `shows_activity`/`activity` or `depicts`/`thing`, limited to the selected kind.
- The claim's label folds to the theme's key.

Use the claim's `owner_name` when present, otherwise its `text`. Fold it in two steps:

1. The query applies Unicode normalization and lowercase, as [Ask](../../crates/library/src/ask.rs) does. The result is the *normalized label*.
2. Rust splits the normalized label into words, keeps their order, and replaces each with the **last** form from the [M17 word-form rules](../../crates/domain/src/search/live.rs). The result is the *theme key*. It is never shown.

Use the last form, which is the plural. The first form is a guessed singular, and it splits common pairs: “prizes” gives “priz” but “prize” gives “prize”. Avalanches, headaches, mazes, axes and brownies fail the same way. The last form joins all of them.

The shared rules miss the [approved word pairs](milestone-20-theme-browser-overview.md#owner-decisions). Add them to the `IRREGULAR` list, which fixes Search too, with two changes to how `forms` uses the list:

- Let an entry hold more than two forms. An exact pair would break matches that Search makes today, because a listed word loses its regular plural: “mango” would no longer find “mangos”. List “mango”, “mangos”, “mangoes”; “volcano”, “volcanos”, “volcanoes”; “cactus”, “cactuses”, “cacti”; and “scarf”, “scarfs”, “scarves” as groups. Every word in a group returns the whole group, so its last form is still one key.
- Look up the list before the three-letter minimum, so “TV” and “TVs” match.

Irregular words that are not listed stay separate, such as “calf” and “calves” or “atlas” and “atlases”.

Add a public folding function beside the private `forms` rule so Search and Themes share it. `Query::parse` sorts and deduplicates its terms, so using it here would merge “house boat” with “boat house”. It also rejects more than 16 words, which a label must not do. Drop a label that has no letters or digits, because its key is empty.

The key excludes the kind, because Analyze can classify the same subject as a theme in one photo and a thing in another. Show the form carried by the most items, with ties broken by the label text.

Account scope limits which items are listed. A finding still counts when it also cites a nearby photo from another account, as in Search.

### Owner corrections

| Correction | Effect |
| --- | --- |
| Reject | The item leaves the theme unless another current finding on it carries the label. |
| Replace | The item moves to the new label's theme. |
| Add | The item joins. |
| Rename shared entity | Every item linked to that node moves. Items with the same label on other nodes stay. |
| Separate | The item stays under its label. A theme says that items share a label, not that they show the same object. Rejecting the finding removes the item. |

AI findings that compete with an owner value or remain unresolved are not effective, so they need no special case.

### Review fixes

[P2-M24](milestone-24-review-architecture.md) publishes its fixes as claim versions with `origin: 'review'`. The membership rule covers them without a special case, but each needs a test.

| Fix | Effect |
| --- | --- |
| Corrected | The item moves to the new label's theme. |
| Removed | The claim stays effective with `rejected: true`, so the item leaves. |
| Added | The item joins. |
| Merged | Every item whose claim moved goes to the surviving value's theme. Nothing moves when both values fold to the same key. Review doesn't merge theme findings, only activities and things. |
| Marked uncertain | The item stays. |
| Undo | Each moved or removed item returns to its earlier theme, and an added one leaves. Undo writes owner claims. |

## Reads

Add `crates/domain/src/themes.rs` for the request, theme, page and cursor types and the folding rule's tests, and `crates/library/src/themes.rs` for the queries on `Browse`. Both reads use the guarded read path, exclude filenames and call no provider.

**Theme list.** Return each folded key in the selected account and kind with its display label and distinct item count.

1. Aggregate effective claims to one row per normalized label, with its distinct item count and its most used original spelling.
2. Fold the labels to theme keys in Rust and keep the normalized labels behind each key. For a key that combines several labels, count its distinct items in a second statement. Adding the label counts would count a photo twice when it has both “garden” and “gardens”.
3. Drop keys with one item. This has to follow folding, because “garden” and “gardens” can each have one item. Order the rest by item count and then label, and keep the result as a snapshot. Page it 100 rows at a time and apply the name filter to the snapshot without another query. The filter matches part of the name shown, or whole words in any word form, so “gardens” finds “garden”.
4. Return the accounts and the [analysis counts](#desktop) with the first page. If the selected account no longer exists, fall back to **All accounts**, as Search does.

**Theme items.** Pass the normalized labels behind the selected key to the query, since the database cannot apply the word-form rule. Read the ordered positions of all matching items once: capture time newest first, undated last, then ID. Page the snapshot 48 items at a time and project each page with the existing row fields. This follows the [similarity snapshot](../../crates/library/src/similarity.rs) but holds every item, because the list must match the count.

Bind both snapshots to the account, kinds, `Browse::epoch` and visible revision, and the items to the theme key. The epoch changes with **Show historical records**, so toggling it restarts both reads. Read the items at the same revision as the list that supplied their labels. After a library change, read the list first, find the selected key in it, then read its items. A continuation from any other binding triggers a [refresh](#states-and-refresh). Check the revision again after each read and discard a result that spans a change. Don't wrap these reads in `Browse::consistent`, which would repeat them.

All Browse, Search, similarity and Status reads share one [worker thread](../../src/browse_worker.rs), so a slow theme read delays them. A newer request replaces an older one in the same lane. Send the item read on `Lane::Window` and the list read on `Lane::Tree`, which only the date tree uses and this controller has none, so neither cancels the other. Give both theme reads a deadline through `select_with_timeout`, as similarity does, instead of the default 30-second statement limit. Report a missed deadline as a failed read, without `recovery_requested`. Set the value from the measurements below. The deadline ends the app's wait, so check in `themes-scale` that Neo4j also stops the statement. If it doesn't, limit the statement on the server, so that retries can't pile up.

Avoid extending the capture-order `DateFilter` for this. It filters while scanning items in date order, so a rare theme would read most of the library before filling one page.

No theme is stored. Corrections, merges and removals already advance the visible revision in their own commit, which meets the [invalidation contract](../software-architecture.md#analysis-and-publication) without a stored result to clear.

### Measurement gate

The list read visits every effective finding in scope, and its cost is unmeasured. The Status scale fixture reads 101,000 items in about 0.8 seconds, but it holds only two findings on about one photo in six, and none has a label.

Before building the interface, add a `themes-scale` suite with 100,000 items, about ten effective findings per item, a few very common labels, and a long tail of labels that occur once. The list read returns that tail before the two-item minimum applies, so it may dominate the cost. Measure cold and warm times for the first list page, the first item page of a common and a rare theme, later pages, and a refresh with ten item pages loaded. Record the number of distinct labels, response size, memory, query plans, and how long a Browse page waits behind a theme read. Give the owner the results and let them choose the target. Search and similarity use a warm p95 of at most one second.

- **Target met:** ship the on-demand reads. The schema stays at 17, or at the version current when this milestone starts.
- **Target missed:** store the folded label on `AGRClaimValue` with an index in the next schema version. Write it wherever a value's text or owner name is set: Analyze publication, Review publication (`save_versions`), owner add, replace, separate and rename, and the rename reset during removal. Canonical merge and undo reuse existing values. Backfill it in the backed-up upgrade. Extend `db-upgrade` for this path.

#### Measurements

Measured on 2026-12-24 with a release build and the disposable server (512 MB heap): 100,000 items, 1,000,000 effective findings, 360,022 distinct spellings and 55,022 themes. The owner then chose on-demand reads with a warm p95 of at most 4 seconds for the list and 1.25 seconds for the first item page. Every measured p95 meets it, and the schema stays at 17.

| Read | First | Warm median | Warm p95 |
| --- | --- | --- | --- |
| Theme list, all accounts | 4,228 ms | 3,533 ms | 3,795 ms |
| Theme list, one of five accounts | 2,026 ms | 1,781 ms | 2,026 ms (5 runs) |
| Theme list, one kind | 1,289 ms | 1,299 ms | 1,308 ms (5 runs) |
| First item page, theme with 50,000 items | 1,292 ms | 1,036 ms | 1,050 ms |
| First item page, theme with 2 items | 1,053 ms | 1,004 ms | 1,053 ms (5 runs) |
| Next item page | 5 ms | 4 ms | 6 ms (5 runs) |
| Refresh with ten item pages loaded | 4,862 ms | 4,533 ms | 4,862 ms (5 runs) |

“First” follows the creation of the fixture, so its data was already in memory. A p95 of 5 runs is the slowest run and can be the first one. The other rows have 20 runs. A debug build takes about 7 seconds for the list.

- The list response holds 22.8 MB and the items of the largest theme 2.0 MB. Theme reads therefore allow 64 MiB instead of the usual 1 MiB response. The list statement takes 63 MB of server memory. Collecting its rows into one value exceeded the 358 MB transaction limit.
- A Browse page takes 4 ms alone, and can wait for a whole theme read on the shared worker.
- Neo4j keeps running a statement after the app stops waiting. Theme reads send `maxExecutionTime`, which stops it, and `db-themes` checks this. The limit is 10 seconds. A read that misses it counts as failed and doesn't start a connection check.
- In a separate trial with a stored, indexed label, the list statement took about 1.3 seconds and needed no second count. The items of a rare theme took under 10 ms, and 50,000 items about 0.2 seconds. The backfill took 3.4 seconds. This trial timed single statements while another suite ran, so treat it as an estimate.

## Desktop

Follow the project-local [qt-ui-design](../../.agents/skills/qt-ui-design/SKILL.md), [apple-design](../../.agents/skills/apple-design/SKILL.md) and [qt-qml](../../.agents/skills/qt-qml/SKILL.md) skills.

```text
Browse → Browse by theme
├── Side bar: capture time · Google Photos order · theme · removed items
├── Side panel: Themes
│   ├── Account · Kind (All, Themes, Activities, Things)
│   ├── Filter themes
│   ├── 1,240 items waiting for analysis  [Analyze…]
│   └── garden          42
│       kayaking        17
│       tea ceremony     6
├── List pane: “garden” · 42 items · Search for this theme
│   └── Thumbnails, then Load more or retry
└── Content pane: selection actions when several items are selected, then existing item details
```

- Search and similarity already run as separate `BrowseController` instances with their own state. Add a fourth instance for themes with its own mode beside [`Similarity`](../../src/browse_controller/search.rs). Browse by capture time and by Google Photos order keep their controller unchanged.
- Reuse the [Search result list](../../qml/SearchResults.qml) for the items and [SearchContent](../../qml/SearchContent.qml) for the content pane. SearchContent wraps BrowseDetails and holds the selection count, **Clear selection**, **Review selected…**, **Remove selected from library…**, their confirmation sheet and the retry for item details. BrowseDetails alone has none of these. Hide the query row, as similarity mode does. Both files hard-code “Search results” as a heading, an accessible name or the removal summary, so name the theme there instead. The account selector sits in the **Themes** panel because it changes both the counts and the items.
- Selecting a theme is single-choice and stays highlighted. Arrow keys move through the list. Keep the label and count on one line and elide long labels with the full text as a tooltip.
- Inherit Search's selection rules. **Select all** covers loaded items, and removal carries the view's revision so a stale selection is refused. Capture-order Browse resolves its whole view without that check, so avoid its path here.
- **Search for this theme** opens Basic Search with the display label and the same account. **Find similar photos**, **Show in Graph**, **Correct details…**, **Review…** and **View change** behave as they do elsewhere in Browse.
- Read the described and waiting counts with the `DESCRIBED` and `WAITING` rules in [analysis.rs](../../crates/library/src/analysis.rs), which Analyze setup and Status already share, for the selected account. The analyzed count is their difference, and it separates “nothing analyzed” from “no shared themes”. Like Analyze, it never counts historical records, even while they are shown. **Analyze…** opens Analyze setup for that account and starts nothing. Set `analysisTarget`, call `showAnalysis` and then `selectWaiting`, as `openStatusTask` does for Status. `runJob("new_analysis")` clears the account.
- **Show in Browse** and other links that reveal an item open the capture-time view, so `revealInBrowse` must leave Themes, as it leaves **Removed items**.
- The workspace unloads a hidden list. Save the scroll position of the theme list and the items when the owner leaves Themes, and restore it on return, as Search does. Clear the view, the filter and both positions when the library changes.

### Affected modules

| Module | Change |
| --- | --- |
| `crates/domain/src/search/live.rs`, new `themes.rs`, `lib.rs` | Shared folding function, theme types and cursors. |
| `crates/library/src/` new `themes.rs`, `lib.rs` | List and item reads. |
| `src/browse_worker.rs` | Theme list and item actions. |
| `src/browse_controller.rs`, `src/browse_controller/search.rs`, new `src/browse_controller/themes.rs` | Theme mode, stale replies and paced refresh. |
| `qml/Main.qml` | The fourth controller: `bindThemes` on a library change and at shutdown, and a poll timer that runs only while the view is shown. |
| `qml/MainWindow.qml` | Side panel, list and content selection, focus, and the item and selection commands, which now assume that Browse means the capture-order or Google Photos order controller. Also every place that names each controller: `onHistoricalShownChanged`, `refreshAfterTransfers`, the `Connections` for `transfersCommitted` and `reviewResolved`, the refresh after a correction or a finished **Remove** job, `confirmationOpen`, `canRunGraph` and `runGraph`. `focusBrowse` and `revealInBrowse` need the new view too. |
| `qml/MainMenu.qml` | **Select All** for the theme list. It calls the text search controller whenever a result list has focus, so it also misses **Similar photos** today. Send it to the controller behind the focused list. |
| `qml/BrowseViewBar.qml`, `qml/BrowsePanes.qml` | The new view. `chooseView` currently passes every ID except `removed` to `setOrder`. |
| New `qml/ThemeList.qml`, theme icon | The **Themes** panel, and a bitmap icon at standard and Retina sizes. |
| `qml/SearchResults.qml`, `qml/SearchContent.qml` | A theme heading and status text, with the account selector and query row hidden in this mode. |
| `scripts/test_suites.py` | `db-themes` and `themes-scale`, and `qml/ThemeList` in the `qml-browse` paths. |

### States and refresh

| State | Show |
| --- | --- |
| Library unavailable or needs an upgrade | The message Browse shows, with the controls disabled. |
| Empty library | “The library has no photos or videos yet.” |
| First load | Progress in the side panel. The window stays usable. |
| No theme selected | “Select a theme.” in the list pane. Don't select one automatically. |
| Nothing described | An explanation that items need descriptions before they can be analyzed, without **Analyze…**. |
| Nothing analyzed | An explanation and **Analyze…**. |
| Analyzed, no shared label | “No themes shared by two or more items.” |
| Filter without matches | “No matching themes.” and a way to clear the filter. |
| Partial analysis | Themes with the waiting count above them. |
| Selected theme gone | Clear its items and details, say the theme no longer has items to show, and keep focus in the theme list. |
| Read failed | Keep any earlier rows, mark them as out of date and offer **Try again**. |

When the visible revision changes, keep the current rows and read again in the background. Allow one read at a time and start at most one every ten seconds while a job keeps publishing. Restore the theme by key, and the selected items and scroll position by ID. Project as many item rows as were loaded before, so a position beyond the first page survives. Skip refreshes while the view is hidden and read once on return if the revision moved. If commits outpace a read, wait for the next refresh, as similarity does, and say that themes are updating when there are no earlier rows to keep. Replace the rows only when the new page arrives. `restart_search` clears them first, so it serves only an explicit change of theme, account, kind or historical setting. Send every other caller to the paced refresh in theme mode: a poll, a reload, a continuation or bulk action that has become stale, and item details read at a newer revision. Show those details instead of discarding them.

While the rows are behind the library, **Review selected…** and removal stay disabled, as in Search. During a long Analyze job that can be most of the time, so say “Themes are updating” next to them. After a failed read, wait for **Try again** or the next library change.

## Related milestones

- **P2-M6** is on `main` up to `a84a19e`. This plan was checked against `be0b902`, and the one later commit changes none of the modules above. The milestone is still active, and the owner decided to finish it first.
- **P2-M22** is done and left the Themes part of its [visibility rule](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md#visibility) and its checks to this milestone.
- **P2-M23** registers **Browse by theme** in the action catalog.
- **P2-M24** is built and on `main`. Its [checklist](milestone-24-review-overview.md#completion-checklist) keeps the Themes check open until `db-themes` shows [review fixes](#review-fixes) correctly. Record the result there too.
- **P2-M27** reruns `themes-scale` with the delivered feature set.

## Delivery order

Start after the owner closes P2-M6 and any remaining commits are on `main`. Each step ends with its suites passing.

1. Add the word pairs and form groups, the folding rule and domain types with unit tests, then the two reads and the `db-themes` suite. Run `core`, `db-themes` and `db-search`.
2. Add `themes-scale`, run the measurement gate and record the choice. Stop for the owner's choice of the latency target, and of the schema version if one is needed.
3. Add the worker actions, theme controller mode and paced refresh, with controller tests for stale replies, details from a newer revision, a failed list read and a refresh with several pages loaded. Run `rust-desktop` and `db-browse`.
4. Add the QML panel, view bar entry and states, with Qt Quick tests. Run `qml-browse`, `qml-search` and `qml-shell`.
5. Run `make test-focused SUITES=native`, the native walkthrough and required validation, update the documentation, and record the Themes result for P2-M24.

## Validation fixtures

Use synthetic data only. Unit-test the folding rule on “garden(s)”, “prize(s)”, “avalanche(s)”, “axe(s)”, “brownie(s)”, “city” and “cities”, “woman” and “women”, every form of the approved word pairs, “house boat” against “boat house”, a label of more than 16 words and one with no letters or digits.

In the database, cover one label on shared and separate nodes, both word forms on one photo, the same label as a theme and a thing, Korean and Chinese labels, a photo held by two accounts, a video, a historical item, an item that is historical in one account only, every correction above, and every review fix with its undo. Include an item whose only finding is rejected, a competing AI value, and a label found on one item. Change the library between pages, during a read and while a removal sheet is open.

## Documentation

Update these with the implementation: [product behavior](../product-behavior.md), [software architecture](../software-architecture.md#search-exploration-and-answers) (its theme row currently places visual candidates alongside findings), [information architecture](../ux-information-architecture.md#destination-layouts), [GUI specification](../ux-gui.md#search-browse-and-graph), [UX terms](../ux-terms.md#destination-components), [action catalog](../ux-actions.md), [user guide](../user-guide.md), the suite table in the [contribution guide](../contribution-guide.md#test-data), the documentation index, the phase document and the changelog.
