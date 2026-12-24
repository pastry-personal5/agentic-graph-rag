# P2-M6 — Import Activity and Statistics

Status: Done

Polish the Import screens at the owner's request: move the recent lists into dialogs, show a photo and text that belong together, add Statistics and Activity Details windows, and add settings for original photos and parallel requests.

[Architecture and delivery](milestone-06-import-activity-statistics-architecture.md) · [Phase 2](../../phase-2/phase-2.md#p2-m6--import-activity-and-statistics)

## Owner decisions

- 2026-12-24 — The owner requested the changes under [Scope](#scope).
- 2026-12-24 — The owner dropped automatic graph database backup and automatic Neo4j restart. The backup script, the **Upgrade library** screen and the rule that the app never stops Neo4j stay as they are.
- 2026-12-24 — In **Activity Details**, the owner placed the title and description below the photo at full width, and the metadata and other cards in a scrollable column to the right of the photo.
- 2026-12-24 — In **Activity Details**, the owner asked for a splitter above the title and description and another to the right of the photo. The app saves both splitter positions and the window position.
- 2026-12-24 — The owner added timing and inference details to the right column of **Activity Details**: photo conversion time, title and description generation time, image dimensions, prompt size and output size.
- 2026-12-24 — The owner chose these behaviors when interviewed:
  - **Recent Activity** shows the last finished photo with its text, not the photo in progress.
  - **Activity Details** shows the full original photo, fitted to the window, with zoom and scrolling. It follows new photos and has **Previous**, **Next** and **Latest** buttons.
  - AI timings and sizes older than seven days show “Not recorded”.
  - The **Statistics** window also remembers its position and size.
- 2026-12-24 — The owner added a switch under **Settings → Import** that turns original photos in **Activity Details** on or off. The factory default is on. When it is off, the window shows a resized photo.
- 2026-12-24 — The owner chose to show both tokens and bytes in **Statistics** and **Activity Details**.
- 2026-12-24 — The owner added a setting for the number of AI requests sent at once, which was fixed at 2. The factory default is 1. The owner first placed it under **Settings → Import** for Describe, then moved it to **Settings → AI backends**, next to **Throttling**, so that it covers Analyze too.
- 2026-12-24 — Only the owner can close this milestone. Keep it `Active` after every check passes, until the owner approves the results.
- 2026-12-24 — The owner reopened work on **Statistics**. **Active AI backend** has two cells to a row, output speeds show the unit “tok/s”, **Average sleep interval** follows **Pace (Latest)**, and each **Average speed** row shows both speeds with and without sleep. **Import** adds only the sleep to its time, not the AI calls, so that the difference between its two values is the sleep.
- 2026-12-24 — The owner exempted this milestone from the checks that the owner had to run by hand: trackpad pinch, and dragging both windows to another screen.
- 2026-12-24 — The owner moved the remaining native checks from [P2-M4](milestone-04-import-setup-polish-overview.md) here, because this milestone replaces the collapsible lists they cover.

## Scope

- **Recent accounts.** In **Import Photos**, replace the collapsible row in the **Google account** card with a **Recent Accounts…** button. It opens an overlay dialog where the owner selects an account.
- **Recent folders.** Replace the collapsible row in the **Takeout export** card with a **Recent Folders…** button and a matching dialog.
- **Matching photo and text.** In **Import progress**, **Recent Activity** shows the photo, title and description of one item, and keeps up with the import.
- **Statistics.** A button at the top right of **Import progress** opens a window with import counts, average speed, average request size and the active AI backend.
- **Activity Details.** A second button beside it opens a window with the original photo and the generated text, metadata and place of the same item.
- **Original photos setting.** Add the switch **Show original photos in Activity Details** to **Settings → Import**.
- **Parallel requests setting.** Add **Parallel requests** to the **Throttling** card in **Settings → AI backends**. It covers Describe and Analyze.

## Behavior

### Recent dialogs

- The top row has **Clear all** with the trash icon on the left and **Close** on the right. The list scrolls below it.
- Clicking an entry selects it and closes the dialog. A folder goes through the existing export check.
- Each row keeps its trash button. Removing an entry leaves the dialog open. **Clear all** still asks for confirmation. Escape closes only the confirmation while it is open, then the dialog.
- Clearing or removing entries keeps the current account, selected export, history, jobs and files.

### Recent Activity

- The card shows the item whose title and description were saved last. Before any text is saved, it shows the latest imported photo with “No title or description yet”.
- A video shows its poster image.
- While the owner is reading, new results wait behind **Show latest**. The photo and text change together.
- If the shown item is removed from the library, the card moves to the newest remaining one.

### Statistics

Gray section titles sit above cards with several cells in a row.

| Section | Cells |
| --- | --- |
| Import | Entries processed, Added to the library, Already in the library, Skipped, Previously removed (when there are any), Problems, Time since start, Estimated time remaining |
| Average speed (Session), (1-minute), (5-minute) and (15-minute) | Import (entries/s), Titles and descriptions (items/s), and both again without sleep |
| Pace (Session average) and (Latest) | Import (seconds per entry), Titles and descriptions (seconds per item), Output tokens per second (tok/s), Response time |
| Average sleep interval | Titles and descriptions (seconds per item) |
| Average size per request | Input tokens, Output tokens, Prompt text (bytes), Image (bytes), Output text (bytes) |
| Active AI backend | Backend, Model, Reasoning effort, Status (Working or Idle), AI calls used, Call limit, with two cells to a row |

- **Session** covers the whole import, including the runs before a stop. The 1-, 5- and 15-minute rows end now while the import runs, and otherwise when it ended, so a finished import always shows the same values. A period without finished work shows “Not recorded”.
- **Import speed and pace** count only the entries that weren’t already in the library, with their share of each batch’s time. A run or period in which every entry was already there shows “Not recorded”.
- **Pace (Latest)** shows the newest batch with such entries, the photo or video of the newest AI response with all of its requests, and that response alone for the other two cells.
- Batches imported before their times were saved don’t count toward the recent speeds or the latest import pace.
- AI averages cover the requests still in the exchange log, which keeps seven days. A value without data shows “Not recorded”.
- Input tokens cover the prompt text and image together, because backends report one total. Token values depend on the backend. Averages use only the requests that reported them. Bytes are available for every backend.
- **Output tokens per second** is measured over the whole response, including the time the model spends reading the prompt and photo. Its help text says so.
- **Titles and descriptions** speed counts finished items over the time at least one request was running, because Describe can send [several requests at once](#parallel-requests).
- **Sleep.** The app sleeps only after AI calls, as set under **Throttling**. The speeds marked “without sleep” leave that time out. The others add the time in which the import only slept, with no request running. A period without work of its own still shows “Not recorded”. **Pace** leaves out sleep.
- **Average sleep interval** divides all sleep of the import by its finished photos and videos. A video adds up the sleep after each of its frames, and parallel requests each count their own. It shows 0 when throttling is off.
- Sleep is recorded from this change on. Values that need it show “Not recorded” for earlier imports, and for periods that began more than seven days ago. An earlier import that is resumed counts only its later sleep until its older requests leave the log.
- **Estimated time remaining** covers the entries not yet imported and the photos and videos that still need text. It leaves out copies and items that already have text in the library. Previously removed items still count until the import reaches them. It is marked as approximate, appears only while the import runs, and shows “Not recorded” until there is enough data.
- **AI calls used** and **Call limit** count metered calls only, as **AI Usage** does. A help text says that local AI calls are not counted.
- **Time since start** includes time the import spent stopped.
- **Active AI backend** shows the newest request in progress. When no request is running, it shows the last one used with the status Idle.

### Activity Details

- The photo is at the top left. A column to its right holds the **Capture date**, **Place**, **File** (format, dimensions, account), **Timing** and **Inference** cards, and scrolls when they don't fit.
- **Timing** shows two durations:
  - **Photo conversion**: the time spent converting or resizing the photo for the model. It shows “Not needed” when the original file was sent unchanged, and is left out for videos.
  - **Title and description**: the time the model took for the request that produced the saved text. For a video, it is the total over its frame requests.
- **Inference** shows the backend, model, reasoning effort, when the text was generated, the dimensions of the image sent, the input and output tokens, and the prompt text, image and output text sizes in bytes. For a video, it shows the number of requests with their total tokens and sizes.
- Timing and sizes come from the exchange log, so they show “Not recorded” after seven days. Items described before this milestone have no conversion time.
- The **Title and description** card spans the full window width below the photo and the column. A long description scrolls inside the card.
- One splitter sits just above **Title and description**. It trades height between that card and the row above. The other sits just right of the photo. It trades width between the photo and the column.
- The app saves both splitter positions and the window's position and size, and restores them the next time the window opens, including after a restart. If the saved screen is gone, the window opens at its default position.
- **Original photo.** The photo opens fitted to its area. Pinch or double-click to zoom up to actual size and back, and scroll or drag to move around. A new photo opens fitted again.
- **Setting.** **Show original photos in Activity Details** is on by default. When it is off, the window shows the photo resized to at most 2,180 pixels on the long edge, the same limit Describe uses, and zoom stops at the resized photo's actual size. A change applies to an open window at once and is kept across restarts.
- The thumbnail, labeled **Preview**, shows at once while the original loads. It stays when the original cannot be read, for example because the export was moved or changed. Imports made before this milestone can show originals too. A video shows its poster image.
- A photo from a TGZ export can take much longer to load, because each archive has to be read from its start until the photo is found. While the window follows a running TGZ import, the next item can arrive before the original loads, so the preview may stay until the owner stops on an item.
- **Previous** and **Next** step through the items described in this import, in the order their text was saved. **Latest** jumps to the newest one. All three are disabled until the import has a described item. Until then, the window shows the latest imported photo with “No title or description yet”.
- The window follows new items until the owner selects **Previous**, zooms, or scrolls or clicks into the description. **Latest** resumes following. Stepping through items does not change **Recent Activity**.
- If the item in the window is removed from the library, the window moves to the newest item and follows again.

Both windows are modeless and resizable, can move to another screen, and update while the import runs. **Statistics** remembers its position and size in the same way.

### Parallel requests

- **Parallel requests** in the **Throttling** card of **Settings → AI backends** offers 1, 2, 3 and 4. The default is 1, also for existing settings, so jobs that ran two requests at once run one until the owner raises it.
- It applies to photo and video titles and descriptions, and to Analyze. Frames of one video are still sent one at a time, and Update library describes one photo at a time, so a higher number helps only when several items are waiting.
- A change is saved at once and kept across restarts. A running import uses it from its next batch. Analyze uses it the next time a job starts or resumes. The card says so.
- The sleep interval still applies after each request, separately for each parallel request.

## Out of scope

- Database backup, restart and upgrade changes.
- Stepping through items from other imports in **Activity Details**. Browse already shows the whole library.
- Playing videos in **Activity Details**.
- Statistics for Update library and Analyze.
- Separate parallel request settings for each task or backend.

## Completion checklist

- [x] Both buttons open their dialogs. Selecting, removing, **Clear all**, canceling the confirmation and **Close** behave as described and keep the current draft. Empty and error states are visible. Long lists scroll.
- [x] Moved from P2-M4: in the native app with disposable data, confirm and cancel **Clear all** in both dialogs, scroll a long list to its last row, and check that both lists show the right entries after a restart.
- [x] A photo and text from different items never appear together, including across a batch boundary, a video, a failed description, a removed item, and a switch to another import. **Show latest** holds and releases both, and a held photo stays visible after later results.
- [x] Imports with no AI backend show the latest imported photo and the empty text state.
- [x] Statistics match known counts, timings and sizes, including overlapping requests. Stopped, resumed, finished and older imports show correct values or “Not recorded”, and never a division by zero. The time remaining is not zero while the last batch still waits for text.
- [x] Speeds with and without sleep, and the average sleep interval, match a known sleep interval, also with parallel requests, with throttling off, and in imports from before sleep was recorded.
- [x] With 100,000 logged requests, refreshing **Statistics** does not delay the import or the interface. The measured time is recorded here.
- [x] **Active AI backend** shows the model and effort of the request in progress and returns to Idle when it ends or the job stops. With two parallel requests, one of them ending keeps it Working, and a request interrupted by a crash does not count after a resume.
- [x] At the minimum and a larger window size, the title and description span the full width below the photo, and the column on the right scrolls to its last card. Every Activity Details card describes the photo shown. A removed item disappears from the window.
- [x] The original loads from a folder, a ZIP and a TGZ export, in every supported photo format, during and after an import. Fit, zoom and scrolling reach every edge at actual size. An import made before this milestone also shows originals. A missing, moved or changed export keeps the labeled preview. Changing photos quickly never shows a late image.
- [x] **Show original photos in Activity Details** starts on, including after upgrading existing settings, and survives a restart. Turning it off shows the resized photo and never decodes the full size. Turning it on again shows the original. Both apply to an open window.
- [x] **Parallel requests** starts at 1, including after upgrading existing settings, and survives a restart. With each value from 1 to 4, an import and an Analyze job never have more requests running than the setting, and reach it when enough items are waiting. A change applies from an import's next batch, and to Analyze when a job starts or resumes. The call limit, **Stop** and resume stay correct at 1 and at 4 for both.
- [x] **Previous**, **Next** and **Latest** visit every described item in order, stop at both ends, and pause and resume following. New results never move the owner off an item they are viewing.
- [x] **Timing** and **Inference** match a scripted request with known durations, dimensions and sizes. Check a converted photo, an original sent unchanged, a retry before success, a video, an item without text, a backend that reports no tokens, and an expired log.
- [x] Both Activity Details splitters resize their areas without hiding the photo, the column or the text. Their positions and the window's position and size survive closing the window and restarting the app. A saved position on a missing screen falls back to the default position.
- [x] **Statistics** restores its position and size in the same cases.
- [x] Both windows open once, come forward when requested again, stay usable beside the main window, and close with it. Both were moved to another screen by script. The owner exempted the check by hand.
- [x] The [required validation](../../contribution-guide.md#required-validation) passes, including the applicable database suites and the native Peekaboo suites, with evidence recorded here. Affected docs are updated.
- [x] The owner approves the results and the closing of this milestone.

## Evidence

- 2026-12-24 — **Statistics read cost.** With 100,000 synthetic requests spread over six days, the first read took 0.9 s in 51 steps of at most 23 ms, and each later refresh took 6 ms. The read does not take the lock that recording uses. Measured in a release build while other test runs loaded the computer: `cargo test -p agr-ai --release large_log -- --ignored --nocapture`. The effect on a running import and the interface still needs a native check.
- 2026-12-24 — **Item read cost.** On an import of 100,000 described photos, opening an item took 343 ms (1.1 s for the first read), **Previous** 298 ms, **Next** 103 ms and **Latest** 140 ms. Suite: `import-items-scale`.
- 2026-12-24 — **TGZ read cost.** The last photo of a synthetic 1 GB export in four TGZ parts took 2.0 s when every part had to be searched, and 0.5 s once its part was known. That is about 500 MB/s, so a photo at the end of a 50 GB part takes well over a minute and a search through several such parts takes minutes. Measured in a release build: `cargo test -p agr-takeout --release one_original_from_a_large -- --ignored --nocapture`.
- 2026-12-24 — **Double-click and pinch.** The Qt Quick tests call the zoom directly, because QtTest cannot send a double tap or a trackpad pinch. The native check below covers the double-click. Pinch is still open.
- 2026-12-24 — **Native check of an import.** The debug app ran with a disposable library, a synthetic folder export of 18 photos and one video, and a local stand-in for oMLX that answered after 2.5 s. The import finished with 19 items added. With **Parallel requests** at 2, the stand-in saw at most 2 requests at once. Statistics showed the known reply time and token counts, Working during the import and Idle after it. **Previous** stepped through all 18 described photos and stopped at the first. Each showed its original: JPEG, PNG, WebP, HEIC, a rotated photo, a 12,000-pixel panorama and a 300-pixel photo.
- 2026-12-24 — **Native check of the settings and the source.** Settings from version 8 kept 2 parallel requests and turned original photos on. Turning the switch off and on changed the open window. With the export moved away, the next photo kept its labeled preview. Closing the window deleted the private copy.
- 2026-12-24 — **Native check with the real mouse.** The owner allowed this for scrolling, dividers, double-click zoom and moving windows. Double-click zoomed in and back to fit, and dragging reached all four edges at actual size. Both dividers followed the pointer and stopped at their limits. The cards scrolled to the last one. After a restart, both window frames and both dividers came back. A window that reached under the Dock came back 19 pixels higher, inside the usable screen, and did not move again on the next restart.
- 2026-12-24 — **Native check of the recent dialogs.** Both lists were intact after a restart. The 31 folders scrolled to the last row. Canceling **Clear all** kept each list and confirming it emptied the list.
- 2026-12-24 — **Fixed during the native check.** A divider could start a drag from an outdated size, large counts in Statistics had no digit grouping, and an empty description drew a small box.
- 2026-12-24 — **Required validation.** `make check` passed all 16 suites (509 tests), and the four native Peekaboo suites passed with their screenshots reviewed. The database suites `db-import`, `db-receipts`, `db-describe`, `db-analysis`, `db-history`, `db-removal`, `db-jobs` and `db-import-items` passed on commit `9025bfe`; only QML, a QML test and docs changed after it.
- 2026-12-24 — **Fixed after a code review.** Zooming hid the fitted photo until the full size loaded. Pausing while a newer item was on its way could leave **Next** disabled. Statistics could keep figures from before the import ended, or stay on “Reading…” after a removal. Opening another import kept the earlier import's item on screen until the new one was read. The **Statistics** and **Activity Details** buttons did nothing while their window was minimized. Each fix has a test that failed before it. `make check` and the four native Peekaboo suites passed afterward with their screenshots reviewed. The database suites were not run again, because no library or workflow code changed.
- 2026-12-24 — **Native check of zoom after the review fix.** With the real mouse and an 8,000 × 7,000 pixel photo, a double-click showed the fitted photo enlarged for about 0.4 s and then the full size, without going back to the preview. Zooming back to fit and widening the window also kept the photo on screen. Zooming with Space was not checked, because macOS Keyboard Navigation was off and [keyboard navigation checks](../../contribution-guide.md#test-scope-by-milestone) wait for P2-M28.
- 2026-12-24 — **Recent speeds and pace.** In the native app, a synthetic import of 24 photos ran with two parallel requests against a stand-in that answered in 1 s. Statistics showed 1.0 s response time, 0.55 s per item, 1.04 s for the latest item and 343 output tokens per second. The finished import showed the same figures after the window was reopened, and the rows fit at the minimum width. The import was shorter than a minute, so only tests cover periods that differ. With 100,000 requests, a refresh of the AI figures took 13 ms. `make check` passed all 16 suites, `db-import`, `db-receipts`, `db-import-items`, `db-history` and `db-jobs` passed, and the four native suites passed with their screenshots reviewed.
- 2026-12-24 — **Speeds with sleep.** In the native app, synthetic imports ran with a sleep interval of 2 s against a stand-in that answered in 1 s. With one request at a time, 8 photos showed 0.33 items/s with sleep and 0.94 without, and 9 entries showed 0.5 entries/s with sleep and 10.0 without. With two parallel requests, 4 photos showed 0.64 and 1.84 items/s. **Average sleep interval** showed 2.0 s per item, and the log held one 2,000 ms sleep for each of the 8 photos. All sections were reviewed at 900 and 720 points wide, with the app at half scale so that the whole window fit on the screen. Only tests cover throttling off, videos, periods that differ, and imports from before sleep was recorded. With 100,000 requests and as many sleeps, a refresh of the AI figures took 24 ms. The parts of `make check` passed separately (561 tests). After a lint fix in the job worker's statistics message, lint and the suites `rust-desktop`, `qml-import` and `qml-shell` passed again. `db-describe`, `db-analysis`, `db-review`, `db-jobs` and `db-import` passed before the last change to the sleep calculation, which they don't cover. The four native suites passed with their screenshots reviewed.
- 2026-12-24 — **Statistics with parallel requests.** With more than one request at a time, the recent speeds were too low when requests were long compared with the period, and the estimated time remaining was too long when a sleep interval was set. Both are fixed, and values for one request at a time are unchanged. Tests cover recent periods with 1 to 4 requests at a time, and the estimate with one and with two. `make check` passed 16 of 17 suites. `qml-import` failed once in `test_focusStaysOnTheJobWhenControlsChange`, which uses stub data and none of the changed code, then passed three runs with the change and three without it. The database suites and a native import were not run again.
- 2026-12-24 — **Native check of the remaining cases.** The app ran with a disposable library and a local stand-in for oMLX that reads a number from each photo and returns it in the title.
  - **ZIP and TGZ.** Imports from three-part ZIP and TGZ exports finished. In the ZIP import, every photo matched its title while it ran and when stepping back through it, and every JPEG, PNG, WebP, HEIC and panorama showed its original. The TGZ import was too fast to check more than one photo on screen.
  - **No AI backend.** The import stopped with a request to choose a backend. **Recent Activity** and **Activity Details** showed the latest photo without text, and AI figures showed “Not recorded”.
  - **Earlier imports.** After removing everything this milestone saves, and the logged requests, the ZIP import still showed all eight originals, and its speeds, pace and sizes showed “Not recorded”.
  - **Crash.** With two requests running, the status was Working. After the app was killed and reopened it was Idle, and after a resume it was Working again.
  - **Parallel requests.** Raised from 1 to 4 during a batch, an import kept to 1 until the batch ended and then reached 4. Analyze reached exactly 1, 3 and 4 with those settings, and stopped each time.
- 2026-12-24 — **Statistics with 100,000 requests during an import.** In a release build, importing and describing 50 photos took 39.6 s and 39.2 s with Statistics open, and 43.5 s and 40.9 s with it closed. Saving a log record took 13 ms in both cases. In a debug build it took about 2 s longer with Statistics open, and the main window answered equally fast (489 ms and 487 ms for a full read of its controls).
- 2026-12-24 — **Fixed: a blurry photo after changing screens.** Moving **Activity Details** from a standard to a Retina screen kept the photo at its lower resolution until the window was resized. It is now loaded again. The sharpness after the move matches a photo loaded on that screen. A test failed before the fix. Both windows were moved between the screens by script, not by dragging.
- 2026-12-24 — **Validation after the screen fix.** `make check` passed all 17 suites (582 tests, `run-5ww5jcus`). `db-import`, `db-receipts`, `db-describe`, `db-analysis`, `db-history`, `db-removal`, `db-jobs` and `db-import-items` passed (25 tests, `run-9253hcqi`). The native Peekaboo suites were blocked: the display had turned off, so no app window appeared (`run-96i6hwz4`). The helper reported this as a failure, because it checks only for a locked console.
- 2026-12-24 — **Native suites.** With the Mac unlocked, all four native Peekaboo suites passed, and their screenshots were reviewed (`run-qctmnuo3`).
- **Not checked by hand.** Trackpad pinch, and dragging both windows to another screen. The owner exempted both.
