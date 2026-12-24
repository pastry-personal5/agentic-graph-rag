# P2-M6 — Import Activity and Statistics Architecture

Status: Done

Reuse the current recent-list component, import activity query, exchange log and window scaffold. The plan adds no dependency and no library schema version. [Overview](milestone-06-import-activity-statistics-overview.md)

## Recent dialogs

Rework [RecentImportList.qml](../../../qml/RecentImportList.qml) from a collapsible pane into a button that owns a modal overlay `Dialog`. Keep its entries, signals, row delegate, error text and **Clear all** confirmation. Remove the `expanded` state and the disclosure button.

```text
 [ Recent Accounts… ]
 ┌──────────────────────────────────────┐
 │ Recent Accounts                      │
 │ [trash] Clear all            [Close] │
 │ ──────────────────────────────────── │
 │ alice                        [trash] │
 │ name@example.org             [trash] │
 └──────────────────────────────────────┘
```

- [ImportSetup.qml](../../../qml/ImportSetup.qml) keeps its two instances and handlers. Close the dialog after `chosen`. The folder check then reports errors in the card, as it does now.
- Move the folder refresh action into the dialog, so a failed read can be retried there.
- Follow the parent, focus and Escape handling of [ImportHistoryDeleteDialog.qml](../../../qml/ImportHistoryDeleteDialog.qml). After closing, return focus to the button, or to the account field after an account is chosen.
- Today, removing a row or closing the confirmation moves focus to the disclosure button. Its replacement sits behind the modal dialog, so move focus to **Close** instead.
- Keep the dialog open while a removal is saving (`busy`), with its actions disabled. Close it when `available` turns false. The confirmation keeps its current rule of closing in both cases.
- Update the two help texts that name the old lists.

## Matching photo and text

**Cause.** `import_activity` in [imports.rs](../../../crates/library/src/imports.rs) reads two unrelated items. `latest_photo_source` is the last photo of the last committed batch. `latest_description` is the last item described. The [import runner](../../../crates/workflows/src/import/runner.rs) commits a batch and then describes it, so the photo jumps to the end of the batch while the text works through it.

**Fix.** Return one subject from the query:

1. The item behind `latest_description`, with the existing fallback to the newest generated text of the job.
2. Otherwise the latest imported photo, with the existing receipt and legacy fallbacks, and no text.

Return the subject's `browse::row_fields()` with its text in one read, so the two cannot differ. `ImportActivity` keeps its `photo` and `text` fields. `photo` can now be a video row, which uses its poster thumbnail. Also return the key of the `AGRSource` the item came from, which **Activity Details** needs to find the original. Generated text stores it as `source_key`, and the photo fallback already starts from it.

In [ImportRecentActivity.qml](../../../qml/ImportRecentActivity.qml), hold the whole pair in `shown`. Drop the “From another photo” line and the help text that explains the mismatch. The controller's stale-reply checks already cover both parts. After a removal, `refresh_reports` in the [job controller](../../../src/job_controller.rs) already clears the pair and loads it again, which also releases a held one. **Activity Details** must clear and reload its item, and drop its staged original, on the same call. `RecentImport::show` replaces the registered thumbnail with each result, so a held photo that has not finished loading would fail. Keep the held thumbnail registered until the card releases it.

## Parallel requests

`WORKERS` in [tasks.rs](../../../crates/domain/src/jobs/tasks.rs) is fixed at 2 and sets both the number of worker threads and the lease size (`WORKERS * 4`). Describe and Analyze share this dispatcher.

