# P2-M2 — Relaxed AI Qualification

Status: Done

Allow the configured AI backends to attempt supported one-shot request paths when exact model-specific qualification is missing.

[Architecture](milestone-02-relaxed-ai-qualification-architecture.md) · [Phase 2](../../phase-2/phase-2.md#p2-m2--relaxed-ai-qualification)

## Owner decision

On 2026-12-21 the owner requested relaxed qualification across every AI backend after oMLX model preset suffixes caused description jobs to stop. The owner approved publishing the alt-ai change on a dedicated branch and updating the app dependency pin.

## Completion checklist

- [x] Settings and dispatch accept unqualified one-shot image or structured output requests on the available connector paths, including listed oMLX preset names, Codex models and reasoning efforts, and Ollama vision models.
- [x] Known unsupported paths, model availability, tool permissions, local endpoint restrictions, and validated replies continue to govern requests.
- [x] Existing stopped jobs can retry their saved assignment when support permits it. The exact selected model ID is sent.
- [x] Record upstream and app validation, including the required aggregate and applicable live checks.

## Validation evidence

- Published alt-ai commit `c25e9439b1b8ac07646709d2e2caab5ee1536bb2` on its [relaxed-one-shot-qualification branch](https://github.com/pastry-personal5/alt-ai/tree/relaxed-one-shot-qualification) and pinned all three app dependency declarations and Cargo.lock. Upstream deterministic fixtures validate relaxed image and schema requests, and the strict-client tests still pass. The upstream `cargo test --offline` passed 266 tests with 46 ignored. Clippy, formatting and rustdoc checks passed.
- The app adapter tests passed (27 tests, report `target/test-runs/run-u4xu0tln/report.json`). `make check` passed formatting, Clippy, documentation links, architecture boundaries and all 15 automated suites (439 passed, 76 skipped, report `target/test-runs/run-cbtlepc3/report.json`). `make dev-build` succeeded.
- Read-only catalog inspection confirmed both of the owner's assigned oMLX preset IDs are listed as vision models. All four `live-omlx` scenarios passed using `Qwen4-35B-A3B-oQ6e-mtp:image-analysis-optimized`, including photo input, video frames and Analyze (report `target/test-runs/run-lf6jtkdo/report.json`).
- `live-ask` passed using `Qwen4-35B-A3B-oQ6e-mtp:agentic-coding-no-ngram-ssd-offl` (report `target/test-runs/run-t8bhpfik/report.json`). Live Ollama remains exempt under the owner-approved test scope. The other live provider checks and disposable database suites are outside the affected workflows.
- The disposable `db-describe`, `db-analysis`, and `db-ask` suites passed all 15 scenarios (report `target/test-runs/run-hub4nqo8/report.json`), including dispatch through frozen job assignments and waiting-category recovery. Existing owner jobs were left for the owner to resume after relaunching the rebuilt application.

## v6.0.0 follow-up

On 2026-12-21 the owner approved upgrading the existing relaxed qualification branch to alt-ai v6.0.0. The v6.0.0 release makes oMLX thinking opt-in. The adapter already sends the saved thinking setting explicitly. The upstream merge `25f58f8cbe8862f38e87a2f347c7ab532754455f` includes both changes and is pinned in all three app dependency declarations and Cargo.lock. At the owner’s request, the same validated commit was merged into upstream `main` and both remote branch heads were verified. Upstream offline tests passed (266 passed, 46 ignored), along with formatting, Clippy and rustdoc checks.

- `make test-quick` passed (194 passed, 62 skipped, report `target/test-runs/run-5jreepy7/report.json`). `make check` passed the formatting, Clippy, documentation, architecture and 15 automated suites (439 passed, 76 skipped, report `target/test-runs/run-7seebfzb/report.json`). `make dev-build` succeeded.
- The disposable `db-describe`, `db-analysis` and `db-ask` suites passed all 15 scenarios (report `target/test-runs/run-o48tzurl/report.json`). Live Ollama remains exempt. Other disposable suites and live providers are outside the changed behavior.
- Live oMLX passed three of four scenarios on both runs with the image-analysis preset (reports `target/test-runs/run-_vnqj2gf/report.json` and `target/test-runs/run-23gb6bqw/report.json`). The readable label source-character and romanization assertion failed both times. The previous v5.4.0 build failed the same assertion with the same preset in a fresh disposable database (`target/test-runs/run-23gb6bqw/old-pin-label-baseline.log`). The label quality check remains unqualified.
- `live-ask` passed with the agentic-coding preset (report `target/test-runs/run-5xqpdrj4/report.json`).

## Qwen4 reasoning effort follow-up

The owner requested working oMLX Qwen4 thinking and reasoning effort with alt-ai 6.0.0 or later. Use the existing backend toggle and per-task effort selection. Qwen4 exposes low, high and xhigh. High is the default when no effort is saved. Turning thinking off takes precedence over the selection.

- [x] Verify the model listing and task readiness, including previously saved assignments.
- [x] Verify the saved toggle and effort reach the dispatched request and persist across restart.
- [x] Run the upstream live Qwen4 check, app adapter and aggregate validation.

The app pins [alt-ai commit `017884a`](https://github.com/pastry-personal5/alt-ai/commit/017884a24e7c4bc3848b8d66a58411f81e335385) on the dedicated `omlx-qwen4-reasoning-effort` branch. It extends v6.0.0 and preserves the relaxed qualification policy.

- The app adapter passed 28 focused checks (report `target/test-runs/run-dxc3c4ne/report.json`). The upstream loopback fixture asserted Low, High, Extra High, and Off in the HTTP body. The base Qwen4 model and both presets passed the upstream live thinking and effort test. The full upstream suite passed with 263 passed and 32 ignored.
- In a disposable native Settings session, the live catalog listed both preset IDs. The existing photo assignment without an effort showed High and Supported. The dropdown offered Low, High, and Extra High. After saving Extra High and enabling Allow thinking, the relaunched app showed Extra High and Supported and the SQLite values were `xhigh` and `true`.
- `make check` passed all 15 automated suites (441 passed, 76 skipped, report `target/test-runs/run-6jwu3nz9/report.json`). `make dev-build` succeeded.
- All 15 disposable Describe, Analyze, and Ask scenarios passed (report `target/test-runs/run-n68zdmdq/report.json`). The base Qwen4 model passed all four app oMLX scenarios, and the agentic-coding preset passed the live Ask scenario (reports `target/test-runs/run-c27x54l_/report.json` and `target/test-runs/run-qmkhr_8u/report.json`).
