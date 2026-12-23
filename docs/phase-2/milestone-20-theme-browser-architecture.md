# P2-M20 — Theme Browser Architecture

Status: Planned

Compute themes on demand from effective findings and show them as a third way to browse. This design follows the [owner decisions](milestone-20-theme-browser-overview.md#owner-decisions).

## Current behavior this builds on

| Fact | Consequence |
| --- | --- |
| [Publication](../../crates/library/src/analysis.rs) shares an `AGRClaimValue` node only when a second item corroborates an activity, thing or theme. Every other finding gets its own node. | One label can span hundreds of nodes. Group by label. A node key identifies one theme only by accident. |
| A finding's value is copied from the item's text in its original language and word form. | “garden” and “gardens” arrive as different labels. |
| A rejection is an owner claim with `effective: true` and `rejected: true`. | Check both flags. |
| `provisional` is false for activities, things and themes. | It cannot mark a theme as tentative. |
| Events are never shared between items by Analyze. | Grouping events by name would invent outings. |
| Every Browse read binds `$historical`, and [P2-M22](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md#visibility) defines what it hides in one account and in all of them. | Theme reads apply the same rule. |
| Every published analysis, import and correction advances the visible library revision. | Refresh must be paced during a running job. |

## Theme membership

An item belongs to a theme when all of these hold:

- The item is a current photo or video and has a copy in the selected account, or in any account for **All accounts**. Without **Show historical records**, a historical copy doesn't count.
- One of its claims is effective and not rejected.
- The claim's predicate and type are `has_theme`/`theme`, `shows_activity`/`activity` or `depicts`/`thing`, limited to the selected kind.
- The claim's label folds to the theme's key.

Use the claim's `owner_name` when present, otherwise its `text`. Fold it in two steps:

1. The query applies Unicode normalization and lowercase, as [Ask](../../crates/library/src/ask.rs) does. The result is the *normalized label*.
2. Rust splits the normalized label into words, keeps their order, and replaces each with the first form from the [M17 word-form rules](../../crates/domain/src/search/live.rs). The result is the *theme key*.

Add a public folding function beside the private `forms` rule so Search and Themes share it. `Query::parse` sorts and deduplicates its terms, so using it here would merge “house boat” with “boat house”.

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

AI findings that compete with an owner value or remain unresolved are not effective, so they need no special case. P2-M24 review fixes are effective claims and are included the same way.

## Reads

Add `crates/domain/src/themes.rs` for the request, theme, page and cursor types and the folding rule's tests, and `crates/library/src/themes.rs` for the queries on `Browse`. Both reads use the guarded read path, exclude filenames and call no provider.

**Theme list.** Return each folded key in the selected account and kind with its display label and distinct item count.

1. Aggregate effective claims to one row per normalized label, with its distinct item count and its most used original spelling.
2. Fold the labels to theme keys in Rust and keep the normalized labels behind each key. For a key that combines several labels, count its distinct items in a second statement. Adding the label counts would count a photo twice when it has both “garden” and “gardens”.
3. Drop keys with one item. This has to follow folding, because “garden” and “gardens” can each have one item. Order the rest by item count and then label, and keep the result as a snapshot. Page it 100 rows at a time and apply the name filter to the snapshot without another query.

**Theme items.** Pass the normalized labels behind the selected key to the query, since the database cannot apply the word-form rule. Read the ordered positions of all matching items once: capture time newest first, undated last, then ID. Page the snapshot 48 items at a time and project each page with the existing row fields. This follows the [similarity snapshot](../../crates/library/src/similarity.rs) but holds every item, because the list must match the count.

Bind both snapshots to the account, kinds, library session and visible revision, and the items to the theme key. Read the items at the same revision as the list that supplied their labels. After a library change, read the list first, find the selected key in it, then read its items. A continuation from any other binding restarts at page one. Check the revision again after each read and discard a result that spans a change.

All Browse, Search, similarity and Status reads share one [worker thread](../../src/browse_worker.rs), so a slow theme read delays them. Give both theme reads a deadline through `select_with_timeout`, as similarity does, instead of the default 30-second statement limit. Report a missed deadline as a failed read. Set the value from the measurements below.

Avoid extending the capture-order `DateFilter` for this. It filters while scanning items in date order, so a rare theme would read most of the library before filling one page.

No theme is stored. Corrections, merges and removals already advance the visible revision in their own commit, which meets the [invalidation contract](../software-architecture.md#analysis-and-publication) without a stored result to clear.

### Measurement gate

The list read visits every effective finding in scope, and its cost is unmeasured. The Status scale fixture reads 101,000 items in about 0.8 seconds, but it contains no findings.

Before building the interface, add a `themes-scale` suite with 100,000 items, about ten effective findings per item, a few very common labels, and a long tail of labels that occur once. The list read returns that tail before the two-item minimum applies, so it may dominate the cost. Measure cold and warm times for the first list page, the first item page of a common and a rare theme, and later pages. Record the number of distinct labels, response size, memory, query plans, and how long a Browse page waits behind a theme read. Propose the target already used by Search and similarity: warm p95 of at most one second.

- **Target met:** ship the on-demand reads. The schema stays at its current version.
- **Target missed:** store the folded label on `AGRClaimValue` with an index in the next schema version. Write it in Analyze publication, owner add, replace, separate and rename, and the rename reset during removal. Backfill it in the backed-up upgrade. Extend `db-upgrade` for this path.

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
└── Content pane: existing item details
```

- Search and similarity already run as separate `BrowseController` instances with their own state. Add a fourth instance for themes with its own mode beside [`Similarity`](../../src/browse_controller/search.rs). Browse by capture time and by Google Photos order keep their controller unchanged.
- Reuse the [Search result list](../../qml/SearchResults.qml) for the items and [BrowseDetails](../../qml/BrowseDetails.qml) for the details. The account selector sits in the **Themes** panel because it changes both the counts and the items.
- Selecting a theme is single-choice and stays highlighted. Arrow keys move through the list. Keep the label and count on one line and elide long labels with the full text as a tooltip.
- Inherit Search's selection rules. **Select all** covers loaded items, and removal carries the view's revision so a stale selection is refused. Capture-order Browse resolves its whole view without that check, so avoid its path here.
- **Search for this theme** opens Basic Search with the display label and the same account. **Find similar photos** and **Show in Graph** behave as they do elsewhere in Browse.
- Read the waiting count with the existing Analyze eligibility rule for the selected account. **Analyze…** opens Analyze setup for that account and starts nothing.

### Affected modules

| Module | Change |
| --- | --- |
| `crates/domain/src/search/live.rs`, new `themes.rs`, `lib.rs` | Shared folding function, theme types and cursors. |
| `crates/library/src/` new `themes.rs`, `lib.rs` | List and item reads. |
| `src/browse_worker.rs` | Theme list and item actions. |
| `src/browse_controller.rs`, `src/browse_controller/search.rs` | Theme mode, stale replies and paced refresh. |
| `qml/Main.qml` | The fourth controller. |
| `qml/MainWindow.qml` | Side panel, list and details selection, polling, focus, and the item and selection commands. These now assume that Browse means the capture-order or Google Photos order controller. |
| `qml/BrowseViewBar.qml`, `qml/BrowsePanes.qml` | The new view. `chooseView` currently passes every ID except `removed` to `setOrder`. |
| New `qml/ThemeList.qml`, theme icon | The **Themes** panel, and a bitmap icon at standard and Retina sizes. |
| `qml/SearchResults.qml` | A theme heading and status text, with its own account selector hidden in this mode. |
| `scripts/test_suites.py` | `db-themes`, `themes-scale` and the new QML path. |

### States and refresh

| State | Show |
| --- | --- |
| First load | Progress in the side panel. The window stays usable. |
| Nothing analyzed | An explanation and **Analyze…**. |
| Analyzed, no shared label | “No themes shared by two or more items.” |
| Filter without matches | “No matching themes.” and a way to clear the filter. |
| Partial analysis | Themes with the waiting count above them. |
| Selected theme gone | Clear its items and details, say the theme no longer has items to show, and keep focus in the theme list. |
| Read failed | Keep any earlier rows, mark them as out of date and offer **Try again**. |

When the visible revision changes, keep the current rows and read again in the background. Allow one read at a time and start at most one every ten seconds while a job keeps publishing. Restore the theme by key, and the selected item and scroll position by ID. Skip refreshes while the view is hidden and read once on return if the revision moved. If commits outpace a read, wait for the next refresh, as similarity does, and say that themes are updating when there are no earlier rows to keep.

## Related milestones

- **P2-M22** tracks historical state on each account's copy and adds one **Show historical records** command for every view. Themes ships after it, so this milestone applies its [shared visibility rule](../archive/phase-2/milestone-22-confirm-moves-and-copies-architecture.md#visibility) to theme counts and items, and passes the command's value to the theme reads.
- **P2-M23** registers **Browse by theme** in the action catalog.
- **P2-M24** publishes corrected, added and merged findings that change themes through the same revision.
- **P2-M27** reruns `themes-scale` with the delivered feature set.

## Delivery order

1. Add the folding rule and domain types with unit tests, then the two reads and the `db-themes` suite.
2. Add `themes-scale`, run the measurement gate and record the choice. Stop for owner approval if it needs a schema version.
3. Add the worker actions, theme controller mode and paced refresh, with controller tests for stale replies.
4. Add the QML panel, view bar entry and states, with Qt Quick tests.
5. Run the native walkthrough and required validation, and update the documentation.

## Validation fixtures

Use synthetic data only. Cover one label on shared and separate nodes, both word forms on one photo, the same label as a theme and a thing, Korean and Chinese labels, a photo held by two accounts, a video, a historical item, and every correction above. Include an item whose only finding is rejected, a competing AI value, and a label found on one item. Change the library between pages, during a read and while a removal sheet is open.

## Documentation

Update these with the implementation: [product behavior](../product-behavior.md), [software architecture](../software-architecture.md#search-exploration-and-answers) (its theme row currently places visual candidates alongside findings), [information architecture](../ux-information-architecture.md#destination-layouts), [GUI specification](../ux-gui.md#search-browse-and-graph), [UX terms](../ux-terms.md#destination-components), [action catalog](../ux-actions.md), [user guide](../user-guide.md), the documentation index, the phase document and the changelog.
