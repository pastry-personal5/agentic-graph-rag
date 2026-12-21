# P2-M20 — Theme Browser

Status: Planned

Let the owner browse library items by shared subjects, such as gardens, tea ceremonies, and coastal landscapes. Use saved descriptions and effective graph findings as evidence and optionally include tentative visual matches from P1-M18.

Plan: [Architecture](milestone-20-theme-browser-architecture.md)

Continued from [P1-M38](../archive/phase-1/phase-1.md#p1-m38--theme-browser).

## Owner decision

On 2026-12-19 the owner moved theme browsing out of [P1-M18](../archive/phase-1/milestone-18-visual-similarity-overview.md) into its own milestone. Schedule it after P1-M20 so the feature can use current findings and owner corrections.

## Scope and open choices

Browse shared subjects across library items and inspect their supporting details. The existing safeguards apply: visual resemblance cannot establish identity, and repeated location alone cannot establish one outing. Groupings without supporting claims remain tentative. Confirm the navigation placement, theme discovery rules, naming, filters and treatment of event groupings with the owner before implementation.

## Completion checklist

- [ ] Resolve the Theme Browser interaction and grouping decisions with the owner and complete its architecture plan.
- [ ] Verify the theme list and associated media against current text, effective claims, owner corrections, canonical account copies and account filtering. Verify tentative visual candidates are distinguished from findings and refresh after evidence changes or removal.
- [ ] Verify bounded paging, empty and failure states, selection and evidence navigation on synthetic fixtures with the applicable [required validation](../contribution-guide.md#required-validation) and [GUI verification](../contribution-guide.md#gui-verification-with-peekaboo).
