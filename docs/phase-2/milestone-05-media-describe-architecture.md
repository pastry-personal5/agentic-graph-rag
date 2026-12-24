# P2-M5 — Photo and Video Describe Pipelines Architecture

Status: Active

How per-task thinking, separate photo and video assignments, the shared image size limit and frame recovery work. The sections before [Remaining steps](#remaining-steps) describe the code on `main`.

[Overview and completion checklist](milestone-05-media-describe-overview.md)

## alt-ai 6.1.0

The root, `agr-ai` and `agr-media` manifests pin revision `c95e14a3a936f2ba6861c7293b46e656303f03b5` of the [v6.1.0 release](https://github.com/pastry-personal5/alt-ai/releases/tag/v6.1.0). The `agr-ai` build script reads the version from `Cargo.lock` into `agr_ai::CONNECTOR_VERSION`, so `agr-library` stays independent of alt-ai. Each reply carries the version that produced it to the saved text or claim. A reply without a version is recorded without one. Claims saved before 2026-12-24 can have a wrong 5.4.0, because that was the old fallback. Another connector upgrade needs a separate owner decision.

## AI Task settings and dispatch

`photo_description` and `video_description` are separate assignments. They use the Settings cards and [copy rules](../archive/phase-2/milestone-01-ai-task-settings-polish-architecture.md#copy-operation) from P2-M1.

### Per-task Off reasoning effort

`Effort` in `crates/domain/src/ai/task.rs` has Off, On, Minimal, Low, Medium, High, Extra High and Max, and `Named` for Ollama's own levels, which are saved as `level:<name>`. `Assignment::effort_explicit` separates a choice made in the dropdown from an inherited one.

| Saved state | Effective behavior |
| --- | --- |
| Inherited local setting, including a level saved before the upgrade | Follow the backend's **Allow thinking** setting. Qwen4 uses the saved level or High, and alt-ai sends `off` when the setting is off. |
| Explicit Off | Send the connector's native disable value. |
| Explicit positive level or On | Enable thinking with that option, whatever the backend setting is. |
| Explicit choice that is no longer supported | Keep it, show a wait reason, and send nothing until it is supported or changed. |
| No selectable control | Use the connector default and the backend setting. |

`candidate` in `crates/domain/src/ai/profile.rs` resolves these rules. `task_options` in `crates/ai/src/backends.rs` builds the provider options for both the support check and the request, in every task.

| Connector | Source of the choices | Off |
| --- | --- | --- |
| Codex App Server | The levels in the model list | Native `none`, when the model lists it |
| oMLX | Qwen4 models and presets, recognized by name: Off, Low, High and Extra High | `enable_thinking: false` and `reasoning_effort: "off"` |
| Ollama | `thinking.values` from `/api/show` on the loopback endpoint. Describe, Analyze and Review send requests to the `:local` form of the model, and Ask to the model as listed. `Task::ollama_local` decides this for both the listed choices and the support check. | `false`, when the model lists it |
| Claude Code | The capability report of the pinned model | `MAX_THINKING_TOKENS=0`, when the report lists levels ([Claude Code contract](https://code.claude.com/docs/en/model-config#extended-thinking)) |

alt-ai 6.1.0 doesn't report Ollama's values, so the app reads them for each model list, and again when it checks support for an explicit choice. The P2-M2 policy for unqualified requests doesn't replace this evidence, so the app never sends an Off that the model doesn't list.

- **Storage.** Preferences schema 7 added `effort_explicit`, with existing rows set to inherited.
- **Frozen profiles.** New profiles have `version: 1` and the explicit flag. A profile without a version keeps its old meaning. Unknown versions and invalid effort codes are rejected.
- **Exchange log.** Each request records the profile, the provider options and the connector version.

### Video request support

| Connector | Frame request | Reply |
| --- | --- | --- |
| Codex | Prompt and PNG, with the `title` and `observation` schema | Structured output |
| Ollama and oMLX | Prompt and PNG | JSON text, validated locally |
| Claude Code | None, so the task shows its wait reason | — |

- `Task::shape` declares the request. `crates/domain/src/video_text.rs` holds the schema and validates the reply. An observation has at most 2,048 characters, so a description of eight frames can reach about 16,400.
- `crates/workflows/src/describe.rs` resolves and freezes the photo and video profiles separately. A category without a usable profile waits while the other continues.
- Each submitted frame, including a retry, counts as one call on a metered backend.
- `call_setup` in `src/settings_controller.rs` counts both categories for Import. The estimate is zero when both are unmetered. Otherwise it is unknown, because the number of items isn't known yet. A category without a backend counts as metered.

## Common image size limit

`DESCRIBE_SIDE` in `crates/domain/src/media.rs` is 2,180. For displayed dimensions `width` and `height`, `scale = min(1, 2180 / max(width, height))`. The shorter side is rounded to a whole pixel, with a minimum of one. For example, 4,360 × 2,180 becomes 2,180 × 1,090. Images are never cropped, padded, stretched or enlarged.

| Input | Long edge | Largest source | Largest request |
| --- | --- | --- | --- |
| Photo for oMLX | 2,180 | 8,192 × 8,192 pixels | 32 MiB |
| Photo for other connectors | 2,180 | 64 million pixels | 4 MiB |
| New video frame | 2,180 | — | 4 MiB, with at most 2 MiB per PNG and 16 MiB per video |
| Frame of a version 1 manifest | 1,536 | — | Same as a new frame |

- **Photos.** `render_original` sends an original unchanged only if it is within the limits, needs no rotation, and has an accepted format without extra metadata. Otherwise it encodes a new image. Import and Update library both use `describe::prepare`.
- **Frames.** `sample_frames` renders each upright frame at the size of its recipe. The eight one-second windows, the blank-frame rule, the timestamps and the 30-second limit are unchanged.
- **Request size.** `describe_request_fits` estimates the full request with base64, the prompt, the schema and 4 KiB for framing. An encoded photo or frame over its byte limit is made smaller. If a prepared frame still can't fit its connector's request, the job waits and the saved manifest stays unchanged.

## Recovery and provenance

- **Versions.** Photo preparation is version 4 and video preparation is version 2. Sampling stays at version 1, because the same frames are selected.
- **Manifests.** A video saves its preparation and sampling versions with its frame list. Resume samples with those versions, and every digest must match. An unknown version or a different digest ends that video's description with one Problem. Changing Settings or upgrading the app never rewrites a manifest.
- **Settled work.** Saved frame replies are not requested again.
- **Attribution.** The title comes from the earliest frame, and the description from all frames in order. The evidence of each frame records its attempt and its connector, provider and preparation versions. The description lists every distinct connector and provider version. Frame keys use the saved sampling version, so they stay stable.
- **Publication.** A photo's texts, or a video's texts and frame evidence, are published in one transaction. A change of job generation or source revision blocks it.

## Remaining steps

### 1. Repeat the live Codex run

Run the `live-codex` suite after the Codex usage limit resets. It covers video frames only, so photo requests on Codex have scripted coverage. If it fails, the message includes the provider's recorded answers. Record an unavailable session, model or limit as blocked.

### 2. Close

If the code has changed since the [recorded validation](milestone-05-media-describe-overview.md#evidence), repeat the affected suites. Record the result in the overview, and update the changelog and the Phase 2 entry. Then archive both plans under the [document lifecycle](../contribution-guide.md#document-lifecycle) and update the links to them.
