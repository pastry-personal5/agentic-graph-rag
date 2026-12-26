# Contribution guide

Status: Active

Set up the development environment, validate changes, and contribute code and documentation to Agentic Graph RAG.

## Setup and development

The root run and build targets use the project's [Cargo workspace](software-architecture.md#runtime-boundaries).

- A Rust toolchain with Cargo, rustfmt, and Clippy.
- GNU Make and Python 3 for the development and test-suite targets.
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

Use the suite runner from the repository root. `make test-list` prints the canonical IDs, native selectors, and prerequisites from [the suite catalog](../scripts/test_suites.py). Agents can choose a small set while iterating and do the applicable milestone validation before marking work done.

| Command | Use |
| --- | --- |
| `make test-quick` | All tests of the Qt-free packages (`agr-domain`, `agr-platform`, `agr-places`, `agr-takeout`, `agr-ai`, `agr-library` and `agr-workflows`), including deterministic evidence checks. No services. |
| `make test-focused SUITES=queue,evidence` | Include only named suites or groups. |
| `make test-focused SUITES=desktop EXCLUDE=browser` | Run the non-browser Qt Quick suites independently. |
| `make test-quick EXCLUDE=evidence` | Omit the evidence tests from the core aggregate explicitly. |
| `make test-changed BASE=HEAD` | Choose suites from staged, unstaged and new files. The report includes path-to-suite reasons. Shared or unknown paths expand coverage. |
| `make test-automated` | All ordinary Rust tests and Qt Quick suites, including the loopback browser. |
| `make test-focused SUITES=native` | Drive the real app with Peekaboo. Needs an unlocked macOS session. [Scripted native suites](#scripted-native-suites) |
| `make test-full` | Ordinary automated suites and the deterministic disposable Neo4j integration scenarios. |
| `make check` | Rust formatting, Clippy, documentation links, module boundaries and `test-automated`. |
| `make check-docs` / `make check-boundaries` | Independent documentation validation, or the crate layer check against Cargo metadata. |

Database suites run `JOBS` at a time (default 4), each scenario on its own fresh Neo4j server. Set `JOBS=1` to run them one after another, for example while debugging. `db-upgrade` runs alone because it restarts its server mid-scenario. Live provider suites and `scale` always run alone, after the rest.

`EXCLUDE` accepts comma-separated suite IDs or groups. Use only the selection needed for the change, then run the remaining applicable checks before completion. An explicit exclusion from a Rust aggregate also excludes that suite's test prefix. Focused disposable scenarios may exercise behavior also covered by an umbrella fixture. Excluding the focused selector leaves the umbrella's own behavior intact.

Each run prints an aggregate or one concise result per suite with passed, failed and skipped counts. The private `target/test-runs/run-*/report.json` records selectors, omissions, execution time, output byte counts, and paths to full logs. Failures print the relevant native invocation and an excerpt. Use `VERBOSE=--verbose` to display all captured output, or inspect only the failed suite's log. The exit status is nonzero on failure, a missing prerequisite, or a selection that runs no tests. A successful partial run covers its selected suites only. Deterministic suites use scripted responses and synthetic data and need no live model inference or provider tokens.

Before opening a pull request, run `make check` and all [applicable integration and live checks](#test-scope-by-milestone). Build before QML lint and perform [native GUI verification](#gui-verification-with-peekaboo) for affected GUI changes. Record the suite report, applicable checks, and any omitted, deferred, or blocked coverage in the milestone evidence.

Individual Rust or Qt Quick tests remain runnable directly through Cargo and `qmltestrunner`. `make test` runs the ordinary Rust aggregate using Cargo. To select a single named Rust test, use `cargo test --quiet -p <package> <test-name>`, where the package is the one that owns the test, such as `agr-domain` or `agr-desktop`. The runner finds the packages and whether they link Qt from Cargo metadata. Add `-- --exact` when using a full native selector. The suite runner handles ignored integration tests with isolated services.

### Test scope by milestone

The [owner approved](product-behavior.md#owner-approved-constraints) milestone test exemptions on 2026-12-13 and quick, selective agent testing in P1-M37 on 2026-12-18.

- **Accessibility tests are exempt until P2-M28.** This covers automated and live checks of accessible names, roles and values, contrast, larger text, and the macOS appearance, Increase Contrast, Reduce Transparency and Reduce Motion settings. Keep implementing the [accessibility requirements](ux-gui.md#keyboard-and-accessibility).
- **Keyboard navigation tests are exempt until P2-M28.** Don't add automated tests or run live checks of moving between or operating controls with the keyboard. Keep implementing the [keyboard requirements](ux-gui.md#keyboard-and-accessibility). Existing tests that press keys while checking other behavior stay in the suite. Where focus goes after an action is ordinary behavior, so keep testing it.
- **Long-running live tests are exempt until P2-M28.** This covers checks that need a prolonged run of the live app, a live service or a full-size library. Keep running short live checks of the changed behavior. Record a deferred check in the milestone evidence.
- **Live Ollama tests are exempt throughout Phases 1 and 2.** The owner decided this on 2026-12-21, including P2-M28. Omit `live-ollama` from required completion validation. It remains available for explicitly requested diagnostics. Keep deterministic tests of shared AI behavior and the other applicable live provider suites.
- **Skip Neo4j tests that are unrelated to the milestone.** Run a disposable Neo4j test only when the milestone changes what it covers, as listed under [test data](#test-data). Record a skipped test as not applicable in the milestone evidence.
- **Defer tests explicitly.** Keep a deferred test in the suite with `skip("Deferred to P2-M28")` in Qt Quick or a matching `#[ignore]` reason in Rust, and list it in the [P2-M28 checklist](phase-2/milestone-28-version-200-acceptance-overview.md#completion-checklist).
- **Keep one test per behavior.** Remove a test when another test already checks the same behavior.

### Qt Quick validation

Run `make test-focused SUITES=desktop` for every Qt Quick suite, or select feature suites with `make test-list`. For native selectors, run the existing tests directly. Build the desktop app before linting QML so CXX-Qt generates its type information.

```sh
qmltestrunner -input tests
make dev-build
qmllint -I target/cxxqt/qml_modules qml/*.qml
```

The Google Photos browser tests need local pages, and skip without them. Run the suite through the server with `python3 tests/viewer_server.py qmltestrunner -input tests`. The server runs the command, stops when it ends and exits with its status. Agents must use this form, never a server started with `&` or as a background task, because a server left running keeps the shell output open and the run never looks finished. You can also run `python3 tests/viewer_server.py` alone in another terminal before `qmltestrunner`. It uses Python 3 and `openssl`, listens on loopback ports 18731 to 18733, and removes its temporary browser profile when stopped with Control-C. After changing the browser, its page rules or `src/viewer-probe.js`, run the suite with the server so that no browser test is skipped.

On a managed shell without access to the macOS display, run the automated suite with `QT_QPA_PLATFORM=offscreen python3 tests/viewer_server.py qmltestrunner -input tests`. Use the live app for native window and menu checks. See [skill usage](../AGENTS.md#required-skill-usage) for test authoring and runner troubleshooting.

## Test data

Use synthetic photo metadata and keep personal photos and credentials out of the repository.

The suite runner provisions a fresh disposable Neo4j Community 2026.11.0 instance for each selected database scenario. It allocates loopback HTTP and Bolt ports, generates a synthetic password and private configuration, waits for the Query API, then stops the service and removes the temporary root when the test ends. It uses the installed Homebrew layout by default. Set `AGR_TEST_NEO4J_HOME` to the resolved installation for another layout and keep the corresponding `neo4j` and `neo4j-admin` commands on `PATH`. The runner requires Python 3 and permission to open isolated loopback listeners. It never selects the owner's real service or library.

Run only the suites [related to the milestone](#test-scope-by-milestone). The executable [suite catalog](../scripts/test_suites.py) provides the exact case names. These are the suite owners for integration changes.

| Suite | Covered changes |
| --- | --- |
| `db-init`, `db-upgrade` | Connection, credentials, protocol, schema and initialization/upgrade recovery. |
| `db-import` | Takeout formats, identity, batch and receipt recovery, suppression, duplicates and repair. |
| `db-receipts`, `db-import-repair` | Focused import/update receipt replay, duplicates report and thumbnail repair with independent seeds. |
| `db-import-items`, `import-items-scale` | Stepping through an import's described items, and the explicit 100,000-item measurement of that read. |
| `db-follow-up` | The job that a finished import, update or analysis adds: its items, faults, limits and restart. |
| `db-jobs`, `db-history` | Queue ordering and recovery, task accounting, hidden history and recent-account behavior. |
| `db-describe` | Recoverable photo and video title/description publication, original inputs, frame manifests and metering. |
| `db-transfers`, `transfers-scale` | Match groups, decisions, undo and per-copy historical state, and the explicit 100,000-item synthetic match benchmark. |
| `db-corrections` | Owner edits, correction replay, Analyze publication races, and the canonical merge picker contract. |
| `db-analysis` | Frozen work, publication, invalidation, quote repair and corroborated people. |
| `db-review` | Review scope, image checks, publication, holds through reanalysis, merges and undo. |
| `db-web` | Web lookups in Analyze with scripted searches, reuse, fallback, restart in each step, and web sources in Browse. |
| `db-index`, `similarity-scale` | Recoverable local Index work, similarity retrieval, account scope, index recovery, and the 100,000-vector production reader benchmark. |
| `db-places` | Scripted Geoapify lookups, quota stop/resume and continuation without places. |
| `db-browse` | Capture order, account filters, date tree, snapshot isolation and query plans. |
| `db-graph`, `graph-scale` | Graph projection, filters, provenance, bounded paging, observed account order, and the explicit 100,000-item synthetic Traverse benchmark. |
| `db-themes`, `themes-scale` | Theme membership, corrections, Review fixes and paging, and the explicit 100,000-item theme benchmark. |
| `db-concepts` | Saved labels, concept placements and the Concepts job. |
| `db-search`, `search-scale` | Saved-text matching, ranked paging, and the explicit 100,000-item synthetic Search benchmark. |
| `db-ask` | Account-scoped matching and citations, scripted Ask investigation, revision refresh, answer reuse and question attempts. |
| `db-status`, `status-scale` | Status coverage counts, and the explicit synthetic measurement of those reads. |
| `db-update`, `db-restart` | Viewer reconciliation, timeline edges, foreground worker and service restart. |
| `db-removal` | Item and bulk removal, suppression, reimport, and private asset cleanup. |
| `live-omlx`, `live-ask`, `live-codex`, `live-geoapify` | Explicit live connector/provider qualification. |
| `live-concepts` | Places a public, hand-labeled set of English and Korean labels with oMLX and prints the match rate. `AGR_FIXTURE_LABELS` names another file, for which it prints totals only. |
| `live-wikipedia`, `live-tavily`, `live-web` | Searches with public and invented subjects only. `live-web` also needs oMLX, and uses Tavily only when `TAVILY_API_KEY` is set. Keep the results private, because Tavily's terms don't allow sharing them. |
| `live-ollama` | Optional diagnostics during Phases 1 and 2 under the owner-approved exemption. |
| `scale` | 100,000-item synthetic viewer chain measurement, run explicitly when applicable. |

For example, `make test-focused SUITES=db-describe,db-analysis` verifies both AI workflows with deterministic replies. `make test-focused SUITES=db-upgrade` verifies an `18-populated` library through an offline backup and upgrade to schema 19. Set `AGR_FIXTURE_FROM` to another supported fixture version (`1`, `2`, `2-populated`, `2-pending-v3`, `3-populated`, `4-duplicates`, `5-populated`, `6-populated`, `7-populated`, `8-populated`, `9-populated`, `10-populated`, `11-populated`, `12-populated`, `13-populated`, `14-populated`, `15-populated`, `16-populated`, or `17-populated`) to test that upgrade.

Live local backend suites need a running loopback model that supports their request paths. `live-codex` exercises synthetic Takeout frames through the authenticated Codex App Server, with a one-call limit followed by Resume. Set `AGR_FIXTURE_CODEX_HOME` and `AGR_FIXTURE_CODEX_MODEL` to an available profile and image model; defaults are `~/.codex` and `gpt-5.6-luna`. The Ollama default is `http://127.0.0.1:8186`, overridden by `AGR_FIXTURE_OLLAMA_ENDPOINT`. `AGR_FIXTURE_UNQUALIFIED_OLLAMA_ENDPOINT` selects an alternate loopback fixture with an unqualified digest. The fixture should complete Describe under the relaxed policy. The oMLX defaults are `http://127.0.0.1:8196` and `Qwen4-35B-A3B-oQ6e-mtp`, overridden by `AGR_FIXTURE_OMLX_ENDPOINT` and `AGR_FIXTURE_OMLX_MODEL`. Set `OMLX_API_KEY` when the isolated oMLX fixture requires authentication. Local inference calls are unmetered by the app. [Backend qualification](archive/phase-1/milestone-15-analyze-architecture.md#ollama-validation)

### Direct disposable fixture commands

For an exact scenario not exposed as a suite, use a fresh private Neo4j Community instance with root `/private/tmp/agentic-*`, loopback ports distinct from the real service, and isolated configuration, data, log and run directories. Put private `global_config.yaml` with mode `0600` and a password beginning with `Synthetic-` in the root's `app` directory and set `AGR_FIXTURE_SETTINGS` to that directory. `home` must be the resolved versioned Homebrew installation path because the app verifies the server's `--home-dir`. For native fixture app verification, set `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` to that same private app directory. Stop the service and remove the temporary root afterward.

List test names with `cargo test --quiet -p <package> -- --list`. The Import, Describe, Analyze, Remove and queue scenarios are in `agr-workflows`; the Update and removal library scenarios are in `agr-desktop`. Run one exact test with `cargo test --quiet -p <package> <full-name> -- --ignored --exact`. Use a fresh instance for every scenario. The focused Takeout names have the prefix `tests::import::disposable_neo4j_import_` in `agr-workflows`; the focused Update names have the prefix `library_tests::update::disposable_neo4j_update_`. Both sets include independent receipt and repair/identity scenarios and retain the umbrella fixtures for deliberately shared-state flows.

For initialization fault points, set `AGR_FIXTURE_INTERRUPT` to `before_schema`, `partial_schema` or `lost_commit` on the direct fixture command. For an upgrade, run the exact upgrade test once to seed the previous version, run `neo4j-admin database dump` against the stopped fixture service, then restart and run the same test with `AGR_FIXTURE_BACKUP` set to that dump and the same `AGR_FIXTURE_FROM`. Use `--nocapture` for diagnostic query plans or scale results. In P2-M28, run `cargo test --release --quiet disposable_neo4j_imports_a_private_export -- --ignored --nocapture` with `AGR_FIXTURE_EXPORT` set to the selected export. Remove that instance afterward because it contains private metadata and thumbnails.

The media files in `tests/fixtures` are synthetic. `tests/fixtures/recorded` holds the native decoder's output for them, which workflow tests replay. After a change to the media adapter or the fixtures, regenerate it with `cargo run -p agr-media --example record_media` and run `SUITES=media`. Image I/O and AVFoundation produced the photo and video fixtures, ImageMagick produced the readable and blurred labels, and the WebP fixture is a one-pixel sample.

## GUI verification with Peekaboo

After changing QML layouts, bindings, or UI state, run the automated tests, then the scripted native suites, then check by hand only what they don't cover. Use Peekaboo for rendered appearance and interactions that depend on native windows or menus. [Peekaboo skill](../.agents/skills/peekaboo/SKILL.md) · [GUI acceptance checks](ux-gui.md#gui-acceptance-checks)

### Scripted native suites

`make test-focused SUITES=native` builds the app, starts it on a disposable library and drives it in the background. You can keep using the Mac, because the app never takes focus and works while other windows cover it. The suites share one app, so running the group costs one startup. Each suite also runs alone.

| Suite | Covered behavior |
| --- | --- |
| `native-setup` | First launch initializes an empty library through the setup prompt. |
| `native-navigation` | Each sidebar destination opens its page, with a screenshot of each. |
| `native-settings` | Settings opens as its own window, reads the web search cache from the library, and keeps its category when reopened. |
| `native-restart` | Quitting and relaunching opens the library without setup and restores the window frame and sidebar. |

The suites run only when named. They need an unlocked macOS session and Peekaboo's Screen Recording and Accessibility permissions, so `make check`, `test-full` and `test-changed` leave them out. Screenshots, `native-session.log` and the report are saved in the run's `target/test-runs/run-*` directory. Look at the screenshots, because the suites check controls and not appearance.

If Peekaboo reports that the ScreenCaptureKit owner Bridge is unavailable and an exact-window capture works with its classic engine, run `AGR_NATIVE_CAPTURE_ENGINE=cg make test-focused SUITES=native`.

A `blocked` result names the missing prerequisite. Fix it, or ask the owner to, and rerun. A `failed` result means the build broke or the app didn't reach the expected state. Read the log and `native-timeout.png` or `native-*-failed.png` before rerunning. Don't rerun a failure until it passes.

In Claude Code, give the exact `make` command to the `test-runner` agent, without a `model`, and tell it to use a Bash timeout of 600000 ms. The default timeout can end the run early.

### Checks the suites don't cover

Don't write new shell commands to launch the app, find windows or wait. Use the [native helper](../scripts/test_native.py), which handles the timing problems listed below and cleans up after itself. Save the script outside the repository, and put related checks in one script so that they share one app.

```python
import sys, tempfile
sys.path.insert(0, "scripts")
from test_native import MAIN, NativeApp

directory = tempfile.mkdtemp()
with NativeApp(directory) as app:
    app.click(MAIN, "open_import", lambda: app.selected(MAIN, "open_import"))
    print(sorted(app.controls(MAIN)))
    app.capture(MAIN, "import")
print(directory)
```

Follow these rules, with the helper or with the CLI:

1. **Use disposable data.** Never point a check at the owner's library.
2. **Name controls by QML `objectName`.** It is the last part of the accessibility `identifier`. If a control has none, add one in QML. Peekaboo's `elem_N` IDs are valid only for the snapshot that returned them.
3. **Name windows by exact title.** The window list can be empty while the app starts, or begin with an untitled placeholder.
4. **Wait for a state, not for a time.** Poll for the control or window you need. Don't use a fixed `sleep`.
5. **Retry reads freely, and clicks only when nothing was sent.** Repeat a click at once if the reply has `mutation_dispatched: false`, using a new snapshot. Otherwise observe the window, because the click may have worked. Peekaboo reports successful Qt clicks as `dispatched_unverified`.
6. **Stay in the background.** Set text with `peekaboo set-value`, because typing is refused there. A normally launched app stops drawing when other windows cover it and ignores commands while it is inactive. The helper loads [a small library](../scripts/test_native_background.m) into its own app to prevent both. It therefore can't test activation, switching between apps or the visible menu bar, so check those by hand.
7. **Ask for foreground input early.** Scrolling, dragging, shortcuts, menus and app switching can need the real mouse and keyboard. As soon as you know a check needs them, ask the owner one short question with a yes or no choice. In Claude Code, use `AskUserQuestion`. Name the checks, say how long you will use the mouse and keyboard, and cover every foreground check in that one question. Continue the background checks first if any remain.
   - **Yes** covers only the checks you named, in the app you started with disposable data. Use a normally launched app for activation and menu checks. Tell the owner when you finish.
   - **No, or no answer:** don't use `--foreground`. Record the checks as unverified.
8. **Look at every screenshot.** With a normally launched app, a screenshot can show an old frame even when the accessibility tree is current.
9. **Quit only the app you started.** Never use a name-wide `pkill`.
10. **Turn a repeated check into a suite.** Add a function to `CASES` in the helper when a check will be needed again and an offscreen Qt Quick test can't make it. It becomes `native-<name>` automatically. Add it to the table above.

For custom canvas or shader content without an accessible control, use window-relative coordinates from a fresh screenshot of that exact window. In P2-M28, also check that interactive controls have a meaningful `Accessible.name` and the correct `Accessible.role`. Set them explicitly where Qt defaults fall short.

If Peekaboo reports a permission problem, compare its hosts with `peekaboo bridge status --verbose --json` and `peekaboo permissions status --all-sources --json`. Check permissions on the host that runs the operation. Record any check that remains unverified.

## Documentation

- Follow the [project language convention](product-behavior.md#owner-approved-constraints).
- Use lowercase kebab-case filenames. Start each doc with a title, a `Status:` line, and a one- to three-sentence summary.
- Add docs to the [documentation index](README.md) and link to existing guidance.
- Keep implementation, tests, and affected docs in the same change.
- Keep the root README focused on the project overview and status. Update it when those change. Put instructions for using the app in the [user guide](user-guide.md) and update this guide when contributor setup or tooling changes.
- Keep coding-agent instructions in [AGENTS.md](../AGENTS.md), milestone planning rules in the [development process](development-process.md), and product decisions in [product behavior](product-behavior.md).

## Document lifecycle

- Outside phase and milestone plans, docs use `Draft`, `Proposal`, `Active`, `Superseded by <link>`, or `Archived`. Proposals are not decisions.
- Move completed or superseded documents to `docs/archive/` with `git mv` when the Git index is writable. Update their status and incoming links as part of the move. Archive closed phase records under `docs/archive/phase-N/`. Keep plans for outstanding work in the active phase.
- Preserve archived documents. Edit an archived file only when a necessary correction cannot be made in active documentation. Exclude links within archived documents from broken-link checks. Links from active documents to archived references are part of active-document validation.
- Link to owner decisions from related plans, specifications, and the phase changelog.

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org):
`<type>[(scope)]: <imperative summary>`. Keep the lowercase title at most 50
characters with no period. Use a short body only to explain why.

Don't put phase or milestone numbers in the scope or title. Describe what changed
instead, and use the affected area as the scope: `fix(web-search): reuse searches
across apostrophes`, not `fix(p2-m21): ...`. The body may mention them when
really necessary.

Keep each commit focused. Example:

    feat(parser): add support for nested lists

    Nested list items were flattened into a single level. Keep the nesting
    so the parsed document matches the source.

## Pull requests

See [deferred owner decisions](product-behavior.md#deferred-owner-decisions).
