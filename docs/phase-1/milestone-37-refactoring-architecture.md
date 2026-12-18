# P1-M37 — Refactoring Architecture

Status: Done

Refactor the application around feature ownership and explicit dependencies. Establish reusable, independently testable contracts for the remaining Phase 1 features, and make focused validation inexpensive in elapsed time, tool output and model calls.

See the [overview and completion checklist](milestone-37-refactoring-overview.md). The module names and commands proposed below can be refined during implementation and must be reconciled with the final documentation.

## Starting point

The December 18 source tree has an independently buildable core and a desktop executable, as established by [P1-M29](milestone-29-refactoring-architecture.md). The desktop still owns substantial use-case orchestration. Schema 11 is defined in [core library.rs](../../crates/domain/src/library.rs), and the root manifest pins alt-ai v5.4.0. Recheck both when work begins.

| Candidate | Current evidence and opportunity |
| --- | --- |
| Queue orchestration | [job_worker.rs](../../src/job_worker.rs) owns commands, queue open/recovery, foreground execution, and worker lifecycle. [ImportRunner](../../crates/workflows/src/import/runner.rs) also dispatches Analyze and Remove. Feature ownership has grown beyond Import. |
| AI processing | [photo_text.rs](../../crates/workflows/src/describe.rs) contains Describe, Analyze, profile serialization, dispatch, original preparation and viewer orchestration. [ai_backends.rs](../../crates/ai/src/backends.rs) combines SQLite preferences, credentials, backend client construction and qualification. [core ai.rs](../../crates/domain/src/ai.rs) contains backend, assignment, preference and profile policy. |
| Library access | [local_library](../../crates/library/src/lib.rs) contains Neo4j transport, schema, connection, queries, job storage, tasks, feature writes, configuration, assets and geographic services. [neo4j.rs](../../crates/library/src/neo4j.rs) combines transaction protocol and schema handling. [tasks.rs](../../crates/library/src/tasks.rs) combines general task/attempt settlement with Describe and Analyze persistence. |
| Sources and places | [source.rs](../../crates/takeout/src/source.rs) combines export selection, inventory, ZIP/TGZ/folder readers, streaming, matching and bounds. [geoapify.rs](../../crates/places/src/lib.rs) combines HTTP lookup, cache, quota and geographic matching. |
| Desktop | [job_controller.rs](../../src/job_controller.rs), [browse_controller.rs](../../src/browse_controller.rs), and [MainWindow.qml](../../qml/MainWindow.qml) have substantial cross-feature state and routing. MainWindow wires Import, Analyze, Update, Browse, dialogs, picker calls and refresh behavior. |
| Tests | [queue_tests.rs](../../crates/workflows/src/tests/jobs.rs) contains over 3,400 lines, including reimport, history deletion, queue, Describe, Analyze, live backends and places. [update_fixture.rs](../../src/library_tests/update.rs) also exceeds 3,400 lines, and [fixture_tests.rs](../../crates/workflows/src/tests/import.rs) exceeds 2,200. The test catalog is partly embedded in prose in the contribution guide. |

Before extracting, trace representative workflows from their actual entry points, record the dependency direction, and inspect existing seams such as `JobRunner`, `TaskStore`, shared writer primitives, `ViewerPort` and scripted fixture providers. Reuse those where they already provide the required contract.

## Target module boundaries

