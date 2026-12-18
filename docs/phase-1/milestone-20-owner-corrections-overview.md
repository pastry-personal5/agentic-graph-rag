# P1-M20 — Owner Corrections

Status: Planned

Let the owner correct metadata and graph claims with **Correct details…**. Owner edits take precedence over AI findings on every later run, and conflicting AI findings stay visible separately.

Plan: [Architecture](milestone-20-owner-corrections-architecture.md)

## Owner decisions

- Owner corrections remain authoritative on subsequent runs. Show conflicting AI findings separately and preserve the corrected value. [AI processing](../product-behavior.md#ai-processing)
- An owner replacement or rejection controls its claim slot across reruns. A new occurrence that could be the corrected object stays unresolved until distinguishable. [Analysis and publication step 6](../software-architecture.md#analysis-and-publication)
- Display an owner title edit first, then the generated title, then the capture time. A capture-time correction can change chronological placement and leaves observed viewer links intact. [Generated media text](../software-architecture.md#generated-media-text)

## Scope

Correct the title, description, capture time and place, and replace, reject or add claims on a selected item. Rename and separate entities where the owner disagrees with a grouping. Removal still deletes the item's corrections. Review-specific undo arrives in P1-M25.

## Completion checklist

- [ ] On disposable Neo4j, correct each supported field and claim. Verify the correction creates a new claim version with owner evidence, moves the current link, and keeps its predecessor. Verify a second occurrence keeps an independent slot.
- [ ] Rerun Analyze with **All items** and confirm owner-controlled slots keep their values, disagreeing AI results appear as grouped competing findings, and other claims publish normally. Verify a correction during an in-flight analysis routes the result to a conflict or rejects it as stale, and the call stays counted.
- [ ] Verify that a correction invalidates dependent themes, text matches and cached answers in the same commit, and Search and similarity reflect it without a rebuild. Verify removal deletes the corrections and Allow reimport starts without them. Verify the schema upgrade with backup and retry.
- [ ] In the macOS app, open **Correct details…** from Search, Browse and Graph. Verify validation, Cancel as default, the authoritative badge and competing findings in **Findings** and Graph. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo).
