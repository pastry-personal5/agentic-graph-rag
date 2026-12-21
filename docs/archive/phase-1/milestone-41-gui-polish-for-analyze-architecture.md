# P1-M41 — GUI Polish for Analyze Architecture

Status: Done

Reuse the Analyze view bar and desktop card styling. Extend the selected-job issue read and failure settlement paths so the Problems list and dialog can explain the cause recorded for each item.

[Overview](milestone-41-gui-polish-for-analyze-overview.md) · [Analyze architecture](milestone-15-analyze-architecture.md)

## Card layout

| View or card | Contents |
|---|---|
| New analysis · Scope | Account, **Waiting items** or **All items**, and the existing reanalysis explanation beside **All items**. |
| New analysis · AI calls | **Call limit**, **Use default**, estimated calls or the reason the estimate is unavailable, and the low-limit warning. |
| New analysis · Ready to start | Number of eligible items, **Start analysis**, and the current loading, empty, error, or queued feedback and applicable actions. |
| Analysis history · Overview | Account, item scope, current state, queued position or stop/failure reason, and valid job controls. |
| Analysis history · Progress or Results | Estimated count before work is frozen, then analyzed and total items, triples published, skipped and failed counts, and progress while relevant. Terminal jobs show the available results and outcome. |
| Analysis history · AI calls | Call usage, allowance, and the existing limit controls where the job state allows them. |
| Analysis history · Problems | Failed items for the selected job, with a bounded vertical list and one **View details** action per row. |

