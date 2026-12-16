# P1-M10 — Update Library Architecture

Status: Active

Run Update library as a foreground session controlled by the embedded browser. The owner opens the starting photo and selects **Start slideshow** in the embedded browser's app-owned bar. The app controls playback, reads one settled slide at a time and commits each accepted step atomically.

## Live viewer qualification

Use fixture pages for development. Qualify the live viewer on the target Mac before enabling production Start and Resume. Verify the app-driven **Next** action, settled-item reads, and stored-file downloads. Use ordinary owner-operated navigation and downloads as the baseline. Stop playback if Google presents a refusal, a sign-in challenge, or a CAPTCHA.

**Download route.** The browser's documented single-photo flow is **More → Download**. The Picker API separately returns an authenticated, temporary `mediaFile.baseUrl` for each owner-selected item. Appending `=d` requests the photo and excludes location from its EXIF metadata. Use the browser Download action for a manual quality baseline. Qualify returned bytes and provenance before selecting a route for the live adapter. A Picker URL establishes access to the selected file and provides no evidence about the viewer's current slide or its neighbors. [Google Photos download help](https://support.google.com/photos/answer/7652919?co=GENIE.Platform%3DDesktop&hl=en-001) · [Photos Picker media downloads](https://developers.google.com/photos/picker/guides/media-items)

Use an isolated `AGENTIC_GRAPH_RAG_LIBRARY_SETTINGS` directory and test accounts to repeat the qualification checks. The standard build enables Start and Resume when the browser and account meet the [setup requirements](#setup). [Owner run evidence](milestone-10-update-library-overview.md#december-16-owner-run)

**Viewer behavior.** Use `~/work/bu` as prior art for an app-owned timer, serialized navigation and reads, checking stable viewer state, and preparing bounded previews. Use the fixture to develop the adapter. Before enabling the live controls, record a short target-Mac qualification run for each check, with its date, app and Qt versions, and sanitized results. [Viewer research](../archive/research/p1-m1/google-photos.md#what-worked-in-bu)

| Check | Design consequence |
| --- | --- |
| The main timeline's **Next** advances one item in the expected direction and the viewer can distinguish a verified end from a missing control. | Stop on an ambiguous transition or end. Change order only with verified evidence. |
| The settled item has a stable ID, and account and context checks work on every transition, including a second account and items around videos. | Stop before writing if the account or context cannot be verified. |
| The single-photo **Download** action supplies the stored photo for the exact settled item and account. Compare a known unedited Original quality upload with its input file and the preview. Record dimensions, decoded image quality and whether the file hash agrees. Check the Storage saver case against a manual download of that same item. | Keep live slideshow downloads disabled until the route and quality pass qualification. |
| The browser bar remains visible and its controls respond during timed playback and page requests. | Stop when the foreground browser is closed or hidden. |

## Affected modules

Give the slideshow its own controller and durable history. Reuse the library writer and playback-neutral matching, receipt and progress code. Run the slideshow independently of the [job queue](../software-architecture.md#job-queue).

| Area | Change |
| --- | --- |
| `crates/agentic-graph-rag-core/src/update.rs` | Session state, the `ViewerSource` port, matching and link rules. |
| `crates/agentic-graph-rag-core/src/import` | Viewer item IDs, source evidence, item issues and [reuse during import](#reuse-viewer-items-during-import). |
| `crates/agentic-graph-rag-core/src/browse.rs` | Positions and cursors for Google Photos order. |
| `src/local_library` | Session history, receipts and step commits in `updates.rs`. Adjust import reconciliation, Browse, and schema definitions. |
| `src/library_update.rs`, `src/main.rs` | Connect the foreground runner directly to the browser and library writer. Run reads and commits off the GUI thread. |
| `src/viewer_controller.rs`, `qml/GooglePhotosBrowser.qml` | Slideshow controls, settled viewer observations, account confirmation and the qualified live reader. |
| `qml` | Update setup, history and progress, and the Browse order choice. Reuse existing presentation components where they do not depend on queued job state. |

The desktop worker runs foreground playback separately from `JobRunner`. It shares the reconciliation, receipt and checkpoint writer with the queued prototype. The disposable update fixture exercises the stored-photo port, and its scale fixture measures the foreground step writer.

Reuse `Writable::stage`, `media::read`, `publish_thumbnail` and the thumbnail recipe for images. No new dependency is needed.

## Session and viewer boundary

### Session storage and writer coordination

- Allow one running or paused foreground session per library across app instances. Bind it to the library, account and starting item. Persist session ID, state, generation, timestamps, stop reason, slideshow interval, last committed step and item, and counts. Use a library-scoped playback lock to identify a live owner across app instances. Acquire it before the initial lifecycle transaction and keep it until the session settles. Check ownership before recovering an interrupted session. Only the step transaction advances its checkpoint.
- Track browser lifetime separately from writer ownership. A foreground session owns playback across dwells and pauses. The shared filesystem and graph write locks are held only for lifecycle changes and step transactions, in that order. Imports can write between steps. If the writer is busy on Start or Resume, show the busy state, leave session state unchanged and require an explicit retry. If the writer is busy at a step, stop dispatch at the last checkpoint. Retain playback ownership until the stopped state can be saved. On app shutdown, the next library open can recover the session if the writer is still busy. Fence completion notices by library epoch, session ID, and generation.
- Recover an interrupted running or paused session as stopped with `app_closed` when its playback owner is gone. A second app instance leaves a session with a live owner alone. Recovery requires neither page navigation nor queue dispatch.
- Read history and item issues from **Update library** using the session ID. Use the [legacy migration](#queued-update-migration) to carry forward existing update records. Import history, controls and dispatch continue through the job store.

### Setup

**New update** shows the signed-in account, a starting-photo preview when available, and the prerequisites. **Open Google Photos** takes the owner to the embedded browser. Enable **Start slideshow** in its app-owned bar when all of these hold.

1. The owner has opened a settled photo in the main timeline. P1-M9 reports a [verified item](milestone-09-google-photos-browser-architecture.md#viewer-states), or reports `account_unclear` and the owner has confirmed the account.
2. The account's initial Takeout import has finished with at least one usable entry. Refresh eligibility when the library revision advances and recheck it when starting.
3. The browser is visible and has an available private profile. Finish startup asset recovery before Start or Resume can claim the writer. Report a busy writer until recovery completes. Repeat the eligibility checks before saving the session. Fixture eligibility uses only the local test viewer.

Bind Start to the account, currently open item and document and route epochs shown to the owner. Reject a stale start. Before Start, show an editable **Slideshow interval** field in the browser bar. Accept a positive whole number of seconds representable by both the persisted value and the timer. Reject overflow before scheduling and prefill 15 seconds for a new session. Explain an invalid value beside the field and disable Start until it is valid. Store the chosen value with the session. Show it during playback and reuse it on Resume. An older session without an interval uses 15 seconds. Measure dwell from when the slide settles with a monotonic clock. Advance only after the chosen interval has elapsed and its step has been committed. If processing takes longer, advance after the commit and start a fresh dwell when the next slide settles.

**Confirming an unclear account.** Bind the owner's choice to the current browser profile, document and account slot. Invalidate it when the page loads, the page process is lost or the library changes. A different address read from the page overrides the confirmation. Stop before accepting another slide when an account change cannot be ruled out.

### Viewer requests

The foreground session runner works off the Qt thread and the page lives on it. `ViewerSource` returns observations bound to the current foreground session. Use a test-only adapter to drive fixture transitions.

| Request | Verified reply |
| --- | --- |
| Verify the open slide | Account, stable item ID, media kind, document and route. |
| Read the settled slide | Optional filename, caption, dimensions, displayed time with any offset, and location. |
| Download the photo | Unmodified bytes from the qualified single-photo download, tied to the settled photo and account. Read a separately qualified poster for a supported video. |
| Advance one slide | The settled adjacent slide or a verified timeline end. |

- Keep one outstanding request tagged with session ID, generation, step and viewer epochs. Obtain fresh identity evidence before accepting metadata or an image. Before **Next**, reverify the expected account, context and current item. For adjacency, require the qualified transition and two agreeing observations of the settled destination. An unexpected route change or uncertain transition stops the session and preserves existing links.
- Parse item details separately from P1-M9's 4 KiB reply and cap details at 64 KiB. Qualify Google Photos' documented single-item **Download** action, including its HTTPS origins and response handling. Accept a download only for the outstanding session request for the current photo. Keep the default download deny rule for unrelated requests. [Google Photos download help](https://support.google.com/photos/answer/7652919?co=GENIE.Platform%3DDesktop&hl=en-001)
- Read details from the visible Info panel for the verified media key. Require two matching readings, close a panel the app opened, and leave a panel the owner opened in place. An unavailable Info panel leaves an item issue. Use a visible image identified as the current video's poster when its pixels are readable. Bound the poster to 256 pixels per side and 16 KiB of JPEG data. An unavailable poster leaves an item issue.
- Download the bytes Google Photos stores at the available upload quality. An Original quality upload must yield an original-quality file. For a Storage saver upload, take the file Google stores and surface the reduced backup quality when known. If the app cannot verify that the file came through the qualified stored-file route, stop before commit. If Google does not expose the backup mode, record it as unknown. Browser previews and thumbnails cannot satisfy this step. [Google Photos backup quality](https://support.google.com/photos/answer/6220791?co=GENIE.Platform%3DDesktop)
- Stream one download at a time to private staging, preserve the returned format and bytes, and validate the completed file before deriving a thumbnail. Set a separate bounded download size and transfer deadline during qualification, sized for supported originals, including files larger than the preview budget. Require a qualified HTTPS origin and reject redirects, incomplete files and mismatched items. Bound decoded image dimensions as well as transfer size. Store only derived assets and provenance. Discard the staged download after processing or interruption, and recover abandoned staging on reopen. Keep media addresses and filenames out of logs.
- Fence late replies by generation and request ID. Wake at least every 250 ms for cancellation and bound an outstanding probe or navigation request to 30 seconds. Keep the playback dwell, navigation deadline and download deadline independent. Distinguish browser detachment from app shutdown so recovery can record `app_closed`.
- A **Next** already sent can finish after Pause or Stop. Disarm the timer immediately and wait for that navigation to settle, or reset the browser before allowing another session. Use the late reply only to settle that navigation. Keep Start and Resume unavailable until the browser is safe to use again.
- If the download click may still produce a late transfer, or WebEngine fails to classify a suspected attachment navigation, require a successful page load before accepting another download. WebEngine's download event carries no playback request ID.

### Run and recovery

1. Verify and read the starting slide. For each photo, including the starting photo and known matches with a thumbnail, download and validate the stored file before committing its step. Derive a thumbnail if needed and revalidate the match at commit. The first step adds no adjacency.
2. After both the dwell and the step commit, send one **Next** request. While the photo downloads, show **Downloading photo…** and hold the current slide. Wait for the new slide to settle before reading it. Recheck identity and epochs at handoff. The writer validates generation and checkpoint.
3. Commit an order link when the qualified transition identifies two items as consecutive and both have surviving local occurrences. Missing details or a video poster can leave an item issue while its verified identity and adjacency still hold. If a known interruption leaves a slide without a usable occurrence, the next accepted occurrence starts a new segment. If the transition itself is uncertain or the owner jumps, stop and preserve the existing links.
4. **Pause slideshow** disarms the timer and cancels unfinished reads or downloads. If a write has already been accepted, settle its receipt first. If **Next** is in flight, let it settle and remember a verified destination in memory without reading or saving its contents. Show the pending Pause state until in-flight work settles. **Resume slideshow** verifies the account and expected visible item and starts a fresh dwell. Retry acquisition for an unsaved slide. Carry the adjacency evidence forward only if the same verified transition and viewer context still hold. If the owner moved the page, stop and ask them to reopen the checkpoint.
5. **Stop slideshow** ends dispatch immediately, cancels reads and downloads, and settles an already accepted write before presenting its final checkpoint. Close or hide the browser to take the same path. Fence work that has yet to enter the writer so it cannot commit. Fence all late callbacks from the old run before allowing a new one.
6. To resume a stopped update, reopen the checkpoint item, or the starting photo if no step has committed, under the original account. **Open Item** can open that item after verifying the account and determining its current account slot. Explicit Resume claims a new generation. At a committed anchor, dwell and then advance without downloading or committing that anchor again. At an unsaved starting photo, retry the full first step. If the anchor cannot be recovered, offer a new update from another photo.

After a lost commit reply, read the receipt and current checkpoint under the graph lock before advancing or reporting the final checkpoint. Continue only when the saved generation and checkpoint still describe this run and the viewer is still at the expected slide. After an uncertain navigation reply, stop and have the owner reopen the checkpoint before sending another advance. When a download failed after **Next**, Resume returns to the saved anchor and retries the next transition. The destination must qualify again because the remote timeline may have changed.

### Outcomes

Saved steps stay in every case. Show the session state and item issues in **Update library**. The Problems tab can link to an affected update session using its own session ID.

| Result | Session state and reason | What the owner can do |
| --- | --- | --- |
| Verified end of the main timeline | Done | View progress. |
| Initial import is missing at start | Start rejected, `import_incomplete` | Import the account and start a new update. |
| Writer busy | Start or Resume rejected. During a step, stop and report that the library is busy. | Retry explicitly from the browser. |
| User stops or closes the browser | Stopped | Reopen the checkpoint and explicitly resume. |
| App closes before an active or paused session settles | Stopped on reopen, `app_closed` | Reopen the checkpoint and explicitly resume. |
| Different account, signed out, or account unclear | Stopped, `viewer_account`, `signed_out`, or `account_unclear` | Restore or confirm the account at the checkpoint. |
| Manual navigation, unexpected context, or lost page | Stopped, `viewer_moved` or `viewer_unavailable` | Return to the checkpoint in the main timeline. |
| Missing or ambiguous **Next**, or a refusal | Stopped, `viewer_unavailable` | Check the page and return to the checkpoint. |
| A transition returns to an earlier slide | Stopped, `repeated_item` | View the saved range or start a new update from another photo. |
| The current photo download fails or the stored-file provenance cannot be verified | Stopped, `photo_download_unavailable` | Read the reason in progress and resume from the saved checkpoint to retry. |
| Saved anchor cannot be recovered | Stopped, `item_unavailable` | Start a new update from another photo. |
| Storage or library failure | As for an [import](milestone-07-job-queue-and-import-controls-architecture.md#outcomes) | As for an import. |

If a settled item is verified but its details or video poster cannot be read, commit its occurrence with `item_unreadable` or `image_unavailable` and count it once as failed. A failed photo download stops before commit and preserves the prior checkpoint. A fresh account and item match remain mandatory even when details are unavailable.

## Matching and source identity

### Media, account copies and viewer occurrences

Build on the schema 5 records from [P1-M28](milestone-28-one-record-per-photo-architecture.md#records). `AGRMedia` holds shared content and the original digest when known. `AGRCopy` holds membership in an account. Each verified timeline occurrence is a viewer-kind `AGRSource` with a unique source key derived from the account ID and stable viewer item ID. It refers to the shared media through the source mapping and resolves to that account's copy. Several viewer occurrences in one account can refer to the same copy. Every edge joins viewer occurrences from one account.

### Match viewer items

Resolve in this order, using only candidates held by the session's account. Deduplicate Takeout candidates by media ID before testing uniqueness.

1. Reuse the media mapped to this viewer source key.
2. Reuse the single media record whose Takeout source has the same qualified viewer item ID. An ambiguous exact ID goes to step 4.
3. Reuse the single media record whose source in this account has the same kind, original filename, normalized dimensions and capture minute. Compare UTC minutes when both have instants. When the viewer shows no offset, require a source to carry the same offset-free local minute. A source with UTC evidence alone cannot supply that local minute. All candidate fields must come from the same account and source. Restrict this fallback to records with no other viewer occurrence in the account.
4. Create a viewer-only media record and an account copy. Record `ambiguous_media` when several records fit a rule. An exact match may add a second viewer occurrence for a single shared record.

For the filename, use the source's sidecar title, falling back to its recorded original filename when available. Keep Takeout-generated path suffixes and placeholders out of metadata matching. Never use a displayed rendition digest as an original digest.

**Qualify the Takeout ID.** With owner access to a representative export and manually opened viewer items, compare the sidecar URL shape, uniqueness and item IDs. Record only sanitized results. Extract the ID only from a qualified URL shape. Use corroborated metadata for unmapped items when the field is absent, disagrees, or remains unverified. Use fixtures to test both paths. Before live acceptance, report coverage and ambiguous or unmatched cases from an authorized sample. Report the number of known pairs, correct matches, mismatches, ambiguous matches and unmatched items.

The December 16 sample qualified `https://photos.google.com/photo/<id>` for extraction. Require the same characters and length as a viewer item ID. Use the field only on the paired media sidecar and check it within the imported account. [Owner run evidence](milestone-10-update-library-overview.md#december-16-owner-run)

Store the qualified ID and sidecar title on the relevant Takeout source. When reimport encounters a known key with the same verified original digest, backfill missing fields without adding media or observations already present. Existing imports stay eligible. Explain that reimporting the export improves matching when those fields are absent. Keep the inventory version because pairing and work order stay the same.

### Reuse viewer items during import

Resolve a known Takeout key first. Require the verified original digest to agree with its binding. Reuse the bound media as the digest match. For a new key, look up the exact original digest across all accounts. In either case, search the importing account for a viewer-only candidate by qualified ID or by the same corroborated fields. Search exact IDs even when an occurrence already maps to original bytes, so a conflicting digest can be detected. Apply the resulting decision in the import batch transaction, including records resolved earlier in that batch.

| Evidence | Write |
| --- | --- |
| One viewer-only match, no digest match | Fill the viewer record's original digest and technical metadata, attach the Takeout source and retain its media ID, occurrence keys and thumbnail. |
| One viewer-only match and an existing digest record | Keep the original-digest record. Move the viewer-only sources, issues and account copies to it, coalescing copies for the same account. Preserve occurrence keys and links, fill a missing thumbnail, and retire the redundant media ID. |
| Digest match alone | Reuse it and add the importing account's copy when needed. |
| Several viewer candidates, or an exact ID tied to different original bytes | Record a typed issue. Attach the source through the global digest rule. Leave conflicting viewer bindings intact. |
| Neither match | Create one media record and account copy. |

Reuse P1-M28's merge rules for ownership of metadata and surviving copies. Recompute the effective values and capture indexes in the same transaction. Invalidate stale detail and preview requests for a retired ID and let Browse resolve its surviving row when the response identifies it. Reclaim redundant thumbnails through the existing asset recovery. Verify the outcome across batch sizes. This merge runs before milestones that attach generated evidence.

### Cross-account copies

On Update progress, show confirmed copies for distinct media visited by that session with a surviving copy in another account. Show likely copies separately when the corroborated metadata rule finds a different record in another account. Require the same evidence in a single source for each candidate. Never merge or establish membership from a suggestion. Exclude a pair from likely copies when both originals have known, different digests. Evaluate candidates with indexed lookups and bounded pages. A report may use update observations when present, with the visit receipt identifying repeat observations. Omit removed items, refresh after library changes, and reuse P1-M28's thumbnail, capture time and account display without exposing filenames.

## Step commit and Browse

### Commit one step

Publish any thumbnail under the filesystem lock, then take the graph lock, as P1-M6 does. In one transaction:

1. Check the receipt keyed by session and viewer source key. The same step is a replay and returns its committed result. A different step with the same key is a repeated item. Keep this key even if the occurrence is later removed. The receipt carries step and outcome plus the aggregate counters needed for replay. Keep report references separable from replay data.
2. Require the session to be Running in this generation with the expected preceding step and viewer anchor. Recheck the account and resolve current source mappings.
3. Write the occurrence, media and account copy as needed. Write a changed observation with the key `<source key>:viewer:<session ID>:<step>` and its observation time. Attach thumbnails and issues, and resolve earlier retryable issues when their input is recovered.
4. Apply link rules only with explicit verified adjacency and surviving endpoints. Keep the last verified remote item as the private resume anchor, independently of the last visible occurrence. P1-M11 may clear the visible occurrence or suppress a step while retaining the resume anchor.
5. Advance the checkpoint and counts, write the receipt, and advance the library revision for visible changes. Count processed steps separately from added, matched and failed so a step with an issue can still have added or matched media.

At a verified end, acquire the filesystem writer lock and then the graph lock. Retire an old successor and any pending outgoing link of the final surviving occurrence, schedule any remaining pending-link reconsideration, repair positions and mark the session Done in one transaction. If the last item has no surviving occurrence, finish without changing any other item's links. Check the running generation and expected anchor before finishing. Resolve a lost commit reply by reading the receipt or the terminal state under the graph lock.

### Viewer metadata

- Always give a new record a `filename` and `kind`. One record without either makes Browse reject the whole page. If the viewer shows no filename, store `Google Photos item`, which the interface never shows. If it shows no kind, use the fetched media's kind, or `photo`. Mark the defaults as fallbacks so matching uses actual evidence. Correct either value when a later step learns it.
- Store the acquired image digest as `rendition_digest` when publishing a thumbnail. Record the stored-photo digest, decoded format and orientation-normalized dimensions on the viewer source even when retaining an existing thumbnail. Record backup quality when the viewer provides it. Keep the Takeout original-file digest separate. A downloaded file may reflect storage compression or edits, so acquiring it does not by itself establish original-file identity. Give new records a `summary`, because Browse details require one for any record with a time.
- Treat a displayed time with an offset as an instant with one-minute precision. Without an offset, keep it as a local time. Omit the capture time from a reading with conflicting date and time candidates in the Info panel.
- Fill a missing comparable capture time from viewer evidence with an offset. Replace an imported instant when the viewer for the currently effective Takeout source's account shows a different minute with an offset. If eligible accounts supply different values, prefer the current Takeout winner's account. With no Takeout instant, use the latest eligible viewer observation, using the source key as a stable tie-breaker.
- Keep Takeout capture ranks separate from viewer evidence. Recompute the effective value when either input changes. A first Takeout instant replaces a viewer fallback. Preserve an explicit viewer replacement while its winning Takeout source and instant stay the same. If the Takeout winner changes, recompute against the new source and its matching viewer evidence. Source observations retain the differing values. Viewer evidence is excluded from import compatibility checks.
- Use the viewer's caption and location as fallbacks when Takeout evidence is absent. Describe viewer location as Google Photos evidence. Keep an offset-free displayed time as local evidence.
- Write the effective capture values and the winning observation key on the media record, and update the capture index values on every `AGRCopy` in the same transaction. Item details show **Google Photos** when the viewer observation is effective.

### Link rules

Use one `AGR_NEXT` relationship for an active link, `AGR_NEXT_PENDING` for a pending one and `AGR_NEXT_PAST` for a retired one. Each joins two viewer-kind sources in the same account and records its session, step and time. For an observed A → C:

1. If A → C is already active, preserve it and clear competing pending links leaving A or entering C.
2. Otherwise retire A's other successor and C's other predecessor, and drop pending links that leave A or enter C. Keep all media.
3. If C already leads to A, hold A → C as pending and show a gap.
4. Otherwise activate A → C.
5. After retiring a link, reconsider still-current pending links from the account in a stable order. An activation requires both endpoints to survive, the relevant outgoing and incoming slots to be vacant, and the edge to remain acyclic. A newer observation for an endpoint slot, a verified end or a removal can invalidate pending evidence. Recompute positions for every endpoint affected by the transaction.

Check rules 3 and 5 inside the step transaction with one `shortestPath((c)-[:AGR_NEXT*]->(a))` query. Do not follow links with one request each, because the transaction holds the library lock that Stop and Cancel also need.

Checked on 2026-12-13 with Neo4j 2026.11.0 on the target Mac, using a synthetic chain of 100,000 items over the Query API, without the app, its lock or other data.

| Query | Time |
| --- | --- |
| `shortestPath` between items about 50,000 links apart, or on two 50,000-item chains that do not meet | 13–14 ms |
| Follow one link per request | 8 ms per link, or about 7 minutes for 50,000 |
| Next 48 rows with `[:AGR_NEXT*1..49]` | 7 ms |
| Last item of a segment 50,000 links away | 53 ms |

Repeat these measurements through the real step commit, including a 100-pending-link case and a Stop waiting on the writer. Bound pending checks per transaction. If more remain, persist a continuation for bounded reconsideration that rechecks the current endpoints and pending observations under the lock. A later update of that account continues the work when it commits its first surviving occurrence, including after reopening the library. Measure the chosen bound against playback and writer responsiveness.

### Schema version 6

| Definition | Use |
| --- | --- |
| Update session ID and account history indexes | Load a session by ID and page its history without querying job state. |
| Existing unique `AGRSource (key)` | Resolve a viewer occurrence by its account-scoped key. |
| `AGRSource (account_id, viewer_item)` | Resolve a qualified Takeout ID within its account. Filter by source kind. |
| Source matching indexes on original title or filename, with normalized kind, dimensions and capture-minute fields | Bound candidate lookups for account matching and cross-account suggestions. Verify actual query plans on synthetic data. |
| `AGRSource (account_id, viewer_head, key)` | Seek segment heads in one account. |
| `AGRSource (account_id, viewer_unverified, key)` | Seek viewer occurrences that have no active edge. |
| `AGRCopy (account_id, viewer_count, media_id)` | Seek Takeout-only rows for Google Photos order. |

- A viewer occurrence is linked when it has an active edge. A segment head has a successor and no predecessor. Store when it became a head to order segments predictably. An isolated occurrence belongs to the unverified group.
- Maintain the occurrence count on each account copy in the same transaction as source changes. When upgrading to version 6 from an earlier release, initialize the counts for Takeout-only copies. Preserve existing viewer occurrence counts when migrating sessions in development libraries already at schema 6 or 7. Treat occurrences and their active links as the source of truth for viewer positions.
- Append definitions to the versioned schema and use the existing backed-up upgrade. Run the version 4 capture and version 5 deduplication steps only when the source version requires them. Resume partial upgrades before or after publication and keep old import payloads, receipts and inventory versions readable.

### Queued-update migration

Run this idempotent migration when the writable library opens, following the backed-up upgrade if required. Keep schema 6 as the viewer-occurrence baseline and retain [P1-M11's schema 7 removal definitions](milestone-11-removal-and-reimport-architecture.md). Install or verify any session lookup definitions before accepting a foreground request. Run data migration behind the shared writer and queue ownership checks before enabling dispatch.

Preserve each old update ID, terminal result, account, saved remote and visible anchors, counts, receipts, issues and link provenance. Convert queued, running and stopped updates into stopped sessions that require explicit Resume. Use 15 seconds where an interval is missing. Make migration and exclusion from queue dispatch atomic for each record. Retain the old ID in history and progress links. Verify replay after interruption, including on libraries already at schema 7, and check that saved import jobs remain readable and dispatchable.

### Google Photos order

- Offer it for one account. With **All accounts** selected, ask the owner to choose one.
- Page segments by newest head first, then by occurrence key. Show a gap between segments and state that their relative order is unknown. Page isolated viewer occurrences and then Takeout-only copies in the final unverified group. A copy with a viewer occurrence contributes no extra Takeout-only row.
- Use a viewer row key for each occurrence, with a separate media ID for details, shared evidence and future actions. Row-based selection and scroll anchors use the row key. Capture order continues to show one row per media in scope. When switching to viewer order with several occurrences of the selected media, choose its first row in the current account and order. When switching back, select the shared media row.
- Make cursor position an enum for capture and viewer order. Include the viewer group, segment head when applicable and row key. Bind it to the existing library, session, account and direction, and to the library revision used to read the viewer page. Read up to 48 rows by following active links in one query, ordered by path length. Find the tail with one path query when paging backward into a segment.
- When a continuation sees a newer library revision, reload around the current row or its surviving media. Keep retained pages in query order. Support single selection, Command-click and Command–A in viewer order. Store a Shift selection as explicit row keys within the retained window. On an order change, clear range and account-wide selections while preserving current item and focus where possible.

## Interface

- **Update library** owns session history, progress and item issues. Reuse matching import presentation components where useful. Progress is reachable from the browser or by selecting a session in Update library. Activity and Problems can link to that progress view.
- Use the browser's existing app-owned bar for **Start slideshow**, **Pause slideshow** or **Resume slideshow**, and **Stop slideshow**. Show the verified account, **Slideshow interval** in seconds, playback or download state, and processed count. Keep the controls available by keyboard and clear of Google's page.
- Progress in **Update library** shows the account, starting item, last saved item and processed, added, matched and failed counts. The total is unknown, so omit a percentage. A stopped session offers **Open Item** followed by **Resume slideshow** in the browser.
- Leave out the call limit, descriptions and follow-up controls. [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [P1-M14](milestone-14-photo-titles-and-descriptions-architecture.md) and [P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs) add them.
- If the library needs an upgrade, point to the existing upgrade screen in Import.
- Add the new labels to [UX terms](../ux-terms.md) and **Open Item** to the [action catalog](../ux-actions.md#action-catalog).

## Delivery and handoffs

Reuse the queued prototype's fixtures and persistence where they still represent the intended behavior. Record evidence against the overview checklist at each handoff.

1. **Foreground storage.** Add the session lifecycle and migrate queued-update records. Verify fresh and upgraded libraries, repeated migration and publish recovery. Exercise ownership, restart and writer contention before connecting browser playback.
2. **Atomic reconciliation.** Carry the matching, import reuse, capture-time and link rules forward into the foreground step path. Update `disposable_neo4j_updates_the_library` for foreground receipts, lost replies, two accounts and both new and known Takeout keys. Run `disposable_neo4j_measures_update_steps` through that path and record the chosen pending-work budget and real timings. Check affected upgrade, job queue and import fixtures.
3. **Fixture playback and desktop controls.** Connect the foreground runner to the scripted `ViewerSource` and the local browser fixture. Verify the timing, downloads, Pause and Stop races, stale callbacks and the second account route. Exercise setup, progress and recovery in Qt Quick and with the native app. Keep fixture requests on local test pages.
4. **Browse and refactoring handoff.** Exercise account-scoped paging, stale cursors, shared media occurrences and selection using the same foreground commits. Preserve compatibility with existing schema 7 development libraries. Hand the completed foreground and migration baseline to [P1-M29](milestone-29-refactoring-overview.md). P1-M11 owns suppression and resume-after-removal acceptance after the refactor. [P1-M11 acceptance](milestone-11-removal-and-reimport-overview.md#completion-checklist)
5. **Live qualification.** Verify the live adapter and download route on the target Mac using the owner’s test accounts and photos. Record sanitized results for account identity, playback, adjacency, and download quality. Enable production Start and Resume after technical qualification passes. Keep the milestone active while required live acceptance is open.

P1-M11 uses the account-scoped viewer source key for [suppression](milestone-11-removal-and-reimport-architecture.md#suppression-and-allow-reimport). A suppressed step advances the remote anchor without a visible occurrence or a bridging link. P1-M14 uses `rendition_digest` to verify an image that it fetches again.
