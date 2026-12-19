# P1-M39 — GUI Polish

Status: Done

Polished Browse, Traverse, Analyze and Update. The owner requested closure on 2026-12-20 with native verification still pending.

[Architecture](milestone-39-gui-polish-architecture.md) · [Phase 1](phase-1.md#p1-m39--gui-polish)

## Completion checklist

- [x] Browse Select all visibly marks selected rows and reports the full selection.
- [x] Item details groups the preview, findings, capture details, Shows and other metadata into cards. Photo actions show an icon and text. Map credits use small gray text and bitmap buttons that confirm links before opening them.
- [x] The Browse view bar opens Removed items with a bitmap icon. Item details has no Removed items button.
- [x] Traverse groups Graph details into cards and labels the Show in Browse, Collapse and Go to Index icons.
- [x] Analyze has bitmap views for New analysis and Analysis history with existing setup and job progress workflows.
- [x] Update has bitmap views for New update and Update history with existing setup and job progress workflows.
- [x] Record applicable automated verification.
- [ ] Verify the rendered app with Peekaboo.
- [x] Owner requests milestone closure.

## Validation evidence

- `make check` passed formatting, Clippy, documentation and architecture checks, with 378 automated tests passed and 66 skipped. See `target/test-runs/run-a0burxo9/report.json`.
- The focused Qt Quick run passed Browse, Traverse, Import and main window suites. It covered Select all state and row marks, the attribution prompt, Removed items routing and refresh, graph cross-links, and both Analyze sidebar views. See `target/test-runs/run-icf5vene/report.json`.
- The final Traverse run passed all 14 checks after the card lookup change. The desktop build and full QML lint passed. See `target/test-runs/run-jy1l5ztx/report.json`.
- The final Browse run passed all 17 checks after the card label edits. Full QML lint passed again. See `target/test-runs/run-otzqnn0_/report.json`.
- Reviewed offscreen screenshots of the synthetic Item details cards and credits, Browse selection, Removed items, Traverse cards, Analyze setup and history, and Update setup, history and progress.
- The Update sidebar follow-up passed the desktop build, full QML lint, and `make check` with 378 tests passed and 66 skipped. The focused Import, Update and shell run covered setup, history, direct progress routing and the update-start event. See `target/test-runs/run-ufhwxatm/report.json` and `target/test-runs/run-ysqexvr_/report.json`.
- The M39 review follow-up passed `make check` with 383 tests passed and 66 skipped, and full QML lint passed. The new cases cover Item details scroll on selection changes, refresh after partial bulk removals, and refresh after a single removal commits while Removed items is open. See `target/test-runs/run-lxszfh_y/report.json`.
- Native Peekaboo verification is pending. The execution host lacks macOS Screen Recording and Accessibility grants, and no bridge socket is available.
- Disposable Neo4j and live backend suites are outside the scope of this GUI and in-memory selection change.