Use the existing `DetailCard` surface, desktop type, and dark palette. On a wide setup pane, place Scope and AI calls side by side above Ready to start. Stack them in reading order at compact widths. In history, keep Overview first, pair Progress or Results with AI calls when space permits, and keep Problems full width below. Let cards and row text wrap at narrow detail-pane widths, with the details button still visible. Use consistent padding, plain-text status labels, and one prominent start action. The history list remains beside the selected job. [Desktop GUI](../../ux-gui.md#analyzing-the-library) · [Apple HIG Boxes](../../../.agents/skills/apple-design/references/hig/boxes.md#best-practices) · [Apple HIG Layout](../../../.agents/skills/apple-design/references/hig/layout.md#visual-hierarchy)

Use `AnalyzePanes.qml` for routing, `AnalyzeSetup.qml` for the setup cards, and the Analyze path in `AnalyzeProgress.qml` for job detail cards. Reuse the history list, existing estimate handlers, `JobCalls`, and `JobControls`. Preserve account preselection from Status, the progress handoff from Jobs, and the Problems handoff when it opens an Analyze job. Keep the Index branch of `AnalyzeProgress` and the Import and Update consumers of `ViewerIssues` compatible.

## Problems and Failure details

- Show the item title or a neutral **Untitled item** label, a one- or two-line reason, and a visible **View details** button. Give the button an accessible name that identifies the item. Show the total from job data when available rather than using the number of loaded rows.
- Give the list a bounded height, a scrollbar when content overflows, and the existing **Show more** paging action when another page is available. Handle the initial load, an empty result, and a failed page request so failures never appear to disappear while data is loading. Keep surrounding cards and the dialog usable with many failures and long text. [Apple HIG Scroll views](../../../.agents/skills/apple-design/references/hig/scroll-views.md#best-practices)
- Open one window-attached, read-only **Failure details** dialog for the selected job ID and issue key. Show the item and a plain-language explanation of the recorded cause. Include the failed stage, an outcome, or a practical next step when supported by the record. Wrap long text and allow its body to scroll. Provide **Close** and Escape, restore the caller's scroll position and focus on close, and fall back to the Problems list when a refresh removes the invoking row. Close the dialog if the job or library selection changes. [Apple HIG Sheets](../../../.agents/skills/apple-design/references/hig/sheets.md#best-practices)
- Keep a job-level failure or stop reason in Overview even when there are no item issues. A completed job can show failed items, and the same dialog works while analysis continues and after the job enters history.

## Failure data

Before P1-M41, the shared issue reader exposed an issue key, the generic `analysis_failed` code, and the current item title. M41 extends that record with the cause and the title from the failed run.

- Record an optional, typed cause on the existing Analyze issue when a failed item is settled. Plan the initial causes around distinctions known at settlement, such as **Analysis input unavailable**, **Invalid AI response**, **Evidence could not be verified**, and **AI request failed**. Add a more specific category only where a typed and safe signal reaches the settlement code. Keep the existing `analysis_failed` code for counts, filtering, and older readers.
- Write the cause in the same transaction as the failed item state and existing issue. Preserve lease checks, receipts, retry behavior, and verified fallback publication. A transient retry, stale input that is skipped, or successful fallback must leave counts and issues consistent with the final outcome.
- Expose the optional cause with the selected job's paged issue data, alongside its stable issue key and display title. Retain the current job and request guards so late updates cannot attach to another job. Both the summary and dialog explanation should use the same category and translated copy.
- Save the generated title from the failed work with the issue. For existing rows, display the item's current generated title when it is available. Page live failures in settlement order so new rows can be appended without losing the reader's position.
- Read older rows and unrecognized codes as **Specific cause unavailable**. For example, the dialog can say “This item could not be analyzed. This run did not record a specific cause.” Preserve any available item identity after reopening. Use app-authored explanations and approved typed metadata. Exclude raw provider text, prompts, model outputs, credentials, filenames, and local paths. [Owner-approved constraints](../../product-behavior.md#owner-approved-constraints) · [Diagnostics](../../user-guide.md#diagnostics)

## Trace logging

- Use the existing app log and TRACE setting. Emit structured Analyze events with an outcome, stage, and stable reason code. For an item failure, use the same typed cause that supplies the Problems summary and dialog, with an explicit unknown code when the stage cannot establish a cause. For a job failure or a blocked stop, use the queue's typed reason and distinguish `job_failed` from `job_blocked`. Include the process-local AI call ID where it is available so an owner can match the event to an existing `ai_backend` trace.
- Emit final-outcome events from the workflow or worker boundary once the corresponding transition commits. Keep log delivery outside the transaction and use the committed outcome to avoid duplicates on receipt replay. Skip final item failure events for retryable attempts, skips, and successful fallback publication.
- The library job store supplies these events after commit. A metadata edit on a stopped job does not count as a new blocked transition. An AI call ID can accompany settlement in the same process and is kept out of the library record.
- Emit a committed `response_rejected` or `response_validated` event for every evaluated reply, including repairs and successful fallback publication. Report the response source and original and retained byte counts, input count, repair status, and the resulting publication action. For invalid replies, report the actual validation rule, JSON error category and location where applicable, claim and citation positions, known missing keys and unexpected-key count, controlled predicate/type values, field types and byte lengths, and relative input references and field codes. A validated reply reports the verified finding and mismatch counts.
- Allow only diagnostic codes, approved counters, and process-local correlation values in the trace fields. Exclude item titles, account identifiers, filenames, paths, credentials, prompts, evidence excerpts, and raw backend messages. Use the existing bounded writer and retention settings. At implementation time, document how to enable TRACE and find the Analyze events. [Application diagnostics](milestone-03-scaffolding-architecture.md#application-diagnostics) · [User guide diagnostics](../../user-guide.md#diagnostics)

## Delivery and verification

1. Confirm which typed causes reach each terminal Analyze failure path. Implement and verify persistence, the desktop read contract, and TRACE events with distinct failure categories and a preexisting generic issue. Use synthetic failures to verify reason matching, log filtering at INFO, and privacy of trace fields.
2. Compose the setup and job detail cards. Check the existing setup and history entry points and the Index view that shares the progress component.
3. Add the bounded list and per-row dialog. Exercise many issues, long titles and explanations, paging, a live refresh, and switching jobs in a synthetic library.
4. At implementation time, use the focused `qml-analysis`, `qml-index`, and `db-analysis` suites, the desktop build, QML lint, and `make check`. Cover paging beyond the first page, dialog targeting and focus return, persistence, and retry or receipt replay. Verify the rendered cards, scrolling, and dialog through the macOS Peekaboo workflow at normal and narrow detail widths. Apply the project validation exemptions. [Required validation](../../contribution-guide.md#required-validation) · [GUI verification](../../contribution-guide.md#gui-verification-with-peekaboo)
