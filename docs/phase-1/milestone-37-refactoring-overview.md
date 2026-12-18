# P1-M37 — Refactoring Overview

Status: Done

Make the application easier to extend, understand, and verify before adding video descriptions and the remaining graph and search workflows. Build on [P1-M29](milestone-29-refactoring-overview.md), using the Import, Update library, Describe, Analyze, Browse, removal, and Settings paths now present in the codebase.

Plan: [Architecture and implementation tasks](milestone-37-refactoring-architecture.md)

## Owner direction

On 2026-12-18, the owner requested a more modular codebase with clear module boundaries, useful abstractions, independently runnable test suites, quick tests for AI coding agents, reduced test-related token usage where possible, and accurate, consistent, up-to-date documentation. Backward compatibility may be broken during this milestone.

This plan places P1-M37 after P1-M36 and before P1-M16. Use the code present when implementation starts as the baseline. Existing owner-approved product and security behavior remains the acceptance contract. Compatibility with old code interfaces, storage formats, and test commands is optional. Identify any affected persisted data and the disposition of existing libraries before changing the schema. Deleting owner data requires its own authorization under the [project rules](../product-behavior.md#owner-approved-constraints).

## Scope and proposed tasks

| Task | Deliverable |
| --- | --- |
| 1. Map the codebase and establish a baseline | Dependency and ownership map, current schema and connector versions, active entry points, test inventory, known failures, and representative timing and output measurements. |
| 2. Establish module boundaries | Framework-independent domain and application contracts, focused infrastructure adapters, desktop composition and presentation. Extract useful capabilities and restrict cross-module visibility. |
| 3. Separate job and session execution | Shared queue lifecycle, feature-specific runners for Import, Analyze and Remove, independent foreground Update library orchestration, and coherent typed progress and outcomes. |
| 4. Separate AI and evidence processing | Independent preferences, backend configuration and qualification, frozen task profiles, metered dispatch, original media preparation, Describe and Analyze, and claim/evidence validation. Prepare shared contracts for video and subsequent graph work. |
| 5. Clarify library and adapter ownership | Transaction and schema owner, feature-specific repository operations, shared publication and recovery invariants, private assets, source adapters and configuration. Simplify obsolete compatibility paths. |
| 6. Modularize the desktop | Feature-owned controllers and QML components, explicit commands and lifecycle events, and a smaller main window responsible for navigation and composition. |
| 7. Modularize tests and fixtures | Move tests into the suites that own their behavior, make expensive scenarios independently selectable, use reusable deterministic fixtures and isolated service setup. |
| 8. Provide an agent-friendly validation workflow | Discoverable quick, focused, full automated and opt-in service/live suites. Support explicit suite inclusion and exclusion, compact summaries, failure details on demand, and a reproducible run report. |
| 9. Update documentation and agent guidance | Reconcile implementation, product specifications, active and upcoming milestone plans, developer commands, and test scope. Establish canonical owners for recurring facts and check local links. |
| 10. Verify and close the milestone | Run the affected flows through their normal entry points and record boundary, coverage, behavior, timing and output evidence. |
| 11. Separate and rename the crates | Owner request on 2026-12-18. Give each layer its own Cargo package with an enforced dependency direction: domain, platform services, storage, sources, media, AI adapters, Qt-free workflows and the desktop. Rename the packages to match. Describe, Analyze, Import and Remove workflows build and test without Qt. |

The [architecture plan](milestone-37-refactoring-architecture.md) identifies concrete extraction candidates, proposed test commands, dependencies between tasks, and acceptance evidence. Implement the refactor in reviewable slices, beginning with test selectors and deterministic fixtures for each affected area. Avoid adding later milestone features during the extraction.

## Completion checklist

- [x] Record the starting revision, effective dependency/module map, reachable workflows, storage contracts, existing test coverage and baseline measurements. Identify the compatibility code to retire and how current owner data will open afterward.
- [x] Verify that domain and application policy compile and run tests without Qt, Neo4j, or provider services. Dependency direction and module ownership agree with the published architecture, and a lightweight check catches unwanted dependencies between layers.
- [x] Verify each queued job kind and the independent foreground session through their normal entry points, covering queue order, stop, resume, cancel, restart, call accounting, and stale or replayed messages where applicable. Job dispatch and lifecycle are reusable for a subsequent kind.
- [x] Verify Describe and Analyze using deterministic providers, including frozen profiles, media acquisition, capture-place continuation, bounded repair, evidence validation and atomic publication. Exercise the planned addition of video Describe against the resulting interfaces.
- [x] Verify the library writer, scoped reads, schema, merge and suppression behavior, shared identity, receipts, asset cleanup and failure recovery for affected operations. Record the retained or retired storage and upgrade paths.
- [x] Verify desktop composition with focused Qt Quick tests and the applicable short native GUI checks. Keep cross-destination selection, progress, confirmations and focus restoration working.
- [x] Inventory and map existing assertions to the modular suites. Each selected scenario runs independently with the documented prerequisites, and aggregate runs discover the moved cases. Record reasons for any removed obsolete or duplicate assertions.
- [x] Demonstrate quick, targeted and explicit exclusion runs without external services. Confirm that an included suite really ran, missing dependencies and zero matches are reported, failed tests return a failure status, and all omitted suites and reasons are visible in the run report.
- [x] Demonstrate that successful agent runs return compact output, that full diagnostic logs are retrievable, and that a failure identifies its test and preserves reproduction details. Deterministic suites make no live model calls. Record before-and-after wall time, executed tests, skips, output size and available token/call counts for equivalent checks.
- [x] Reconcile the active documentation and upcoming milestone handoffs against the delivered code. Verify links, example commands, suite names, versions, feature status and terminology. Update [AGENTS.md](../../AGENTS.md) and the [contribution guide](../contribution-guide.md) with the delivered validation workflow and selection rules.
- [x] Separate the layers into renamed Cargo packages whose dependency direction is checked against Cargo metadata. Workflows, storage, sources and AI adapters build and test without Qt. Native media and the desktop are the only Qt users.
- [x] Run applicable [required validation](../contribution-guide.md#required-validation) using the delivered suite workflow. Record results, scoped skips and blocked checks, then update this plan, the phase status, and the changelog.

## Completion evidence

Recorded on 2026-12-18 on one Mac against fresh disposable Neo4j Community 2026.11.0 instances. Run reports are under `target/test-runs/`.

### Baseline and storage

- The starting revision is `d5fc2b7`. The P1-M37 changes were developed on top of it. The [implemented module ownership](../software-architecture.md#implemented-module-ownership) records the resulting module map.
- The library schema remains version 11. The preferences SQLite migrations, the alt-ai v5.4.0 pin and the Neo4j job, task and receipt properties are unchanged. Existing libraries and preference files open without an upgrade, and no owner data is affected.
- No compatibility path was retired:
  - Upgrades from schema 1 through 10 remain supported, and `db-upgrade` verifies the `10-populated` path through an offline backup.
  - Reading legacy separate title and description tasks remains covered by the Describe queue tests.
  - The queued Update dispatcher in `library_update.rs` was already test-only (`#[cfg(test)]`). It stays as a fixture driver, and production dispatch sends Update to its foreground session.

### Module boundaries

- `make check-boundaries` passes with no issues. It checks two things:
  - The core crate has no Qt, CXX-Qt, alt-ai, SQLite or Neo4j dependency.
  - The workflow, runner and library modules do not reference the CXX-Qt bridge or Qt controllers.
- `make test-quick` runs the 91 core tests without Qt, Neo4j or providers. They cover queue transitions, the task executor, AI backend, preference and profile policy, and evidence validation.

### Jobs, AI and library behavior

All runs used the normal queue, foreground-session and library entry points.

- The disposable Neo4j suites passed in `make test-full`: `db-init`, `db-upgrade`, `db-import`, `db-jobs`, `db-describe`, `db-analysis`, `db-places`, `db-browse`, `db-update`, `db-restart`, `db-removal` and `db-history`. Together they cover:
  - Import, Analyze and Remove jobs, with queue order, stop, resume, cancel and restart.
  - The foreground Update library session, including service restart.
  - Call accounting, frozen profiles, bounded Analyze repair and atomic publication.
  - Capture-place continuation, removal suppression, asset cleanup and history.
- The independent receipt-replay, duplicate-report and thumbnail-repair scenarios passed separately (`db-receipts`, `db-import-repair`).
- The live suites `live-omlx` and `live-geoapify` passed.
- [Extension walkthroughs](milestone-37-refactoring-architecture.md#extension-walkthroughs) check P1-M16 video Describe and the P1-M25 and P1-M26 job kinds against the delivered contracts. The core's scripted `JobRunner` exercises the shared queue lifecycle without any feature runner.

### Desktop

- The Qt Quick suites passed: `qml-browse` 16, `qml-import` 36, `qml-analysis` 8, `qml-update` 4, `qml-settings` 14, `qml-shell` 35, and `browser` 21 with the loopback server. One Import accessibility test remains deferred to P1-M64.
- `qmllint -I target/cxxqt/qml_modules qml/*.qml` reported no warnings.
- A short native Peekaboo run on a fresh, empty disposable library checked the composed shell:
  - First-run initialization worked.
  - **Browse**, **Import Photos**, **Update library** and **New analysis** each rendered their extracted pane components.
  - The Takeout export panel opened as a sheet and cancelled without changing the draft.
- The native run covered rendering and the picker cancel only. Progress, confirmations, cross-destination selection and focus restoration rest on the Qt Quick tests, partly because Peekaboo's accessibility tree does not report keyboard focus.

### Test inventory

- The split moved the large fixture files into per-behavior modules without losing cases. The Rust test inventory went from 217 to 220 `#[test]` function names (a source count that leaves out tests generated by macros):
  - `asks_for_and_accepts_up_to_24_claims` became two single-behavior tests.
  - `disposable_neo4j_publishes_photo_pairs` and `disposable_neo4j_accounts_for_ai_tasks` are new standalone seeds.
  - The assertion count is unchanged at 2,281 (`assert*!`, `compare` and `verify` calls across `src`, `crates` and `tests`), and 55 assertions moved from the desktop crate into the core. No assertion was removed.
- The Qt Quick test function names are unchanged. The Update setup cases moved from `tst_ImportJobs.qml` to `tst_UpdateSetup.qml`.

### Validation workflow

- An unknown suite exits with status 2 and points to `make test-list`.
- A deliberately broken evidence assertion produced a nonzero exit. The 1,023-byte output contained the failed test, the assertion values, the rerun command and the log path, and the assertion was then restored.
- `make test-quick EXCLUDE=evidence` ran 79 tests. Its report lists `evidence` as explicitly excluded and every other suite as outside the selection.
- `make test-changed BASE=HEAD` on the milestone's working tree selected 29 suites. Shared paths such as `Makefile` and `build.rs` expanded the selection to every deterministic suite. Owned paths added their own suites, for example `src/preferences.rs` added `preferences` and `src/takeout_import/source/archives.rs` added `source`. The report records the path list behind each suite. Run with `EXCLUDE=integration,desktop,db-receipts,db-import-repair`, it ran only `core` and `rust-desktop` and listed every exclusion.
- With `AGR_TEST_NEO4J_HOME=/nonexistent`, `make test-focused SUITES=db-init` reported `blocked` with the reason "Neo4j Community installation and CLI required" and its log path, and exited nonzero.
- `scripts/test_suites_test.py` checks the following:
  - A selection that runs no tests fails.
  - Failure statuses propagate.
  - Changed shared paths expand the selection.
  - Exclusions reach the native runner.
- Deterministic suites report zero live provider calls and tokens.

### Before and after measurements

Each figure is the median of three warm runs. Before is the baseline worktree at `d5fc2b7` with the equivalent direct Cargo command.

These figures were measured before task 11. Since the crate split, `make test-quick` runs every Qt-free package, 160 tests, and also compiles alt-ai and tokio.

| Check | Before: time, tests, output | After: time, tests, output |
| --- | --- | --- |
| Core (`make test-quick`) | 0.64 s, 79, 307 B / 10 lines | 0.84 s, 91, 140 B / 3 lines |
| Queue (`SUITES=queue`) | 0.16 s, 26, 142 B / 5 lines | 0.22 s, 26, 144 B / 3 lines |
| Analyze evidence (`SUITES=evidence`) | 0.20 s, 12, 258 B / 9 lines | 0.11 s, 12, 150 B / 3 lines |
| Ordinary Rust (`SUITES=core,rust-desktop`) | 12.09 s, 190, 838 B / 22 lines | 12.73 s, 191, 220 B / 4 lines |

- Successful output shrank by 42–74% wherever the old output was not already compact.
- The queue check was already focused. Its runner summary adds the report path and stays about the same size.
- Wall time is unchanged within noise. The 12 evidence tests moved into the Qt-free core, so the quick suite now includes them.
- Skips: before, 28 ignored database tests were selectable only by hand. After, `rust-desktop` reports 49 ignored, counting the focused seeds, and each is selectable through a catalog suite. `qml-import` reports its one P1-M64 skip.
- Not baselined: the database scenarios, the full aggregate and service setup time. Before this milestone, each database scenario needed a manually provisioned Neo4j instance, so there is no comparable command to time. Afterwards, one command provisions an instance and runs a scenario, for example `make test-focused SUITES=db-describe` (86 s including setup, about 200 bytes of output on success). `make test-full` ran 21 suites in 884 s.

### Crate split (task 11)

The [architecture](milestone-37-refactoring-architecture.md#crate-layout-task-11) describes the layout and the changes to dependency direction. Validation ran on the split tree:

- Packages: `agr-domain`, `agr-platform`, `agr-places`, `agr-takeout`, `agr-ai`, `agr-media`, `agr-library`, `agr-workflows`, and the root `agr-desktop`, which still builds the `agentic-graph-rag` binary. No data path derives from a package name, so existing settings, libraries and logs are unaffected.
- `make check-boundaries` checks 9 packages against the layer table with no issues. Its unit test injects an upward dev edge, a Qt build edge in storage, SQLite in the domain and an unlisted package, and each is reported.
- `cargo tree -e normal,build,dev` for every Qt-free package contains no `cxx-qt`, `qt-build-utils`, `agr-media` or desktop crate.
- Each package passes Clippy with `-D warnings` when built alone with `--all-targets`, with and without its `test-support` feature. The first full run caught a workflow test hook that only compiled in the workspace build; it was fixed before the recorded runs.
- Test inventory from `cargo test -- --list`, which also counts tests generated by macros: 243 Rust tests with no duplicate names. `agr-domain` 97, `agr-platform` 6, `agr-places` 12, `agr-takeout` 13, `agr-ai` 17, `agr-media` 10, `agr-library` 13, `agr-workflows` 34 and `agr-desktop` 41. Before the split, the same listing gave 240. The additions are two Describe preparation tests and the recorded-media check.
- Internals that only the desktop's integration tests use are reachable through `agr_library::testing`, which only the `test-support` feature compiles. `cargo tree -e normal,build` shows that the production binary enables no `test-support` feature.
- Assertions are unchanged from `d5fc2b7`: 1,684 `assert_eq!`, 21 `assert_ne!` and 576 `assert!` in Rust (2,281), and 599 QML `compare` and `verify` calls.
- `make check` passed: 327 tests passed and 50 ignored across `core`, `rust-desktop`, the QML suites and `browser`, with 87 documents and 1,483 local links.
- `make test-focused SUITES=integration,db-receipts,db-import-repair` passed 14 suites and 28 scenarios in 1,005 s.
- `make test-focused SUITES=live-omlx` passed 2 scenarios against the local oMLX server.
- Every focused unit suite selects tests after the move: `queue` 26, `evidence` 13, `ai-policy` 12, `preferences` 7, `ai-adapter` 16, `source` 13, `media` 9, `geo` 11 plus 1 live skip, and `viewer` 25. All passed.
- After the review fixes, `db-removal`, `db-update`, `db-restart` and `db-receipts` passed again (8 scenarios).
- `make test-focused SUITES=live-geoapify` passed. The test now reads the credential file from the workspace root; run from its package directory, it would otherwise have looked in the wrong place.
- The workflow integration tests moved from the desktop crate to `agr-workflows` at the owner's request, so Import, Describe, Analyze, Remove and queue scenarios build and run without Qt. They decode media through `agr_domain::media::testing::RecordedMedia`, which replays native output stored under `tests/fixtures/recorded`. `recorded_media_matches_native` in `agr-media` compares replay and native results for every fixture, extended copies of each, and all seven format sets on both backend classes. While the move was being built, this check caught two replay gaps that the native adapter covers: it tries the source's own format first, and it encodes afresh when the connector rejects an unchanged original. The library tests for the Update session and removal paging stay in the desktop crate because they use its job worker and browse modules.
- Live checks after the move: `live-omlx` and `live-geoapify` passed, and `scale` passed. `live-ollama` fails `disposable_neo4j_describes_original_takeout_with_ollama`: 1 of 3 photos is described. The same failure reproduces at `0078c63` with the native decoder, so it predates the move and remains open.
- Database suites now run four at a time (`JOBS`, default 4), each scenario still on a fresh private Neo4j server. Teardown kills the private process instead of waiting for a checkpoint, and a failed start is retried on fresh ports. The 14 database suites (29 scenarios) passed in 231 s, against 1,005 s one at a time. `db-upgrade` runs alone, because it restarts its server mid-scenario. `JOBS=1` still runs them in sequence. [Design](../superpowers/specs/2026-12-18-parallel-database-suites-design.md)
- The desktop opened its main window on a fresh disposable library, with an empty log, and shut down cleanly. Screenshots were not possible because the macOS session was locked.
- The linker now warns about a duplicate `-rpath` for Homebrew's library directory, because the media adapter and the desktop both link Qt. The warning is harmless.

### Aggregate validation

- `make check` passed (formatting, Clippy, 87 documents with 1,459 local links, module boundaries, and `test-automated`).
- `make test-full` passed 21 suites in 884 s.
- `make check-docs` reports no broken links or anchors.
- Not run:
  - `live-ollama`, because this project's live provider checks use oMLX. It holds the only live Analyze test, and the Analyze request path moved into `ai_execution.rs`. Live Analyze therefore remains outstanding coverage. Deterministic `db-analysis` and live oMLX Describe exercise the shared request path.
  - `scale`, because no viewer-chain or step-commit code changed its performance contract.
  - The P1-M64 accessibility and long-running acceptance checks, which remain deferred.
