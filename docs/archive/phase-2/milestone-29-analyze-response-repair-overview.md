# P2-M29 — Analyze Response Repair

Status: Done

Address the owner-reported Invalid AI response on 2026-12-22 and reduce avoidable evidence repairs. [Architecture](milestone-29-analyze-response-repair-architecture.md)

The latest trace recorded a `took_place_at` claim without a subject. Six of eight initial replies required repair, including incorrect quote offsets. The owner requested claim-level repair, a stronger claim schema and prompt, and deterministic resolution of uniquely quoted evidence.

## Completion checklist

- [x] Invalid event links enter repair while verified independent findings remain available for fallback.
- [x] The schema and prompt require the event subject and distinguish photo locations from event locations.
- [x] Resolve unique exact quotes locally and preserve disambiguation for repeated quotes.
- [x] Verify synthetic regressions derived from the captured exchange, applicable automated and disposable database tests, and short live backend checks.

## Validation evidence

- A private local replay used the eight retained first-pass replies and their recorded evidence from the 15:08–15:13 job. The failed panda item now yields eight verified findings and three repair problems, including the missing subject. Two other replies recover three and five findings respectively. Across the eight replies, the new validator retains 54 findings, up from 38. No private prompts, replies or descriptions were saved in the repository. The replay validates the original replies without further model inference.
- `QT_QPA_PLATFORM=offscreen make check` passed formatting, Clippy, documentation links, module boundaries and automated Rust and Qt Quick tests with 449 passed, 76 skipped and zero failures. See `target/test-runs/run-7x6nsjve/report.json`. The initial sandboxed `make test-quick` hit the six existing macOS accounting failures, which passed in the native run. The desktop debug build also passed.
- All five disposable Analyze scenarios and all four correction scenarios passed, including the missing-subject repair and fallback regression. All four live oMLX scenarios passed using the model preset from the failed trace. The live Analyze scenario published five triples across two items with two completed exchanges, two published validations and zero repairs or failures. See `target/test-runs/run-lri_9n3o/report.json`.
- Both configured backend profiles are oMLX. Live Codex was unavailable and live Ollama remains exempt. The schema alternatives were checked deterministically and through the configured oMLX model. Unrelated disposable database scenarios and full-size live runs remain outside this milestone under the [test scope](../../contribution-guide.md#test-scope-by-milestone).

## Review and follow-up validation

The review advanced the graph extraction prompt to version 15 and its output schema to version 5. Invalid event-subject strings and unusable numeric citation offsets now have bounded recovery paths. Localized event-place evidence must contain complete ASCII terms on both sides, and an ambiguous event dependency has a claim-specific repair diagnostic. The live test now checks successful publication for both items. [Review refinements](milestone-29-analyze-response-repair-architecture.md#review-refinements)

- [x] Verify missing, malformed, rejected and ambiguous event dependencies, distinct occurrences, exact quotation offsets and word boundaries. All 22 focused evidence tests passed.
- [x] `QT_QPA_PLATFORM=offscreen make check` passed formatting, Clippy, documentation links, crate boundaries and automated tests with 451 passed, 76 skipped and zero failures. See the final report `target/test-runs/run-p04utww4/report.json`. The sandboxed quick run encountered the six known macOS accounting failures, which passed in the native check.
- [x] All five disposable Analyze and four correction scenarios passed, including repair and fallback with a negative unique-quote offset. See the final report `target/test-runs/run-e7re9oxc/report.json`.
- [x] All four live oMLX scenarios passed with the previously qualified `Qwen4-35B-A3B-oQ6e-mtp:image-analysis-optimized` preset. Analyze published four triples across both items, with two completed exchanges and two published validations. The initial run on the default model ID stopped Analyze before its first inference request, while the three Describe scenarios succeeded. See `target/test-runs/run-co9pfj0m/report.json` and `target/test-runs/run-nh3szfs9/report.json`.
- [x] The final desktop debug build passed. The linker reported a duplicate Homebrew runtime search path.
- Live Codex remains unavailable and live Ollama is exempt. Full-size live runs and unrelated database scenarios remain outside M29's validation scope.
