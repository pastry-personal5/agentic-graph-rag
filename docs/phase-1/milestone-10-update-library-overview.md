# P1-M10 — Update Library

Status: Planned

Queue an update from a verified Google Photos account and starting item. Match each visited item to the library and let the owner browse each account in its observed Google Photos order.

## Scope

- Add Update library as a job kind with setup, history, progress, recovery and Problems in the shared queue.
- Match visited items to the account's imported media, add new items with bounded thumbnails, and save each observed **Next** link with a checkpoint that is safe to replay.
- Add **Google Photos order** to Browse for one account at a time, with separate segments, gaps and items without a verified position.

Removal, AI descriptions, call limits, follow-up jobs and transfers between accounts belong to [later milestones](phase-1.md#milestones).

## Implementation prerequisites

- Complete [P1-M28](milestone-28-one-record-per-photo-overview.md) first, then revise this plan for [its effects](milestone-28-one-record-per-photo-architecture.md#effects-on-later-milestones). The plan still assumes one record per account and schema version 5.
- [P1-M9](milestone-09-google-photos-browser-overview.md) is done and supplies the account and item checks. It did not check switching accounts with an item open on the real site, so [live qualification](milestone-10-update-library-architecture.md#live-viewer-qualification) covers that.
- Follow the [architecture plan](milestone-10-update-library-architecture.md). It lists the [P1-M7 and P1-M8 code](milestone-10-update-library-architecture.md#affected-modules) that assumes every job is an import or every position is a capture time.
- The owner [approved live access](../product-behavior.md#owner-approved-constraints) on 2026-12-13. Pass the [page checks](milestone-10-update-library-architecture.md#live-viewer-qualification) before enabling it. Fixture work does not need them.
- Check the [Takeout item ID](milestone-10-update-library-architecture.md#match-viewer-items) in the owner's export before writing the matching rules. Without it, updates can add duplicates of imported items.

## Completion checklist

- [ ] **Setup.** With the fixture viewer, verify a missing initial import, no open item, an unclear account, the wrong account and an eligible item. An account becomes eligible as soon as its first import finishes, without opening Browse. A confirmed account expires when a page loads and cannot override a different address. Until the page checks pass, the app keeps **Start update** disabled with an explanation.
- [ ] **Queue.** Run an import and an update in one queue, one at a time. A queued update opens its saved item after the owner navigates elsewhere. A finished update leaves an earlier import problem visible. Opening an update keeps the open import, and the Job menu and **View progress** act on the right one.
- [ ] **Matching.** Across two accounts, verify a known item, a Takeout ID match if qualified, a corroborated match, an ambiguous match, a new item, a file that Takeout renamed, and two viewer items that share one imported record. Importing an export again adds the new source fields without adding media. An import after an update [reuses the item that the update added](milestone-10-update-library-architecture.md#reuse-viewer-items-during-import), keeping its ID, links and thumbnail, and adds a separate record only when no item or several match. Accounts never mix.
- [ ] **Metadata.** Verify retained provenance, bounded thumbnails, capture-time placement with and without an offset and after a later import, Browse with a new item that has no filename or thumbnail, and that an unreadable item keeps its position and appears in **Problems**.
- [ ] **Recovery.** Verify each [outcome](milestone-10-update-library-architecture.md#outcomes), a repeated step, a lost commit reply, stop and restart without committing the checkpoint item again, an account switch during **Next**, and an account signed in under `/u/1`. Late replies never write, advance progress or stop the next job. Quitting during a viewer request does not hang and leaves the job stopped as `app_closed` on the next open.
- [ ] **Links.** Verify an inserted, removed and moved item, a pending link and its later activation, a repeated item, a verified end and an inconclusive end. Displaced items stay in the library and unvisited links stay intact. Record step times on a chain of 100,000 synthetic items, including a step in the middle and one with 100 pending links. Compare them with the [planning measurements](milestone-10-update-library-architecture.md#link-rules).
- [ ] **Browse order.** Page forward and backward through a long chain, several segments and unverified items. Switch account and order with an item selected, and verify row order, focus and each kind of selection.
- [ ] **Upgrade.** Upgrade a populated version 4 library and resume an interrupted version 4 upgrade. Import history and stopped imports still work.
- [ ] **Privacy.** After the fixture runs, the app log and standard error contain no addresses, item IDs, filenames or media URLs.
- [ ] **Live access.** Record the page checks. If they pass, complete a short pass with the owner on the target Mac and compare it with the main timeline. Otherwise record the blocked checks.
- [ ] Run the [required Cargo, Qt Quick and Peekaboo checks](../contribution-guide.md#required-validation) and update the affected docs. The browser changes, so run the Qt Quick suite with `tests/viewer_server.py`. This milestone also changes the schema, jobs, imports and Browse, so run every [disposable Neo4j test](../contribution-guide.md#test-data) except the private export, plus the new `disposable_neo4j_updates_the_library`.
