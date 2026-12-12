# Contribution Guide

Status: Active

How to set up `Agentic Graph RAG`, validate a change, write commit messages, and open a pull request.

## Setup and development

- A Rust toolchain with Cargo, rustfmt, and Clippy.
- Qt development libraries and tools, plus a C++ compiler compatible with Qt and CXX-Qt.
- A local Neo4j service, installed with `brew install neo4j`. Run `scripts/start-neo4j.sh` to start it in the foreground.

```sh
cargo build                                # build the application
cargo run                                  # launch the Qt application
cargo test                                 # run the tests
cargo fmt --all                            # format Rust code
cargo fmt --all -- --check                 # check Rust formatting
cargo clippy --all-targets -- -D warnings  # lint all targets and treat warnings as errors
```

## Required validation

Changes confined to P1-M1 or P1-M2 are exempt from formatting checks, Clippy, and tests under the [definition of done](development-process.md#definition-of-done).

For all other changes, including P1-M3, run these commands from the repository root before opening a pull request.

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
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
