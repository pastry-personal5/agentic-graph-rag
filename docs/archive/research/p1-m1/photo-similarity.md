# Photo similarity, themes and events

Status: Archived

P1-M1 research, 2026-12-12. Two photos can depict the same object, look alike or belong to the same outing. Each question needs its own evidence and evaluation.

## R4. What counts as similar?

| Owner question | Candidate method | Failure to check | How to measure it |
|---|---|---|---|
| Is this the same file? | Compare original bytes by SHA-256, verifying bytes if a destructive action is contemplated. | An EXIF edit or re-encoding changes the digest. Two source records can intentionally share a file. | Same bytes match on reimport. Different renditions retain independent source links. |
| Is this another copy of the shot? | Normalize orientation and size. Compare a [perceptual hash](https://www.phash.org/docs/design.html) by Hamming distance and review candidates. | Crops can evade detection. A burst can contain distinct shots with very close hashes. | Pair precision and recall on resizes, crops, recompression, bursts and unrelated lookalikes. Count false merges separately. |
| Which scenes look alike? | Compare [Apple Vision feature prints](https://developer.apple.com/documentation/vision/analyzing-image-similarity-with-feature-print) by distance. Smaller is closer. This is a Mac-native baseline. | Similar colors or composition can hide different subjects. | Owner-judged precision among the first five results, with copies suppressed. |
| Which photos are about kayaking? | Rank a fixed set of phrases against image vectors from a [CLIP-style image and text model](https://proceedings.mlr.press/v139/radford21a.html). Compare with caption-derived labels. Allow several themes or none. | A kayak on a rack supports the object but does not establish that someone was kayaking. | Per-theme precision, recall and abstentions on withheld images, including hard negatives. Compare against text search alone. |
| Which photos belong to one outing? | Start with capture-time gaps. Compare known locations and visual continuity before grouping. [Cao et al.](https://iacl.ece.jhu.edu/proceedings/cvpr2008/papers/042.pdf) distinguish scene and event evidence in personal collections. | Repeated visits can look identical. Missing GPS, camera-clock drift and midnight boundaries can split an outing. | Compare same-event pairs against owner labels. Count split outings and merged visits separately. |

Use typed relationships for each result. A near copy, a visually similar scene, a shared theme and a suggested event membership can coexist. A score is meaningful only with its method, model revision, preprocessing and metric. Keep inferred event membership provisional. Never propagate a neighbor's GPS or timestamp as a measured property.

### A small ranking check

Consider P17, a synthetic photo of two kayaks by a pier. The question is “Which other distinct photos show kayaks?” These scores were assigned by hand to test ranking logic. No model produced them.

| Photo | Illustrative similarity to P17 | Known content | Relevant? |
|---|---:|---|---|
| P18 | 0.99 | Confirmed re-encoding of P17 | No, same shot |
| P20 | 0.96 | Same pier a year later, no kayaks | No |
| P22 | 0.88 | Red rowboats at another dock | No |
| P21 | 0.86 | Kayaks on a dry rack | Yes |
| P19 | 0.78 | Carrying a kayak during the same outing | Yes |

Sorting and counting gave **0 of 3** relevant results for visual similarity alone. Suppressing the known copy raised it to **1 of 3**. Filtering the full candidate set by confirmed kayak evidence returned P21 and P19. A top-three visual cutoff would have discarded both. For an outing query, P19 is the useful match and P21 can drop out.

**Implication for retrieval.** Combine candidates from graph facts and vector search before truncating. Show why each photo matched. Confirmed object labels can be precise but miss unreviewed photos, so keep tentative matches distinguishable. Compare normalized theme labels such as “paddling” with owner vocabulary before merging synonyms.

### A size check for this Mac

As an illustration, 100,000 photos with one 512-component float32 vector each need about 195 MiB of raw vectors, before index and metadata overhead. All unordered pairs would number 4,999,950,000. Keeping ten directed neighbors per photo caps that representation at one million links. Neither the library size nor the vector dimension is an observed requirement.

Start the comparison with exact search over a small labeled collection. Benchmark approximate search against that baseline only if latency warrants it. Split related copies and bursts together when separating calibration and evaluation sets. Tune thresholds per method on the calibration set and report errors on the other set. There is no measured threshold or selected embedding model yet.
