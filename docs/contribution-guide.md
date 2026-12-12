# Contribution Guide

Status: Active

How to set up `Agentic Graph RAG`, validate a change, write commit messages, and open a pull request.

## Setup and development

- A Rust toolchain with Cargo, rustfmt, and Clippy.
- GNU Make for the development targets.
- Qt development libraries and tools, plus a C++ compiler compatible with Qt and CXX-Qt.
- A local Neo4j service, installed with `brew install neo4j`. Run `scripts/start-neo4j.sh` to start it in the foreground.

```sh
make              # show available targets
make dev-build    # build in debug mode
make rel-build    # build in release mode
make dev-run-mac  # build and run the macOS app in debug mode
make rel-run-mac  # build and run the macOS app in release mode
make clean        # remove Cargo build artifacts
```

Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` to `debug`, `info`, `warn`, or `error` to set the minimum application log level. The debug run target defaults to `debug`, and the release run target defaults to `info`.

```sh
AGENTIC_GRAPH_RAG_LOG_LEVEL=warn make dev-run-mac
```

## Required validation

Changes confined to P1-M1 or P1-M2 are exempt from formatting checks, Clippy, and tests under the [definition of done](development-process.md#definition-of-done).

For all other changes, including P1-M3, run `make check` from the repository root before opening a pull request. It runs these Cargo commands.

```sh
cargo fmt --all -- --check
cargo clippy --quiet --all-targets -- -D warnings
cargo test --quiet
```

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org):
`<type>[(scope)]: <imperative summary>`. Keep the lowercase title at most 50
characters with no period. Use a short body only to explain why.

Keep each commit focused. Example:

    feat(parser): add support for nested lists

    Nested list items were flattened into a single level. Keep the nesting
    so the parsed document matches the source.

## Pull requests

Pull request conventions are pending. Revisit them when the first pull request is opened.
