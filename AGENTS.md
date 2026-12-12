# AGENTS.md

Instructions for contributors and AI coding agents. This is the single source of agent instructions; `CLAUDE.md` imports it with `@AGENTS.md`.

## Project

`Agentic Graph RAG`: Version 1.0.0 aims to let the owner build and manage a graph from their Google Photos library.

Stack: Rust with CXX-Qt, Qt Quick and QML.

See [README.md](README.md) for the overview and [docs/product-behavior.md](docs/product-behavior.md) for product scope. Setup and contribution rules are in [docs/contribution-guide.md](docs/contribution-guide.md); other docs are indexed at [docs/README.md](docs/README.md).

## Agent workflow

- Work only on a clear task in the active milestone. Read its plans, relevant design docs, and applicable "Undecided" items first.
- Before implementation, add a verifiable completion checklist to the milestone overview. Check items only when evidence exists.
- Keep implementation, tests, and affected docs together. Follow the [definition of done](docs/development-process.md#definition-of-done). Skip formatting checks, Clippy, and tests for P1-M1 and P1-M2 only. If a required check cannot run, leave its item unchecked and report the blocker.
- Ask before building on an undecided item, changing dependencies or build tools, deleting user data, or broadly restructuring the repository. Other work within the approved task and milestone may proceed.
- Follow the active phase and milestone order in `docs/roadmap.md` unless the phase plan says otherwise. Create the roadmap when planning the first phase.

## Decided — ask before changing

- The target system is the owner's current Mac, which runs macOS 27.2.1 on Apple silicon (`arm64`).
- Use Rust with CXX-Qt, Qt Quick and QML, following `~/work/bu` for Qt integration.
- Use a separately installed local Neo4j service with integrated vector search. See [software architecture](docs/software-architecture.md).
- **Product scope:** [product-behavior.md](docs/product-behavior.md).
- **Interaction model:** [ux-gui.md](docs/ux-gui.md). Component vocabulary is in [ux-terms.md](docs/ux-terms.md) and the layout containment model in [ux-information-architecture.md](docs/ux-information-architecture.md).
- **License:** Apache-2.0 for all project code.
- **Process:** numbered phases contain numbered milestones; milestone numbering restarts per phase. IDs use `P1-M2`. See [docs/development-process.md](docs/development-process.md).

## Prior art

- Refer to `~/work/bu` for the Google Photos integration and the Qt GUI.
- Refer to `~/work/alt-ai` for connecting to AI services from the owner's Mac.
- Refer to the [CXX-Qt study](https://github.com/pastry-personal5/ai-anki-deck-creator/blob/main/docs/research/cxx-qt.md) for Qt integration on macOS.

## Undecided — ask before inventing

- Decide how many opening video frames to analyze when implementing video support. Select text and visual web search providers later.
- Ask the owner about the [local Qwen JPEG compatibility issue](docs/archive/research/p1-m1/local-ai-and-qt.md#local-compatibility-result) when implementing local photo descriptions.

## Environment

- A Rust toolchain with Cargo, rustfmt, and Clippy.
- Qt development libraries and tools, plus a C++ compiler compatible with Qt and CXX-Qt.

## Commands

```sh
cargo build                                # build the application
cargo run                                  # launch the Qt application
cargo test                                 # run the tests
cargo fmt --all                            # format Rust code
cargo fmt --all -- --check                 # check Rust formatting
cargo clippy --all-targets -- -D warnings  # lint all targets and treat warnings as errors
```

## Code conventions

- Keep graph operations in Rust so tests can exercise them without starting the Qt GUI.
- Expose the data and operations the GUI needs through CXX-Qt.
- Run long photo imports and graph updates off the Qt GUI thread.
- Use synthetic photo metadata in tests and keep personal photos and credentials out of the repository.

## Dependencies

Approved dependencies must have licenses compatible with Apache-2.0.

## Documentation

- `README.md` is user-facing; `AGENTS.md` holds contributor rules; `docs/` holds plans and design; `docs/archive/` holds inactive docs.
- Use lowercase kebab-case filenames. Start each doc with a title, `Status:` line, and one- to three-sentence summary.
- Add every doc to [docs/README.md](docs/README.md). Follow [docs/development-process.md](docs/development-process.md) for phase and milestone plans.
- Update affected docs with code. Update `README.md` for user-visible changes and this file for tooling, commands, or decisions.
- Link instead of copying facts.
- Archive completed or superseded docs: update status, `git mv` them under `docs/archive/` (completed phase directories go under `docs/archive/phases/`), and fix links. Archived docs are not maintained.

## Token efficiency

- Skip build/dependency output (`target/`, `build/`, `cmake-build-*/`), lockfiles, `LICENSE`, and `docs/archive/` unless needed. Search with `git grep` or `rg`.
- Start at `docs/README.md` and read only relevant docs or sections.
- Keep logs short with quiet flags or filtering. When the [validation checks](docs/contribution-guide.md#required-validation) apply, run affected tests while iterating and the full set of checks once at the end.
- Consult only the needed dependency source/module for API details.
- Make targeted edits; inspect `git diff --stat` before a full diff.
- Reply with concise summaries, not raw logs.
