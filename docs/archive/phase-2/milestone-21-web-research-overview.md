# P2-M21 — Web Research

Status: Done

Let Analyze look up things and places it reads about in a photo or video, and save what it learns with the web source. Searches are text only and count toward the job's call limit. They go to Tavily, or to Wikipedia when Tavily can't be used.

[Architecture](milestone-21-web-research-architecture.md) · [Execution plan](milestone-21-web-research-execution-plan.md) · [Provider research](milestone-21-web-search-providers-research.md) · [Phase 2](../../phase-2/phase-2.md#p2-m21--web-research)

Continued from [P1-M21](../phase-1/phase-1.md#p1-m21--web-research).

## What the owner gets

A photo's description says "a grey DMG-01 handheld next to a Musée d'Orsay ticket". Without web search, Analyze can only repeat those words. With it, the photo also gains sourced findings:

```text
photo 17        ── depicts ──────▶ Game Boy          web: "… the Game Boy (model DMG-01) …"
Game Boy        ── made by ──────▶ Nintendo          web
Musée d'Orsay   ── located in ───▶ Paris             web
Musée d'Orsay   note: "The museum opened in 1986 in a former railway station."
```

None of these say that the photo was taken in Paris.

## Owner decisions

Decided on 2026-12-24, unless another date is given.

- **What a search can add.** Confirmed names, place links, maker links and background notes. [Rules for each](milestone-21-web-research-architecture.md#what-a-search-can-add)
- **Provider.** Tavily, for text search. The owner chose it knowing that Tavily may use search text to improve its services. [Research](milestone-21-web-search-providers-research.md#owner-selections)
- **Fallback.** Use Wikipedia's free search when Tavily can't be used. [When it applies](milestone-21-web-research-architecture.md#fallback-to-wikipedia)
- **Text first.** Visual search waits until after v2.0.0 as a [deferred decision](../../product-behavior.md#deferred-owner-decisions).
- **Excerpts only.** Evidence is the short passages that the search returns. The app doesn't open result pages.
- **Search cap.** At most two searches for one photo or video in one analysis.
- **People's names.** Searches may include them. A web result still can't identify a person in a photo by itself.
- **Live tests.** Use only Tavily's free monthly searches, and count every one. This replaces the hold of 2026-12-20 on trials that need an account key. Paid searches still need the owner's approval.
- **Accounting.** Each search uses one unit of the job's call limit, even when it is free. [Per-job accounting](../../software-architecture.md#per-job-accounting)
- **Nearby photos.** Searches may use details from nearby photos. They never include account labels, the owner's identity, exact coordinates or file names. [Analysis and publication](../../software-architecture.md#analysis-and-publication)

## Approved planning calls

The plan proposed these, and the owner approved them on 2026-12-24.

| Call | Reason |
| --- | --- |
| Web findings are provisional. | A search result can be wrong or about something else with the same name. |
| No web finding or note is attached to a person. | A note about some "Alex Lee" beside a person in a photo would claim that they are the same person. |
| Web search is unavailable while the Analyze backend may read files or run commands. | Web text comes from strangers and could try to misuse that access. Both permissions are off by default. |
| Wikipedia takes over when Tavily has no key, refuses the key, has no searches left, is busy or doesn't answer. It doesn't when Tavily answers with no results. | An empty answer is a real answer, and a second search would use another call. |
| The cap of two counts subjects looked up. A lookup that tries Tavily and then Wikipedia uses two calls, and Wikipedia is retried up to twice at one call each. | Each request is a call under the owner's accounting rule. |
| Requests to Wikipedia name the app and its public repository address as the contact. | Wikipedia requires a contact. The address shows the owner's GitHub account name, but no email address. |
| A found result is reused for 180 days, and an empty one for 30. | Names, places and makers rarely change. |
| The job stops with a reason only when neither service answers. | Continuing would mark items as analyzed without their web findings. |
| Each service passes the pilot only with no wrong finding in the ambiguous and no-match cases. | It matches the owner's zero-error limit for Review. |

## Scope

- Text lookups inside the existing Analyze job for photos and videos, with saved results that later items reuse.
- Two new finding types, **Located in** and **Made by**, in Browse, Traverse, Ask, Review, owner corrections and Status.
- A **Web search** page in Settings with a switch, the state of both services and a test. Web search also works without a Tavily key.
- The web evidence check that keeps [P2-M24](../../phase-2/milestone-24-review-overview.md#owner-decisions) open.

**Out of scope:** visual search, opening result pages, a choice or order of services, searches started by Review or Ask, and a separate research job.

**Turning it on doesn't revisit old photos.** Items that are already analyzed gain web findings only when they are analyzed again, for example with **All items**, which repeats their AI calls.

**Prerequisites:** all delivered. P1-M13 metered tasks, P1-M15 Analyze, P1-M20 owner corrections, P2-M18 video evidence, P2-M20 Themes and P2-M24 Review. The library is at schema 17, so this milestone adds schema 18 unless another change takes it first.

## Completion checklist

- [x] The owner has selected both services, and the research records their terms, price and limits.
- [x] The pilot ran on both services, the owner accepted the results, and the number of Tavily searches is recorded.
- [x] With web search off, Analyze sends the same prompt and publishes the same findings as before.
- [x] Each kind of web finding needs its evidence from the photo and from the web. Unsupported links, web-only identities and capture places or dates taken from the web are rejected.
- [x] Outgoing searches contain only approved terms. The key stays out of prompts, logs, the library and Settings.
- [x] Every search uses one unit, and a reused result uses none. The cap of two holds through Stop, Resume, restart and failures. An uncertain Tavily search isn't sent again in that job.
- [x] Each fallback case moves to Wikipedia, and the job says so. An empty search still publishes the item's local findings. When neither service answers, the job stops with a clear reason after other work finishes.
- [x] Wikipedia excerpts show their article link and licence.
- [x] An upgrade from schema 17 keeps every finding. Removal, reanalysis, corrections and merges leave no orphaned web text.
- [x] Browse and Traverse show the excerpt, source, link and date. Ask uses place and maker links without claiming where a photo was taken.
- [x] Status shows a number for **Web triples**, including zero.
- [x] Review judges web findings against their saved evidence, and its labeled set still has no wrong removal or correction.
- [x] The [required validation](../../contribution-guide.md#required-validation), [Qt Quick checks](../../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../../contribution-guide.md#gui-verification-with-peekaboo) pass, and the affected docs are updated.

### Evidence

Recorded on 2026-12-25 with synthetic, public and invented data only.

- `make check` passed: 634 tests in 17 suites. The 14 database suites in the plan passed 44 tests, and `native` 4 of 4. All ran after the fixes from the final review, except that one sentence rule changed after 11 of the database suites; `db-web`, `db-analysis` and `db-ask` ran again after it.
- **Live.** `live-web` ran Analyze and Ask on oMLX with web search off, with Wikipedia only, and with Tavily. It passed again on Wikipedia after the review fixes, as did `live-ask`. `live-omlx` covered a short live Review, and the [labeled set](../../phase-2/milestone-24-review-execution-plan.md) had no wrong removal or correction. The owner exempted Ollama on 2026-12-25.
- **Tavily searches used: 20**, all free: 11 in the pilot and 9 in the live Analyze run.
- **Final review.** A separate review found seven important defects and nine minor ones. The seven and five of the minor ones are fixed, each with a test. The important ones were a search that could be paid for twice, a web page that could name a person, web text sent to a Review backend with permissions, searches that went on after Settings showed web search as off, page titles read as markup, a missing explanation in Ask, and one oversized reply that stopped a whole job.
- **Pilot.** Wikipedia ran on two days and Tavily on one. The owner accepted the results on 2026-12-25 and skipped Tavily's second day.
- **Native checks.** Settings, Analyze setup, Status, Browse details with the link prompt, and the **Evidence** tab passed with Peekaboo on a disposable library.
- **Second review and the Cache card.** After the milestone was marked done, another review found seven more important defects, all fixed. All but one have a test: the check of a resumed job's permissions doesn't, because the case needs a permission to change while a job runs. Searches are now also reused across apostrophe styles, and Settings gained the **Cache** card.
- **Checks after those changes.** `make check` passed 636 tests in 17 suites. The 23 database suites passed 68 tests, and `db-index` failed once at `tests/index.rs:245` while other suites ran beside it. It then passed 3 of 3 runs alone. The cause isn't confirmed. `live-wikipedia`, `live-web` and `live-omlx` passed, and `live-web` sent 7 searches in its first run and 1 when it analyzed the same items again. `native-settings` passed, and the card and both of its dialogs were checked on a disposable library with 40,000 synthetic searches. `live-tavily` didn't run again, because no key was set.
- **Closing.** The owner approved closing the milestone on 2026-12-25. Merging and archiving wait for a separate decision.
