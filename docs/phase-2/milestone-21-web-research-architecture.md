# P2-M21 — Web Research Architecture

Status: Planned

Extend Analyze with bounded, explicitly dispatched web research, reusable public findings and revision-bound evidence. Implement provider-specific details after the [research and owner selections](milestone-21-web-research-overview.md#open-owner-decisions).

[Overview](milestone-21-web-research-overview.md) · [Execution plan](milestone-21-web-research-execution-plan.md)

## Responsibilities and starting point

| Owner | Proposed responsibility |
| --- | --- |
| `agr-domain` | Typed search and page-fetch ports, evidence handles, allowed lookup operations, query and result validation, dispatch and accounting invariants. |
| `agr-workflows` | Analyze investigation, bounded continuation and repair, selection of verified inputs, reuse, and final evidence validation. Extend existing workflow services with the domain ports. |
| `agr-library` | Durable lookup operation state and attempts, cache and evidence persistence, publication fences, migration and lifecycle cleanup. |
| `agr-media` | Verified input decoding, orientation, bounded crop and metadata-free pixel re-encoding through the existing media port. |
| `agr-ai` | Model execution with versioned investigation and extraction prompts, backend qualification, and non-secret preferences via the existing SQLite store. |
| `agr-desktop` | Compose chosen search and isolated page-fetch adapters, private configuration, provider settings controller, setup/readiness and evidence presentation. |

Preserve the [approved workspace dependency direction](../software-architecture.md#runtime-boundaries). Keep transport, credentials, paths and provider-specific response parsing out of the domain and workflows. Use exact request-shape qualification from the provider research to finalize adapter limits.

Today [Analyze](../../crates/workflows/src/analyze/workflow.rs) prepares one extraction request from saved evidence and repair feedback. The [dispatcher](../../crates/domain/src/jobs/tasks.rs) has a metered `Call::Search(String)` placeholder, shares the task attempt counter with extraction, and can return a retry outcome after an unknown search response. [Library settlement](../../crates/library/src/tasks.rs) treats Analyze results as extraction replies. Replace these placeholder paths with typed stages and operation-specific settlements before enabling a live adapter.

## Provider ports and settings

Define text search with a validated query, language and result limit, and visual search with prepared image bytes, media type, dimensions and result limit. A crop is applied locally before dispatch. Results are bounded typed candidates with request-scoped IDs, public source URL, title, excerpt, result kind and provider provenance. Keep a visual similarity score or match category distinct from identity evidence. Treat provider errors, quota state, empty results, and uncertain submissions as distinct outcomes.

Resolve each credential from its documented environment variable first and the private global configuration second, following Geoapify's precedence. Store provider identity, enablement and non-secret options as versioned SQLite preferences. Bind a job's selected configuration to the existing frozen-profile contract. On resume, validate readiness against current settings. If a provider changes or is disabled, revalidate its pending operations on resume. Record any explicit configuration change in the checkpoint. Preserve the original operation IDs, settlements and valid evidence, and create a distinct request key for any newly authorized lookup under the changed profile. Never silently route a frozen request to a different provider or replace an uncertain operation with another submission. Keep credentials out of prompts, logs, evidence, preferences and diagnostics.

Use exactly the provider endpoint and request shape qualified in research. Disable built-in model web tools, automatic search transport retries, batch searches, and implicit pagination. Each additional submitted search requires its own reservation. A direct, bounded fetch of a returned public page is ordinary unmetered I/O. Any service that performs another search or charges for page extraction needs a separately approved accounting contract.

## Recoverable Analyze investigation

1. Freeze the normal Analyze work set and load its current bounded, revision-tagged primary and nearby evidence. Preserve M15 and M20's input and authority rules. When both search modes are disabled, use the existing extraction path. With research enabled, use the first model reply to request a lookup or return final claims, so an item that needs no lookup requires no extra classification call.
2. Qualify the current model for strict structured replies through the existing execution service. Extend the prompts under `assets/prompts/` with a typed reply that either requests one allowed operation or returns final claims. This works with the current one-shot text connectors using successive bounded requests. Keep search transport and result validation in Rust. Charge each model request under the existing backend policy.
3. Accept only the current task's evidence handles and validated operations below. Persist the operation identity, input signature and validated outcome before continuing. Supply a bounded result excerpt or typed unavailable outcome to the next model request. Repeated requests for the same lookup resolve against its recorded state.
4. End with the existing validated claims/repair contract extended for web citations. Save the prompt and contract version with the attempt. Recheck accumulated source revisions, accepted web evidence and entity decisions at publication. Preserve the last valid extraction response for the existing repair fallback.

| Operation | Valid input and result |
| --- | --- |
| `search_text(evidence_ref, subject_span, question_kind, language)` | An exact, unique span (or verified offset) of previously supplied evidence and an allowlisted research intent such as identification or public location. Rust builds a bounded query from the verified term and intent. Any extra distinguishing terms must also resolve to permitted evidence. |
| `search_image(image_ref, crop?)` | The selected item's verified image handle and optional bounded rectangle in upright pixel coordinates. Rust resolves the source, prepares the crop and returns candidate identities and public sources. |
| `fetch_page(result_id)` | An opaque ID from an accepted current lookup result. Rust resolves its validated public URL and returns bounded plain-text evidence, if available and permitted. |
| Final claims | Controlled M15 predicate/value pairs and evidence handles, with exact source quotes or spans and explicit item-to-subject support. |

Set finite per-item limits on search operations, model continuation, repair, fetches, result count, input/output bytes and active investigation time, independently of job-wide usage. Carry consumed limits across resume. During qualification choose and record concrete ceilings, including provider limits, and test every boundary. Keep the existing extraction retry allowance separate from investigation steps. When the investigation bound is reached, ask for final claims using available evidence within the remaining model allowance. If search is disabled, produces no useful result, or an image is unavailable, continue with locally supported findings. Preserve prior findings if the final extraction fails validation. A selected provider with missing credentials or an actionable rate/quota failure parks affected work with a specific reason and allows independent runnable work to finish. Known transient failures follow bounded retry with a newly reserved attempt and provider backoff.

## Outbound data and public page fetching

- Construct queries from verified spans and a fixed intent vocabulary. Reject unknown handles, arbitrary model-supplied URL or query text, prohibited fields and recognized representations of account labels, owner identity, exact coordinates and file names even when copied into a source description. Use a conservative rejection when a term cannot be sent within that contract. Preserve original Unicode wording and use byte and character boundaries. Search for distinctive public subjects first, skipping generic scenes.
- Use the existing verified retained image when adequate for the search. Qualify an original-source fallback through the existing source and media ports, using current identity and revision checks, when label or crop detail needs it. If the required source is unavailable, return an unavailable result. Validate positive crop dimensions, orientation, bounds and pixel budget, and re-encode decoded pixels without EXIF, GPS, IPTC, XMP or source names. Record the prepared input digest, source version, preparation recipe and crop. For video, the input must be an available verified P2-M18 frame with a precise offset. A video thumbnail alone cannot stand in for an unrelated frame.
- Keep web search, public fetch and signed-in Google Photos browser sessions isolated. No viewer cookies, owner headers, credential forwarding, local paths, account-specific identifiers, signed media URLs or provider access tokens enter a public page request. Do not persist private or signed result URLs as public evidence.
- Permit direct page fetches only for validated HTTPS result IDs. Parse the URL, reject credentials and unsafe destination ports, resolve the host, and reject non-public addresses (including IPv4-mapped IPv6, loopback, link-local, private and reserved ranges). Connect only to a validated address while preserving TLS host verification. Revalidate every redirect and DNS resolution to prevent rebinding; bound redirect count. Use an isolated client without ambient proxies or browser session data. Test with injected resolution/transport and an isolated local server; loopback remains denied by production policy.
- Bound connect and total deadlines, response and decompressed bytes, content type and extracted text. Parse supported text/HTML without running scripts, loading subresources, following page links, opening files or making additional requests. Treat image text, snippets, pages and model output as untrusted data. Prompt the model to use them as evidence only, and apply the same typed validation and permission checks regardless of their contents.

## Dispatch, accounting and recovery

Reuse the [shared dispatch and settlement contract](../software-architecture.md#per-job-accounting). Identify each logical lookup under its parent Analyze work item with a stable operation key and input signature. Give its distinct dispatch attempts their own IDs, kind and retry counters. Separate investigation and extraction results so a search reply can never reach claim publication as a model reply.

Check compatible saved evidence before reserving. Under the library writer, acquire or join the single pending lookup for a matching key in the current library. Only the leader atomically reserves one unit and writes the dispatching attempt under its current generation and lease. Followers wait for its persisted outcome without holding another unit. Network work happens outside the writer. Settle and persist permitted result data once, including when the originating worker stopped. A proven unsent request releases its reservation. An unknown outcome is spent when reconciliation is complete and is recorded against its operation; repetition or resume cannot resend that operation blindly. A distinct retry after a known, retryable response reserves a fresh unit.

When capacity is exhausted, let cache hits, completed replies and other runnable unmetered work proceed. Park outstanding metered operations, retain partial investigation state, and stop through the shared Call limit reason once no runnable work remains. Raising the limit and resuming continues from durable state. Stop keeps valid completed operations and fenced late results for reuse; Cancel discards unfinished private results. On reopen reconcile unsettled dispatches once, then revalidate inputs before reuse. Recheck waiting followers when a leader fails, is fenced or settles. Test both race orders of settlement, correction, removal and job transition.

## Evidence and reuse

Persist two distinct records with the next additive, backed-up schema migration.

| Record | Required identity and content |
| --- | --- |
| Lookup cache | Provider, operation and request-shape version, canonical validated query and language or prepared-image and crop digest, normalized request options, retrieval and expiry times, status, bounded permitted result snapshots. Scope private lookup associations to the library and recorded input versions. |
| Web finding | Immutable cited public excerpt or visual result, source URL, title, retrieval time, provider and originating lookup/attempt, data kind, precise quote/span, optional content digest and freshness policy. Link the item-specific use to its task, source revision and supporting identity evidence. |

Only reuse records the provider terms permit retaining, with a valid freshness window and compatible request shape. Choose freshness periods and a bounded cache capacity from research, distinguishing negative results and time-sensitive facts. Expire or evict reusable entries independently of permitted immutable citations; protect evidence reachable from retained claim versions and owner history. Provider outages and uncertain attempts are distinct from a successful empty result. For a successful direct fetch, distinguish the search observation time from the page retrieval time and identify the exact excerpt used. A refreshed source creates new evidence with its own retrieval time. Expired saved citations remain dated observations where the terms permit historical retention.

A web finding can support a public statement about an identified entity. Connecting it to the selected photo requires independent local observation or corroborated visual identity tied to the photo's current version. A matching museum name or image of its poster does not establish the photo's capture place or date. Similar images and search-engine guesses remain leads. Preserve M15 citation limits and literal support, P2-M18 frame references, and M20 owner-controlled slots and entity separations. Extend the validator with typed web evidence, immutable span checks and per-predicate item support rules. Keep the existing person identity requirements and prohibit web-only identity, automatic person merges and inference of owner visits from public facts.

Recheck the evidence and identity association under the writer lock before publication. Commit accepted findings, claim versions, evidence links, task receipt and visible revision together. Route disagreements against current owner decisions, and retire dependent effective claims when required support is invalidated. A corrected identification invalidates that item's match and its dependent assertions, while independently supported public evidence remains available. An outdated cache association cannot make a corrected or separated entity match again.

Index lookup keys, task/input references, expiry and reverse citation links; page reads and cleanup in bounded batches. Removing an item purges its private search inputs, associations, held results and evidence history under M11 and M20. Remove lookup records and web findings without surviving permitted support, retaining only minimal settlement records required for accounting. Cancel and failed investigation clean up unpublished private material. Canonical merge transfers only compatible still-valid associations under M20's merge policy and fences old IDs. Late callbacks cannot recreate removed evidence. Reimport starts with new item-owned evidence. Keep payloads and cache private and covered by the library backup policy.

Extend the [Status triple count](../archive/phase-2/milestone-19-status-architecture.md#analyze-and-web-supported-triples) to count current effective Analyze tuples with verified WebFinding citations. Count a tuple once per owning item regardless of how many web results support it, and expose a numeric subset including zero after web provenance is supported.

## Settings and evidence presentation

Use the existing **Settings → Web search** category and shared Settings controls. Present separate **Text search** and **Visual search** sections, each with an enable control, chosen provider, credential/readiness status and **Test provider** action. A new unconfigured mode is off. Explain that enabled searches can send permitted text or image pixels to the selected service. A test uses fixed public or synthetic test material and may consume provider quota outside any Analyze job. Test only on explicit action, show progress and a row-local result, and discard obsolete results if the configuration changes. Credentials stay in private configuration.

In Analyze setup show the enabled/available modes and provider names, the existing minimum model call estimate and that additional searches depend on the evidence. The same call limit covers submitted metered model calls and searches. Display missing configuration, limit and provider wait reasons in existing job progress and Problems. Keep the normal item progress and used/reserved usage semantics. Use existing settings navigation for fixing a provider.

Extend the existing Browse findings and Traverse evidence paging with the saved web excerpt, source title and URL, retrieval date, provider, and visual match/identity provenance where relevant. Show citations against the claim version they support, including competing findings. Use the external-site confirmation pattern in [Browse details](../../qml/BrowseDetails.qml) for owner-initiated opening of a validated public source in the system browser. Render provider text as plain text. Review reads the same saved evidence contract with freshness and identity status. Ask receives current local evidence from its scoped retrieval path.

Follow the [Settings layout](../ux-settings-information-architecture.md#settings-window-layout), [GUI specification](../ux-gui.md#settings), and [Traverse evidence](../ux-graph-information-architecture.md). Use existing dark surfaces, component tokens and accessible control properties.

## Delivery and validation

Follow the ordered [execution plan](milestone-21-web-research-execution-plan.md), with fake adapters and deterministic model replies by default. Keep search disabled until the chosen request shapes, durable accounting, evidence lifecycle and settings paths are qualified. Select the current suite IDs using `make test-list`, and record the actual reports, live provider results and GUI evidence in the overview.
