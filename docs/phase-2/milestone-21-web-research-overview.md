# P2-M21 — Web Research

Status: Planned

Let Analyze use independently configured text and visual web search providers when they can resolve a visible subject or establish a relevant public fact. Meter every submitted search against the job's allowance and retain traceable, permitted evidence for reuse in later analyses and reviews.

Plan: [Architecture](milestone-21-web-research-architecture.md) · [Execution plan](milestone-21-web-research-execution-plan.md) · [Provider research](milestone-21-web-search-providers-research.md)

Continued from [P1-M21](../archive/phase-1/phase-1.md#p1-m21--web-research).

## Owner decisions

- Text and visual search providers are independently configurable. Agents may send crops or whole images to a visual search provider without a per-search prompt. [AI processing](../product-behavior.md#ai-processing)
- Each text or visual search consumes one unit of the job's allowance, including a free search. [Per-job accounting](../software-architecture.md#per-job-accounting)
- The agent may read details from nearby photos and use them in searches. Exclude account labels, owner identity, exact coordinates and file names. Re-encode outgoing images without embedded metadata. [Analysis and publication](../software-architecture.md#analysis-and-publication)
- On 2026-12-18, the owner requested written provider research before implementing web search.

## Open owner decisions

- **Text search provider.** Tavily leads the comparison on documented local retention and reuse. Account terms, regional access, owner selection and live qualification are pending. [Text provider comparison](milestone-21-web-search-providers-research.md#text-candidates) · [Deferred owner decisions](../product-behavior.md#deferred-owner-decisions)
- **Visual search provider.** Left open by the owner on 2026-12-18. Decide after the research doc.

The research must establish which providers permit the intended local retention and reuse, what processing and retention of submitted images they perform, and the costs of the required request shapes. Present recommendations for each search mode and obtain the owner's selections before implementing adapters or changing dependencies. Record the selections and any resulting retention or upload conditions in product behavior. If no candidate meets a mode's requirements, bring that mode back to the owner for a decision.

## Scope and prerequisites

- Build on M13 durable dispatch and accounting, M15 Analyze and literal evidence validation, P2-M18 frame provenance, M19 evidence inspection, and M20 authoritative corrections and occurrence separation. Confirm the current schema and correction and media merge contracts after the preceding milestones land.
- Add bounded typed text and visual lookups during Analyze, optional direct fetches of public pages returned by approved adapters, a library-local evidence cache, and independent provider controls in **Settings → Web search**.
- Qualify text extraction with the existing model connectors and prompt assets. Keep the current local-only Analyze path usable when search is disabled or a subject needs no research. Search is an optional investigation step within the existing Analyze job.
- Treat a visual match as a candidate identity. Require independent evidence linking the selected photo to that subject before publishing a new assertion about the photo. Text research can also use verified video observation spans. Qualify the availability and precise source identity of any visual video input before enabling it.
- Retain supported web citations in Browse and Traverse, including the source URL, retrieved excerpt and date. Review in P2-M24 reuses saved findings without making new searches. Ask continues to query the local library.

## Completion checklist

- [ ] Complete the [provider research and owner decisions](milestone-21-web-research-execution-plan.md#1-provider-research-and-selection), including a reproducible benchmark, current primary-source terms, pricing and privacy evidence, and recorded provider selections.
- [ ] Verify the existing no-search Analyze path, the bounded typed investigation protocol and model repair path with deterministic replies. Reject invalid references, queries and crops, prompt-injected commands, unsupported claims and uncorroborated identities.
- [ ] Verify provider isolation, metadata-free outbound images, excluded-field filtering, credential redaction, and direct page fetch address, redirect, connection and size limits.
- [ ] Verify every submitted search settles one unit; cached and coalesced results consume zero additional units; uncertain operations cannot be inadvertently resubmitted; and limit stops, Stop, Resume, Cancel and restart preserve work and usage correctly. Preserve extraction's independent attempt budget and finish runnable work at the limit.
- [ ] On disposable Neo4j, verify additive upgrade, immutable web citations, bounded cache reuse, independent photo identity support, M20 precedence and invalidation, saved-evidence reads suitable for Review, and cleanup on supersession, merge, cancellation and removal.
- [ ] Verify the [Status web-triple count](../archive/phase-2/milestone-19-status-architecture.md#analyze-and-web-supported-triples) on the same library. Check numeric zero when no current Analyze triples cite verified web evidence, deduplication across citations, and changes after evidence invalidation or item removal.
- [ ] Verify the separate text and visual settings, readiness tests, Analyze setup estimate and search-related progress and Problems, and persisted evidence in Browse and Traverse. Existing disabled, unconfigured and no-search paths remain supported.
- [ ] Complete short live qualifications of the selected providers and model request shape using synthetic or public test material with permission to upload it. Record the exact service, endpoint, request shape, model, limits and observed results without private payloads or credentials.
- [ ] Run the applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo). Update affected specifications and user documentation, and record results and deferred coverage here before closing the milestone.
