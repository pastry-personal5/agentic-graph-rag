# Owner test checklist

Status: Archived

Use this checklist on your Mac for the Google Photos slideshow. The local removal walkthrough is optional for P1-M11, which exempts all owner-run tests. [P1-M11 validation](milestone-11-removal-and-reimport-execution-plan.md#6-run-focused-fixtures-and-close-the-milestone)

## Before you start

- Use two Google test accounts and a separate, disposable test library. Get the prepared test settings folder and test endpoint from the developer. The folder contains `global_config.yaml` for the running test database.
- Have a small Google Photos Takeout export for each account. For the slideshow, have one unedited **Original quality** upload and its original file, one **Storage saver** upload, and a few neighboring items in the main Photos timeline. Include an identical test photo in both exports if you choose to try the optional removal walkthrough.
- Keep the files on your Mac. If Google denies access or shows a CAPTCHA or sign-in challenge during playback, stop and record the message.

## 1. Open the test app and import

1. Quit any open copy of the app. Open **Terminal**, paste this whole block, and press Return. Pick the **test settings folder** when macOS asks.

   ```sh
   (
     cd /Volumes/Work_Volume/agentic-graph-rag || exit
     test_settings="$(osascript -e 'POSIX path of (choose folder with prompt "Choose the prepared test settings folder")')" || exit
     if [ ! -f "$test_settings/global_config.yaml" ] || [ "$test_settings" -ef "$PWD/config" ]; then
       echo "Choose the separate test settings folder supplied for this run."
       exit 1
     fi
     AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS="$test_settings" make dev-run-mac
   )
   ```

2. If the app asks you to open or initialize a library, check the displayed endpoint against the test endpoint the developer gave you before continuing.
3. Click **Import** → **New import**. Enter the first test account’s email address, click **Choose Export…**, pick its export, then click **Start import**. Wait for it to finish. Repeat for the second account.
4. Click **Browse**. **Pass** if you can pick each test account and see its photos.

## 2. Play, pause, and stop Google Photos

1. Click **Update library** → **Open Google Photos**. Sign in to the first test account. Open the Original quality photo from the main **Photos** timeline. **Pass** if the bar shows the right account and photo, and **Slideshow interval** shows **15**. If **Start slideshow** stays disabled, copy the explanation into your results.
2. Set **Slideshow interval** to **5** and click **Start slideshow**. Watch the bar. **Pass** if the count reaches **1 saved** and the viewer advances to its immediate neighbor once both the save and 5 seconds have elapsed. Note which direction it goes.
3. Click **Pause slideshow**. Once the bar says **Paused**, wait about 10 seconds. **Pass** if the photo and saved count stay put. Click **Resume slideshow**, let one more photo save, then click **Stop slideshow**. Wait about 10 seconds after it finishes stopping. **Pass** if playback resumes with **5 seconds** and the viewer stays on the same photo after Stop.
4. Click **View progress** or close the browser, open **Update library**, and click the stopped row in **Update history**. **Pass** if the session shows **Stopped** and a **visited** count. In **Browse**, choose the first account and **Google Photos order**. **Pass** if the saved photos follow the order you just saw.
5. Open Google Photos again and switch to the second test account with a photo open. Open the Storage saver photo from that account’s main **Photos** timeline and check the account in the bar before starting. Save at least one photo, then click **Close Google Photos** during playback. **Pass** if the photo appears under the second account in **Browse** and the second session shows **Stopped** in **Update history**.
6. For the technical qualification, start a short pass at a photo near a video and the end of the main timeline. Note whether the pass reaches the video, whether its thumbnail and capture details appear in Browse, and whether the last slide ends the session as **Done**. Confirm the immediate neighbors with ordinary navigation in Google Photos.

For the download comparison, open the same Storage saver photo in your regular browser. Click **More** (three dots) → **Download**. Keep that download and the source file for the Original quality photo on your Mac. Share their local paths with the developer to compare against the digests, dimensions, and formats the app recorded. The app deletes the temporary downloads after processing.

For Takeout matching, keep the small exports on your Mac. In each test account, manually open the main-timeline photos that correspond to entries in the export. The developer compares those known pairs on your Mac and records aggregate match counts.

## 3. Remove a photo and allow it back

This walkthrough is optional and its results are outside P1-M11 acceptance.

Use the identical photo from both exports. Before removing it, check that it appears under each account and that its **Item details** lists both accounts. For the order check, use a prepared **Google Photos order** timeline with the shared photo between two saved neighbors. Record the order check as skipped if the fixture has no saved neighbors.

1. In **Browse**, click the shared test photo, then **Remove from library…**. Check that the confirmation lists both accounts and explains what happens to local information, Google Photos and older backups. **Pass** if **Cancel** has focus and clicking it returns you to the same photo.
2. Click **Remove from library…** again and click **Remove**. **Pass** if the photo disappears from Browse for both test accounts, unrelated photos stay, and focus returns to the timeline. In **Removed items**, find the entry by removal time and the two accounts. In the prepared timeline, verify that the two surviving neighbors remain in separate segments.
3. Click **Import** → **New import** and run one account's same Takeout export again. **Pass** if its progress reports the photo as suppressed and the photo stays out of Browse.
4. Go to **Browse** → **Removed items** and click **Allow reimport** for that entry. Check that the entry disappears and the photo stays absent from Browse until another observation. Run the same export again. **Pass** if the photo returns for the account you imported and the job reports it as added.

## Send back your results

Copy this block into your reply. Write **PASS**, **FAIL**, or **SKIP** on each line. If something fails, add the step and what appeared on screen. Leave out email addresses, photo names, and Google Photos links.

```text
Test app and both imports:
Slideshow timing and direction:
Pause, Resume, and Stop:
Stopped history and Browse order:
Second account and Close Google Photos:
Video details and verified end:
Original file, Storage saver download, and Takeout samples ready:
Problem or skip reason:
```

The developer records the stored-download comparison, Takeout ID and matching counts, and any remaining technical qualification checks. [Live viewer qualification](milestone-10-update-library-architecture.md#live-viewer-qualification) · [Removal acceptance](milestone-11-removal-and-reimport-overview.md#completion-checklist)
