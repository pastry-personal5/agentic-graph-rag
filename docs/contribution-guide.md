# Contribution guide

Status: Active

Set up the development environment, validate changes, and contribute code and documentation to Agentic Graph RAG.

## Setup and development

The root run and build targets use the [two-crate Cargo workspace](phase-1/milestone-03-scaffolding-architecture.md#build-and-startup).

- A Rust toolchain with Cargo, rustfmt, and Clippy.
- GNU Make for the development targets.
- Qt development libraries and tools, including Qt WebEngine, `qmltestrunner` and `qmllint`, plus a C++ compiler compatible with Qt and CXX-Qt.
- The installed Peekaboo CLI or connected Peekaboo tools for [live macOS GUI verification](#gui-verification-with-peekaboo).
- The macOS app opens a separately installed local Neo4j service. See [library setup](user-guide.md#open-your-library). Run `cargo run --quiet -- --search-preview` to use the synthetic search preview without Neo4j.

```sh
make                    # show available targets
make dev-build          # build in debug mode
make rel-build          # build in release mode
make run                # alias for dev-run-mac
make dev-run-mac        # build and run the macOS app in debug mode
make run-trace          # alias for dev-run-trace-mac
make dev-run-trace-mac  # build and run the macOS app with TRACE diagnostics
make rel-run-mac        # build and run the macOS app in release mode
make clean              # remove Cargo build artifacts
```

See the [user guide](user-guide.md#diagnostics) for log paths and retention.

Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` to `trace`, `debug`, `info`, `warn`, or `error` to set the minimum application log level. The debug run target defaults to `debug`, and the release run target defaults to `info`. The TRACE run target sets the level to `trace`.

```sh
AGENTIC_GRAPH_RAG_LOG_LEVEL=warn make dev-run-mac
```

## Required validation

When validation applies under the [definition of done](development-process.md#definition-of-done), run affected tests while iterating and run `make check` from the repository root before opening a pull request. Use quiet output where available. The target runs these Cargo commands.

```sh
cargo fmt --all -- --check
cargo clippy --quiet --all-targets -- -D warnings
cargo test --quiet
```

### Test scope by milestone

The [owner approved](product-behavior.md#owner-approved-constraints) these rules on 2026-12-13.

- **Accessibility tests are exempt until P1-M64.** This covers automated and live checks of accessible names, roles and values, contrast, larger text, and the macOS appearance, Increase Contrast, Reduce Transparency and Reduce Motion settings. Keep implementing the [accessibility requirements](ux-gui.md#keyboard-and-accessibility).
- **Keyboard navigation tests are exempt until P1-M64.** Don't add automated tests or run live checks of moving between or operating controls with the keyboard. Keep implementing the [keyboard requirements](ux-gui.md#keyboard-and-accessibility). Existing tests that press keys while checking other behavior stay in the suite. Where focus goes after an action is ordinary behavior, so keep testing it.
- **Long-running live tests are exempt until P1-M64.** This covers checks that need a prolonged run of the live app, a live service or a full-size library. Keep running short live checks of the changed behavior. Record a deferred check in the milestone evidence.
- **Skip Neo4j tests that are unrelated to the milestone.** Run a disposable Neo4j test only when the milestone changes what it covers, as listed under [test data](#test-data). Record a skipped test as not applicable in the milestone evidence.
- **Defer tests explicitly.** Keep a deferred test in the suite with `skip("Deferred to P1-M64")` in Qt Quick or a matching `#[ignore]` reason in Rust, and list it under [P1-M64](phase-1/phase-1.md#p1-m64--version-100-acceptance).
- **Keep one test per behavior.** Remove a test when another test already checks the same behavior.

### Qt Quick validation

Run the existing tests directly. Build the desktop app before linting QML so CXX-Qt generates its type information.

```sh
qmltestrunner -input tests
make dev-build
qmllint -I target/cxxqt/qml_modules qml/*.qml
```

The Google Photos browser tests need local pages, and skip without them. Run the suite through the server with `python3 tests/viewer_server.py qmltestrunner -input tests`. The server runs the command, stops when it ends and exits with its status. Agents must use this form, never a server started with `&` or as a background task, because a server left running keeps the shell output open and the run never looks finished. You can also run `python3 tests/viewer_server.py` alone in another terminal before `qmltestrunner`. It uses Python 3 and `openssl`, listens on loopback ports 18731 to 18733, and removes its temporary browser profile when stopped with Control-C. After changing the browser, its page rules or `src/viewer-probe.js`, run the suite with the server so that no browser test is skipped.

On a managed shell without access to the macOS display, run the automated suite with `QT_QPA_PLATFORM=offscreen python3 tests/viewer_server.py qmltestrunner -input tests`. Use the live app for native window and menu checks. See [skill usage](../AGENTS.md#required-skill-usage) for test authoring and runner troubleshooting.

## Test data

Use synthetic photo metadata and keep personal photos and credentials out of the repository.

For local library integration, provision a fresh disposable Neo4j Community 2026.11.0 instance. Give it a private temporary root under `/private/tmp/agentic-*`, loopback ports distinct from the real service, and isolated configuration, data, logs, and run paths. Put the app’s fixture settings in a private subdirectory and set `AGR_FIXTURE_SETTINGS` to that directory. Add a `global_config.yaml` with mode `0600` there. It holds the fixture’s ports and paths, and a synthetic password beginning with `Synthetic-`. Set `home` to the resolved installation path, which for Homebrew is the versioned `Cellar/neo4j/<version>/libexec` rather than the `opt` link, and start the instance from that installation. The app resolves `home` and checks it against the server's `--home-dir`, so a mismatch fails every request with `Peer`. The fixture test writes synthetic data and changes the fixture library identity. Use a fresh instance for each run.

Run only the tests [related to the milestone](#test-scope-by-milestone).

| Test | Run when the milestone changes |
| --- | --- |
| `disposable_neo4j_recovers_planned_initialization` | Connection, credentials, Neo4j transport, the schema or library initialization |
| `disposable_neo4j_imports_and_recovers` | Takeout import, import storage, thumbnails or the schema |
| `disposable_neo4j_runs_the_job_queue` | The job queue, job storage, AI tasks and call accounting, the import runner or the schema |
| `disposable_neo4j_deletes_import_history_entries` | Import History deletion and recent-account history ordering, deduplication and recovery |
| `disposable_neo4j_reimports_removed_photos` | Job-scoped Takeout reimport, removal ordering, and restart or retry behavior |
| `disposable_neo4j_resumes_capture_place` and `disposable_neo4j_resumes_update_capture_place` | Capture place lookup, source checkpoints and stop/resume with scripted Geoapify responses. |
| `disposable_neo4j_skips_import_capture_places` | Takeout imports with capture-place lookup off and continuation after a blocked lookup |
| `disposable_neo4j_describes_original_sources` | Original-photo description in Import and Update library, or generated text storage |
| `disposable_neo4j_checks_ollama_photo_input` | Live backend-qualified HEIC conversion and saved text through the local Ollama backend |
| `disposable_neo4j_describes_original_takeout_with_ollama` | Live label recognition through the local Ollama backend, using readable and blurred labels |
| `disposable_neo4j_checks_omlx_webp_input` | Live HEIC-to-WebP requests and saved text through the local oMLX backend |
| `disposable_neo4j_describes_original_takeout_with_omlx` | Live label recognition through the local oMLX backend, using readable and blurred labels |
| `disposable_neo4j_analyzes_photos` | Analyze eligibility, durable work, call accounting, and claim publication or invalidation |
| `disposable_neo4j_links_corroborated_people` | Analyze person identity claims and their shared evidence |
| `disposable_neo4j_repairs_mismatched_claims` | Analyze claim validation, repair feedback, or the attempt bound |
| `disposable_neo4j_analyzes_with_ollama` | Live extraction through Ollama from seeded text and a synthetic HEIC import |
| `disposable_neo4j_upgrades_a_previous_library` | The schema, library upgrade or backup checks |
| `disposable_neo4j_browses_capture_time` | Capture order, account filters, the capture date tree, read isolation, or the Browse indexes |
| `disposable_neo4j_updates_the_library` | Viewer matching, Next links, step receipts, or update suppression |
| `disposable_neo4j_recovers_foreground_update_after_restart` | Foreground update recovery across a Neo4j service restart |
| `disposable_neo4j_removes_shared_items` | Removal, Allow reimport, thumbnail cleanup, or tasks of removed items |
| `disposable_neo4j_runs_bulk_removal` | Remove jobs, their frozen items, stop and resume, or Google Photos order selection |
| `disposable_neo4j_imports_a_private_export` | Nothing before P1-M64, where it is an acceptance check |

Run `cargo test --quiet disposable_neo4j_recovers_planned_initialization -- --ignored`. Set `AGR_FIXTURE_INTERRUPT` to `before_schema`, `partial_schema`, or `lost_commit` to exercise recovery at that point. For the running app, `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` selects the private settings directory. The app then reads `global_config.yaml` from that directory and ignores the one in `config/`.

Import tests use the same variable and require the settings directory to be named `app`. Each run needs a fresh instance.

- Run `cargo test --quiet disposable_neo4j_imports_and_recovers -- --ignored` for formats, identity, interruptions, recovery and repair. For a focused change, run one scenario instead with `cargo test --quiet <name> -- --ignored --exact`, each on its own fresh instance. The scenarios are `takeout_import::fixture_tests::disposable_neo4j_import_` followed by `formats_and_accounts`, `browses_committed_batches`, `identity`, `suppresses_removed_aliases`, `issues_and_outcomes`, `sessions`, `resources` or `interruptions`. Each ends with the same integrity checks as the full run. The interruptions scenario first runs the formats scenario, whose photo it reuses. Duplicates and thumbnail repair build on earlier imports and run only in the full test.
- Run `cargo test --quiet disposable_neo4j_runs_the_job_queue -- --ignored` for queue order, stop, cancel, reopening, commit races and a second queue owner.
- On fresh instances, run `cargo test --quiet disposable_neo4j_describes_original_sources -- --ignored` for deterministic original-photo inputs in Import and both update runners. Use `cargo test --quiet disposable_neo4j_checks_ollama_photo_input -- --ignored` for live import with the selected qualified format and `cargo test --quiet disposable_neo4j_describes_original_takeout_with_ollama -- --ignored` for label recognition. The live tests require a loopback **Ollama native chat - Local** server and model qualified for PNG by the pinned connector. The default endpoint is `http://127.0.0.1:8186` and an isolated server can set `AGR_FIXTURE_OLLAMA_ENDPOINT`. Set `AGR_FIXTURE_UNQUALIFIED_OLLAMA_ENDPOINT` to a loopback fixture serving a digest without photo input qualification to check that the import waits with zero provider attempts and resumes with the qualified endpoint. [Ollama validation](phase-1/milestone-15-analyze-architecture.md#ollama-validation)
- For M14 live Describe acceptance, run `cargo test --quiet disposable_neo4j_checks_omlx_webp_input -- --ignored` and `cargo test --quiet disposable_neo4j_describes_original_takeout_with_omlx -- --ignored` on separate fresh instances. The **oMLX Chat Completions - Local** defaults are `http://127.0.0.1:8196` and `Qwen4-35B-A3B-oQ6e-mtp`. Use `AGR_FIXTURE_OMLX_ENDPOINT` or `AGR_FIXTURE_OMLX_MODEL` for a different qualified setup. If the server requires authentication, use `OMLX_API_KEY` or `config.ai_backend.omlx.api_key` in the disposable app’s `global_config.yaml`.
- Run `cargo test --quiet disposable_neo4j_analyzes_photos -- --ignored` for controlled extraction and recovery. Use separate fresh instances for `cargo test --quiet disposable_neo4j_repairs_mismatched_claims -- --ignored` and `cargo test --quiet disposable_neo4j_links_corroborated_people -- --ignored`. Run `cargo test --quiet disposable_neo4j_analyzes_with_ollama -- --ignored` on a fresh instance for the live path. The live test uses `AGR_FIXTURE_OLLAMA_ENDPOINT` or the default loopback endpoint above. [Analyze validation](phase-1/milestone-15-analyze-architecture.md#ollama-validation)
- Run `cargo test --quiet disposable_neo4j_upgrades_a_previous_library -- --ignored` twice on one instance. Set `AGR_FIXTURE_FROM` to `1`, `2`, `2-populated`, `2-pending-v3`, `3-populated`, `4-duplicates`, `5-populated`, `6-populated`, `7-populated`, `8-populated`, `9-populated`, or `10-populated` for both runs. The first run creates a library with that schema version. Stop the service, create a dump with `neo4j-admin database dump`, restart the service, and set `AGR_FIXTURE_BACKUP` to the dump for the second run. The `2-pending-v3` case records a partially applied v3 attempt after the dump exists.
- Run `cargo test --quiet disposable_neo4j_browses_capture_time -- --ignored --nocapture` to verify timeline order, read isolation and the actual query plans. It prints index names and row counts from the synthetic dataset.
- Run `cargo test --quiet disposable_neo4j_updates_the_library -- --ignored` for update matching, receipts and viewer order. The focused scenarios are `local_library::updates::fixture::disposable_neo4j_update_` followed by `browses_viewer_order`, `places_viewer_metadata`, `preserves_interrupted_order`, `reconciles_qualified_ids` or `recovers_when_worker_closes`, run the same way. Viewer reuse during import, legacy queue dispatch and the stored-photo port build on earlier steps and run only in the full test. Run `cargo test --quiet disposable_neo4j_measures_update_steps -- --ignored --nocapture` on a separate fresh instance to measure real step commits and Stop on a 100,000-item synthetic chain.
- Run `cargo test --quiet disposable_neo4j_recovers_foreground_update_after_restart -- --ignored` on its own fresh instance started with `neo4j start`. The test uses `neo4j` from `PATH` and stops and restarts the service using the fixture's private `conf` directory and `run/neo4j.pid`. Stop that instance after the test.
- In P1-M64, run `cargo test --release --quiet disposable_neo4j_imports_a_private_export -- --ignored --nocapture` with `AGR_FIXTURE_EXPORT` set to an export. It prints counts only. Delete the instance afterward because it holds private metadata and thumbnails.

The media files in `tests/fixtures` are synthetic. Image I/O and AVFoundation produced the photo and video fixtures, ImageMagick produced the readable and blurred labels, and the WebP fixture is a one-pixel sample.

## GUI verification with Peekaboo

After changing QML layouts, bindings, or UI state, run the automated tests and use Peekaboo to verify the affected behavior in the macOS app. Use it for rendered appearance and interactions that depend on native windows or menus. [Peekaboo skill](../.agents/skills/peekaboo/SKILL.md) · [GUI acceptance checks](ux-gui.md#gui-acceptance-checks)

If the CLI reports a capture or input permission problem, compare its hosts with `peekaboo bridge status --verbose --json` and `peekaboo permissions status --all-sources --json`. Check permissions on the host that runs the operation.

1. **Launch and target the app.** Run `cargo run &` or launch the rebuilt `.app` with synthetic data. Identify the app's PID and poll `peekaboo window list --pid "$APP_PID" --json` until the intended window appears. Resolve the ID of each new window or dialog before interacting.
2. **Inspect before acting.** Set `CAPTURE_DIR=$(mktemp -d)` and run `peekaboo see --window-id "$WINDOW_ID" --fresh --path "$CAPTURE_DIR/window.png" --json`. Inspect the screenshot and use the accessibility tree to find controls. In P1-M64, also check that interactive controls expose a meaningful `Accessible.name` and the correct `Accessible.role`. Set them explicitly where Qt defaults fall short.
3. **Exercise the change.** Prefer background input using element IDs and a fresh snapshot, such as `peekaboo click --on "$ELEMENT_ID" --snapshot "$SNAPSHOT_ID"`. Confirm field focus with a fresh snapshot before typing. For custom canvas or shader content without an accessible target, use window-relative coordinates from a fresh screenshot of that exact window. Use foreground input only when authorized and needed.
4. **Verify the result.** Capture again after each action and compare the layout, focus, and state with the expected result. A dispatched action may have changed the UI even if Peekaboo could not confirm it. Observe the window before retrying, and record any checks that remain unverified.
5. **Clean up.** Even if verification fails, quit only the app instance you launched. Never use a name-wide `pkill`.

## Documentation

- Follow the [project language convention](product-behavior.md#owner-approved-constraints).
- Use lowercase kebab-case filenames. Start each doc with a title, a `Status:` line, and a one- to three-sentence summary.
- Add docs to the [documentation index](README.md) and link to existing guidance.
- Keep implementation, tests, and affected docs in the same change.
- Keep the root README focused on the project overview and status. Update it when those change. Put instructions for using the app in the [user guide](user-guide.md) and update this guide when contributor setup or tooling changes.
- Keep coding-agent instructions in [AGENTS.md](../AGENTS.md), milestone planning rules in the [development process](development-process.md), and product decisions in [product behavior](product-behavior.md).

## Document lifecycle

- Outside phase and milestone plans, docs use `Draft`, `Proposal`, `Active`, `Superseded by <link>`, or `Archived`. Proposals are not decisions.
- Update the status of completed or superseded docs, move them with `git mv` to `docs/archive/`, and fix incoming links. Move completed phase directories to `docs/archive/phases/`. Archived docs are inactive.
- Link to owner decisions from related plans, specifications, and the phase changelog.

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org):
`<type>[(scope)]: <imperative summary>`. Keep the lowercase title at most 50
characters with no period. Use a short body only to explain why.

Keep each commit focused. Example:

    feat(parser): add support for nested lists

    Nested list items were flattened into a single level. Keep the nesting
    so the parsed document matches the source.

## Pull requests

See [deferred owner decisions](product-behavior.md#deferred-owner-decisions).
