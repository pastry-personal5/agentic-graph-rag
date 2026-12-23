# P2-M26 — Live Video Descriptions

Status: Planned

Generate a title and description when foreground Update library encounters a video whose Google Photos rendition can be verified. This is the follow-up specified in the [owner's video decisions](../archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md#owner-decisions).

[Architecture](milestone-26-live-video-descriptions-architecture.md) · [Phase 2](phase-2.md#p2-m26--live-video-descriptions)

## Scope

Qualify acquisition under the foreground browser and current account and item. Reuse the video assignment, sampling, and frame evidence contracts from P2-M18 for new and already retained videos that lack a current description. Separate backfill, playback controls, transcription, and video similarity remain outside this milestone.

## Completion checklist

- [ ] On an owner-approved test account, verify the viewer rendition belongs to the current video and account and can be acquired again for explicit resume. Record how verification works and the behavior for unavailable, changed, or unsupported input. If the acquisition gate fails, leave implementation pending and record the owner's disposition.
- [ ] Exercise successful Describe, unchanged rendition reuse, re-encounter of an undescribed video, and changed or missing rendition handling. Verify one item in the timeline, correct evidence invalidation, and zero AI requests for unverified input.
- [ ] Verify Stop, Resume, account switch, and browser close with a partly completed video, including durable frame responses, call accounting, and late results. Verify the next transition is recorded only when the current slide is settled and adjacency is verified.
- [ ] Run applicable [required validation](../contribution-guide.md#required-validation) and a short native Update, Analyze, and Browse walkthrough. Check timestamp attribution and removal, update the user guide, and record exact qualification evidence.
