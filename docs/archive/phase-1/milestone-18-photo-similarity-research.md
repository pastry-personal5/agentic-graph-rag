# P1-M18 — Photo Similarity and Retrieval Research

Status: Active

Investigate algorithms for ranking edited copies and broadly similar photos together from the retained 512-pixel thumbnails. The recommended starting point is a local DINOv2 encoder with Neo4j vector retrieval. An exploratory experiment with existing encoder outputs suggests that a second visual representation may improve ranking if independently confirmed.

See the [encoder qualification](milestone-18-image-encoder-research.md) for model artifacts, license, preprocessing, and measured inference performance, and the [M18 architecture](milestone-18-visual-similarity-architecture.md) for the job and retrieval contracts.

## Research questions

| Priority | Question | Candidate approaches and evidence |
| --- | --- | --- |
| 1 | Can one representation retrieve both edited copies and similar scenes? | Global DINOv2 class-token cosine is the baseline. Compare with SigLIP 2, Apple Vision, and weighted DINOv2/SigLIP 2. DINOv2 learns general visual features, while SigLIP 2 trains with language supervision and additional objectives. [DINOv2](https://arxiv.org/abs/2304.07193) · [SigLIP 2](https://arxiv.org/abs/2502.14786) |
| 2 | Which edits cause missed copies? | Evaluate perceptual hashing by Hamming distance for small visual changes, and SSCD (Self-Supervised Copy Detection) for edits such as crops and overlays. SSCD was evaluated against substantial distractor populations in DISC21. Use these as comparison methods if the baseline misses copies. [Perceptual hash design](https://www.phash.org/docs/design.html) · [SSCD](https://arxiv.org/abs/2202.10261) · [DISC21](https://arxiv.org/abs/2106.09672) |
| 3 | Does a small matching region establish stronger visual resemblance? | Compare global embedding retrieval followed by verification with local patch features or geometric keypoint matching. DELG combines global retrieval and local verification. Examples include a portrait cropped out of a group photo and the same building from another angle. [DELG](https://arxiv.org/abs/2001.05027) |
| 4 | How can weak matches be suppressed? | Measure per-query highest irrelevant score, precision at a cutoff, recall, and the false-match rate of queries with zero relevant images. Repeat with increasing numbers of distractors. Compare fixed, calibrated, and local-background-normalized scores. SSCD investigates normalization for copy detection. [SSCD implementation](https://github.com/facebookresearch/sscd-copy-detection) |
| 5 | How much approximate retrieval quality is lost under an account filter? | Compare exact cosine over the eligible records with HNSW retrieval, adaptive over-fetch, and exact fallback. Filter selectivity and correlation with the query matter. [HNSW](https://arxiv.org/abs/1603.09320) · [ACORN](https://arxiv.org/abs/2403.04871) |
| 6 | Would a newer model improve retrieval sufficiently to justify migration? | DINOv3 is a relevant future candidate, including image retrieval and dense features. Its model materials use a separate DINOv3 license, and the target Mac and thumbnail performance need qualification. [Model card](https://github.com/facebookresearch/dinov3/blob/main/MODEL_CARD.md) · [License](https://github.com/facebookresearch/dinov3/blob/main/LICENSE.md) |

## Exploratory ranking experiment — 2026-12-19

Reuse the existing normalized, first-pass embedding matrices from the encoder qualification on the M5 Max. The DINOv2 reference-crop CPU/GPU Core ML profile has 384 values per photo, and the SigLIP 2 whole-image-fit CPU/GPU profile has 768. No new images, models, dependencies, or owner library assets were needed.

For query `q` and candidate `p`, score the pair as follows:

```text
score(q, p) = w × dot(DINO(q), DINO(p)) + (1 − w) × dot(SigLIP(q), SigLIP(p))
```

The experiment sorts all eligible held-out candidates by descending score, breaking ties by manifest position. Broad precision and binary nDCG use the same 72 original photos as the encoder qualification. Near-duplicate recall uses the 12 anchors with five transformed copies each and all 132 held-out images as candidates, excluding the anchor. Mixed nDCG@10 gives transformed copies relevance 3, other same-category images relevance 1, and other images relevance 0. It uses linear gains discounted by `log2(rank + 1)` and averages over those 12 anchors.

| DINOv2 weight | SigLIP 2 weight | Near-duplicate recall@10 | Broad precision@10 | Broad nDCG@10 | Mixed nDCG@10 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100% | 0% | 100% | 73.8% | 79.2% | 98.2% |
| 75% | 25% | 100% | 77.4% | 82.7% | 98.8% |
| 50% | 50% | 100% | 80.6% | 85.3% | 99.8% |
| 25% | 75% | 100% | 82.1% | 86.8% | 99.8% |
| 0% | 100% | 100% | 79.0% | 84.0% | 99.0% |

All weight combinations retrieved all five variants in the top ten. The worst last-copy rank was six for DINOv2 alone and five for each remaining combination. At 25% DINOv2 and 75% SigLIP 2, broad precision improved by 8.3 percentage points over DINOv2 alone. For dogs, the weakest DINOv2 category, precision improved from 43.3% to 65.0%, while SigLIP 2 alone scored 70.0%. This sweep reused the held-out results to explore weights, so that split has now been used for model selection. A fresh evaluation corpus is required to confirm the improvement. Category labels are an imperfect proxy for visual similarity, and the corpus has limited subject variety and distractors.

### Cutoff audit

Recompute the F1-maximizing cutoff and the 90th percentile of the highest different-category score per tuning query on the 24 tuning originals for each score combination. Apply each cutoff to the 72 held-out originals, using the same pairwise and negative-only procedure as the [encoder evaluator](../../../scripts/encoder-research/evaluate.py). The stricter cutoff results are shown below. Copy coverage counts the 60 transformed pairs involving the 12 held-out anchors.

| DINOv2 weight | Raw cutoff | Held-out pair precision | Held-out pair recall | Negative-only queries with a false match | Copy coverage |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100% | 0.2296 | 93.0% | 50.0% | 26.4% | 60/60 |
| 75% | 0.3422 | 92.2% | 51.0% | 27.8% | 60/60 |
| 50% | 0.4549 | 92.7% | 51.0% | 26.4% | 60/60 |
| 25% | 0.5713 | 91.2% | 52.3% | 29.2% | 60/60 |
| 0% | 0.7174 | 85.8% | 33.6% | 25.0% | 60/60 |

At the F1-tuned cutoff, DINOv2 scored 84.7% precision, 61.6% recall, and a 55.6% negative-only false-match rate. The 25% DINOv2 combination scored 81.8% precision, 67.9% recall, and a 48.6% false-match rate. The combined ranking merits further evaluation. Both calibrations still yield frequent false matches. The negative-only stress test has only 60 different-category candidates per query. A much larger distractor corpus can produce higher maximum irrelevant scores. Use fresh, graded judgments and a no-match set across multiple corpus sizes before fixing a display cutoff. Compare rejection rate, copy retention and broad recall at the same threshold alongside F1 and pair precision.

Reproduction uses `target/m18-encoder-research/manifest.json` and the `embeddings` array in `results/dinov2-reference-coreml-cpu-gpu.npz` and `results/siglip2-fit-coreml-cpu-gpu.npz` under the same benchmark root. Select the `heldout` split, apply the formula for each table weight, and compute the metrics above. For cutoff calibration, use the `tune` split as described. The audit rechecked the manifest SHA-256 (`d59beea3d80e6f977bf33b7437c468f89cd5581939640ff1fa121a0779e6447d`), both converted package digests, and both source weight checksums against the [encoder provenance records](milestone-18-image-encoder-research.md#conversion-and-artifact-provenance). See the [existing research tools](../../../scripts/encoder-research/README.md) for input generation.

### Possible single-index implementation of the combined score

With unit vectors from both encoders, concatenating `sqrt(w) × DINO` and `sqrt(1 − w) × SigLIP` creates a unit 1,152-dimensional vector. Its dot product is exactly the weighted score above in real arithmetic. This allows one vector index and one ranking for a fixed combination. Both encoder artifacts, preprocessing recipes, and the weight would be part of the profile identity. The stored vector and index are larger, and encoding requires both models. A weight change requires a replacement index population.

## Recommended initial algorithm

1. Use the qualified DINOv2 profile to encode each retained upright thumbnail once, with fixed preprocessing and unit normalization. Record the model and input identities for future recomputation and compatibility checks.
2. Read the anchor vector, determine the eligible canonical photos in the selected account scope, and retrieve HNSW candidates for large scopes. Compute exact cosine for small scopes. In larger scopes, qualify exact fallback against an explicit scan limit and request deadline.
3. Recompute candidate scores using full vectors, exclude the anchor and stale or removed records, enforce canonical account membership, and rank by score and canonical ID. Widen candidates when filtering leaves insufficient results. Serve stable pages from the resulting bounded snapshot.
4. Apply a cutoff calibrated on realistic photos and no-match queries before displaying the ranked list. The initial encoder study's raw DINOv2 cutoff of 0.2296 still returned a false match for 26.4% of its artificially negative-only queries. This value is provisional. A high score alone cannot establish identity, movement between accounts, or a factual graph relationship.
5. Compare the single-model ranking with the dual-model proposal on fresh data before choosing whether the additional inference and storage costs are justified. Evaluate copy-specialized or local-feature reranking if the remaining failures are concentrated in highly transformed copies or partial matches.

## Vector database decision

Use the already installed Neo4j Community Edition 2026.11 service. It supports native HNSW vector indexes, property-based index filters, and exact cosine functions. The ability to store native `VECTOR` properties in Community Edition requires the block store format as of 2026.11. Verify the existing store format on a disposable upgrade fixture before choosing native vectors or float lists. [Neo4j vector index reference](https://neo4j.com/docs/cypher-manual/current/indexes/search-indexes/vector-indexes/) · [Exact vector functions](https://neo4j.com/docs/cypher-manual/current/functions/vector/)

| Representation at 100,000 photos | Raw float32 vector values | Assessment |
| --- | ---: | --- |
| DINOv2, 384 values | 146.5 MiB | Initial candidate |
| SigLIP 2, 768 values | 293.0 MiB | Alternative for broad relevance |
| Combined, 1,152 values | 439.5 MiB | Experimental candidate |

These are raw payload sizes, excluding the graph records, index, and database format overhead. The prior [synthetic exact scan](../research/p1-m1/timeline-and-scale.md#exact-similarity-lookup-on-the-target-mac) over 100,000 512-dimensional vectors had a 31.65 ms warm p95 on this Mac. The following Neo4j pilot measures database-side scoring and graph account filtering. The existing service also owns photo identity and removal, so placing vectors there allows publication and invalidation to use the same transaction. Reconsider a dedicated second vector database only if the integrated index and exact-scoring fallback fail the milestone's measured retrieval requirements after tuning.

Verify two details during implementation.

- Neo4j uses a remapped cosine score `s = (1 + raw_cosine) / 2`. A raw cutoff of 0.2296 corresponds to a Neo4j score of 0.6148. Convert consistently at the library boundary and test antiparallel, orthogonal, and identical vectors. [Cosine definition](https://neo4j.com/docs/cypher-manual/current/indexes/search-indexes/vector-indexes/#vector-index-similarity-functions)
- Account membership follows canonical graph relationships. Post-filtering globally retrieved candidates can require excessive over-fetch, particularly when a single account holds a small fraction of photos. For example, a random 1% eligible fraction requires about 4,800 candidates on average to yield 48 eligible hits. Use exact scope scoring when appropriate. Native filters support declared scalar properties such as the current flag. [Neo4j filtered vector search](https://neo4j.com/blog/genai/vector-search-with-filters-in-neo4j-v2026-01-preview/)

## Neo4j retrieval pilot — 2026-12-19

Ran the [reproducible pilot](../../../scripts/encoder-research/neo4j_retrieval_pilot.py) on an isolated Neo4j Community 2026.11.0 service on the M5 Max. The fixture reused the 96 normalized original DINOv2 vectors from the licensed benchmark as centroids. It generated 100,000 synthetic 384-dimensional vectors as normalized `centroid[j] + 0.05 × sin((i + 1) × (j + 11) × 0.127831)`, choosing centroid `i % 96`. Each had a separate synthetic media node and one or more account copies. Two percent of vectors were marked stale. Independent account buckets were `(i × 7919) % 10000` with thresholds of 1,000, 100 and 10. A correlated scope held just centroid zero. This produces intentionally clustered synthetic data and tests retrieval of known vector neighbors, independent of semantic relevance.

The fresh database stored vector values as float lists and used the default `vector-2026.08` provider, binary quantization, search expansion factor 3.0, HNSW M=16, and efConstruction=100. The current flag was an in-index filter. Account membership was a graph filter after ANN retrieval. The exact query scored all current vectors for the selected scope, using an indexed account lookup for filtered scopes. Both paths scored using full vectors, excluded the anchor, and returned up to 240 ID/score pairs in score-descending, ID-ascending order. No display cutoff was used. The fixture used the repository's disposable server configuration (512 MiB maximum Java heap and 128 MiB page cache).

For each scope, discard one warm-up anchor, then measure 30 distinct query anchors (`0`, `96`, `192`, and `(2777 × n) % 100000` for `n=1…27`). Measure one HTTP Query API request per exact or ANN query. Recall@k is the overlap between the retrieved and exact top k for that scope, divided by the number of available exact results up to k. The reported p95 is the nearest-rank percentile of 30 measurements. The earlier seven-anchor run is retained separately in the ignored benchmark directory.

| Scope (current vectors) | ANN candidates | Mean recall@48 | Mean recall@240 | ANN p50 / p95 | Exact p50 / p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| All (98,000) | 240 | 89.8% | 81.9% | 8.7 / 13.7 ms | 461.0 / 492.7 ms |
| All (98,000) | 960 | 99.7% | 99.9% | 15.6 / 24.0 ms | 461.0 / 492.7 ms |
| All (98,000) | 3,840 | 100% | 100% | 37.4 / 49.7 ms | 461.0 / 492.7 ms |
| 10% (9,800) | 960 | 99.8% | 40.1% | 8.7 / 9.9 ms | 65.5 / 69.9 ms |
| 10% (9,800) | 3,840 | 100% | 99.9% | 19.1 / 21.4 ms | 65.5 / 69.9 ms |
| 1% (980) | 3,840 | 80.0% | 16.0% | 16.8 / 18.2 ms | 7.4 / 8.8 ms |
| 0.1% (100) | 3,840 | 7.8% | 3.8% | 16.4 / 17.7 ms | 2.5 / 3.3 ms |
| Correlated (1,042) | 3,840 | 13.1% | 10.6% | 16.3 / 21.2 ms | 7.1 / 8.7 ms |

The 960-candidate global search had a minimum recall@48 of 95.8% and minimum recall@240 of 99.2% across the 30 queries. Global ANN with only 240 candidates missed the 95% recall@48 target. A 10% scope reached high first-page recall at 960 candidates but would leave most later-page results missing. Exact scoring of the small scopes found all their closest matches and was faster than wide ANN for sparse scopes. Correlation between account membership and vector clusters makes selectivity alone an unreliable predictor of how many global candidates survive filtering. A separate rerun of the finalized pilot produced the same recall values at every reported precision, with 23.4 ms global ANN p95 at 960 candidates and 476.2 ms global exact p95.

The fresh fixture inserted its 100,000 media/embedding records and account copies in 1,000-record transactions in 10.1 seconds. Vector index population took 4.6 seconds. The on-disk database file sizes totaled 553.8 MiB, including 155.3 MiB of vector index files and 12.6 MiB of other schema index files. These file sizes were read while the disposable database was running and exclude transaction logs. The probe successfully wrote a native `VECTOR` property in the fresh database. Exact cosine returned 0.0, 0.5 and 1.0 for antiparallel, orthogonal and identical vectors. The populated schema 12 store's native-vector support still needs testing. No owner library database or original personal photo was involved.

**Initial retrieval policy.** Use the existing index, start global ANN at 960 candidates, widen up to 3,840, and score scopes with at most 10,000 current compatible vectors exactly. For larger scopes, the pilot suggests exact fallback when too few candidates survive filtering or thresholding. Qualify a scan limit and request deadline on the production reader. If the bounded approximate search returns no rows without an exact scan, report that no matches were retrieved. [Reader contract](milestone-18-visual-similarity-architecture.md#similarity-query-and-paging) Return a bounded snapshot of up to 240 matches. The default binary-quantized index is a viable starting configuration. Compare other supported quantization and expansion settings if needed to achieve recall and latency targets on the production graph. Keep the 100,000-vector benchmark as a repeatable qualification fixture.

This is a retrieval feasibility pilot using synthetic media and account nodes, compact ID/score responses, and batch loading. The 10.1-second insertion measurement covers only the synthetic batch writes. The measurements omit application startup, thumbnail IO, encoding, guarded per-item publication, consistent revision reads, page projection and continuation delivery. Complete the production reader's 100,000-vector benchmark, including warm and cold first/continuation latency, write and removal behavior, storage, and recall on representative distributions before checking the milestone acceptance item. The first 30-anchor measurements are saved in `target/m18-encoder-research/retrieval-pilot-results-30.json`. Subsequent script runs write to `retrieval-pilot-results.json` and keep the server log in the same benchmark directory.

## Experiments to complete during qualification

| Experiment | Proposed evaluation |
| --- | --- |
| Owner-library-like relevance | Assemble licensed or synthetic photo families with meals, landmarks, landscapes, interiors, pets, documents, screenshots, bursts, portrait and landscape aspect ratios. Have relevance judgments distinguish edited copies, the same subject, similar scene or composition, and unrelated images. Keep source families apart across tuning and evaluation. |
| Robustness | Add severe crops, mirror flips, screenshots with borders, occlusions, overlays, aspect shifts, and color adjustments. Track recall by edit type and compare SSCD or local matching if needed. |
| Ranking and rejection | Compare DINOv2, SigLIP 2, Vision, and fixed dual-model weights. Measure recall@10 for transformed copies, broad precision@10, mixed graded nDCG@10, and false matches for no-match anchors as the distractor population grows. Include hard negatives with similar color, composition, or category. [Revisited Oxford and Paris](https://arxiv.org/abs/1803.11285) illustrates the importance of distractors and reliable relevance annotation. |
| Storage and search | Extend the completed 100,000-vector pilot to the production schema and reader. Include clustered and less correlated distributions. Sweep candidate bounds and supported HNSW/quantization settings as needed. Compare recall@48 and recall@240 with exact cosine, record p50/p95 warm and cold first/continuation page times, memory, build time, incremental update and removal costs. Include filters of 100%, 10%, 1%, and below 1% eligibility. |
| Cost of combining models | Measure dual-model indexing throughput, memory, storage and app responsiveness on the M5 Max. The original single-model measurements exclude persistence and mixed-model execution. |

Qualification targets remain those in the [M18 architecture](milestone-18-visual-similarity-architecture.md#validation-and-delivery-order) and [encoder research](milestone-18-image-encoder-research.md#qualification-procedure). The exploratory ranking sweep and scale pilot add evidence for the initial design. Model approval, independent quality validation, production reader scale tests, and full implementation remain open.

## Production reader benchmark — 2026-12-19

The production reader fixture created 100,000 normalized 384-dimensional synthetic float-list vectors, canonical photo nodes and account copies. It used the qualified binary-quantized cosine vector index, a 960-candidate start, widening to 3,840 and exact scoring up to 10,000 compatible vectors (20,000 fallback limit, one-second ranking deadline). It compared the 240-result snapshot to exact cosine and projected each 48-photo page under the current library revision. Thirty warmed anchors per scope followed one cold anchor. Insertion took 8.03 seconds and index population took 7.41 seconds. These are synthetic batch-write costs, with guarded per-photo job publication measured separately.

| Scope | Ranking | Recall@48 | Recall@240 | Cold first | Warm first p95 | Warm continuation p95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All accounts | ANN | 99.31% | 99.43% | 781.1 ms | 91.6 ms | 22.5 ms |
| 10% | Exact | 100% | 100% | 234.6 ms | 132.6 ms | 18.1 ms |
| 1% | Exact | 100% | 100% | 40.1 ms | 45.0 ms | 16.7 ms |
| Approximately 0.1% | Exact | 100% | 100% | 32.1 ms | 34.5 ms | 15.5 ms |

The selected fixture passed the 95% mean recall and one-second warm p95 requirements. Report `target/test-runs/run-n5s6x1z1/report.json` in the M18 worktree, with timings in its `similarity-scale.log`. The native quality holdout and owner-approved threshold are recorded in [encoder qualification](milestone-18-image-encoder-research.md#native-qualification--2026-12-19).

A subsequent run with all profile metadata and identity predicates enabled measured 592,911,183 bytes of database files (565.4 MiB), including 179,215,138 bytes of schema indexes (170.9 MiB). Batch insertion took 8.00 seconds and vector index population took 7.25 seconds. Global mean recall@48 and @240 were 98.89% and 99.22%, with per-anchor minima of 95.83% and 97.50%. Warm initial/continuation p95 was 118.1/20.7 ms globally, 173.4/17.8 ms for 10%, 45.9/17.1 ms for 1%, and 40.9/17.9 ms for the sparse scope. Scoped exact recall remained 100%. Report `run-za97gnsj`.

The extended benchmark (`run-7dvomagf`) added an approximately 15.6% correlated account. At the maximum cosine cutoff, the global ANN query returned an empty approximate ranking in 215.3 ms, and the correlated account finished bounded exact fallback in 363.5 ms. Global recall@48 and @240 remained 99.31% and 99.32%, with 122.1 ms initial and 22.7 ms continuation warm p95. Database size including the additional account copies was 600,024,975 bytes, of which 180,135,778 bytes were schema indexes.
