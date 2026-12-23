# P2-M3 — Import and Update Progress Architecture

Status: Done

Keep Import History's job list and redesign the selected job pane. For foreground **Update library**, feed the slideshow bar and the matching Update history entry from the same live session progress.

## Affected components and interface

- `crates/workflows/src/import/runner.rs` publishes phase and import progress after durable batch commits and as descriptions settle. Keep the cursor and current phase together so a complete entry bar does not imply that the job has finished.
- `crates/domain/src/jobs/` carries the typed progress snapshot and notifications. Use the existing import progress and `UpdateCheckpoint` fields where they express the durable state; add a field only when existing state cannot represent a user-visible requirement.
- `crates/library/src/imports.rs`, `crates/library/src/describe.rs` and `crates/library/src/updates.rs` provide bounded, provenance-aware reads and committed update checkpoints. Keep storage reads off the GUI thread and use current records rather than reconstructing state from activity messages.
- `src/job_worker.rs`, `src/job_worker/foreground.rs`, `src/job_controller.rs` and `src/library_controller.rs` route worker snapshots to the selected job and active foreground session. Tag requests and replies with library opening, job or session ID, and run generation. For Update, also reject checkpoints older than the latest accepted `step`.
- `src/viewer_controller.rs` publishes active playback state independently from the selected Update history row. A history selection changes the detail pane; it must not retarget the slideshow bar.
- `qml/ImportHistory.qml`, `qml/ImportProgress.qml`, `qml/UpdatePanes.qml`, `qml/UpdateProgress.qml` and `qml/SlideshowBar.qml` present the snapshots. Reuse `InfoHelpButton`, `ImportDuplicates`, `ViewerIssues`, and existing job controls where their current contracts fit.

Return import progress, report availability, latest eligible photo identity, latest saved title and description pair, and their source identity in one bounded progress snapshot where possible. Resolve the thumbnail through the existing private thumbnail path. Keep report pages independently pageable. Snapshot reads may arrive after newer notifications, so apply replies only to the library and selection they were requested for and only when they do not regress accepted progress.

## Selected job pane

| Card | Contents |
| --- | --- |
| **Progress** | Account, current phase, committed entry bar and count, and compact Added, Already in Library, Skipped and Problems counts. Surface any stop or failure reason next to the relevant actions. Keep Stop, Resume and recovery controls in the card footer. |
| **Recent Activity** | A **Latest Photo** thumbnail above its capture time when known. Beside it, show **Latest Generated Text** with the wrapped title and compact description. When the text belongs to another item, identify its source by generated title, then capture time, then media type. Do not show a filename or source path. |
| **AI Usage** | Calls used and the current limit, descriptions written, description failures and the existing limit controls when available. On completion, show the waiting-for-analysis count and **Go to Analyze** when applicable. |
| **Problems** | Group issue details and their page controls in a compact, scrollable card. Keep stop reasons and recovery actions visible in Progress. |
| **Duplicates** | Group copy details and their page controls in a matching compact, scrollable card. |

At wider content widths, put Progress and AI Usage in the left column and Recent Activity in the right. When the list divider narrows the detail pane, stack Progress, Recent Activity, AI Usage and the reports. Keep the account and job state at the top. Put export source and start time in compact job details. Use the project’s dark Fusion palette, raised neutral card surfaces, thin borders, 10 px radius and 16 px padding. Use the macOS system font with 18 pt card headings, a 14 pt title in Recent Activity and a 12 pt description that can scale up. Give the description a readable measure and aim for the project’s 7:1 small-text contrast target. Keep color on the progress bar, actionable controls and focus.