- **Dispatcher.** Replace the constant with a `workers` field on `Dispatcher`, used in both places. [Describe](../../../crates/workflows/src/describe.rs) and [Analyze](../../../crates/workflows/src/analyze/workflow.rs) both pass the setting, as they already do with `throttle`.
- **Range.** Allow 1 to 4. The connector runs at most four requests at once per backend profile. More would wait in its queue and be returned unsent after 30 seconds.
- **Setting.** Store `parallel_requests` in `Preferences` with one appended migration: an integer column with a default of 1 and a check for 1 to 4. Add a setter to the settings controller. Add a row with a `ComboBox` of the four values to [SettingsThrottling.qml](../../../qml/SettingsThrottling.qml), below **Sleep interval**. A fixed list needs no input error. When a save fails, return to the saved value and show a message as the sleep interval does.
- **When it applies.** Both workflows load the preferences when they start. Describe starts again for each batch, so a change reaches a running import at its next batch. Analyze starts once per run, so a change needs a new or resumed job. Neither needs more code.
- The call limit needs no change, because each request reserves its call in a transaction.

## Statistics

| Value | Source |
| --- | --- |
| Counts, problems, call use and limit | The opened job, already in the controller |
| Time since start | `started_ms` to `settled_ms` or now. It includes time spent stopped. |
| Import speed | Entries processed that weren’t already in the library, divided by their share of a new `importing_ms` total |
| Titles and descriptions speed | Distinct items with a completed response divided by the time at least one request was running |
| Recent speeds | The same two ratios over the batches committed, and the requests ended, in the last 1, 5 and 15 minutes |
| Speeds with sleep | The same ratios, with the time in which the import only slept added to both |
| Average sleep interval | All sleep of the job divided by its distinct items with a completed response |
| Pace | The inverse of the session speeds without sleep, and the newest batch, item and response |
| Response time, sizes and tokens | Describe requests and responses of this job in the exchange log |
| Backend, model and effort | The profile saved with the newest running request of this job, or the newest request when none is running |
| Estimated time remaining | See **Time remaining** below |

