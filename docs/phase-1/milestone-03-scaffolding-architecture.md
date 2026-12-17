# P1-M3 — Scaffolding architecture

Status: Done

Implement the search path through the [runtime boundaries](../software-architecture.md#runtime-boundaries). Keep search independently testable and verify delivery through the real Qt event loop.

## Build and startup

Create two Cargo packages with separate manifests in the same workspace.

| Package | Location | Owns |
|---|---|---|
| `agentic-graph-rag` | Repository root | Desktop binary, CXX-Qt build script and bridge, QML resources, worker execution, in-memory query adapter, rotating application log, and startup wiring. |
| `agentic-graph-rag-core` | `crates/agentic-graph-rag-core/` | Qt-independent library with domain values, the search use case, and its query port. |

Declare the desktop's path dependency on the core in the root manifest. Set workspace default members to both packages so root Make targets build and validate both. Keep the desktop as the runnable package. Use `cargo build --quiet -p agentic-graph-rag-core` and `cargo test --quiet -p agentic-graph-rag-core` for independent core checks.

- Use the [P1-M1 Qt integration findings](../archive/research/p1-m1/local-ai-and-qt.md#r7-qt-integration-on-the-current-mac) and `~/work/bu` as the setup reference. Propose the same CXX-Qt 0.10.0 family used there (`cxx-qt`, `cxx-qt-lib`, `cxx-qt-build`) and the required `cxx` crate, subject to owner approval and Apache-2.0 license compatibility. Limit Qt modules and Rust features to those needed to start Qt Quick, load QML and deliver results.
- In desktop startup, construct the synthetic adapter, inject it into the search use case, and expose the controller to the QML engine. Treat failure to create the root QML object as a startup error. The normal launch path uses the synthetic adapter and requires no service setup.

## Application diagnostics

Desktop startup owns an `AppLog` for `~/Library/Logs/Agentic Graph RAG/`. Start it before constructing the Qt engine, record startup and shutdown, and let it drain the queue as the application exits. If the log cannot start, report the I/O error kind to stderr and continue with startup.

The background writer rotates on a UTC day change or when the next entry would exceed 10 MiB. It deletes recognized segments seven days after the segment's first entry, including while the app is idle. Startup removes files that expired while the app was closed. The log directory and new files have owner-only permissions.

On macOS, the writer also checks that the current account owns the log directory and that its ACL grants no additional access.

Read `AGENTIC_GRAPH_RAG_LOG_LEVEL` once at startup as the minimum severity. Accept `trace`, `debug`, `info`, `warn`, and `error` case-insensitively. An unset or invalid value uses `info`. The regular Make run targets supply different defaults for debug and release while honoring an explicit setting. `dev-run-trace-mac` and its alias `run-trace` set `trace`. [Run commands](../contribution-guide.md#setup-and-development)

Use static component and event codes for diagnostic records. Keep private data out of the log according to the [trust boundaries](../software-architecture.md#trust-boundaries). The writer uses a bounded queue so logging does not stall the GUI thread.

## Search contract

| Boundary | Responsibility |
|---|---|
| Core domain | Own stable media IDs. |
| Core application | Accept search text, a bounded page size and an optional cursor. Return typed rows with media IDs and labels, the next cursor when available, and the fixture revision. Define the query port using these types. |
| In-memory adapter | Match synthetic labels with a deterministic text filter and order by stable media ID. Bind the cursor to the query and the last returned ID. Provide enough matches to span pages, and fixtures for a query with no matches. |
| Desktop controller | Track the current query, selected media ID, cursor, and view request ID. Translate QML actions into typed requests and publish loading, results, no matches, or failure on the GUI thread. |
| QML | Render the field, selectable results, page control and status. Return submits the query. Expose keyboard focus and accessible names and roles, and render fixture text as plain text. |

Choose the simplest page and cursor representation that satisfies these cases. Account and order filters, ranking, and persistence-backed revision behavior follow the later [paging and retrieval design](../software-architecture.md#independent-library-orders).

## Request lifecycle

1. On search submission, assign a fresh view request ID, reset selection and pagination for the new query, and submit the first page to a desktop worker. The search use case calls the adapter on that worker. Request later pages using the last accepted cursor and allow only one current page request at a time.
2. Queue the typed completion to the controller through CXX-Qt. Before changing any UI state, check that its request ID still matches. Replace rows for the first page and append rows for later pages. Retain selection by media ID while the selected row remains present.
3. A selection change invalidates a pending page request and settles its loading state. Keep the last accepted rows and cursor so the owner can request that page again. The worker skips superseded requests from the same controller. Other controllers keep their queued work. A superseded completion cannot alter any current view state, even if its fixture revision matches.
4. Invalidate outstanding requests when the view closes. Worker code holds a Qt thread handle for delivery and never dereferences or extends the lifetime of the receiver. Handle a failed queue operation after destruction. Coordinate desktop shutdown so outstanding fixture work can finish or cancel and the worker can exit.

## Verification sequence

1. Implement and test the core search contract without Qt. Use stable fixture IDs in assertions for page boundaries and selection.
2. Add desktop startup, the worker and queued controller delivery, then connect the QML view. Exercise an initial query and a next page through the normal entry point.
3. Use a controllable fixture gate to force completion order in automated tests. Verify that a queued completion applies on the receiver thread, that selection invalidates an old completion even after replacement work succeeds, and that teardown is safe with either a queued callback or a still-running request. Use explicit synchronization with bounded test timeouts.
4. Apply the [required QML skills and Peekaboo workflow](../../AGENTS.md#required-skill-usage) during implementation. Run the Search subset of the [GUI acceptance checks](../ux-gui.md#gui-acceptance-checks) on the app instance launched for verification. Record commands, outcomes and outstanding blockers against the [completion checklist](milestone-03-scaffolding-overview.md#completion-checklist).
