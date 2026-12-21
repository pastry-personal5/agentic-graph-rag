# P1-M41 — GUI Polish for Analyze

Status: Done

Organize **New analysis** and the details of ongoing and past analyses into cards. Make each failed item easy to scan in a scrollable **Problems** card and give it a **View details** button that opens its failure explanation.

[Architecture](milestone-41-gui-polish-for-analyze-architecture.md) · [Phase 1](phase-1.md#p1-m41--gui-polish-for-analyze)

## Scope

- **New analysis** uses **Scope**, **AI calls**, and **Ready to start** cards. Place account and item choices together, budget and estimate feedback together, and the eligible count and start action together.
- **Analysis history** remains the entry point for ongoing and past analyses. Group the selected job into **Overview**, **Progress** for unfinished jobs or **Results** for terminal jobs, and **AI calls**. Show status and available controls near the top.
- **Problems** appears below those cards when the selected analysis has item failures. Every row shows the affected item, a short reason, and **View details**. The read-only **Failure details** dialog explains what happened, what the job saved or left pending when known, and what the owner can do next when applicable. For older failures with only a generic record, explain that the specific cause was not recorded.
- **TRACE diagnostics** record the stage and reason for item failures, job failures, and stops caused by a blocker. Item failure entries use the same cause shown in Problems. [Trace logging plan](milestone-41-gui-polish-for-analyze-architecture.md#trace-logging)
- Preserve queue controls, existing entry points, reanalysis semantics, and the distinction between job-level stops or failures and individual failed items.

[Analyze workflow](milestone-15-analyze-overview.md) · [Existing Analyze navigation](milestone-39-gui-polish-architecture.md) · [Job states](../../product-behavior.md#jobs-and-the-job-queue)

## Completion checklist

- [x] New analysis cards keep the correct account, item scope, estimate, call limit, warnings, empty states, and start action visible and usable.
- [x] Queued, running, stopped, done, failed, and canceled analyses show the appropriate cards, counts, reasons, and controls. History and existing progress links open the intended job.
- [x] In an analysis with enough failures to exceed one page, the Problems list scrolls within its card, exposes more rows, and keeps the short reason and **View details** reachable for each row.
- [x] Opening details for two different rows shows the matching item and recorded cause every time. Closing the dialog returns focus to the invoking row or the Problems list if that row is gone.
- [x] New failures retain distinct, safe explanations when revisited in history after reopening the app. Legacy and unknown failures have an honest fallback. A successful retry, a successful zero-triple result, and a skipped item never gain a failure row.
- [x] With TRACE enabled, deterministic item failures report the same causes used by the Problems rows. Private fixture values stay out of the log, and TRACE entries are filtered at INFO.
- [x] Confirm job failure and blocked-stop events in the app log and verify that replay of a failed item receipt adds no duplicate TRACE event.
- [x] Record applicable automated, disposable Neo4j, desktop build and QML lint results.
- [x] Verify rendered Analyze cards, failure details, and Problems scrolling with synthetic data in native Peekaboo harnesses at wide and compact widths.

## Verification evidence

- `QT_QPA_PLATFORM=offscreen make check` passed with 401 automated checks passed and 72 skipped. Analyze Qt Quick coverage includes a compact Problems list with 101 rows, page retry, unknown-cause text, a long scrollable explanation, dialog focus return, and call-limit drafts across job changes. The desktop controller test verifies late failure updates and retrying the same page cursor. See `target/test-runs/run-l5mekdky/report.json`.
- Offscreen Qt Quick rendering covered the setup and selected-job cards at 1500 and 480 points, including the bounded Problems list, the stopped job's call-limit controls, and the failure dialog.
- `db-analysis` passed all five disposable Neo4j scenarios. The failure fixture reopened stored records, checked distinct causes and both title formats, verified one TRACE event for a replayed failed receipt, and confirmed one job failure and one blocked stop. Private fixture text stayed out of TRACE entries, and the platform log test verified INFO filtering.
- `db-jobs`, `db-import`, and `db-removal` passed six disposable scenarios. See `target/test-runs/run-tq980fe2/report.json`. The desktop build and full QML lint passed.
- Peekaboo verified the native Analyze results pane and failure dialog using a synthetic Qt Quick harness at 1500 × 900. At a compact width of 480 points, it verified the setup cards and scrolled through a Problems list with 120 synthetic failures.
- Follow-up diagnostics for invalid replies add the validator's specific rejection rule and claim position to TRACE. Evidence tests cover the returned rule, and the platform test verifies its formatting and INFO filtering. The desktop build and `QT_QPA_PLATFORM=offscreen make check` passed with 401 checks passed and 72 skipped. All five `db-analysis` scenarios passed, including the invalid-reply diagnostic and receipt replay checks. See `target/test-runs/run-0m7ccx_l/report.json` and `target/test-runs/run-twdy4on0/report.json`. Live failure reproduction remains pending.
- Expanded response diagnostics cover citation position, JSON error location, field types and limits, received and retained response sizes, and the committed repair, fallback, publication, or failure action. The desktop build and `QT_QPA_PLATFORM=offscreen make check` passed with 402 checks passed and 72 skipped. All five `db-analysis` scenarios passed. The evidence test verifies that unknown model keys and private strings stay out of the diagnostic. See `target/test-runs/run-c_genzy3/report.json` and `target/test-runs/run-wv0mmprb/report.json`.
- The live oMLX trace on 2026-12-20 showed four item failures after successful inference, caused by a missing primary citation, a capture date cited from the description, and two unsupported predicate/type pairs. Analyze now excludes those claims, sends repair feedback, and retains verified findings through the existing fallback. TRACE records the repair rule and claim position. The desktop build and `QT_QPA_PLATFORM=offscreen make check` passed with 403 checks passed and 72 skipped. All five `db-analysis` and four `db-corrections` scenarios passed, including the expanded repair and fallback fixture. The live Ollama Analyze and photo-input scenarios passed. The separate live Describe scenario failed because only one of three expected photos was described. The original oMLX items still await a live rerun. See `target/test-runs/run-gz8cgrux/report.json`, `target/test-runs/run-8pv35g3t/report.json`, and `target/test-runs/run-3symygl_/report.json`.
