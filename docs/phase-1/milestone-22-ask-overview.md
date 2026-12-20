# P1-M22 — Ask

Status: Planned

Enable **Ask** in Search so the owner can ask about the local library and inspect the photos, video frames, and saved evidence behind each answer.

Plan: [Architecture](milestone-22-ask-architecture.md) · [Ask information architecture](../ux-ask-information-architecture.md) · [Ask GUI](../ux-ask-gui.md) · [Research and experiments](milestone-22-ask-research.md)

## Owner decisions

- In the Search destination, show a second vertical sidebar with **Basic Search** and **Ask** icon buttons. **Basic Search** opens the existing search interface. **Ask** opens a chat in the content pane, with messages above the composer. Enter sends and Shift–Enter inserts a newline. Show reasoning with each reply and stream responses when the assigned backend supports the delivery contract. [Search views](../ux-information-architecture.md#search-views) · [Ask GUI](../ux-ask-gui.md)
- Attach citations to the claims they support. Opening a citation shows the media item and evidence. Returning restores position and focus. When only supporting photos are available, show them with a short explanation.
- A question has no job ID and draws on no job's allowance. It uses the **Answer questions about the library** task assignment. If the evidence changes during generation, regenerate once. On a second change, show the current matching items without a written answer. [Product behavior](../product-behavior.md#ai-processing) · [Per-job accounting](../software-architecture.md#per-job-accounting)
- Abstain when support is missing. Vector similarity can rank candidates. Exhaustive queries require a complete deterministic match set. [Search, exploration and answers](../software-architecture.md#search-exploration-and-answers)

## Scope

- Answer questions about current descriptions, effective findings, and capture metadata. Support listing, counting, and earliest or latest among matching canonical media. Use account, date, place, and media kind filters. Report what matched the saved library records, with coverage limits where they affect the result.
- Investigate the saved Analyze triples through direct reads and registered two-hop paths, starting with media, event and place. For questions with missing evidence after the first retrieval, let the assigned backend request bounded follow-up graph reads and source inspection. Cite every relationship required for a joined answer. Keep provisional paths available as tentative evidence.
- Reuse M17 text search and M18 photo similarity for candidate retrieval and ranking, M19 for evidence inspection, and M20 for owner-corrected values. Use M38 theme results for discovery when available. Read retained M21 evidence locally under its existing validity and reuse rules. Ask makes zero web lookups.
- Keep one in-memory chat per open library. Follow-ups can reuse verified referents within the same account scope. Each submission has its own question request and can use multiple backend calls. Persistent chat history and text-to-image search are outside the proposed first release. M23 adds historical-record filtering.

## Completion checklist

- [ ] Script planning, adaptive reads and answer selection. Verify that paraphrases preserve intent, unresolved or contradictory filters stop exact answers, and every displayed assertion is assembled from verified facts or complete registered paths. Cover stale handles, repeated reads, budget exhaustion, wrong predicates and incomplete paths.
- [ ] On disposable Neo4j, verify exact counts and extrema independently of prompt size, page size, and vector availability. Cover shared copies, account-scoped captions, corrected or provisional findings, missing dates, and a match added outside the cited subset during generation. Verify that both edges and all cited support of a joined path respect the selected account, even when both endpoints of an edge are shared entities.
- [ ] Verify regeneration once, current evidence on a second change, and stale delivery fencing across removal, merge, reconnect, and scope or question changes. Verify that evidence opened from a citation resolves to the saved version and video frame.
- [ ] Verify durable question attempts with zero job reservations, reconciliation of uncertain attempts without redispatch, and usable local results when planning or answer selection is unavailable.
- [ ] Qualify planner, investigation and final-selection stages on the assigned oMLX model through the pinned connector with a synthetic corpus. Compare fixed and adaptive graph retrieval on held-out cases and record where extra turns improve fully supported answers. Record intent accuracy, complete-path retrieval, citation support, abstention, calls and latency using the [research rubric](milestone-22-ask-research.md#qualification).
- [ ] Verify the secondary sidebar, composer, reasoning, both response delivery paths, scroll anchoring and citation return using the [GUI acceptance walkthrough](../ux-ask-gui.md#acceptance-walkthrough). Record applicable [required validation](../contribution-guide.md#required-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo).
