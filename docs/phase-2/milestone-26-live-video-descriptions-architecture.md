# P2-M26 — Live Video Descriptions Architecture

Status: Planned

Qualify the browser acquisition boundary before extending the foreground Update workflow. Feed a verified staged rendition into the existing versioned video sampling and Describe paths. [Scope and completion checklist](milestone-26-live-video-descriptions-overview.md)

Inherit the independent video AI assignment and shared 2,180-pixel Describe input limit from [P2-M5](milestone-05-media-describe-architecture.md).

## Qualify source acquisition

Use the [foreground session and viewer verification rules](../archive/phase-1/milestone-10-update-library-architecture.md#live-viewer-qualification). Verify the active account and timeline item before acquisition and again before using the result. Record the rendition identity and digest. A changed account, item, or rendition must fence pending input. If the browser cannot provide a verified rendition, preserve the current viewer behavior and surface the reason through the existing Update progress and Problems path.

## Reuse the video workflow

Pass verified temporary media to the existing media decoder and [frame sampling contract](../archive/phase-2/milestone-18-video-descriptions-and-evidence-architecture.md#sample-verified-originals). Use the foreground session's explicit resume, frozen video assignment, and persisted call accounting. Bind the description work to the verified rendition and reuse settled frame results only for the same bound input. Publish through the existing versioned description and evidence path. Keep temporary media lifetime bounded and release it after processing. Sampling also saves a [preview of each frame for Review](milestone-24-review-overview.md#owner-decisions), because a queued review cannot fetch the video again. Reuse a matching completed pair and retain the existing changed-rendition invalidation behavior.

## Verification order

Qualify acquisition with a short owner-approved clip. Cover replay and failure cases with deterministic viewer observations, media output, and AI responses before the combined native walkthrough. Include account changes, changed rendition, verified adjacent navigation, and regression coverage for photo updates.
