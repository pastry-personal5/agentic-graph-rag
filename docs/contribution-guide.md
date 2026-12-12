# Contribution guide

Status: Active

Set up the development environment, validate changes, and contribute code and documentation to Agentic Graph RAG.

## Setup and development

The root run and build targets use the [two-crate Cargo workspace](phase-1/milestone-03-scaffolding-architecture.md#build-and-startup).

- A Rust toolchain with Cargo, rustfmt, and Clippy.
- GNU Make for the development targets.
- Qt development libraries and tools, plus a C++ compiler compatible with Qt and CXX-Qt.
- Later library features use a local Neo4j service. The current synthetic search scaffold runs without it. Run `scripts/start-neo4j.sh` to start a separately installed service when needed.

```sh
make              # show available targets
make dev-build    # build in debug mode
make rel-build    # build in release mode
make dev-run-mac  # build and run the macOS app in debug mode
make rel-run-mac  # build and run the macOS app in release mode
make clean        # remove Cargo build artifacts
```

See the [user guide](user-guide.md#diagnostics) for log paths and retention.

Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` to `debug`, `info`, `warn`, or `error` to set the minimum application log level. The debug run target defaults to `debug`, and the release run target defaults to `info`.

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

Run the search view's Qt Quick tests with `qmltestrunner -input tests/tst_FindPhotos.qml`. Build the desktop app before linting QML so CXX-Qt generates its type information. Then run `qmllint -I target/cxxqt/qml_modules qml/*.qml`.

## Test data

Use synthetic photo metadata and keep personal photos and credentials out of the repository.

## GUI verification with Peekaboo

After changing QML layouts, bindings, or UI state, run automated tests and use Peekaboo to verify the affected behavior in the macOS app. [GUI acceptance checks](ux-gui.md#gui-acceptance-checks)

1. **Launch and target the app.** Run `cargo run &` or launch the rebuilt `.app` with synthetic data. Identify the app's PID and poll `peekaboo window list --pid "$APP_PID" --json` until the intended window appears. Resolve the ID of each new window or dialog before interacting.
2. **Inspect before acting.** Set `CAPTURE_DIR=$(mktemp -d)` and run `peekaboo see --window-id "$WINDOW_ID" --fresh --path "$CAPTURE_DIR/window.png" --json`. Inspect the screenshot and accessibility tree. Check that interactive controls expose a meaningful `Accessible.name` and the correct `Accessible.role`. Set them explicitly where Qt defaults fall short.
3. **Exercise the change.** Use IDs from the snapshot to send background input with commands such as `peekaboo click --on "$ELEMENT_ID" --snapshot "$SNAPSHOT_ID"`. Confirm field focus before typing. Only fall back to window-relative coordinates from a fresh screenshot for custom canvas or shader content without an accessible target.
4. **Verify the result.** Capture again after each action. Check the rendered layout, focus and state against the expected result before continuing or retrying. Report any checks you could not complete and why.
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
