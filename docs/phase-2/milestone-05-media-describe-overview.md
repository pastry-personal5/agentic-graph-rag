# P2-M5 — Photo and Video Describe Pipelines

Status: Active

Let the owner configure the AI backend, model, and supported reasoning effort independently for photo and video title and description generation. Limit the longest dimension of every newly prepared Describe image to 2,180 pixels, preserving its aspect ratio. The work is built and checked, except for the live Codex run, which [is blocked](#remaining-work) until the Codex usage limit resets.

[Architecture](milestone-05-media-describe-architecture.md) · [Phase 2](phase-2.md#p2-m5--photo-and-video-describe-pipelines)

## Owner requirements

- Upgrade the app's pinned alt-ai dependency to version 6.1.0 before implementing the task settings and media pipeline changes.
- Under **Settings → AI Task → Task assignments**, expose independent backend, model, and reasoning effort selections for **Generate video title and description** and **Generate photo title and description**. Each assignment produces both texts for its media kind.
- Add **Off** to the **Reasoning Effort** dropdown for every AI task whose selected model and connector support disabling thinking. Selecting Off turns thinking off for that task's requests, including when the backend's default thinking setting is enabled. A different task using the same backend can select its own supported effort.
- For each verified photo and each sampled video frame, find the larger of its displayed width and height. If it exceeds 2,180 pixels, scale the image proportionally so that its longer side is 2,180 pixels. Images at or below 2,180 pixels retain their dimensions whenever the provider's request budget permits. Apply the limit before sending the Describe request. Further reduction is permitted by the existing request-size fallback when required by the connector.

## Scope

- Reuse the two task cards delivered in [P2-M1](../archive/phase-2/milestone-01-ai-task-settings-polish-overview.md) and the [P2-M2 qualification policy](../archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md). Send video frames through every connector that accepts images. Reasoning effort options follow the selected model's capabilities.
- Apply the resize rule to Takeout photos, verified stored photos from Update library, and the opening frames of verified Takeout videos. [P2-M26](milestone-26-live-video-descriptions-overview.md) inherits the rule when it adds viewer videos.
- Keep the [P2-M18 video sampling, assembly and evidence contract](../archive/phase-2/milestone-18-video-descriptions-and-evidence-architecture.md), source verification and recoverable task accounting. One value changed on 2026-12-23: a frame observation can have up to 2,048 characters instead of 450, because valid replies were being rejected.
- Resize only the image that is sent. Source files, their metadata, Browse thumbnails and similarity indexing stay unchanged.
- Reuse saved titles, descriptions and evidence. Resumed jobs keep their frozen assignment and the frame recipe they started with.

**Out of scope:** regenerating completed descriptions, viewer video acquisition, new connector types, and other changes to video sampling or evidence. [P2-M24](milestone-24-review-overview.md) owns Review, which now runs and uses the same effort controls.

## Known limits

- **oMLX models other than Qwen4** have no **Reasoning Effort** choices, so they can't be set to Off per task. alt-ai 6.1.0 doesn't report whether their chat template has a thinking switch. They follow the backend's **Allow thinking** setting.
- **Claude Code** can't describe photos or videos, because its connector accepts no images.
- **Ollama** Describe requests use a fixed context of 4,096 tokens. A large frame now has about twice as many pixels as it did at 1,536, so a model that uses many tokens per image could run out of context. This hasn't been measured, and live Ollama tests are [exempt](../contribution-guide.md#test-scope-by-milestone).

## Completion checklist

Done, with [evidence](#evidence):

- [x] All three alt-ai declarations and `Cargo.lock` use the 6.1.0 release revision. New replies and captures record the connector version that produced them, and saved text keeps it.
- [x] Off comes first among the choices of a model that supports it. An explicit choice overrides **Allow thinking** in both directions, and **Use backend default** restores inheritance. An upgraded schema 6 database keeps its efforts as inherited.
- [x] Photo and video assignments are independent. A missing video assignment waits without holding back photos or using a call.
- [x] Codex, Ollama and oMLX have a video frame request, and Claude Code has none.
- [x] Photos and frames have a long edge of at most 2,180 pixels and keep their displayed shape. The oMLX photo budget stays at 32 MiB.
- [x] A video manifest from the previous recipe resumes with the same frame digests, sends each outstanding frame once, and records the connector version of each reply.
- [x] Each frame request is metered. Stop, resume, cancel, removal and a replaced rendition neither duplicate nor lose a publication.
- [x] On an Ollama backend, Review offers exactly the efforts that its support check accepts.
- [x] An Analyze reply saved without a connector version is recorded as unknown, not as 5.4.0.
- [x] Tests cover frozen profiles, the preferences upgrade, a photo reply saved by the previous version, square, mirrored and very narrow photos, and the Import call estimate.
- [x] `live-omlx` and `live-ask` pass on the final code.
- [x] In the native Settings window, the photo and video cards accept different backends, models and efforts. Off can be selected and reset, and the choices survive a restart.

Still open:

- [ ] `live-codex` passes on the final code.
- [ ] The [required validation](../contribution-guide.md#required-validation) passes, affected docs are current, and the results are recorded here.

## Remaining work

| Step | Work | Needs |
| --- | --- | --- |
| [1. Live Codex run](milestone-05-media-describe-architecture.md#1-repeat-the-live-codex-run) | One existing suite | Codex usage. The weekly limit resets on 2026-12-27 at 12:18 KST. The suite makes at least three metered calls. |
| [2. Close](milestone-05-media-describe-architecture.md#2-close) | Evidence and archiving | Step 1 |

## Evidence

**Deterministic, 2026-12-24.** Both runs passed on the code of `dcb5d88`, before it was rebased onto `f4eaf68`, which changes only P2-M6 statistics. After the rebase, run `run-87h5uksy` passed `core` (245 tests) and `rust-desktop` (70).

| Run | Scope | Passed | Failed | Skipped |
| --- | --- | --- | --- | --- |
| `run-ikub40um` | `make check` | 581 | 0 | 98 |
| `run-3ijya_8v` | `db-describe` | 9 | 0 | 0 |
| `run-3ijya_8v` | `db-update` | 1 | 0 | 0 |
| `run-3ijya_8v` | `db-restart` | 1 | 0 | 0 |
| `run-3ijya_8v` | `db-analysis` | 5 | 0 | 0 |
| `run-3ijya_8v` | `db-ask` | 2 | 0 | 0 |

Before the two fixes, run `run-tc5edwsy` failed only in their new tests: Review listed efforts that its support check rejected, and a claim without a connector version recorded 5.4.0.

**Live, 2026-12-24.** Run `run-s8_qk3nw` on the code of `a175e97`, also before the rebase, passed `live-omlx` (5 tests) and `live-ask` (1). Only a test file changed after that commit.

`live-codex` is **blocked**. It failed in that run and in the diagnostic run `run-djioxekx`. Codex answered the first call with `RateLimited`, and the account reported that its weekly limit was used up. The suite last passed on 2026-12-22 in `run-d371dpl9`, before `b8d8d00` (effort support and photo shape) and `5d558d9` (observation limit and prompt version 2).

**Native, 2026-12-24.** Checked in the real Settings window with a disposable library, and every screenshot was reviewed:

- The photo card took oMLX with Qwen4 and the video card took Ollama with Qwen 3.6. Both showed **Supported**.
- With one oMLX model on both cards, photo was set to **Off** and video to **High**. Both choices remained after a relaunch.
- **Use backend default (Off)** on the video card removed its saved choice and showed the effective value.

The dropdown can't be operated in the background, so the owner allowed the real mouse for it.
