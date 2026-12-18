# P1-M18 — Visual Similarity and Themes

Status: Planned

Enable **Find similar photos** for a selected item, using local image vectors in a Neo4j vector index. Group items into tentative themes from current text and effective graph claims, kept separate from established facts.

Plan: [Architecture](milestone-18-visual-similarity-and-themes-architecture.md)

## Owner decisions

- Keep search vectors and thumbnails on the owner's Mac. Compute vectors with a compatible local image encoder, independently of Describe, so a caption failure leaves visual search usable. [Local data](../product-behavior.md#local-data) · [AI processing step 2](../software-architecture.md#analysis-and-publication)
- Resemblance cannot establish identity, and a repeated location alone cannot establish one outing. Show themes and event groupings as tentative. [Search, exploration and answers](../software-architecture.md#search-exploration-and-answers)
- Local encoding is unmetered and consumes no call allowance.

## Open choices

- The image encoder model, its license and its vector dimension need implementation review. Record the candidate comparison in a research note before the encoder is fixed. The owner approves any new dependency.

## Scope

Encode photos and the P1-M16 sampled video frames, backfill existing items as a recoverable job, and search similar items across **All accounts** or one account. Each canonical item appears once, and a video ranks by its best frame. Theme lists combine effective claims, current text and visual candidates. Graph exploration, owner corrections, web research, Ask, historical-record filters and Review arrive in their [scheduled milestones](phase-1.md#milestones).

## Completion checklist

- [ ] Write the encoder research note with candidates, licenses, model size, speed on the owner's Mac and retrieval quality on synthetic fixtures. Record the owner's dependency approval.
- [ ] On disposable Neo4j, verify vector writes, index creation and readiness, rejection of non-finite, zero and wrong-dimension vectors, and that only current compatible embeddings are eligible. Verify self-exclusion, stale-revision removal, account filtering, best-frame collapse per video, stable ties, widening and exact scoring of small sets.
- [ ] Run a backfill job with Stop, Resume, Cancel and restart, and confirm partial-coverage feedback. Verify that removal deletes embeddings, a pixel change replaces the vector, and an index rebuild restores search from stored vectors. Verify the schema upgrade with backup and retry.
- [ ] Verify theme lists separate tentative groupings from effective facts and recompute after a description or claim changes.
- [ ] In the macOS app with synthetic data, verify **Find similar photos** from Browse and Search, results, paging, selection and empty, unavailable-index and failed states. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo). Record full-size timing as a P1-M64 deferral.
