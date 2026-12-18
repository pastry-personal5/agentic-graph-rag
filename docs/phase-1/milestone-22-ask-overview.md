# P1-M22 — Ask

Status: Planned

Enable **Ask** in Search so the owner can ask natural-language questions about the library and get an answer whose claims cite supporting photos and evidence.

Plan: [Architecture](milestone-22-ask-architecture.md)

## Owner decisions

- Keep **Find photos** and **Ask** together above the active field, labelled **Search photos** and **Ask a question**, and retain each mode's input and results when switching. [Search, Browse and Graph](../ux-gui.md#search-browse-and-graph)
- Attach citations to the claims they support. Opening a citation shows the photo and evidence, and returning restores position and focus. When only supporting photos are available, show them with a short explanation.
- A question has no job ID and draws on no job's allowance. It uses the **question answering** task assignment. [Per-job accounting](../software-architecture.md#per-job-accounting)
- Abstain when support is missing. Vector similarity can rank results but cannot prove completeness. [Search, exploration and answers](../software-architecture.md#search-exploration-and-answers)

## Scope

Questions over effective claims, current text, metadata and P1-M18 similarity, with deterministic filters and counts. Ask makes no web searches. Historical-record filtering arrives in P1-M23.

## Completion checklist

- [ ] With a deterministic answer backend, verify plan validation, filter and count execution, evidence keyed by ID, rejection of unknown references and uncited assertions, abstention, and display of unresolved filters.
- [ ] On disposable Neo4j, verify exhaustive questions enumerate graph matches independently of any vector cutoff. Change evidence during generation and verify one regeneration, then the evidence-only page on a second change. Verify a correction or removal invalidates cached answers.
- [ ] Verify the question attempt is recorded under its request ID with no reservation, an uncertain attempt is not resent, and an unavailable backend leaves verified photo results accessible.
- [ ] Qualify the question-answering prompt on oMLX with synthetic data and record the result.
- [ ] In the macOS app, verify mode switching, citations, focus restoration, supporting-photos-only, abstention, unavailable-backend and failed states. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo).
