# P1-M16 — Video Descriptions and Evidence

Status: Planned

Describe videos from the opening of verified Takeout files and make them eligible for Analyze. Keep one timeline item per video and show the timestamps supporting its findings in Browse.

Plan: [Architecture](milestone-16-video-descriptions-and-evidence-architecture.md)

## Owner decisions

The owner chose up to eight distinct opening frames, one per second starting at `0:00`. Short clips use the frames available in that interval. If no sampled frame is usable, keep the video in Browse, record one item-level Problem and continue.

Use the pinned alt-ai v5.4.0 connector with **oMLX Chat Completions - Local** first. Send one request and receive one response per usable frame. A full opening produces eight requests and eight responses before retries. Keep one Settings assignment and one saved title and description per video. Enable other backends after their frame request is qualified. Show supporting timestamps next to video findings in Browse.

Ship Takeout video descriptions in P1-M16 and deliver live **Update library** video descriptions in a follow-up. Describe existing videos when a later Import encounters them again and, once the follow-up ships, when **Update library** encounters them again. [Product behavior](../product-behavior.md#owner-approved-constraints)

On 2026-12-18 the owner added a capture place for videos. Look it up from the location embedded in the verified Takeout video under the P1-M34 lookup, cache, quota and stop rules, and show it in Browse like a photo's place. [Video capture place](milestone-16-video-descriptions-and-evidence-architecture.md#capture-place-for-videos)

## Scope and prerequisites

- Extend the [recoverable AI task path](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [photo Describe publication](milestone-14-photo-titles-and-descriptions-architecture.md) and [Analyze publication](milestone-15-analyze-architecture.md). Cover Takeout archives and extracted folders, including matching an existing video.
- Preserve source metadata and the Browse poster. Store immutable description and frame provenance, then resolve Analyze citations to that evidence. Show elapsed video timestamps alongside the supported findings.
- Build on P1-M15 Analyze. Qualify the exact single-frame prompt and response pipeline through the app using the pinned connector. [Single-frame request](milestone-16-video-descriptions-and-evidence-architecture.md#qualify-the-single-frame-request)
- Resolve a capture place from verified embedded video location through the [P1-M34 place path](milestone-34-photo-capture-place-architecture.md). Takeout sidecar coordinates stay ineligible. The place adds no Analyze input.
- The follow-up owns acquisition and live qualification of a verified Google Photos video rendition. Separate backfill, playback controls, audio transcription, frame previews, embeddings, and Review are outside P1-M16.

## Completion checklist

- [ ] Sample synthetic clips with known frame contents and presentation times. Cover variable and low frame rates, short clips, nonzero track start or edit offsets, boundary timestamps, rotation, static detail, dark scenes, partial blank openings, and footage after the eighth window. Verify bounded staging and decode, one frame per window at most, exact elapsed offsets, and clean stop during sampling. For an accepted video with an unusable or unreadable opening, verify one Browse item and one Problem, zero provider attempts, and continued import.
- [ ] Through the pinned alt-ai adapter, verify eight single-image requests and eight validated responses for a full opening, and one per usable frame for a short clip. Check per-request limits and each observation's attribution against known fixture content. Verify the locally assembled pair uses the earliest sampled frame's title and observations in elapsed order. Confirm Settings and dispatch agree, a missing video assignment stops pending video work with zero attempts, and oMLX records zero metered units. Verify a photo-only import runs independently.
- [ ] With a controlled metered backend, stop a video mid-sequence at its call limit, reopen, increase the limit, and resume. Verify it sends only outstanding frames and reserves and settles one unit per metered submission. Exercise a recoverable frame error, a frame that exhausts its attempts, and an uncertain frame settlement. Verify one Problem for a failed video and no partial text publication. Recover a lost final publication reply from the durable results.
- [ ] On disposable Neo4j, exercise extracted folders, ZIP and multipart TGZ, mixed batches, duplicate account copies, and a preexisting video without text. Verify bounded TGZ prefix replay, receipt replay, restart and resume, Stop, Cancel, lost publication replies, changed source bytes, and removal during work. Confirm one canonical video and one atomic text pair per publication, fresh evidence after Allow reimport, and no duplicate Problems or charges. Verify the populated schema 11 upgrade preserves photo text, findings, and job state through backup and retry.
- [ ] Resolve capture places for synthetic videos with QuickTime metadata location, user-data `©xyz` location, both, neither, and invalid values. Verify sidecar coordinates are ignored, a verified absence settles once, a blocked lookup stops after any valid text pair is saved and **Resume** retries it, a video with an unusable opening still gets its place, and removal, supersession and merges follow P1-M34. Confirm the setting skips video lookups when off and that no coordinates reach frame or Analyze requests.
- [ ] Run Analyze in **Waiting items** and **All items** with photos and described videos. Verify account filters, frozen counts and revisions, and reanalysis. Exercise exact quotes with multibyte text, invalid or ambiguous spans, quotes crossing observation boundaries, stale or foreign frame evidence, and valid metadata-only claims. Verify repair, uncertain commit recovery, source supersession and removal. Reopen the library and confirm that surviving findings still resolve to the correct saved offsets.
- [ ] In the macOS app, import and analyze a synthetic video. Verify Settings support, shared progress and Problems, the Import **Go to Analyze** handoff, and elapsed timestamps below the appropriate findings. Switch rapidly between the video, a photo and a video without findings, then reanalyze the selected video and confirm that the timestamps refresh. Verify wrapping at the minimum window size. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation), and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo). Record checks with evidence and any P1-M64 deferrals.
