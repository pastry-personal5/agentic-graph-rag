# P1-M17 — Photo Search

Status: Planned

Enable **Find photos** in the macOS app. Search local library items by saved text and account, including titles and descriptions as soon as Describe publishes them.

Plan: [Architecture](milestone-17-photo-search-architecture.md)

## Owner decisions

- Search current saved titles and descriptions, imported captions, saved place names, and effective Analyze findings. A place must be named in searchable text to match a place-name query.
- Match case-insensitively and include common English word forms such as `woman` and `women`. A label recorded as `五粮液` matches `Wuliangye` when that spelling is also saved in searchable text for the item. Search uses the saved spellings.
- Require every word in a multiword query. The words can appear in any order and in different fields. Rank by relevance, giving title matches the most weight. Break ties by newest capture date.
- Compare `Wuliangye`, `Woman`, and `Tea` in the app and Google Photos. The app passes when the expected photo is reachable anywhere in the results for each query. Record Google Photos outcomes for comparison.

## Scope

Search includes photos and videos with matching saved text, including items without Analyze findings. Each canonical item appears once. **All accounts** is the default, with one-account filtering available beside the results. Search reads the local library and uses its existing previews. Visual similarity, Graph exploration, owner corrections, Ask, historical-record controls, and Review arrive in their [scheduled milestones](phase-1.md#milestones).

## Completion checklist

- [ ] On disposable Neo4j, find items through each supported source of text. Cover an item before Analyze, one with an effective finding, and one with a superseded finding. Verify saved spellings, common word forms, multiword matching across fields, account filters, deduplication, and stable ranking across pages.
- [ ] Verify a later Describe or Analyze publication becomes searchable without rebuilding the library. Check removal, item merges, and revision changes during paging. Confirm empty queries, no matches, and failed reads produce the corresponding states.
- [ ] Walk through Search in the macOS app with synthetic data. Verify Command–F opens Search and focuses its field, then verify submission, account filtering, paging, selection, available photo actions, and reuse of private previews. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation), and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo).
- [ ] Have the owner compare the three agreed queries with Google Photos. Record expected-photo presence for each query in each app and leave personal photos and account identifiers out of the evidence.
