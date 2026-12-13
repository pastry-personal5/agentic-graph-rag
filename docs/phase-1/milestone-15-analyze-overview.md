# P1-M15 — Analyze

Status: Planned

Let the owner run Analyze on waiting or all described items for one or all accounts. Publish connected triples with evidence and replace earlier AI findings only after successful reanalysis.

## Scope

- Deliver **New analysis**, **Start analysis**, account and item choices, an estimated count, and analysis history and progress using shared job controls.
- Analyze the saved description and bounded local evidence. People are described generically under the current [owner decision](../product-behavior.md#deferred-owner-decisions).
- Publish claims and their evidence for later graph inspection and correction. Video frame evidence, Graph exploration, owner correction controls, web research, Review and automatic follow-up are covered by [later milestones](phase-1.md#milestones).

## Implementation prerequisites

Follow the [architecture plan](milestone-15-analyze-architecture.md), [Analyze GUI](../ux-gui.md#analyzing-the-library), and [publication rules](../software-architecture.md#analysis-and-publication). Seed versioned descriptions and deterministic provider replies to verify Analyze while P1-M14's connector is being qualified. End-to-end acceptance uses descriptions produced by [P1-M14](milestone-14-photo-titles-and-descriptions-overview.md).

## Completion checklist

- [ ] Verify account filters, **Waiting items** and **All items**, estimate and empty-state reasons. Confirm the eligible set and description revisions are fixed at first run and reused on resume.
- [ ] Publish zero, one, or several valid triples from fixture descriptions. Connect shared entities only where evidence supports the link and record provisional associations. Reject malformed claims, unsupported identities and invalid UTF-8 evidence ranges without partial publication.
- [ ] Verify successful reanalysis replaces earlier AI findings atomically, and that cancellation before commit or invalid output preserves prior results. Resolve a lost commit reply from the receipt and verify the result is published once. Check applicable corrections and review precedence with seeded state.
- [ ] Race Analyze with removal and replacement of a description or cited nearby evidence. Verify obsolete work cannot publish and failed or stale items can be selected again when eligible. Verify the item's private graph evidence is removed without deleting unrelated support.
- [ ] Run a shared-queue job against a disposable library, including restart and call-limit recovery. Verify history, progress, Problems and keyboard focus on the target Mac, and run the applicable [required validation](../contribution-guide.md#required-validation).