- **Import timing.** Measure each batch from its start until just before its commit, and add the time to `importing_ms` in that commit, so a replayed batch counts once. Checking the export is not included. This is an optional property on `AGRImport`. Set it to 0 when the session is created and only add to an existing value. An import that began before the property existed then stays without one, even after a resume, and shows “Not recorded”. Confirm that library inspection accepts it without a schema version.
- **Batch times.** Each batch receipt also saves `took_ms` and `committed_ms`, both optional, in the same commit. The recent import speeds and the latest pace add up those receipts. The receipt key starts with the import ID, so its unique index finds them without a new index or schema version.
- **Overlapping requests.** With [parallel requests](#parallel-requests), adding up response times would count the same seconds more than once and show a speed that is too low. Merge the intervals between each request's `captured` time and its final record's, and divide by the merged time. **Response time** and **Output tokens per second** stay per request. In a recent period, count time only from the last request that ended before it. Otherwise a parallel request that started earlier brings in time whose other requests are not counted, and the speed is too low.
- **Sleep.** After each sent call, the dispatcher reports how long it slept through `Provider::slept`, also when that is zero, so a call without sleep differs from one logged before sleep was. The log keeps it as a `slept` event of the same run, so it expires and is removed with the request. The figures merge the sleep with the request intervals and subtract the request time, which leaves out sleep that overlaps another request. A period that began before the log's seven days has no speed with sleep, because `importing_ms` and the batch receipts outlive the log.
- **Time remaining.** Add two parts:
  - Entries left × import time per entry.
  - Items still to describe × time per item, which is the merged time of requests and sleep. These are the job's unfinished photo and video tasks, without frame tasks, plus the positions in `AGRImport.text_positions` from the cursor on. The runner saves those positions each time it opens the export: the first entry of each digest that has no current text in the library. A share of the processed entries can't be used instead, because an export that was partly imported before starts with entries that need no text and ends with entries that all do. Without the waiting tasks, the estimate would reach zero while the last batch, up to 50 entries, still waits for text. Scale this part from the average response and logged sleep per request to the average response and its `Throttle::pause`, because the setting can change. Adding the whole pause to the request time instead would count it again when parallel requests run during each other's sleep.
- **AI figures.** Add one aggregate read to [exchanges.rs](../../../crates/ai/src/exchanges.rs), filtered by library, job and the two Describe stages. Averages use records of kind `response` with status `Completed`. Text and image sizes come from the `bytes` of each request part, response size from the response text, and response time from `timings.total`. Tokens come from `usage`, where either value can be missing. Output tokens per second divides output tokens by response time over the requests that reported output tokens. Return numbers and profile labels only. Prompt and reply text stay in the store.
- **Working or Idle.** Working means the job is running and any of its requests has neither a final record nor a settlement event. Checking only the newest request would show Idle while an older one still runs. Compare the lease generation saved in the request's `context.binding` with the job's generation, so a request interrupted by a crash does not count after a resume.
- **Read cost.** `Store::write` takes the lock that recording uses and syncs to disk, and the existing reads go through it. Use a read-only transaction instead, so an open window never slows an import. The figures need the JSON of every request, so refresh them on the same triggers as **Recent Activity**, at most once a second. Check Working or Idle once a second. Advance the elapsed time in QML. Measure the aggregate with 100,000 logged requests. If one read takes more than 100 ms, keep running totals and add only the responses logged since the last read.
- Read on the job worker, never the GUI thread, and only while the window is visible.

## Activity Details

- Add the existing `Browse` details read for the item the window shows: capture date and origin, place and attribution, format, dimensions and accounts. Generated text already records its backend, model and creation time. The remaining **Timing** and **Inference** values come from the exchange log.
- **Request shown.** Read the request and response of the attempt that produced the saved text. A photo's generated text keeps it as `attempt_id`. A video keeps one per frame on its `AGR_OBSERVES` links, so add those up. An earlier failed or rejected attempt must not supply the numbers.
- **Already logged.** The reasoning effort, image dimensions, and text and image `bytes` are in the request. The output text, `usage` tokens and `timings.total` are in the response. If any frame of a video lacks a token count, show “Not recorded” instead of a partial total.
- **Photo conversion time.** This is new. Time the `render_original` call in [describe.rs](../../../crates/workflows/src/describe.rs). The native call already reports whether it reused the original bytes, so return that in `PreparedPhoto`. Carry the duration and the reused flag on `Call::Photo` and add both to the logged request. The flag means “Not needed”, and a request without either field means “Not recorded”, so older records still read. The duration excludes copying the file out of the export. It includes decoding, because the adapter decodes, resizes and encodes in one call.
- **Finding the original.** The library already stores this for every import, so nothing new is saved. The item's `AGRSource` has the `path`, `bytes`, `digest` and `locator`, and is deleted when the item is removed. For a folder, `path` is the file's path in the export. For an archive, the last part of `locator` is the entry number, and the part before it is the archive's digest, not its name. The job's saved selection has the current folder or archive paths.
- **Reading it.** `Source::open` hashes the whole export, which is too slow for one photo. Add a single-file read to the [Takeout source](../../../crates/takeout/src/source.rs) with the same path safety and limits:
  - A folder uses `service_parent` and `open_inside`.
  - An archive tries each selected part and takes the entry whose number and path both match. A ZIP part needs only its central directory. A TGZ part is read from its start up to that entry.
  - Archive readers use `BlockFile`, which hashes the whole part first. Let it open without that scan for this read only.
  - Accept the file only if its digest matches the `AGRSource`. This also replaces the skipped archive check.
  - Run it on its own cancelable worker, so it never delays the import, and cancel it when the shown item changes.
  - Measure a photo in the last part of a multi-part TGZ export. If searching the parts is too slow, save the archive names by digest on `AGRImport`, once per import, and open the right part directly.
  - Measured on 2026-12-24 at about 500 MB/s (see the overview's evidence). Instead of saving archive names, the worker remembers which file held each part it has read. The first photo of a part can still need a search through the earlier files, and later ones open the right file directly. This also works for imports made before this milestone.
- **Showing it.** Copy the verified file into the private staging folder and decode it with the native media adapter, which already handles every import format. Use `render_photo` in [the media adapter](../../../crates/media/src/lib.rs), which already takes the longest side, pixel limit and output size, through a new `MediaDecoder` method. Decode at the fitted size first, in screen pixels, and at full size only when the owner zooms. Its output size must fit a full photo, because the renderer shrinks an image that doesn't fit, and actual size would then be wrong. Encode as JPEG unless the original bytes are reused. Accept photos with up to 8,192 × 8,192 pixels in total, the larger of Describe's two limits, and keep the preview for a larger one. Shrink a panorama whose long edge exceeds the graphics texture limit to that limit. Keep one original at a time, and delete the staged file when the item changes, the window closes or the library closes. This follows the [architecture's rule](../../software-architecture.md) to keep full-size input transient. The current provider in [browse_images.cpp](../../../src/browse_images.cpp) accepts only small JPEG thumbnails, so originals need their own registered path.
- **Setting.** Store `show_original_photos` the way `look_up_capture_places` is stored: a `Preferences` field that defaults to true, one appended migration in [preferences.rs](../../../crates/ai/src/preferences.rs) with a default of 1, and a setter in the settings controller. Put a `Switch` styled with the app palette in [SettingsImport.qml](../../../qml/SettingsImport.qml), with the same disabled and failed-save handling as the checkbox there. When it is off, use the same single-file read but limit decoding to `DESCRIBE_SIDE`, so there is one path for both. This saves memory and decoding time. It still reads the photo from the export, so an unavailable export shows the preview in both modes.
- **Zoom.** Put the image in a `Flickable` with a `PinchHandler` and a double-tap that switches between fitted and actual size. Actual size means one image pixel per screen pixel, so divide by the screen's pixel ratio. A photo smaller than its area stays at actual size.
- **Previous, Next and Latest.** Read the neighboring generated text of this job by `created_ms` and ID, one item per request. `AGRGeneratedText` has no index on `job_id`. Start from the job's finished tasks, which are indexed, and match each description by ID, because it equals the task key. Measure the query on a 100,000-item import before relying on it. The window keeps its own item and following state, and starts from the item shown in **Recent Activity**.

```text
 ┌────────────────────────────────────────────────────────┐
 │                    [ Previous ] [ Next ]    [ Latest ] │
 │ ┌─────────────────────────────────┐ ┌────────────────┐ │
 │ │                                 │ │ Capture date   │ │
 │ │                                 │ ├────────────────┤ │
 │ │                                 │ │ Place          │ │
 │ │   Photo (fit, zoom, scroll)     │ ├────────────────┤ │
 │ │                                 │ │ File           │ │
 │ │                                 │ ├────────────────┤ │
 │ │                                 │ │ Timing         │ │
 │ │                                 │ ├────────────────┤ │
 │ │                                 │ │ Inference      │ │
 │ └─────────────────────────────────┘ └── scrolls ─────┘ │
 │ ┌────────────────────────────────────────────────────┐ │
 │ │ Title and description                              │ │
 │ └────────────────────────────────────────────────────┘ │
 └────────────────────────────────────────────────────────┘
```

- Put the photo and a `ScrollView` of cards in one row, with the text card below it. The photo takes the extra width and height when the window grows.
- Reuse [ResizeDivider.qml](../../../qml/ResizeDivider.qml) for both splitters: a horizontal one above the text card that sets its height, and a vertical one right of the photo that sets the column width. The column is on the right, so negate its range and value, as the inspector divider in [GraphWorkspace.qml](../../../qml/GraphWorkspace.qml) does.
- Give the photo, column and text card minimum sizes of 360, 280 and 120 points. Limit the sizes in use to the current window, and keep the saved sizes unchanged when a smaller window limits them.
- Scroll a long description inside the text card, as `ImportRecentActivity` does.
- When the item changes, return both scroll areas to the top.
- **Saved layout.** Add the geometry of both windows, the text card height and the column width to [LayoutSettings.qml](../../../qml/LayoutSettings.qml), which already stores the main window's layout in `layout.ini`. Share its connected-screen check and its rule that full screen never becomes the saved size. Save a window's geometry only while it is visible, so its hidden startup state never overwrites the saved one.

## Windows

- Add `ImportStatistics.qml` and `ImportActivityDetails.qml` on `ScaffoldWindow`, which defaults to a visible window of at least 1500 × 900. Start both hidden, with minimum sizes of 720 × 480 for **Statistics** and 900 × 640 for **Activity Details**. Reuse `ProgressCard`, and register both files in `build.rs`.
- Create them in [MainWindow.qml](../../../qml/MainWindow.qml) beside `SettingsWindow`, so they outlive the **Import progress** pane when the owner opens another destination. Close both in the main window's closing handler, after its check for an open file picker.
- Follow the `SettingsWindow.open()` pattern: show once, then raise. Both follow the opened import and show an empty state when there is none.
- Put **Statistics** and **Activity Details** at the right end of the **Import progress** heading row.

## Delivery order

1. Matching photo and text: query, controller, card and tests.
2. Recent dialogs.
3. Parallel requests: dispatcher field, preference and setting.
4. Statistics: import timing, aggregate read, window.
5. Activity Details: details and neighbor reads, window, splitters and saved layout.
6. Original photo: single-file read, full-size display, zoom and the setting. Measure the TGZ read before building the display.
7. Native verification, evidence and the owner's review.

Give each step its own commit with its tests and doc updates. Before writing QML, read the [required skills](../../../AGENTS.md#required-skill-usage).

## Validation

- **Rust.** Extend the activity tests for the pairing cases in the checklist. Test the aggregate read with known sizes and timings, two overlapping requests, an expired log, an unfinished request, a request from an earlier run and an empty job. Scripted backends log `fixture_response` records without timings or tokens, so write `response` records to the log directly in these tests. Test the time remaining during the last batch and with a pause between calls. Test the per-item timing and size read for a photo, a retry and a video, and the conversion time for a converted and a reused original. Test that a replayed batch adds its time once, that a resumed older import stays “Not recorded”, and the order and ends of Previous and Next. Test the single-file read for a folder, multi-part ZIP and multi-part TGZ, a changed or missing file, a missing part, an unsafe path, cancellation, and cleanup of staged files. Test both preferences migrations, their defaults, and the size limit when original photos are off. Test that the dispatcher never exceeds 1 and 4 workers and reaches 4, that a stop ends all of them, and that the call limit holds at 4. The existing tests in `tasks_tests.rs` that wait for two requests at once need two workers, so set two there.
- **Qt Quick.** Update the recent-list and recent-activity cases in `tst_ImportJobs.qml` and the `StubJobs` data. The current cases open the lists through their `Disclosure` controls. Cover both dialogs with their focus and Escape order, the held pair, both windows and their empty states. Extend the layout test in `tst_MainWindow.qml` with the Activity Details splitters and geometry, including a missing screen and invalid saved sizes. Cover the new switch and the parallel requests list in `tst_Settings.qml`.
- **Suites.** Use `qml-import`, `qml-settings`, `qml-shell`, `queue`, `preferences`, `ai-adapter`, `source`, `media` and `rust-desktop` while iterating. Finish with the full automated check and `db-import`, `db-receipts`, `db-describe`, `db-analysis`, `db-history` and `db-removal`. Add `db-upgrade` if inspection rules change.
- **Native.** Run the `native` suites, then check both dialogs and windows with disposable data through the helper in [test_native.py](../../../scripts/test_native.py). Scrolling, dragging the splitters, pinching and moving a window to another screen need the real mouse or trackpad. Ask the owner once, before starting, for all of them.

## Documentation to update

[User guide](../../user-guide.md), [UX terms](../../ux-terms.md), [information architecture](../../ux-information-architecture.md), [GUI requirements](../../ux-gui.md) (recent lists, Recent Activity and the smaller window minimums), [settings layout](../../ux-settings-information-architecture.md), [software architecture](../../software-architecture.md) (preferences schema version 9 after both new settings, the new logged fields and the single-file read) and the recent-list and Throttling text in [product behavior](../../product-behavior.md), each with the change it describes.