Use the [architecture's domain, application, adapter and composition layers](../software-architecture.md#runtime-boundaries) with explicit ownership within each feature. Start with Rust modules in the current workspace. Extract an independently buildable crate when a dependency or test-build boundary benefits from Cargo enforcement, for example Qt-free use cases or native-independent adapters. Any extra packages and build changes should be justified by the baseline and approved where required by the [project rules](../product-behavior.md#owner-approved-constraints).

```mermaid
flowchart TD
    Desktop[Desktop composition] --> UI[Qt controllers and QML]
    Desktop --> Adapters[Storage, source and provider adapters]
    Desktop --> App[Application workflows and ports]
    UI --> App
    Adapters --> App
    App --> Domain[Domain rules, identities and evidence]
```

Arrows represent source dependencies. The application defines the capabilities it needs and startup supplies adapter implementations. A feature may use shared domain types and another feature's published contract. Private persistence, UI state, and provider details stay inside their owners.

| Owner | Public capability | Internal responsibilities |
| --- | --- | --- |
| Domain | Typed media/account/job/task/attempt identities, revisions, dates, claims and evidence, state transitions | Identity matching policy, eligibility, evidence rules, allowance and transition decisions. |
| Application workflows | Start or control a job/session, process an item, query media, remove an item, manage preferences | Feature-specific sequencing, cancellation, progress, bounded work and typed outcomes. |
| Job and task execution | Schedule jobs, lease work, dispatch and settle attempts, recover interrupted runs | Shared queue and attempt transitions, generation and cancellation fencing. |
| Library persistence | Atomic feature commits, bounded reads and receipts, schema inspection and recovery | Neo4j queries, row mapping, transactions, schema definitions, revision and lock discipline, asset lifecycle. |
| Acquisition and media | Verify source identity, enumerate or reacquire media, encode originals, read metadata | Takeout readers, viewer bridging, native decoders and transient staging. |
| AI and external services | Resolve qualified profiles and capabilities, execute typed request, look up capture place | alt-ai and Geoapify transport, credentials, request conversion, cache and provider diagnostics. |
| Desktop | Display typed models, send commands, route navigation and compose workers | CXX-Qt bridge, QML presentation, asynchronous reply delivery, native windows and picker integration. |

Prefer concrete functions for deterministic policy. Use narrow traits at actual I/O boundaries and where replacing an external dependency enables a useful deterministic test. Expose complete atomic operations and keep query and transaction handles private to persistence. Restrict visibility to the smallest necessary module, keep implementation details out of other features, and consolidate shared behavior using existing types. Check cycles and forbidden dependencies with Cargo's package metadata for crates and a small source- or build-based boundary check for important module edges. Keep the checks aligned with the documented architecture.

### Crate layout (task 11)

Task 11 turns the layers into Cargo packages, so Cargo itself rejects a wrong-way dependency. The [software architecture](../software-architecture.md#runtime-boundaries) lists the nine packages and the dependencies each one may have. `make check-boundaries` checks every normal, build and dev edge against that table, using Cargo metadata, and reports a package that has no layer. Only `agr-media` and the `agr-desktop` root link Qt. The binary keeps its name, `agentic-graph-rag`, and no data path derives from a package name.

The split needed these changes to the dependency direction:

| Former edge | Change |
| --- | --- |
| Storage held the concrete AI service to freeze profiles into new jobs | The domain port `ai::ProfileSnapshots` has the snapshot methods. `agr-ai` implements it, and storage holds the port. |
| Import and Update decoded media through the Qt adapter directly | The domain port `media::MediaDecoder` reads media and renders AI photo inputs. `agr-media` implements it. Workflows receive it in `Services`, and the library's `UpdateWriter` pairs it with the library for Update steps. |
| Photo encoding called alt-ai to check each container | The media port takes an `accept` callback. `agr-ai` supplies it, so `agr-media` has no alt-ai dependency. |
| Storage read the analysis prompt and schema versions from the workflow | The prompts, the graph extraction contract and the photo text contract moved to `agr-domain`, beside the evidence rules they serve. |
| Storage used the Takeout sidecar type | `AttachedSidecar` moved to `agr_domain::import`. |
| Workflow functions were methods of the AI service | Describe and Analyze are free functions in `agr-workflows` that take the service. |

Qt-free packages keep their unit tests. The [workflow integration tests](../../crates/workflows/src/tests.rs) run in `agr-workflows` and decode media through the recorded decoder in `agr_domain::media::testing`. The recording is generated from the native adapter by an `agr-media` example, and an `agr-media` test checks the replay against native output for every fixture, extended copies of each, and every format set on both backend classes. The [library tests](../../src/library_tests.rs) for the Update session and removal paging use desktop modules and native media, so they stay in the desktop crate. Tests reach library internals through its `test-support` feature. Shared media samples and temporary directories live in `agr_platform::testing`, so no Qt-free package needs `agr-media` even as a dev dependency. The suite runner reads the packages from Cargo metadata, runs Qt-free packages as `core` and Qt packages as `rust-desktop`, and finds the owning package of each named integration test.

## Production refactoring tasks

### Job and foreground session execution

- Separate job kind dispatch from `ImportRunner`. Give Import, Analyze and Remove their own runners and register or select them in one queue composition point. Put common lifecycle, transition validation, work claims, reporting and settlement with the queue and task execution owner.
- Separate foreground Update library lifecycle from queued execution in `job_worker.rs`, preserving the shared writer and distinct user controls. Isolate library-open/reopen and worker shutdown from feature commands. Use explicit lifecycle and revision events to refresh affected consumers.
- Consolidate duplicated state and outcome conversions between worker, controller and QML. Keep start request identity, resume priority, frozen work sets, call counters, late-result fencing and unknown-commit receipt recovery through normal entry points.
- Exercise the resulting runner contract with an existing runner and a scripted runner. Walk through P1-M25 Review and P1-M26 follow-up jobs to identify where registration, new parameters, work planning and transactional follow-up would fit.

### AI processing, preferences and evidence

- Split AI preferences and SQLite schema/storage from backend configuration, credential resolution, discovery, task capability checks and request construction. Split the overly broad core AI module along those same policy boundaries. Keep one canonical backend type/task support table. Inject a preferences reader or immutable snapshot into workflows instead of reading Settings through Qt.
- Extract common qualified-profile resolution and request dispatch from `photo_text::Service`. Implement Describe and Analyze as separate workflows using the shared recoverable task executor. The executor owns metering, attempts, throttling, cancellation and result settlement; each workflow owns input preparation and output validation. Keep provider-specific types and secrets in the adapter.
- Keep photo source verification and original encoding behind media/acquisition contracts used by both Takeout and Update library. Prepare a typed input contract for photo renditions and future video frames, with stable identity and revision references. Implement video sampling in P1-M16.
- Move deterministic Analyze citation and claim validation, including localized text and byte spans, into independently testable policy modules. Separate prompt assets, response parsing, repair feedback and graph publication. Define reusable evidence references for later owner corrections, Review and Ask, using the current Analyze cases to constrain the design.
- Preserve combined title and description requests, qualified encodings, frozen model profiles, local versus remote metering, provisional identity rules, repair attempt bounds and existing atomic text/claim publication. Script deterministic replies, including malformed or stale responses, at the provider port.

### Storage, source and service adapters

- Separate Neo4j connection/transport and transaction protocol from schema inspection, initialization and upgrades. Split `local_library` by storage capability: job/session/task persistence, media identity and sources, generated text, graph findings, removals, and bounded retrieval. Keep row mapping and query text with the owning operation. Expand Browse's query contracts for reuse by later Search and Traverse.
- Keep transactions owned by complete use cases, with helpers operating on the caller's transaction for related updates. Centralize shared revision, suppression, receipt, merge, invalidation and asset-cleanup mechanics. Keep file, playback, queue and graph lock ordering explicit. Preserve evidence and all dependent invalidations when an item changes or is removed.
- Separate private-file operations, staging and local configuration from Neo4j Settings and provider credentials. Centralize common configuration parsing and path/permission handling without weakening current checks. Keep configuration, preferences, and graph data authorities distinct.
- Split Takeout inventory and binding from entry readers and media/sidecar preparation. Use one bounded stream contract for ZIP, TGZ and folders, preserving format-specific resumability, entry limits and verified reacquisition. Keep native decoding and conversion behind media preparation. Split Geoapify transport, persistent cache, quota decisions and geographic matching so pure geography/quota tests do not need HTTP or SQLite.
- Review unreachable compatibility paths against current production callers and stored data. Candidate retirements include the test-only queued Update dispatcher, separate legacy title tasks and old schema conversion branches. If retiring legacy formats is advantageous, consolidate to one supported baseline with explicit version checks and a documented unsupported-data recovery procedure. Preserve an opening path for current valid library data, or document the proposed data disposition and obtain authorization before any destructive operation. Remove obsolete migration-only tests only after establishing the supported baseline and its initialization, reopen and recovery coverage.

### Desktop composition

- Move feature-specific state, commands, selection reconciliation and model mapping out of large controllers into feature-owned presentation modules and typed application requests. Keep QObject bindings and Qt delivery in the bridge. Pass shared services at composition and make worker ownership and shutdown explicit.
- Move feature pane assembly, setup, dialogs and progress routing from MainWindow into the corresponding Import, Browse, Analyze and Update components. Keep window navigation, global actions, destination composition and coordinated focus in the shell. Use existing reusable controls and explicit component properties/signals for dependencies.
- Keep shared job status presentation, history selection, account labels and command availability canonical. Remove duplicated formatting or command logic as it moves. Keep the existing QML module registration and build working from the actual app startup. Follow the [required project skills](../../AGENTS.md#required-skill-usage) for implementation, review, test changes and macOS verification.

## Modular test suites

Treat suite selection as a developer-facing interface. Each suite has one stable ID, owner, test level, prerequisites, exact native selectors, covered behaviors and related production paths. Maintain one suite catalog consumed by the runner and exposed by its list/help command. Keep individual tests directly runnable through Cargo or `qmltestrunner`. Split by independent behavior or service requirements, preserving multi-step cases that deliberately share state.

| Suite family | Proposed split and prerequisites |
| --- | --- |
| Domain and application | Identity and dates, queue transitions, task accounting, preference policy, Describe replies, Analyze evidence and source-independent workflow tests. Pure Rust with deterministic ports, no Qt, database, browser or provider credentials. |
| Adapters | Preference SQLite, archive readers, media decoding, Geoapify cache/parsing, viewer observation and backend request mapping. Separate native and local-service prerequisites from pure cases. |
| Library integration | Connection/schema, import batches and receipts, job recovery, Describe persistence, Analyze publication and repair, places, Browse, viewer reconciliation, history, removal and asset cleanup. Each scenario seeds its own minimal data in a fresh disposable Neo4j instance. Keep intentional restart and upgrade sequences together. |
| Qt Quick | Feature suites for Browse, Import setup/history, Analyze, Settings, job controls and shell routing with small controller stubs. Browser/WebEngine integration has its own loopback-server suite. Move independent cases out of `tst_ImportJobs.qml` and `tst_MainWindow.qml` as their feature owners emerge. |
| Live and scale | Backend qualification per connector/task, live Geoapify, signed-in viewer, native window/picker interactions, restart/backup and scale. Explicit service, credential, display, data and duration requirements. Preserve P1-M64 deferrals. |

Split `takeout_import/queue_tests.rs` first along the corresponding job, Describe, Analyze, places, reimport and history boundaries. Follow with the update and import umbrella fixtures. Retain existing focused selectors where practical and establish equivalent standalone seeds for receipt replay, duplicate/merge repair, removal suppression, and viewer reuse that currently depend on earlier scenarios. Preserve assertions for durable consistency, private data and reopen, and use one test per behavior unless a separate layer needs a contract check.

Extract shared fixture support for synthetic sources, temporary private directories, deterministic providers, fixture database provisioning, clocks, fault injection and cleanup. Keep the data for each test local and small. A service fixture must use disposable data and loopback ports and clean up after a failure. Preserve the server wrapper's lifecycle from [Qt Quick validation](../contribution-guide.md#qt-quick-validation). Tests must avoid hidden ordering dependencies or a real library, and concurrent runs must either isolate resources or declare exclusivity.

## Agent validation and token usage

### Suite selection and verification levels

The runner uses existing project tooling and Make entry points. The [contribution guide](../contribution-guide.md#required-validation) documents the delivered commands, and `make test-list` prints the suite catalog. The plan called for these commands:

| Command | Behavior |
| --- | --- |
| `make test-list` | List suite IDs, prerequisites and coverage, with an option to inspect one suite. |
| `make test-quick` | Run domain/application smoke and relevant fast deterministic tests without external services. Keep a useful default for an AI agent's initial iteration. |
| `make test-focused SUITES=queue,analysis` | Run only the named suites and their declared prerequisites. Allow exact test selection via the underlying native runners. |
| `make test-changed` | Suggest and run suites relevant to the changed paths, including additions, deletions and dependent behavior. Accept a comparison revision and account for staged, unstaged and new files. Report the selection and its rationale. Unknown or ambiguous mappings must expand coverage or request explicit selection. |
| `make test-focused SUITES=desktop EXCLUDE=browser` | Allow explicit exclusions, disclose them in the result, and flag any required coverage still outstanding. |
| `make test-full` | Run all deterministic automated suites, including Qt Quick, with isolated local integration services when their suites require them. Report unavailable prerequisites as blocked. |
| `make test-focused SUITES=live-omlx` | Opt in to a particular live/provider qualification or other expensive service suite. |

The delivered suite IDs are listed by `make test-list`. Quick, focused, and changed modes are valid for development iteration. Agents may omit unrelated suites and expensive live tests within the applicable owner-approved test scope. Before a milestone is marked done, run formatting, Clippy and all affected contract and integration coverage, including cross-feature tests when shared code changes. Before a pull request, run the documented aggregate deterministic checks and applicable integration and GUI checks. Update the current `make check` workflow and [contribution guide](../contribution-guide.md#required-validation) consistently with the delivered policy. A broad M37 refactor is expected to affect multiple suite families. Keep existing P1-M64 exemptions.

Validate suite names, ensure selected test filters resolve to a nonzero test count, and distinguish passed, failed, blocked, skipped and deferred cases. Preserve the underlying nonzero failure status. The run report includes executed selectors, per-suite counts, exclusions and reasons, prerequisites, elapsed time and outstanding coverage. The report must identify a partial run even when all selected tests passed. Make the coverage mapping available for agents without making them read large source files or the entire contribution guide for routine test selection.

### Compact diagnostics and deterministic AI

- Default to quiet successful output with one concise summary per selected suite or aggregate. Capture full stdout and stderr to a local run log. On failure print the failed test, relevant assertion/error excerpts, the selector to rerun it, and the log path. Retain detailed output for explicit verbose runs or targeted inspection. Stream concise progress for long suites. Suppress routine compiler noise, fixture-server messages, successful per-test lines and repeated status output while retaining errors and actionable warnings.
- Use synthetic, minimal inputs and deterministic scripted AI replies in unit, workflow and persistence suites. Keep real backend, web and geographic calls opt-in. Reuse saved synthetic responses when verifying parsing, accounting and publication without inference. Never cache a passing test result across revisions or changed inputs. Live qualification remains necessary when changing its covered integration.
- Measure test-related model calls and tokens when provider usage is available. Report zero live calls for deterministic suites and any actual usage for live suites. Measure bytes or lines returned to the coding agent as an output-size proxy where exact coding-agent tokens are unavailable. Keep log files private and preserve existing secret redaction.
- Baseline the current smallest equivalent checks, such as queue resume, Describe reply validation, Analyze repair, a selected import/update receipt replay, job presentation, and a full aggregate. Use three warm runs on the same Mac and record median wall time, rebuild and service setup time, case counts, live calls and visible output size. Compare the equivalent selectors afterward. Aim for a material reduction in agent-visible successful output and unrelated test work, with an explanation for cases already effectively focused. Include a failing-case run to prove the shortened output remains actionable.

## Documentation consistency

Start with an inventory of authoritative documents, current facts and plan status. Update documentation alongside each code slice, followed by a cross-document audit before completion.

| Canonical owner | Information to verify |
| --- | --- |
| [Software architecture](../software-architecture.md) | Actual module/crate map, dependency direction, startup, ports, transactions, query and publication contracts, current storage/schema and recovery. Clearly identify planned features. |
| [Product behavior](../product-behavior.md) | Current owner decisions, approved exceptions, permissions, compatibility scope and terminology. Resolve conflicts using owner decisions; retain deferred decisions for their milestones. |
| [UX terms](../ux-terms.md), [actions](../ux-actions.md), [GUI](../ux-gui.md), [information architecture](../ux-information-architecture.md), and [Settings](../ux-settings-information-architecture.md) | Match actual labels (including Traverse, Import, Update and their subviews), IDs, routing, job controls and settings categories. Distinguish shipped and planned screens. |
| [User guide](../user-guide.md) and [root README](../../README.md) | Verify build/use instructions, supported formats, actual workflows, library paths, configuration, backend names and versions, diagnostics and planned capabilities. |
| [Contribution guide](../contribution-guide.md), [AGENTS.md](../../AGENTS.md), and [development process](../development-process.md) | Document exact new test commands and meanings of quick/focused/full modes, skip evidence, suite ownership, required validation, service fixture setup, and skill usage. Link the catalog from the instructions so agents can locate the right suite quickly. |
| [Documentation index](../README.md), [Phase 1](phase-1.md), [changelog](changelog.md), and upcoming milestone plans | Check index completeness (including existing M30/M33 plans), milestone statuses, links, handoffs and references to modules, schema, connectors and test selectors. Reconcile P1-M16 through P1-M27 with the delivered boundaries. Preserve dated evidence in completed plans and link superseding decisions. |

Remove or consolidate duplicated current guidance, label historical snapshots as such, and use links to the canonical owner for mutable facts. Verify local Markdown targets and anchors, module paths, command examples and suite selectors with lightweight checks using existing tooling. Add a documentation check to the validation entry points when it can be maintained locally. Verify current version and status statements against the manifest, schema definitions, build registration, actual UI entry points and acceptance evidence. Keep archived research and historical acceptance results attributable to their original versions.

## Extension walkthroughs

These walkthroughs check the delivered contracts against the next planned features. They do not implement those features.

**Video Describe (P1-M16).**
- `Task::VideoDescription` already has its own task ID, assignment row and frozen profile slot. `Task::shape` returns `None` for it until P1-M16 defines the per-frame `Shape::Image` request.
- The core `TaskStore`, `Provider` and executor (`jobs::tasks`) already plan, lease, reserve, meter, settle and fence work per category. Their keys are flat `(job, item, category)`, with no parent and child link. P1-M16 extends `TaskStore` and `tasks::key` with a frame-child key (parent task and window ordinal) and a manifest write before the first reservation. The reservation, metering, settlement and fencing rules stay shared.
- The [AI execution service](../../crates/ai/src/execution.rs) resolves the qualified profile and sends one typed request per call. A frame request has the same one-text, one-image shape as a photo.
- The video-specific code is local to its owners:
  - Frame sampling extends the `MediaDecoder` port and its [native implementation](../../crates/media/src/lib.rs).
  - Input preparation and reply parsing follow the [Describe workflow](../../crates/workflows/src/describe.rs) `prepare` and the [photo text contract](../../crates/domain/src/photo_text.rs) `texts` pattern.
  - Atomic pair publication goes next to photo publication in [describe.rs](../../crates/library/src/describe.rs).
  - Evidence spans reuse the byte-span validation in the core [evidence](../../crates/domain/src/evidence.rs) module.
- The [P1-M16 plan](milestone-16-video-descriptions-and-evidence-architecture.md) was written before this split and places Describe persistence in `tasks.rs`. Read it with this mapping: attempt settlement stays in `tasks.rs`, Describe publication moves to `describe.rs`, and the request lifecycle moves to `agr_ai::execution`.

**Review and follow-up jobs (P1-M25, P1-M26).**
- A new queued kind adds a `jobs::Kind` and `Payload` variant in the core. It also adds one match arm each in `Runner::run` and `Runner::source_ready` in the [workflow runner](../../crates/workflows/src/runner.rs), and its own runner module following the [Analyze runner](../../crates/workflows/src/analyze/runner.rs).
- Queue order, stop, resume, cancel, generation fencing and restart recovery come from the shared `JobStore` and `JobRunner` contracts without changes. The core's scripted `JobRunner` in `jobs/tests.rs` exercises those contracts independently of any feature.
- Review work planning uses `TaskStore::plan` with `Task::ReviewTriples`.
- A transactional follow-up, such as a Review that enrolls corrected claims, commits within the feature's own library operation, in the same way as `finish_analysis`. Persisted job parameters extend `Payload` and its storage mapping in [jobs.rs](../../crates/library/src/jobs.rs).

## Implementation sequence

| Stage | Work and exit evidence |
| --- | --- |
| 1. Baseline and suite catalog | Record the dependency map, storage and compatibility inventory, existing assertions and timing/output baseline. Establish quick selection and reporting, and independent fixtures for the first extracted behavior. |
| 2. Execution | Separate Import, Analyze, Remove and foreground Update orchestration. Verify queue, session, cancellation, replay and recovery before moving further shared policy. |
| 3. AI, media and providers | Separate preferences, requests, accounting and workflow-specific validation. Exercise deterministic Describe/Analyze and original acquisition from both sources; document the P1-M16 frame handoff. |
| 4. Storage and source adapters | Move transaction and schema mechanics, feature queries, asset and source capabilities. Apply supported-format decisions, verify coherent commits and disposable-library regressions. |
| 5. Desktop | Extract feature composition and controller state. Verify Qt Quick and short native behavior for affected screens. |
| 6. Test and documentation closeout | Finish suite splitting and coverage mapping, demonstrate selection and failure reporting, compare baseline measurements, audit docs and planned feature handoffs, and run applicable aggregate checks. |

Move production code, its tests, suite mapping and affected documentation together within each stage. Record deviations, dependency changes, retired interfaces and supported storage formats as decisions in the [changelog](changelog.md). Close P1-M37 only when the [completion checklist](milestone-37-refactoring-overview.md#completion-checklist) has evidence.
