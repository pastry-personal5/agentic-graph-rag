# P2-M2 — Relaxed AI Qualification

Status: Done

Allow the configured AI backends to attempt supported one-shot request paths when exact model-specific qualification is missing.

[Architecture](milestone-02-relaxed-ai-qualification-architecture.md) · [Phase 2](phase-2.md#p2-m2--relaxed-ai-qualification)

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
