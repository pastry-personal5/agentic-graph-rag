# P2-M5 — Photo and Video Describe Pipelines

Status: Active

Let the owner configure the AI backend, model, and supported reasoning effort independently for photo and video title and description generation. Limit the longest dimension of every newly prepared Describe image to 2,180 pixels, preserving its aspect ratio. The features are built, and two small fixes, some tests, new live runs and a native Settings check [remain](#remaining-work).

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

Built, with [current evidence](#evidence):

- [x] All three alt-ai declarations and `Cargo.lock` use the 6.1.0 release revision. New replies and captures record the connector version that produced them, and saved text keeps it.
- [x] Off comes first among the choices of a model that supports it. An explicit choice overrides **Allow thinking** in both directions, and **Use backend default** restores inheritance. An upgraded schema 6 database keeps its efforts as inherited.
- [x] Photo and video assignments are independent. A missing video assignment waits without holding back photos or using a call.
- [x] Codex, Ollama and oMLX have a video frame request, and Claude Code has none.
- [x] Photos and frames have a long edge of at most 2,180 pixels and keep their displayed shape. The oMLX photo budget stays at 32 MiB.
- [x] A video manifest from the previous recipe resumes with the same frame digests, sends each outstanding frame once, and records the connector version of each reply.
- [x] Each frame request is metered. Stop, resume, cancel, removal and a replaced rendition neither duplicate nor lose a publication.

Still open:

- [ ] On an Ollama backend, Review offers exactly the efforts that its support check accepts.
- [ ] An Analyze reply saved without a connector version is recorded as unknown, not as 5.4.0.
- [ ] The [missing tests](milestone-05-media-describe-architecture.md#3-add-the-missing-tests) pass.
- [ ] `live-omlx`, `live-ask` and `live-codex` pass on the final code.
- [ ] In the native Settings window, the photo and video cards accept different backends, models and efforts. Off can be selected and reset, and the choices survive a restart.
- [ ] The [required validation](../contribution-guide.md#required-validation) passes, affected docs are current, and the results are recorded here.

## Remaining work

| Step | Work | Needs |
| --- | --- | --- |
| [1. Review efforts on Ollama](milestone-05-media-describe-architecture.md#1-match-review-efforts-on-ollama) | Small fix and a test | — |
| [2. Unknown connector version](milestone-05-media-describe-architecture.md#2-record-an-unknown-connector-version) | Small fix and a test | Disposable Neo4j |
| [3. Missing tests](milestone-05-media-describe-architecture.md#3-add-the-missing-tests) | Tests only | Disposable Neo4j |
| [4. Live runs](milestone-05-media-describe-architecture.md#4-repeat-the-live-runs) | Three existing suites | A running oMLX server and a signed-in Codex profile. `live-codex` makes at least three metered calls. |
| [5. Native Settings check](milestone-05-media-describe-architecture.md#5-check-settings-natively) | One script | An unlocked macOS session and two backends that list models |
| [6. Close](milestone-05-media-describe-architecture.md#6-validate-and-close) | Validation, evidence and archiving | Steps 1 to 5 |

## Evidence

**Deterministic, 2026-12-24.** Run `run-gl82r6m5` passed on `460fa3e`, with unrelated uncommitted P2-M6 statistics changes in the working tree. It made no live provider calls.

| Suite | Passed | Failed | Skipped |
| --- | --- | --- | --- |
| `ai-policy` | 14 | 0 | 0 |
| `ai-adapter` | 35 | 0 | 1 |
| `preferences` | 9 | 0 | 0 |
| `rust-desktop`, which includes `media` | 69 | 0 | 13 |
| `qml-settings` | 15 | 0 | 0 |
| `qml-import` | 53 | 0 | 1 |
| `db-describe` | 9 | 0 | 0 |
| `db-update` | 1 | 0 | 0 |
| `db-restart` | 1 | 0 | 0 |
| `db-analysis` | 5 | 0 | 0 |
| `db-ask` | 2 | 0 | 0 |

**Live, 2026-12-22.** Run `run-d371dpl9` passed `live-omlx` (4 tests), `live-ask` (1) and `live-codex` (1). The Codex test stops after one call, resumes, and uses three calls for three frames. The run predates `b8d8d00` (effort support and photo shape) and `5d558d9` (observation limit and prompt version 2), so step 4 repeats it.

**Native, 2026-12-24.** `native-settings` passed, but it only opens Settings and checks that the category is remembered. It doesn't cover the effort controls.
