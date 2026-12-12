# AI backends, web research and usage limits

Status: Archived

P1-M1 follow-up, 2026-12-12. One Settings button can assign a backend to three tasks. Each task still needs a separate capability check, and a model that accepts photos may have no way to search the web by image.

## R10. What can each backend actually do?

The [Settings requirements](../../../ux-gui.md#settings) allow one selection for everything or separate choices. The current `~/work/alt-ai` checkout has advanced to 1.3.0 at `5c2b5cfe797d`. This is newer than the [original research snapshot](local-ai-and-qt.md#r3-from-image-to-description). The findings below describe the connector's verified operations, not the maximum capabilities of the underlying models.

| Profile | Photo description | Extraction and Q&A | Consequence for one shared choice |
|---|---|---|---|
| Local-only Ollama | One trailing JPEG with a version, model and digest check | Final text. Parse and validate any proposed triples in the application. | A possible shared backend after the [deferred compatibility decision](local-ai-and-qt.md#local-compatibility-result). |
| Ollama chat | One trailing PNG on the tested reference profile | Text and streaming. Schema enforcement failed in the recorded trial. | Verify the exact image format and endpoint. |
| Codex App Server | Inline PNG in a qualified one-shot request with tools off | Text and separately qualified schema output. Cached web search is opt-in. | Separate image description from schema extraction. Verified support for each feature alone does not qualify a combined request. |
| Claude Code | Image input unverified | Text and isolated one-shot schema output on the tested profile | Useful for text tasks. Image capability remains unresolved. |
| Qwen Code | Image input unverified in both profiles | ACP text, or headless schema output in a specific patched setup | A model listing alone cannot establish where an image will be processed. |

Evidence under `~/work/alt-ai` includes `src/api/check.rs`, `src/runtime/capability.rs`, `src/connector/codex/policy.rs` and `docs/phase-1/evidence/README.md`. The working tree's `docs/research/backend-capabilities.md` also reports the image-plus-schema limitation. No providers were invoked for this review.

**Suggested behavior.** Applying one backend sets all three preferences. Show readiness for the selected model, input type, delivery mode, output and tools per task. If descriptions cannot run, retain the pending task and explain why. Extraction from existing text and Q&A can remain available. Avoid redirecting a failed request to a different provider. No additional confirmation is needed for the configured task.

## When web research helps

| Evidence available | Useful action | What can be reused |
|---|---|---|
| Legible museum name and city | Search by text first and favor the institution's own site. | Public facts about the identified museum with source URL and observation date. |
| Distinctive building with no reliable name | Search a crop that isolates the building. Use the whole photo if context is necessary. | Match candidates and their sources for the same visual input. Confirm identity separately on another photo. |
| A second photo of a known museum | Consult existing evidence before paying for another lookup. | Stable information about the museum. Check freshness for exhibits and opening hours. |
| Generic street, no distinguishing evidence | Keep the visual description. Skip a search unlikely to resolve the location. | No location inference from resemblance alone. |

Separate public knowledge from claims about the owner's photo. A page can support a museum's address. It cannot by itself establish when the owner visited or that a photo of a poster was taken there. Keep the entity, question, language, source, retrieval time and relevant evidence together. Reuse only material that the provider permits retaining. An updated photo crop or corrected entity invalidates the corresponding match.

**A visual search option to evaluate.** [Cloud Vision Web Detection](https://docs.cloud.google.com/vision/docs/detecting-web) can return entities, matching pages, full or partial matches and similar images. Those are leads for the agent. The [data usage FAQ](https://docs.cloud.google.com/vision/docs/data-usage) distinguishes online image processing in memory from temporary image storage for asynchronous operations and notes temporary logging of request metadata. No search provider has been chosen. This example requires a separate integration from the observed `alt-ai` search capability.

Image text and web pages can contain [instructions aimed at an agent](https://genai.owasp.org/llmrisk/llm01-prompt-injection/). Treat them as evidence only. The application controls which provider receives which image, how much usage is available and which graph records may change. Exclude session cookies, signed viewer URLs and unrelated graph records from requests.

## A cost example at 100,000 photos

The [published Cloud Vision list price](https://cloud.google.com/vision/pricing) for Web Detection on the research date includes 1,000 free units per month, then USD 3.50 per 1,000 units in this range. One image with one feature uses one unit. The illustration assumes a single month, the entire free allowance available and one submitted image per lookup.

| Visual lookups after reuse | Share of collection | Illustrative USD |
|---:|---:|---:|
| 1,000 | 1% | 0.00 |
| 5,000 | 5% | 14.00 |
| 10,000 | 10% | 31.50 |
| 100,000 | 100% | 346.50 |

Additional crops, retries or features may add units. The figures exclude text search, model usage, storage, taxes and other services. They are scenarios, not a forecast of how many photos will need research.

## Enforcing the owner's limit

The observed `alt-ai/src/api/outcome.rs` exposes optional input and output token totals, including on failure. It gives no universal monetary charge. Tool events lack an individual call ID, so interleaved searches with identical tool names cannot be paired reliably. [Google Cloud alerts-only budgets](https://cloud.google.com/billing/docs/how-to/budgets) also cannot enforce an immediate stop.

**Proposal for evaluation.** Check for reusable evidence and merge identical pending lookups before admitting paid work. Reserve the maximum known units before dispatch. Reconcile completed work, release a reservation known to be unsent and hold uncertain usage across restarts. Pause just the affected tasks at the limit. A limit on app-issued requests cannot guarantee a currency ceiling for a provider with opaque internal billing.

### Synthetic reservation check

A sequential in-memory exercise gave eight distinct lookup keys and one duplicate to a three-unit allowance. Each lookup reserved one unit.

| Event | Charged | Still reserved | Available |
|---|---:|---:|---:|
| Admit A, duplicate A, B and C. Hold subsequent work. | 0 | 3 | 0 |
| A billed, B confirmed unsent, C outcome unknown | 1 | 1 | 1 |
| D uses the released unit and completes. E waits. | 2 | 1 | 0 |

Counting the duplicate twice wastes capacity. Refunding C on timeout risks overspending. This exercise did not test concurrent writers or a provider invoice. P1-M2 should distinguish the unit, reset period and scope of the limit from the product decision that the owner can set one. A hard limit on third-party searches requires individually observable calls or a provider-enforced bound.

### Retries and period boundaries

An app can count submitted requests consistently across providers. Per-feature units or tokens are more precise when the provider exposes them. A currency ceiling requires a reliable maximum charge per dispatch or an actual provider cap. For example, one Vision request can contain multiple images and features, with charges based on each image and feature. Google distinguishes alerts-only budgets from spend caps where supported. [Cloud Vision pricing](https://cloud.google.com/vision/pricing) · [Google Cloud budgets](https://cloud.google.com/billing/docs/how-to/budgets)

A timeout can leave execution and billing uncertain. Retain the attempt's reservation and use the provider's documented retry or reconciliation behavior. Automatic retries of non-idempotent requests require evidence that the operation can safely be repeated or that the original call was never applied. [RFC 9110 §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2)

A temporary SQLite fixture carried an unresolved two-unit reservation across a period boundary. A late one-unit settlement updated the original period, a duplicate settlement had no effect, and the next period retained its own one-unit reservation. This checks one app-side accounting model. Providers may assign charges to a different billing period.

For M2, compare a per-import allowance with a calendar allowance per provider. In either model, show used and reserved units and which tasks are paused. Choose the unit, reset period and provider mapping during architecture. Keep the original attempt's period for reconciliation.
