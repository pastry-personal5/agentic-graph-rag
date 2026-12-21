# P1-M18 — Visual Similarity Execution Plan

Status: Done

Implement local, manual photo indexing and visual similarity in the `p1-m18` worktree. Start from the delivered Traverse at `86cc66b` and schema 12. Use disposable libraries and deterministic encoders for automated tests, and qualify the approved production encoder on the target Mac.

[Overview](milestone-18-visual-similarity-overview.md) · [Architecture](milestone-18-visual-similarity-architecture.md) · [Phase order](phase-1.md#p1-m18--visual-similarity)

## Decisions and gates

- The owner approved DINOv2 ViT-S/14, Core ML linkage and local provisioning of the verified model package outside the checkout. Use the existing conversion research, keep conversion tooling outside the app build, and document the artifact digest, license and local installation procedure.
- Qualify native preprocessing and output against the reference fixture. The owner approved at least 90% near-duplicate recall@10, at least 70% broad precision@10 and at most 15% false matches on no-match queries at the display cutoff. Record the independent holdout results and chosen cutoff before release.
- Use the architecture's retrieval and GUI acceptance criteria. The owner approved the calibrated raw cosine cutoff of 0.268864 on 2026-12-19. Full-size live indexing and timing are deferred to P1-M64. Keep unfinished checks unchecked and record the reason.

## 1. Encoder contract and verified thumbnails

- [x] Type the approved profile, exact thumbnail identity and validated unit vectors. Define the encoder boundary and use a deterministic implementation in automated tests.
- [x] Reuse the private thumbnail reader and expose a typed outcome to distinguish missing or damaged input from incompatible references and retryable I/O.
- [x] Add the native adapter and prove source-artifact verification, offline provisioning, preprocessing parity, cancellation, finite output, and resource bounds.

## 2. Schema and lifecycle

- [x] Add the schema 13 embedding constraint and profile index. Check its configuration and online status separately from required graph definitions. Verify migration from a populated schema 12 through backup, interruption and retry.
- [x] Add guarded embedding writes and cleanup in thumbnail replacement, repair, both merge paths and removal. Check that stale work cannot publish after a merge, removal or reimport.
- [x] Rebuild an app-owned index from current stored vectors and check that Browse, Search text, claims and Next remain usable while the vector index is unavailable.

## 3. Recoverable Index job

- [x] Wire the Index job through the shared queue and worker. Freeze an account-scoped canonical work set on first run, validate expected inputs at claim and publish, and commit vector, receipt and visible revision atomically.
- [x] Verify Stop, Resume, Cancel, restart, duplicate start, lost commit replies, overlapping scopes, concurrent Update library, per-photo errors, missing model, incremental eligibility and zero metered calls.

## 4. Similarity query and scale qualification

- [x] Implement a verified reader with account filtering, exact reranking, bounded ANN widening and deadline-bound exact fallback. Distinguish exact exhaustion from an empty approximate result.
- [x] Bind the bounded result snapshot to the anchor, account scope, profile, policy, consumer and library revision. Verify stable paging, invalidation, readiness changes, stale requests and score conversion.
- [x] Run the 100,000-vector production reader benchmark. Verify at least 95% mean ANN recall at 48 and 240 and warm p95 of at most one second for first and continuation pages. Record latency by scope, scan limits, storage and build costs. Complete the independent cutoff qualification.

## 5. Desktop and Traverse

- [x] Implement Index navigation, setup, history, progress and shared job controls. Wire Find similar photos into Browse and Search, including account filtering, source context, coverage, retry and return to text search.
- [x] Add computed similarity to Traverse with the shared scene budget, distinct undirected edge IDs, retained expansion ownership, scores and input provenance.
- [x] Build before QML lint and run focused Qt Quick, disposable Neo4j and native Peekaboo checks against synthetic data.

## 6. Closeout

- [x] Run the applicable [required validation](../../contribution-guide.md#required-validation), link its reports and record the applicable and deferred checks in the overview.
- [x] Update the user guide and design references. Set milestone status from the [definition of done](../../development-process.md#definition-of-done).

## Evidence

Record results under the relevant step as checks pass. The [initial encoder study](milestone-18-image-encoder-research.md#initial-qualification-results--2026-12-19) and [Neo4j pilot](milestone-18-photo-similarity-research.md#neo4j-retrieval-pilot--2026-12-19) are input evidence for this execution plan.

## Implementation evidence

- The [native qualification](milestone-18-image-encoder-research.md#native-qualification--2026-12-19) records the installed artifact, native parity, measured independent holdout and owner-approved cutoff.
- The [implementation evidence](milestone-18-visual-similarity-overview.md#implementation-evidence--2026-12-19) and [production-reader benchmark](milestone-18-photo-similarity-research.md#production-reader-benchmark--2026-12-19) record validation reports and native walkthrough results.
