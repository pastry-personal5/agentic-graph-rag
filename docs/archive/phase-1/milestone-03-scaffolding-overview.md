# P1-M3 — Scaffolding

Status: Done

Launch a minimal Qt Quick desktop app on the owner's Mac and exercise one complete search path from QML through CXX-Qt to an independently buildable Rust core. Use synthetic records to verify paging, selection changes, and shutdown.

## Scope

- Create two crates in one Cargo workspace: the `agentic-graph-rag` desktop executable and the Qt-independent `agr-domain` library. Wire the desktop to an in-memory query adapter at startup.
- Expose a minimal **Find photos** view with a **Search photos** field, selectable result rows, and a way to request the next page. Exercise the same search use case in core tests and through the running app.
- Cover normal queued delivery, a delayed page after selection changes, and a result delivered after the receiver closes.
- Provide an application diagnostics log that rotates automatically and retains segments for up to seven days.

The [P1-M2 delivery order](milestone-02-software-overview.md#delivery-order) leaves persistence, source integration, enrichment, and full retrieval for later work. Product UI features beyond this search view, including **Ask**, are outside the scaffold. Use synthetic fixtures throughout. See the product scope for [deferred owner decisions](../../product-behavior.md#deferred-owner-decisions).

## Implementation prerequisite

Obtain the [required owner approval](../../product-behavior.md#owner-approved-constraints) before adding dependencies or changing build tools. Use the existing Cargo and Qt setup as the baseline. The [architecture plan](milestone-03-scaffolding-architecture.md#build-and-startup) lists the proposed bridge dependencies and prior art for that approval.

## Completion checklist

- [x] The owner authorized completing the scaffold with the proposed bridge dependencies. Cargo resolved `cxx-qt`, `cxx-qt-lib`, and `cxx-qt-build` at 0.10.0 and `cxx` at 1.0.205.
- [x] Verify that plain `make` shows help and that the phony run, build, validation, and clean targets invoke the documented Cargo commands. Help passed in the repository, and both build profiles, validation, and cleanup passed in a disposable two-package Cargo workspace.
- [x] Cargo metadata lists both workspace members and the desktop's path dependency. The root debug and release builds and validation ran against the workspace.
- [x] The core built and passed its two tests in isolation. Its dependency tree lists only the core package.
- [x] Core and fixture tests cover stable result IDs, deterministic page order, bounded pages, a final page, and no matches.
- [x] The running app returned three `coast` matches and appended the fourth while keeping the selected result. The Qt delivery test verified publication on the receiver thread.
- [x] Verify day and size rotation, seven-day expiry at startup and while idle, owner-only permissions, and preservation of unrelated files with synthetic log data. The logger's five tests passed in a dependency-free Cargo fixture.
- [x] Verify that the log-level environment variable filters diagnostics and overrides the defaults for both Make run targets. The logger fixture confirmed filtering, both Make defaults, explicit overrides, and the fallback for an invalid value.
- [x] The running app recorded startup and shutdown in owner-only diagnostic files on the target Mac.
- [x] The Qt delivery test held a next-page response, changed selection, delivered a replacement for the same cursor, and then released the old response. The stale completion changed neither rows, selection, pagination, nor status.
- [x] The Qt delivery test covered a completion after view close, a callback queued before receiver destruction, and a worker completion after destruction. The first two published nothing and the last was rejected.
- [x] QML implementation, review, and Qt Quick Test covered the search view. On macOS 27.2.1 with Qt 6.11.2, Peekaboo verified field focus, Return and Search submission, actionable result names and roles, pointer and arrow-key selection, final-page disabling, and the rendered empty state after resizing an occluded test window. Only the test app was closed.
- [x] `make check` passed with eight desktop tests and two core tests. Qt Quick Test reported five passing cases, including three behavioral cases. The [user guide](../../user-guide.md#try-the-search-preview) and [contribution guide](../../contribution-guide.md#required-validation) describe how to run the preview and tests.

Use Cargo's `--quiet` flag for builds, Clippy, and tests, including package-specific checks. Preserve diagnostics and failure exit codes.