```text
Wide                                  Narrow
┌──────────────┐ ┌─────────────────┐  ┌─────────────────┐
│ Progress   ⓘ │ │ Recent Activity ⓘ│  │ Progress      ⓘ │
│ Phase  Count │ │ Photo  Title    │  ├─────────────────┤
│ Bar  Actions │ │        Text ↕   │  │ Recent Activity ⓘ│
├──────────────┤ │                 │  │ Photo           │
│ AI Usage   ⓘ │ └─────────────────┘  │ Title / Text ↕  │
└──────────────┘                      ├─────────────────┤
  Reports below                       │ AI Usage      ⓘ │
                                      └─────────────────┘
                                        Reports below
```

Use the retained thumbnail at its original aspect ratio in a fixed preview area. Give the description about 140 logical pixels of vertical space with an as-needed scrollbar. Wrap and keep the full text selectable. Make the scroll area keyboard-focusable and let the surrounding pane take over at the ends of the description. When a newer result arrives during active reading, offer **Show latest** and preserve the displayed text and scroll position until selected. Reset the reading state on a job switch. [Project GUI style](../../ux-gui.md#dark-appearance) · [Apple HIG typography](../../../.agents/skills/apple-design/references/hig/typography.md#ensuring-legibility) · [Apple HIG scroll views](../../../.agents/skills/apple-design/references/hig/scroll-views.md#best-practices)

## Problems and Duplicates cards

Place the two report cards below the main progress cards in Import History and Update history. Use side-by-side cards when the detail pane gives both lists comfortable reading width. Stack **Problems** above **Duplicates** when space is tight. Group failures and notices under Problems. Under Duplicates, keep confirmed and likely copies distinct where both reports apply. Keep each card heading and available count above its scrolling list.

Use 11 pt system text for report rows, secondary labels and paging controls. Use 14 pt semibold card headings. Let the font and rows grow for larger text settings and wrap long entries. Keep control hit areas comfortable and aim for 7:1 contrast for small report text. Use the same neutral card surface and border as the other progress cards.

Let each report list grow with its content up to 240 logical pixels at the default text size, then scroll vertically with its own scrollbar. Keep **Show more** with the corresponding list and append its next page without moving the visible row or keyboard focus. Support keyboard focus in each list and hand scrolling back to the outer pane at either end. Preserve existing report visibility and empty states, and retain the current page and scroll position when live progress triggers a report refresh.

## Information overlays

Reuse the existing `InfoHelpButton` with the circled information PNG at standard and Retina resolutions. Check the glyph at 16 logical pixels in a 30 × 30 button and refine the bitmap only if it needs more contrast or sharper edges. Put it in the heading of Progress, Recent Activity and AI Usage. Give each a specific tooltip and accessible name.

Click opens a compact, nonmodal overlay anchored to the button. Show one at a time and dismiss on Escape, an outside click, or a second click on the same button. Keep the overlay inside the pane and restore keyboard focus to its button after Escape. Explain what the entry bar measures, when a description appears, and how the AI call limit works. Keep warnings and required actions visible on their cards. [Apple HIG popovers](../../../.agents/skills/apple-design/references/hig/popovers.md#best-practices)

## Progress and preview data

- Publish each durable batch cursor and its committed entry counts immediately after the batch commits, before starting Describe or other follow-up work. Once the total is known, label the bar **Entries processed** and keep the value visible during Describe and verification. Keep the phase label visible when the bar fills. During inventory checking, use the same bar location with an indeterminate value. During Describe, publish each successfully saved title and description pair promptly. Keep successful descriptions and failed items as separate counts. Carry state and counts through the existing job notifications.
- Interpret **Latest Photo** as the newest photo entry in the selected job's committed import order, independent of which entry most recently completed Describe. Use its current local thumbnail when present; show a placeholder when it is absent. Keep the previous photo when a later committed entry is a video. Show an explicit empty preview before the first photo entry.
- Read **Latest Generated Text** from the newest title and description pair saved by this import, whether for a photo or video. Read and display that pair as one result. If its source differs from the thumbnail, identify it by generated title when present, otherwise capture time when known, otherwise **Photo** or **Video**. Show **No title or description generated yet** before the first saved pair, and preserve the latest saved result while work on another item is pending or fails.
- Read the two results from the selected job's import and description provenance. Prefer existing durable records. Return one bounded snapshot through the job worker and keep reads off the GUI thread. Discard superseded replies using library opening and selected job identity, and do not let a read overwrite a newer progress notification. Clear the preview on job or library changes and invalidate removed items. Reuse existing thumbnail access and keep original files and intermediate model text out of the preview. Save each batch's ordered photo source keys with the receipt and the last source key with the import checkpoint. This allows a reused photo to appear in the right run and lets the preview fall back to a surviving photo after removal. Older receipts can fall back to recorded Describe task positions when available. A title and description pair can use its existing publication provenance even if an older job lacks the latest-description pointer.

## Live Update library progress

Previously the selected progress pane reread the session and reloaded issue and copy reports after each slide. The slideshow bar used that same history selection for its counter. Post-commit events now carry the checkpoint directly so a slow report read or a change in history selection cannot delay the count.

- Carry the committed `UpdateCheckpoint` from the runner's post-commit callback through the job worker to the controller. Publish its `step`, `added`, `matched`, `failed` and `suppressed` counts to the active session and matching history detail. `Visited` is the durable processed-slide count (`step`), including added, matched, suppressed and committed failed items. Show `failed` as a subset count, not as additional visits. Publish before Describe or the slideshow dwell. Initialize from the persisted checkpoint when resuming and reconcile terminal state and call counts from the persisted session when stopping, failing or completing.
- Bind slideshow status and **Visited** to the active session identity, independently from the selected history row. Selecting a different row changes only the detail pane. Seed that pane from the latest accepted checkpoint when reopening the running session. Scope progress and playback updates to library opening, session ID and run generation. Reject a lower `step` within that run, and ignore delayed replies that would replace newer progress or a terminal state.
- In the slideshow bar, use **Visited** for the processed-slide count. In Update history, show the same count with Added, Matched, previously removed and issue counts. Keep phase visible during downloads, saves, Describe and pauses. Use an activity indicator while work is active because the total is unknown. Hold committed counts steady during waits and pauses; update playback state separately for downloading, saving, playing, pausing, paused and stopping.
- Refresh issue and copy reports separately on relevant changes and at settlement. Coalesce repeated refreshes and retain the visible page while fetching. Keep stop reasons, recovery actions and verified checkpoint rules from the [Update library design](../phase-1/milestone-10-update-library-architecture.md#interface).

## Validation sequence

Use `make test-list` and select the affected database suites from `db-import`, `db-describe`, `db-history`, `db-update` and `db-receipts` according to changed paths; do not run unrelated suites. Run the applicable Qt Quick desktop suite and build/lint commands from the [validation guide](../../contribution-guide.md#qt-quick-validation).

First verify committed entry and description updates with a scripted Takeout fixture. Include a slower Describe call, a reused photo, mixed photo and video results, and a switch between jobs and libraries. Confirm the entry bar can be full while Describe or verification remains active, that failed descriptions do not increment the successful description count, and that the latest text source can differ from the latest photo preview. Then verify card layout, overlays and the scrollable description in Qt Quick, including a result arriving during reading. Finish with Peekaboo at wide and minimum window sizes on a synthetic library and record any blocked coverage.

Use multi-page Problems and Duplicates fixtures to check that each card scrolls independently, reports stack at the minimum content width, long labels wrap at larger text sizes, and paging or a live refresh preserves the visible row.

Use the scripted foreground slideshow to check counts while Describe, a download or report loading is held open. Include added, matched, failed and previously removed slides; pause during a download; switch between old and running history entries; and stop and resume. Verify the slideshow bar stays bound to the active run, both views show each committed checkpoint before the next step, stale reads cannot regress it, and terminal counts agree with the saved session. Exercise the same live transitions in the native app with a synthetic fixture.
