# P1-M21 — Web Research

Status: Planned

Let Analyze use independently configured text and visual web search providers when they add useful context. Meter every search against the job's allowance and keep the evidence for reuse in later analyses and reviews.

Plan: [Architecture](milestone-21-web-research-architecture.md) · Research: to be written first

## Owner decisions

- Text and visual search providers are independently configurable. Agents may send crops or whole images to a visual search provider without a per-search prompt. [AI processing](../product-behavior.md#ai-processing)
- Each text or visual search consumes one unit of the job's allowance, including a free search. [Per-job accounting](../software-architecture.md#per-job-accounting)
- The agent may read details from nearby photos and use them in searches. Exclude account labels, owner identity, exact coordinates and file names. Re-encode outgoing images without embedded metadata. [Analysis and publication step 3](../software-architecture.md#analysis-and-publication)
- 2026-12-18: the owner asked for careful provider research, written up as research docs, before any P1-M21 implementation.

## Open owner decisions

- **Text search provider.** Decide after the research doc. [Deferred owner decisions](../product-behavior.md#deferred-owner-decisions)
- **Visual search provider.** Left open by the owner on 2026-12-18. Decide after the research doc.

## Scope

Typed text and visual lookups during Analyze, page fetches only for URLs the adapter returns, a public evidence cache, and settings for each provider. Review reuses saved findings and makes no new searches. Ask stays local.

## Completion checklist

- [ ] Write `milestone-21-web-search-providers-research.md`. Compare text and visual providers on result quality for the owner's subjects (labels, landmarks, products, non-English text), API terms on storing and reusing results, image retention and training use, pricing and free quotas, rate limits, credential handling, regional availability and failure behaviour. Cite current primary sources with access dates. Record the owner's choice of each provider in [product behavior](../product-behavior.md#owner-approved-constraints).
- [ ] With fake adapters, verify Rust-built queries reject entities absent from the read evidence, cap length, strip excluded fields, and re-encode images without metadata. Verify page fetches reject non-HTTPS, loopback and private addresses after resolution and on every redirect.
- [ ] Verify each search reserves and settles one unit, cache hits and coalesced lookups consume zero, an at-capacity job holds searches and stops with the limit reason, and an uncertain search is never resent. Verify reuse requires separate identity evidence for a second photo and a corrected identification invalidates the match.
- [ ] On disposable Neo4j, verify web findings are stored as evidence with URL, retrieval time and freshness, cited by claims, read by Review fixtures, and deleted by item removal when no surviving item cites them.
- [ ] Verify the [Status web-triple count](milestone-40-status-architecture.md#analyze-and-web-supported-triples) on the same library. Check numeric zero when no current Analyze triples cite verified web evidence, deduplication across citations, and changes after evidence invalidation or item removal.
- [ ] Run a live check against each chosen provider with synthetic public images and record the result. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo) for the provider settings.
