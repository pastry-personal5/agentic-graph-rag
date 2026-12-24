# P2-M20 — Theme Browser

Status: Done

Let the owner browse photos and videos by shared subjects, such as gardens, tea ceremonies, and coastal landscapes. Group items by the labels of their effective findings, with owner corrections applied.

Plan: [Architecture](milestone-20-theme-browser-architecture.md) · [Phase 2](../../phase-2/phase-2.md#p2-m20--theme-browser)

Continued from [P1-M38](../phase-1/phase-1.md#p1-m38--theme-browser).

## Owner decisions

On 2026-12-19 the owner moved theme browsing out of [P1-M18](../phase-1/milestone-18-visual-similarity-overview.md) into its own milestone, scheduled after P1-M20 so it can use current findings and owner corrections. Both prerequisites are done.

On 2026-12-23 the owner approved these decisions:

1. **Placement.** Add **Browse by theme** to the Browse view bar. **Themes** fills the side panel, as **Date groups** does for capture time. The list pane shows the selected theme's items and the content pane shows the existing item details.
2. **What counts as a theme.** Use the labels of **Has theme**, **Shows activity**, and **Depicts** (things) findings, with a control to show one kind. List a label once at least two items in scope carry it. Including things brings in everyday objects such as tables, which the kind control can hide.
3. **Naming.** Ignore letter case and treat English singular and plural forms as one theme, using the existing [search word forms](../phase-1/milestone-17-photo-search-architecture.md). Show the form that most items use. Synonyms and translations stay separate, so “kayak” and “카약” are two themes. The rule also joins a few unrelated words, such as “glass” and “glasses”.
4. **Text and visual matches.** Keep them out of the theme's items, so every listed item has a finding behind it. Offer **Search for this theme**, which opens Basic Search with the label and account filled in, and the existing **Find similar photos** on each item. This replaces the earlier plan to use saved descriptions as evidence and allow tentative visual matches.
5. **Filters.** Offer account, kind, and a field that filters the theme list by name. Order themes by item count and items by capture time, newest first.
6. **Selection.** Let **Select all** cover the loaded items, as in Search, and refuse a bulk removal if the library changed after the items were selected. The Browse timeline instead selects every matching item, loaded or not.
7. **Events.** Leave outings and other events out. Each unedited event finding has its own graph node, so grouping by name could present separate outings as one. Traverse and Ask keep showing events with their evidence.

On 2026-12-24 the owner added these decisions:

8. **Uncertain findings.** Keep an item in a theme when Review marks its finding uncertain, as Search does. Browse details label the finding **Changed by review** and link to the change.
9. **Word pairs.** Add “wolf” and “wolves”, “hero” and “heroes”, “cactus” and “cacti”, “ski” and “skis”, and “scarf” and “scarves” to the shared word forms. Search then matches both forms too. The owner later approved “volcano” and “volcanoes”, “mango” and “mangoes”, “loaf” and “loaves”, “snowman” and “snowmen”, “bookshelf” and “bookshelves”, and “TV” and “TVs” as well. Regular plurals that Search already matches, such as “mangos”, keep working.
10. **Speed target.** Read themes on demand, without a schema change. At 100,000 items, a warm read takes at most 4 seconds for the theme list and 1.25 seconds to open a theme, at the 95th percentile. The owner chose this from the [measurements](milestone-20-theme-browser-architecture.md#measurements).
11. **Order.** Finish and merge P2-M6 before starting this milestone.

## Scope

**In scope**

- A paged theme list with item counts, for all accounts or one account.
- The selected theme's photos and videos, each canonical item listed once, with the existing details, findings, corrections, **Show in Graph** and removal actions.
- Results that follow new analyses, owner corrections, review fixes and their undo, merges, removals and account changes.
- The number of items waiting for analysis, with a note that themes may be incomplete until they are analyzed.

**Out of scope**

- New AI calls, prompt changes, saved theme records, or new graph facts. Browsing themes consumes zero metered units.
- Creating, merging, or renaming a whole theme. **Correct details…** keeps changing findings one item at a time, and its shared rename keeps its P1-M20 meaning.
- Grouping by person, place, date or event.
- Video similarity, which remains deferred.

The existing safeguards apply. Visual resemblance cannot establish identity, and a repeated location alone cannot establish one outing.

## Completion checklist

Before implementation:

- [x] Record the owner's answer to each decision here, in product behavior and in the changelog, and revise the architecture to match.

Before building the interface:

- [x] Record list and item timings on the 100,000-item fixture with findings, the latency target that the owner chooses from them, and the resulting choice between on-demand reads and a stored label. [Measurement gate](milestone-20-theme-browser-architecture.md#measurement-gate)

Acceptance:

- [x] On disposable Neo4j, verify that separate graph nodes with the same label form one theme, that counts are distinct canonical items and equal the number of listed items, and that letter case, word forms, non-English labels and the two-item minimum behave as decided.
- [x] Verify owner corrections: a rejected or replaced finding leaves its old theme, an added or replacement finding joins the right one, a shared rename moves every linked item, and a separated finding follows the documented rule. Competing and unresolved AI findings stay out.
- [x] Verify [review fixes](milestone-20-theme-browser-architecture.md#review-fixes): corrected, removed, added, merged and uncertain findings, and the undo of each. Record the result in P2-M24's checklist as well.
- [x] Verify account scope with shared items, theme counts and items with **Show historical records** off and on, videos, canonical merge, removal and reimport.
- [x] Verify stable paging, rejection of a page request after the library changes, and refresh during a running Analyze job that keeps the selected theme, item and scroll position while they still exist, including with several pages loaded and when an item is opened during the job.
- [x] Verify that **Select all**, from the list and from the **Edit** menu, covers loaded items only, that **Review selected…** passes the same items, and that a bulk removal prepared before a library change is refused.
- [x] In Qt Quick, verify loading, an empty library, nothing described, nothing analyzed, no theme selected, no shared themes, partial analysis, no filter matches, a theme that disappears, read failure with retry, and unavailable library states. Verify that switching Browse views or leaving Browse preserves each view's state and scroll position, and that **Show in Browse** leaves Themes.
- [x] In the native app with synthetic data at 1500 × 900 and a wider size, verify the view bar, theme list, items, details, **Search for this theme**, **Find similar photos**, **Show in Graph** and return navigation with [Peekaboo](../../contribution-guide.md#gui-verification-with-peekaboo).
- [x] Record `make check`, `make test-focused SUITES=native`, the new `db-themes` suite, `db-search` for the shared word forms, `db-browse` for the worker, `db-review` and `db-corrections` for the claims themes read, and the `themes-scale` measurements under the [required validation](../../contribution-guide.md#required-validation). `make test-changed` selects every suite because the new modules edit `lib.rs`, so record the unrelated database suites as not applicable. Add `db-upgrade` if the measurement gate needs a schema version.
- [x] Update the [affected documentation](milestone-20-theme-browser-architecture.md#documentation) in the same change.

### Evidence

Recorded on 2026-12-24 with synthetic data only. The owner approved closing the milestone the same day.

- `make check` passed: 544 tests in 17 suites. `native` passed 4 of 4, `db-themes` 3, `db-search` 1, `db-browse` 2, `db-review` 6, `db-corrections` 4 and `db-removal` 3. The [measurements](milestone-20-theme-browser-architecture.md#measurements) come from `themes-scale`. The other database suites are not applicable, because this milestone changes no schema and no writes.
- **Refresh.** The desktop tests deliver newer library revisions to the controller, with 83 items loaded and an item opened between them. No real Analyze job ran during the check.
- **Reimport.** `db-removal` confirms that a reimported item is a new record. It has no findings until it is analyzed, so it then joins themes as any new item does. No test covers a reimported item inside a theme.
- **Native.** Peekaboo covered the view at 1500 × 900 and 1709 × 968 points, without the title bar: the list, items, details, **Search for this theme**, **Find similar photos**, **Show in Graph**, **Analyze…** and each return. With the owner's permission, real input covered the arrow keys and **Edit → Select All**. Peekaboo reported the wheel scroll as failed, although the list had moved. The new position was kept on return.
- **Found and fixed.** A result list lost its scroll position on return, in Search as well. A later review the same day fixed four more defects, each with a test: blank details after removing the open item, a filter that missed other word forms, a theme list without visible focus while the filter hides the chosen theme, and menus that showed the first choice on return.
- **Before closing.** On `41754c5`, which includes the review fixes, `make check` passed 582 tests in 17 suites, `native` 4 of 4 and `db-themes` 3.
