# Google Photos timeline and import scale

Status: Archived

P1-M1 follow-up, 2026-12-12. An offline viewer traversed 100,000 synthetic items. The same viewer lost its ability to resume from an old position, and the slideshow's eligibility rules would discard useful photos.

## R8. What the viewer can verify

The [owner's workflow](../../../product-behavior.md#import-and-timeline-order) starts at an open photo and follows Next on the main timeline. A new session, a changed sequence and a confirmed end need distinct outcomes.

### Evidence from bu

Inspected `~/work/bu` at `aa0b642ca2bf`. The following offline checks used its existing `qml/page-driver.js` and synthetic `Viewer` in `crates/buddi-google-photos/tests/support/page.cjs`. The fixture simulates the page, history, controls and elapsed time. It makes no Google requests.

| Check on the owner's Mac | Observed result |
|---|---|
| Run `node --test` on `page_selection.cjs` and `page_fetch.cjs` in that test directory | 31 passed, including cancelled navigation, lost viewer context, missing controls, incomplete Info panels and confirmed end. |
| Open item 0 in a fresh 100,000-item fixture. Request the successor of each returned ID and assert every expected ID. | Reached item 99,999 after 99,999 moves. One more request returned `end`. |
| From that position request the successor of item 0, then the successor of 99,998. | Item 0 returned `NotFound`. The recent position still returned 99,999. The driver keeps only 4,608 positions in memory. |
| Open item 500 in a fresh fixture and request resume after 300. | Returned 500. The viewer starts a new sequence when the prior context is gone. It did not verify a link from 300 to 500. |
| Observe 0 → 1 → 2, return to 0, remove 1 from the fixture and request the successor of 0. | The existing trace returned `NotFound`. A changed neighbor needs a new observation before the graph can be updated. |

The fake viewer exercises identity checks and state transitions. It cannot establish real login persistence, network speed, route stability or uninterrupted operation at this scale. The [previous access assessment](google-photos.md#what-worked-in-bu) still applies. The owner's choice of viewer leaves the [Google terms](https://policies.google.com/terms?hl=en&gl=KR) and [automated access restrictions](https://photos.google.com/robots.txt) relevant.

### What to preserve across interruptions

| Situation | Suggested behavior to evaluate in P1-M2 |
|---|---|
| Confirmed Next from A to B | Record the source identity, verified main-timeline context, photo and observed link together with the last completed position. Key repeated work by photo and revision. AI completion order must never set timeline order. |
| Pause, crash or login expiry | Retain the last committed position and pending work. Recheck the open photo and context before continuing. If the position cannot be matched, expose the gap and allow a new segment without joining unrelated endpoints. |
| Timeout, missing control or album navigation | Leave the prior link intact. Only a confirmed boundary establishes an end. Only an observation in the main timeline can replace a main-timeline edge. |
| Date or GPS missing | Keep the photo and mark the field unknown. `crates/buddi-domain/src/info.rs` requires both for a slide. `crates/buddi-application/src/slideshow/prepare.rs` can cache the skip. Reusing those rules would make graph coverage depend on metadata completeness. |
| Video between two stills | The slideshow can skip a video. Decide whether the graph needs a position-only record or an explicitly labeled next-still link. Do not claim that the stills were immediately adjacent without evidence. |

Google allows the owner to [change displayed timestamps](https://support.google.com/photos/answer/6128850?co=GENIE.Platform%3DDesktop&hl=en) and [archive a photo while retaining it in albums and search](https://support.google.com/photos/answer/7362432?co=GENIE.Platform%3DDesktop&hl=en). These are concrete reasons to store observed order separately from capture time and existence.

### Google Takeout and viewing order

**Takeout can supply bulk metadata without opening each photo. It does not guarantee the main timeline's Next sequence.** [Google's export guide](https://support.google.com/photos/answer/3024190?hl=en) describes embedded timestamps and separate JSON files. It documents no viewer position or previous/next links. Two photos taken in the same second illustrate why sorting timestamps cannot establish which one Google shows first.

| Source | Evidence available without opening each photo |
|---|---|
| Original files and Takeout JSON | Read capture time and GPS from EXIF when present. [Examples of exported JSON](https://github.com/drinnird/google_takeout_metadata_fixer) include `photoTakenTime.timestamp`, `geoData` and `geoDataExif`. Field availability varies. Keep the source of each value because [location edits in Google Photos](https://support.google.com/photos/answer/6153599?hl=en) may differ from the camera location. |
| Google Photos Picker | Selected items expose [creation time](https://developers.google.com/photos/picker/reference/rest/v1/mediaItems). [Downloads exclude location metadata](https://developers.google.com/photos/picker/guides/media-items). |

An optional first import could use Takeout for historical metadata and the signed-in viewer for subsequent updates and order verification. Match exported records to viewer photos before combining evidence. Leave ambiguous matches unresolved. This option has not been tested against the owner's export.

For the graph, `NEXT_CHRONOLOGICAL` could describe a derived time sort and `NEXT_IN_GOOGLE_PHOTOS` a directly observed main-timeline transition. These names are illustrative. If the viewer's successor is unknown, leave it unknown. Neither archive file order nor a time sort should fill that gap or overwrite a verified link.

### Replacing a link without losing a photo

An independent in-memory exercise used a set of 100,000 IDs and forward and reverse maps. For each verified pair, remove the displaced successor and predecessor links before recording the new pair. Check both directions after each pass.

| Pass | Photo records | Active links | Result |
|---|---:|---:|---|
| Load IDs 0 through 99,999 | 100,000 | 99,999 | One chain |
| Replay starting at 48,700 | 100,000 | 99,999 | No duplicate links |
| Observe 49,999 → 50,001 | 100,000 | 99,998 | Photo 50,000 retained, both displaced links removed |
| Observe the original two links again | 100,000 | 99,999 | Original chain restored |

This checks the owner's A → C example. It does not prove crash safety or detect all cycles. For example, C → A can close a loop even when each node has only one successor. Reject or isolate contradictory segments before committing them. Later storage tests should cover interrupted writes and stale observations from an older run.

### Mixed media and interrupted writes

In `bu`, selection advances to a viewer item before the slideshow decides whether to skip its video. The selected item's ID and its eligibility for analysis are separate observations. The Picker schema independently distinguishes photos and videos. Picker documents a 60-minute media URL lifetime, which applies to Picker URLs. The signed-in viewer has a separate, unmeasured lifetime. [Picker media schema](https://developers.google.com/photos/picker/reference/rest/v1/mediaItems) · [Picker media URLs](https://developers.google.com/photos/picker/guides/media-items)

A temporary SQLite fixture represented A → V → B with V marked as video. An injected exception rolled back a partial link replacement and checkpoint change. After reopening the fixture, the original two links and checkpoint were intact. Committing a newly verified A → B then replaced both links and retained the V record. This exercised transaction rollback and reopening in the fixture. Live navigation and process-crash recovery still need verification.

For M2, consider position-only records for confirmed videos. They preserve immediate viewer order while leaving the video out of photo analysis. A still-only view can derive A → B from the two observed transitions. If any step is unverified, display the gap. For deferred analysis, record the source item and the required input quality. Use a retained thumbnail when sufficient and otherwise resume when the source can be reopened and its identity verified.

## R9. What 100,000 photos imply

### Time and storage estimates

| Component | Assumption or observation | Implication |
|---|---|---|
| Captioning | The [older bu trial](local-ai-and-qt.md#r3-from-image-to-description) reported 1.3 seconds per warm request on a small sample. | At that rate, 100,000 serial requests take about 36.1 hours for captions alone. This excludes navigation, graph extraction, search, retries and time offline. |
| Thumbnails | Mean encoded size of 8, 32 or 64 KiB | Approximately 0.76, 3.05 or 6.10 GiB respectively. Measure the actual format and dimensions before choosing a disk budget. |
| One visual vector per photo | 512 float32 values per vector | 195.3 MiB of raw values. Additional models, indices and graph data add to this. |
| Earlier bu caches | In separate 100,000-key overwrite trials, the closed photo-info store was 19,836,928 bytes and the description store was 330,969,088 bytes. | These are synthetic SQLite measurements from `bu`, with different fixtures. Neither predicts graph database size. |

Cache evidence is in `~/work/bu/docs/archive/phases/phase-1/`, under `milestone-19-photo-info-cache-overview.md` and `milestone-18-description-cache-research.md`. The latter used multiple description versions per photo. Avoid interpreting its key count as a count of distinct photos.

**A practical conflict.** A usage limit can pause image analysis for hours while navigation continues. Only thumbnails are retained long term. If a pending task needs a higher-quality image, it must either revisit the source or use an explicitly bounded temporary preview. When previews run out, pause the steps that require them. Advancing an unlimited queue of inaccessible viewer URLs would make resume unreliable.

### Exact similarity lookup on the target Mac

A disposable in-memory measurement on the Apple M5 Max used arm64 Node 26.8.1. One query scanned all 100,000 normalized 512-component float32 vectors by dot product and maintained the ten highest scores. Each query's own row had to be first, with a score within 0.00001 of one and ten distinct returned IDs.

| Timed queries | Minimum | Median | 95th percentile | Maximum |
|---:|---:|---:|---:|---:|
| 31 | 30.91 ms | 31.25 ms | 31.65 ms | 31.78 ms |

To reproduce the inputs, start with seed 20261212 and advance a 32-bit unsigned value by multiplying by 1664525 and adding 1013904223 modulo 2³². Divide by 2³¹, subtract one, round to float32 and normalize each row. Query row (2777 × run number) modulo 100,000, starting at run zero. Discard five warm-ups and use nearest-rank percentiles. The sum of second-place IDs over all 36 runs was 1,665,226.

**Interpretation.** An exact scan is a credible comparison point for interactive lookup on this Mac. These are warm, synthetic, single-query timings. They exclude encoding, cold reads, filtering, graph traversal, UI work and competition from inference. They say nothing about semantic accuracy. P1-M2 can compare alternatives against this baseline without assuming that a dedicated vector service is required.
