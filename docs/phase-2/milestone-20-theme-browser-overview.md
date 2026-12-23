# P2-M20 — Theme Browser

Status: Planned

Let the owner browse photos and videos by shared subjects, such as gardens, tea ceremonies, and coastal landscapes. Group items by the labels of their effective findings, with owner corrections applied.

Plan: [Architecture](milestone-20-theme-browser-architecture.md) · [Phase 2](phase-2.md#p2-m20--theme-browser)

Continued from [P1-M38](../archive/phase-1/phase-1.md#p1-m38--theme-browser).

## Owner decisions

On 2026-12-19 the owner moved theme browsing out of [P1-M18](../archive/phase-1/milestone-18-visual-similarity-overview.md) into its own milestone, scheduled after P1-M20 so it can use current findings and owner corrections. Both prerequisites are done.

On 2026-12-23 the owner approved these decisions:

1. **Placement.** Add **Browse by theme** to the Browse view bar. **Themes** fills the side panel, as **Date groups** does for capture time. The list pane shows the selected theme's items and the content pane shows the existing item details.
2. **What counts as a theme.** Use the labels of **Has theme**, **Shows activity**, and **Depicts** (things) findings, with a control to show one kind. List a label once at least two items in scope carry it. Including things brings in everyday objects such as tables, which the kind control can hide.
3. **Naming.** Ignore letter case and treat English singular and plural forms as one theme, using the existing [search word forms](../archive/phase-1/milestone-17-photo-search-architecture.md). Show the form that most items use. Synonyms and translations stay separate, so “kayak” and “카약” are two themes. The rule also joins a few unrelated words, such as “glass” and “glasses”.
4. **Text and visual matches.** Keep them out of the theme's items, so every listed item has a finding behind it. Offer **Search for this theme**, which opens Basic Search with the label and account filled in, and the existing **Find similar photos** on each item. This replaces the earlier plan to use saved descriptions as evidence and allow tentative visual matches.
5. **Filters.** Offer account, kind, and a field that filters the theme list by name. Order themes by item count and items by capture time, newest first.
6. **Selection.** Let **Select all** cover the loaded items, as in Search, and refuse a bulk removal if the library changed after the items were selected. The Browse timeline instead selects every matching item, loaded or not.
7. **Events.** Leave outings and other events out. Each unedited event finding has its own graph node, so grouping by name could present separate outings as one. Traverse and Ask keep showing events with their evidence.

## Scope

**In scope**

- A paged theme list with item counts, for all accounts or one account.
- The selected theme's photos and videos, each canonical item listed once, with the existing details, findings, corrections, **Show in Graph** and removal actions.
- Results that follow new analyses, owner corrections, merges, removals and account changes.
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

- [ ] Record list and item timings on the 100,000-item fixture with findings, the owner's approval of the latency target, and the resulting choice between on-demand reads and a stored label. [Measurement gate](milestone-20-theme-browser-architecture.md#measurement-gate)

Acceptance:

- [ ] On disposable Neo4j, verify that separate graph nodes with the same label form one theme, that counts are distinct canonical items and equal the number of listed items, and that letter case, word forms, non-English labels and the two-item minimum behave as decided.
- [ ] Verify owner corrections: a rejected or replaced finding leaves its old theme, an added or replacement finding joins the right one, a shared rename moves every linked item, and a separated finding follows the documented rule. Competing and unresolved AI findings stay out.
- [ ] Verify account scope with shared items, theme counts and items with **Show historical records** off and on, videos, canonical merge, removal and reimport.
- [ ] Verify stable paging, rejection of a page request after the library changes, and refresh during a running Analyze job that keeps the selected theme, item and scroll position while they still exist.
- [ ] Verify that **Select all** covers loaded items only and that a bulk removal prepared before a library change is refused.
- [ ] In Qt Quick, verify loading, nothing analyzed, no shared themes, partial analysis, no filter matches, a theme that disappears, read failure with retry, and unavailable library states. Verify switching Browse views preserves each view's state.
- [ ] In the native app with synthetic data at 1500 × 900 and a wider size, verify the view bar, theme list, items, details, **Search for this theme**, **Find similar photos**, **Show in Graph** and return navigation with [Peekaboo](../contribution-guide.md#gui-verification-with-peekaboo).
- [ ] Record `make check`, the new `db-themes` suite, `db-search` for the shared word forms, any other database suite `make test-changed` selects for the changed paths, and the `themes-scale` measurements under the [required validation](../contribution-guide.md#required-validation).
- [ ] Update the [affected documentation](milestone-20-theme-browser-architecture.md#documentation) in the same change.
