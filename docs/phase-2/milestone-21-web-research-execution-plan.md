# P2-M21 — Web Research Execution Plan

Status: Active

Seven stages, each with its own checks. The pilot of both search services comes first, because poor results would change or stop the rest.

[Overview](milestone-21-web-research-overview.md) · [Architecture](milestone-21-web-research-architecture.md) · [Phase order](phase-2.md#p2-m21--web-research)

## Before starting

- [x] Research the providers and record the owner's selections. [Research](milestone-21-web-search-providers-research.md)
- [x] The owner approved the [planning calls](milestone-21-web-research-overview.md#approved-planning-calls) on 2026-12-24.
- [x] The owner creates a free Tavily account with no payment method, and puts the key in the private configuration file. Wikipedia needs no account, so its half of stage 1 can start first.

## 1. Search services and pilot

- [x] Add the `web` module, the Tavily key lookup, limits and error mapping to `agr-places`. Test each service with scripted replies: the exact request, results, no results, every error, and replies that are too large, malformed or redirected. Check that search operators and quotation marks in a term have no effect on Wikipedia.
- [x] Test every row of the [fallback table](milestone-21-web-research-architecture.md#fallback-to-wikipedia), and both services failing.
- [x] Register `live-wikipedia` and `live-tavily` in the [suite catalog](../../scripts/test_suites.py), beside `live-geoapify`. They send only the public and invented cases of the [pilot](milestone-21-web-search-providers-research.md#pilot). `live-tavily` stops before the free monthly searches run out.
- [ ] Run the pilot on both services on two days. Give the owner the results privately, and get their decision before stage 2.
  - Wikipedia ran on 2026-12-24 and 2026-12-25, and Tavily on 2026-12-25. Tavily's second day and the owner's decision are open. Stages 2 to 7 were built before the decision, because the pilot's own check needs the finding rules. Nothing merges before it.

**The repository is public, and Tavily's terms don't allow sharing its performance results.** Keep rates, response times and example results in the private report under `target/test-runs/`. In these docs, record only that the pilot ran, how many Tavily searches it used and what the owner decided.

## 2. Finding rules

- [x] Add `located_in` and `made_by`, the web excerpt input, lookups and notes to `evidence.rs`. Test each kind with its evidence and without it, a subject found only in a nearby photo, a name inside a longer word, and Korean, Chinese and French text.
- [x] Reject web support for people, events, capture places and dates. Reject more than two lookups, copied text that doesn't match, and each kind of private text.
- [x] Add the lookup section to `graph_claims.yaml` and a new `web_claims.yaml`. Test that the prompt is unchanged when web search is off.

## 3. Records and upgrade

- [x] Add schema 18, saved lookups and findings, reuse, expiry and cleanup. Test an upgrade from a filled schema 17 library, and an interrupted one.
- [x] Extend `invalidate`, `purge`, removal and canonical merge. Test a subject that is corrected or removed, an excerpt that two items use, and removal of one and then both.

## 4. Search steps

- [x] Build the saved steps, `Call::Search` and its routing. Add a `db-web` suite with scripted searches and model replies.
- [x] Test a full item with zero, one and two lookups, a reused result, two workers that need the same lookup, and one remaining call.
- [x] Test Stop, Cancel and a restart in every step, an uncertain search, a failed reading step, a changed description between steps, and the switch turned off in the middle. Check the exact used and reserved counts each time.
- [x] Test a job that switches to Wikipedia in the middle, one with no Tavily key, and a Resume that returns to Tavily. Test the new stop reason when neither service answers, and Resume after it.

## 5. Settings and Analyze setup

- [x] Build the **Web search** page, the preference, the test action and the setup and progress texts. Test no key, a refused key, a used-up plan, one or both services failing the test, a late test reply, and an Analyze backend that may read files or run commands.
- [x] Remove the placeholder from Settings.

## 6. Browse, Traverse, Ask, Status and Review

- [x] Show sources, the Wikipedia licence and notes in Browse and Traverse, and support both new types in owner corrections.
- [x] Teach Ask both types. Test that "photos taken in Paris" doesn't return a photo of a Musée d'Orsay poster, and that "photos of things in Paris" does and explains why.
- [x] Count web triples in Status.
- [x] Give Review the saved excerpts, then repeat its labeled set and a short live review on oMLX. The owner's limit stays at zero wrong removals or corrections. Then tick the web evidence check in [P2-M24](milestone-24-review-execution-plan.md#stage-9-evidence).

## 7. Live check and closeout

- [x] Run a short live Analyze with oMLX on synthetic photos and a synthetic video, once with Tavily and once with Wikipedia only. Use a disposable library, and compare it with the same run with web search off.
- [x] Run `make check` and these suites:
  - `db-web,db-analysis,db-review,db-jobs,db-upgrade,db-corrections,db-removal,db-import`
  - `db-status,db-browse,db-search,db-graph,db-ask,db-themes`
  - `qml-settings,qml-analysis,qml-browse,qml-graph,qml-corrections,qml-review,qml-ask,qml-status`
- [ ] Check Settings, Analyze setup, Browse details and the **Evidence** tab with [Peekaboo](../contribution-guide.md#gui-verification-with-peekaboo).
  - The Settings page, Analyze setup and Status passed on 2026-12-25. Browse details and the **Evidence** tab are blocked, because the Mac's screen locked during the check.
- [x] Update product behavior, the software architecture, the Settings, Traverse and terms docs, the user guide, the example configuration and the test data guide.
- [ ] Record the evidence and the total number of live Tavily searches in the overview, and apply the [definition of done](../development-process.md#definition-of-done).
