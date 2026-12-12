# P1-M3 — Scaffolding

Status: Planned

Launch a minimal Qt Quick desktop app on the owner's Mac and exercise one complete search path from QML through CXX-Qt to an independently buildable Rust core. Use synthetic records to verify paging, selection changes, and shutdown.

## Scope

- Create two crates in one Cargo workspace: the `agentic-graph-rag` desktop executable and the Qt-independent `agentic-graph-rag-core` library. Wire the desktop to an in-memory query adapter at startup.
- Expose a minimal **Find photos** view with a **Search photos** field, selectable result rows, and a way to request the next page. Exercise the same search use case in core tests and through the running app.
- Cover normal queued delivery, a delayed page after selection changes, and a result delivered after the receiver closes.
- Provide an application diagnostics log that rotates automatically and retains segments for up to seven days.

The [P1-M2 delivery order](milestone-02-software-overview.md#delivery-order) leaves persistence, source integration, enrichment, and full retrieval for later work. Product UI features beyond this search view, including **Ask**, are outside the scaffold. Use synthetic fixtures throughout. Video frame count, web search providers, and local Qwen compatibility remain deferred until their features are implemented.

## Implementation prerequisite

Obtain owner approval before adding dependencies or changing build tools, per [AGENTS.md](../../AGENTS.md#agent-workflow). Use the existing Cargo and Qt setup as the baseline. The [architecture plan](milestone-03-scaffolding-architecture.md#build-and-startup) lists the proposed bridge dependencies and prior art for that approval.

## Completion checklist

- [ ] Record the owner's dependency approval and the resolved versions in the implementation change.
- [x] Verify that plain `make` shows help and that the phony run, build, validation, and clean targets invoke the documented Cargo commands. Help passed in the repository, and both build profiles, validation, and cleanup passed in a disposable two-package Cargo workspace.
- [ ] Confirm Cargo lists both crates as workspace members and that the desktop declares a path dependency on the core. Verify that root build and validation targets cover both crates.
- [ ] Build and test `agentic-graph-rag-core` in isolation. Confirm its resolved dependency graph contains no Qt, Neo4j, or provider libraries.
- [ ] Verify the search use case against synthetic records. Cover stable result IDs, deterministic page order, a bounded page, a final page, and no matches.
- [ ] Build and launch the desktop app with the in-memory adapter. Submit a query in QML and verify that the queued result updates the model on the GUI thread, the next page appends once, and selection follows the stable media ID.
- [x] Verify day and size rotation, seven-day expiry at startup and while idle, owner-only permissions, and preservation of unrelated files with synthetic log data. The logger's five tests passed in a dependency-free Cargo fixture.
- [x] Verify that the log-level environment variable filters diagnostics and overrides the defaults for both Make run targets. The logger fixture confirmed filtering, both Make defaults, explicit overrides, and the fallback for an invalid value.
- [ ] Start the rotating log at desktop startup and verify that the running app records its startup and shutdown diagnostics.
- [ ] Hold a next-page response, select another row, then release the old response. Verify that it changes neither rows, selection, pagination nor status and that a fresh request for the same page succeeds.
- [ ] Close the receiver with a page in flight, release the response, and verify safe shutdown without a model update after close. Cover both a queued callback and a worker completion that arrives after receiver destruction.
- [ ] Use the required QML implementation, review, and test skills for the affected code. On macOS, use Peekaboo to verify the applicable [GUI acceptance checks](../ux-gui.md#gui-acceptance-checks). Record evidence for search submission, keyboard focus, accessible names and roles, selection, and the displayed states. Quit only the test instance.
- [ ] Pass [required validation](../contribution-guide.md#required-validation) and record results. Update the affected setup and user documentation, and mark the milestone complete in the phase plan when the evidence is in place.

Use Cargo's `--quiet` flag for builds, Clippy, and tests, including package-specific checks. Preserve diagnostics and failure exit codes.
