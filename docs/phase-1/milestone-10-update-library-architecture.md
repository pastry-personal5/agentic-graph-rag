# P1-M10 — Update Library Architecture

Status: Planned

Add Update library as a second job kind in the shared queue. The core owns the job, matching and order rules, the desktop supplies viewer observations, and Neo4j commits each step atomically.

## Live viewer qualification

Build and accept the application, storage and GUI against a fixture viewer first. The live route then needs the page checks below.

**Permission.** The owner [approved live access](../product-behavior.md#owner-approved-constraints) on 2026-12-13. A job may open items and their Info panel, press **Next** and fetch images in the owner's signed-in session. The approval does not change Google's rules. On the same day, its terms prohibited automated access that violates machine-readable instructions, and the Google Photos robots file disallowed `/photo/` for every user agent. Google could block the session or restrict the account. Send one request at a time, and stop the job on a refusal, a CAPTCHA or an unexpected page. Never retry around one or disguise the browser. [Google Terms of Service](https://policies.google.com/terms?hl=en&gl=KR) · [Google Photos robots.txt](https://photos.google.com/robots.txt) · [Viewer research](../archive/research/p1-m1/google-photos.md#what-worked-in-bu)

**Page behavior.** Qualify these points with the owner before writing the live script. Record sanitized structure only. Until they pass, keep **Start update** disabled and explain that updates from Google Photos are not available yet. Only tests can supply the fixture viewer. Do not add a setting, environment variable or command-line argument that enables the live route early.

| Question | If the answer is no |
| --- | --- |
| Does the page render and move between items while the browser is closed? | Test keeping the view visible beneath the opaque workspace. If that also fails, report to the owner, because updates would then need the browser open. |
| Does **Next** change the route within one document, and is the end of the timeline distinct from a missing control? | Stop and report. Order cannot be verified. |
| Does switching accounts with an item open always load a new document? P1-M9 checked this with synthetic replies only. | Stop and report. A step could otherwise mix two accounts. |
| With two accounts signed in, does `/u/<n>/photo/<id>` keep the account of slot `<n>`? | Stop and report. A job could not open items for the second account. |
| Does an item keep the same ID across sessions? | Stop and report. Saved positions and mappings depend on it. |
| Which fields does the Info panel expose, and does it include the original filename, a time offset and the dimensions? Are the dimensions those of the rotated image, as the library stores them? | Match with Takeout item IDs alone. |
| Which exact HTTPS origins serve images, and can the page script fetch from them without a redirect? | Keep the item without a thumbnail. |

## Affected modules

P1-M7 expected the queue to stay unchanged. Its scheduling does, but its job type, storage and Problems query assume an import.

| Area | Change |
| --- | --- |
| `crates/agentic-graph-rag-core/src/jobs` | Job kinds, the update payload, progress and phase, new stop reasons, and kind-aware actions. |
| `crates/agentic-graph-rag-core/src/update.rs` | The `ViewerSource` port, item matching and link rules as pure functions. |
| `crates/agentic-graph-rag-core/src/import` | The viewer item ID in a sidecar, the `Viewer` origin the issue codes `item_unreadable` and `image_unavailable`, and the rule for [reusing viewer items](#reuse-viewer-items-during-import). |
| `crates/agentic-graph-rag-core/src/browse.rs` | Positions and cursors for Google Photos order. |
| `src/local_library` | `updates.rs` for step commits. Changes to `jobs.rs`, `imports.rs`, `browse.rs`, `neo4j.rs` and `writable.rs`. |
| `src/library_update` | The update runner and the desktop side of `ViewerSource`. |
| `src/main.rs` | Connect the viewer port to the job worker, as `job_controller::connect` does for commands. |
| `src/job_worker.rs`, `src/job_controller.rs` | History by kind, and the update commands and rows. |
| `src/viewer_controller.rs`, `qml/GooglePhotosBrowser.qml` | `cxx_qt::Threading`, job requests, a fresh probe on demand, account confirmation and, after qualification, the live page script. |
| `qml` | Update setup, history and progress, and the order choice in `BrowseTimeline.qml`. Reuse the job controls, rows and cancel sheet. [Shared code that assumes Import](#interface) also changes. |

Reuse `Writable::stage`, `media::read`, `publish_thumbnail` and the thumbnail recipe for images. No new dependency is needed.

## Job and viewer boundary

### Job kinds

- Replace the job's `selection` with a payload that is either an import selection or an update's `{ account_id, start_item }`. Both kinds keep the account address and lookup key.
- Store `kind` from the payload. Read existing records as imports. Today one record without export paths fails the whole Jobs read and makes the queue unavailable, so parse by kind and test a queue that holds both.
- Keep one `JobRunner` for the queue. It passes each job to the import or update runner by kind.
- Offer **Choose Export…** for import source problems only.
- Add the phase `updating`. The existing phases describe an export.
- Filter history by kind with the existing `agr_job_history` index. Select the latest finished job per account **and kind**, so a finished update cannot hide a failed import in Problems.
- Keep the update's checkpoint on its `AGRJob` record. It holds the last committed step and item, and the added, matched and failed counts. Only a step commit writes these fields. A state change must not overwrite them.
- Store an update's issues as `AGRIssue` with the job ID as `import_id` and the step as `position`, so the existing index pages them. The issue list and failed count currently go through `AGRImport`, which an update does not have. An update issue has no path. List it with the item's thumbnail and capture time, not its [filename](../product-behavior.md#owner-approved-constraints).

### Setup

**New update** opens setup and **Start update** queues the job. Enable **Start update** when all of these hold.

1. P1-M9 reports a [verified item](milestone-09-google-photos-browser-architecture.md#viewer-states), or `account_unclear` for a settled item in the main timeline and the owner has confirmed the account.
2. That account has `imported = true`, which an import sets when it finishes with at least one usable entry. Check it again when the job is claimed.

The second condition needs three changes. Return `imported` with the accounts that `BrowseController` publishes. Advance the library revision when `finish_import` sets it, because the account list reloads only on a new revision. Poll while Update library is open, not just Browse and the browser.

**Start update** sends the account, item and P1-M9 epochs that the owner saw. Reject it if the viewer has moved on.

Show the address, the item's media kind and a preview. Use the retained thumbnail when the item is already matched, and otherwise show **Open in Google Photos** as text. Name each missing prerequisite beside the button.

**Confirming an unclear account.** The owner picks one imported account. Keep the choice in memory, bound to the current page document. It expires when a page loads, the page process is lost or the library changes, and a different address read from the page always wins. Because opening an item loads a new document, a job cannot open its own item under a confirmation. It runs only if the item it needs is already open in the confirmed document. Otherwise it stops with `account_unclear`. The stopped job then offers **Open Item**, which loads its saved item in the browser. The owner confirms the account there and selects **Resume**.

### Viewer requests

The runner works on the job thread and the page lives on the Qt thread. `ViewerSource` hides that split. The viewer controller registers itself with the job worker, as the job controller does with `Command::Attach`. With none registered, the job stops as `viewer_unavailable`. The queue still works without a window.

| Request | Verified reply |
| --- | --- |
| Open an item | Account, item ID, media kind and document |
| Read the open item | Filename, caption, dimensions, displayed time with any offset, and location, each optional |
| Fetch its image | Bytes of the displayed image or video poster |
| Next from an item | The next item, or a verified end |

- Send one request at a time, tagged with the job ID, generation, step and P1-M9's document and route epochs. Queue it to the Qt thread and wait on a channel.
- Build an item's address with the `/u/<n>` prefix of the current page, or none if it has none. A bare `/photo/<id>` can open the browser's first account. Never store the prefix, because the number can change and does not identify the account.
- Ask for a fresh probe before each read, fetch and **Next**, and again before the commit. P1-M9 stops probing once an item is verified, so its saved observation does not show a later account change.
- Parse item details separately from P1-M9's `Reply`, which accepts exactly three fields and 4 KiB. Accept at most 64 KiB, the exact field types and nothing else.
- Wake at least every 250 ms to check the job's cancel flag, and give up after 30 seconds. Quitting destroys the page before it joins the job thread, so an unbounded wait would hang the app. A closed channel means the app is quitting. End the run as `NotRunning` and write no job state, so the next open records `app_closed`.
- Accept **Next** only if the origin was the expected item, the document is unchanged, the route changed once, and P1-M9's two equal replies confirm the destination and account.
- After a lost reply, reopen the last committed item and request **Next** again. Never assume that a press had no effect.
- Any route change the job did not request means the owner moved the page. Stop the job.
- A stopped request can still move the page. Keep it outstanding until its reply arrives or a new document replaces the page, and send no other request before then. Otherwise the next update could blame the owner for that move.
- If a job needs the browser before the owner has opened it, the viewer controller signals `MainWindow` to set `browserLoaded` and leave `browserOpen` false.
- Reject an image whose origin is not on the qualified list, that redirects, or that exceeds 16 MiB. Never store or log its address.

### Run

1. Check the account and prerequisite. If a step is already committed, open its item, verify the item and account, and go to step 4 without committing it again. Otherwise open the starting item.
2. Read the item. Fetch its image only if the matched record has no intact thumbnail, so most known items need no download.
3. Commit the step. The first step adds no link.
4. Request **Next** and repeat from step 2 until the timeline ends.

### Outcomes

Saved steps stay in every case. A stopped or failed update appears in **Problems** under the same rule as an import. The runner `Outcome` carries only import interruptions today, so add variants that stop or fail a job with one of these reasons.

| Result | Job state and reason | What the owner can do |
| --- | --- | --- |
| Verified end | Done | None |
| Initial import is missing | Failed, `import_incomplete` | Import the account, then start a new update. |
| Another account is signed in | Stopped, `viewer_account` | Open the named account in the browser, then Resume. The job continues with that page's `/u/<n>` prefix. |
| Signed out | Stopped, `signed_out` | Sign in, then Resume. |
| Account cannot be identified | Stopped, `account_unclear` | **Open Item**, confirm the account, then Resume. |
| The owner moved the page | Stopped, `viewer_moved` | Resume. |
| Page failed, timed out, refused access, or had no usable **Next** control | Stopped, `viewer_unavailable` | Check the connection and the page in the browser, then Resume. |
| The saved item no longer opens in the main timeline | Stopped, `item_unavailable` | Try Resume, or cancel and start a new update from another item. |
| **Next** returned an item already visited by this job | Failed, `repeated_item` | Start a new update. |
| Storage or library failure | As for an [import](milestone-07-job-queue-and-import-controls-architecture.md#outcomes) | As for an import |

An item whose details or image cannot be read is not a job failure. Commit its ID and position with the issue `item_unreadable` or `image_unavailable`, count it as failed and list it in **Problems**. A later update that visits it tries again.

Always allow **Resume** for a stopped update. The runner checks the account and item when the job is claimed, because the queue cannot read page state safely from its own threads.

## Match viewer items

Display images differ from Takeout originals, so their digests cannot match. Resolve an item within its account in this order.

1. **Seen before.** A viewer source for this item already points to a record.
2. **Takeout item ID.** Exactly one record has a Takeout source with this ID.
3. **Corroborated match.** Exactly one record has the same original filename and dimensions, and its capture time falls in the displayed minute. If the page shows no offset, search from 14 hours before to 14 hours after the displayed time and still require one result. All three fields must be present.
4. **New record.** If more than one record fits rule 2 or 3, also add an `ambiguous_media` issue.

For rule 3, compare the displayed filename with the sidecar `title`, or with the record's `filename` if it has no sidecar. The record's `filename` comes from the export path, where Takeout can add `(1)` or `-edited`. P1-M6 reads the title to pair files but does not store it.

Both source types use `AGRSource`. Give a viewer source `kind: 'viewer'` and a key hashed from the account ID and item ID, so rules 1 and 2 cannot confuse them.

Rules 2 and 3 skip a record that already belongs to another viewer item. Two identical uploads share one Takeout record but hold two positions in Google Photos, so the second becomes its own record. Otherwise the step would link a record to itself.

**Qualify the Takeout ID first.** Some export parsers define a `url` field in the sidecar. P1-M6 neither recorded nor reads it, and no reviewed source confirms its format. Before step 3 of the [delivery order](#delivery-and-handoffs), check the field in the owner's export and report only its presence, path shape and uniqueness. Compare a few IDs with the item IDs shown by P1-M9 as the owner opens those items.

- If they agree, parse the ID with P1-M9's item rule and store it on the Takeout source as `viewer_item`.
- If they disagree or the field is absent, omit rule 2. Every item that fails rule 3 becomes a second record for media already imported. Report the expected duplicate rate to the owner before enabling live updates.

Store the sidecar title as `title` on the source in either case. Neither value reaches sources already in the library, because `write_items` only counts a source it knows. Make it fill both when they are missing, and test that a repeated import does so without adding media. Tell the owner to repeat the import before the first update. Leave the inventory version unchanged, because matching and work order do not change.

### Reuse viewer items during import

An import must not add an item again after **Update library** added it. [Owner decision](../product-behavior.md#owner-approved-constraints). The viewer image is not the original file, so the digest cannot show that they are the same. When `write_items` finds no record with the file's digest, look for one in the account that has a viewer source and no `digest`.

1. Match the Takeout item ID, if qualified.
2. Otherwise match the original filename, dimensions and capture time as in rule 3 above. All three are required. The stand-in filename for an unnamed item never matches.

- **One match.** Add no media and count the file as reused. Attach the Takeout source and observations to the record, and fill in its `digest`, `filename`, `format`, dimensions, `bytes`, `duration_ms` and `summary`. Keep its ID, links, position and thumbnail. It then matches by digest like any imported record. A second file in the same batch cannot claim it unless the bytes are identical.
- **No match.** Add a record as today.
- **Several matches.** Add a record with an `ambiguous_media` issue, because the app cannot tell which one is the same item.

A viewer item without a filename, dimensions or time can be matched only by its Takeout ID. If that ID is not qualified, such an item can still be duplicated. Include it in the rate reported to the owner.

Apply this rule when a batch commits, so unfinished imports use it too. It does not change sidecar pairing or work order, so the inventory version stays the same.

## Step commit and Browse

### Commit one step

Publish any thumbnail under the filesystem lock, then take the graph lock, as P1-M6 does. In one transaction:

1. Look up the receipt `update:<job ID>:<item ID>`. The same step number is a replay and returns the stored result. A different step number is a repeated item. This unique key is also the durable list of visited items.
2. Require the job to be Running in this generation, with the expected previous step and item.
3. Resolve the item and write its source, observation, thumbnail and issues. Put the item ID in the source's `viewer_item`. Write an observation only when its values differ from the source's newest one, with the key `<source key>:viewer:<job ID>:<step>` and the time it was read. The import key `<source key>:<origin>` allows only one observation per origin.
4. Apply the link rules and update the position markers.
5. Advance the checkpoint and counts, write the receipt, and advance the library revision if visible data changed.

At a verified end, retire the last item's old successor and mark the job Done in the same transaction. Resolve a lost reply by reading the receipt, or the job state at the end, under the graph lock.

### Viewer metadata

- Always give a new record a `filename` and `kind`. One record without either makes Browse reject the whole page. If the viewer shows no filename, store `Google Photos item`, which the interface never shows. If it shows no kind, use the fetched media's kind, or `photo`. Correct either value when a later step learns it.
- Store the image digest as `rendition_digest`. Leave `digest` empty so that Takeout matching never compares the two. Give new records a `summary`, because Browse details require one for any record with a time.
- Treat a displayed time with an offset as an instant with one-minute precision. Without an offset, keep it as a local time.
- Fill in a missing capture time from the viewer. Replace a Takeout instant only if the viewer shows an offset and a different minute. An export that is already imported is older than the viewer's observation, so this follows the [capture-time order](../software-architecture.md#independent-library-orders).
- Mark whether the viewer filled in a time or replaced one. A later import overwrites a filled-in time and clears the mark. It keeps a replaced one, because an import reuses a record only when its instants agree with the stored ones and so repeats the old time. `write_items` currently sets `capture_ms` whenever a new source wins, so it must check the mark.
- Use the viewer's caption only if the record has none. An import that supplies one then replaces it.
- Keep stored capture ranks as they are and add the viewer evidence beside them. Exclude it from import compatibility checks, since its precision would cause false conflicts.
- Keep the displayed location as evidence. Use it only if the record has no location, and never label it as camera GPS.
- Update `capture_unknown` with the capture time. When the viewer value is the effective one, record its observation key on the media record. Item details read that key before the stored ranks and show **Google Photos** as the origin.

### Link rules

Use one `AGR_NEXT` relationship for an active link, `AGR_NEXT_PENDING` for a pending one and `AGR_NEXT_PAST` for a retired one. Each records its job, step and time. For an observed A → C:

1. If A → C is already active, change nothing.
2. Otherwise retire A's other successor and C's other predecessor, and drop pending links that leave A or enter C. Keep all media.
3. If C already leads to A, hold A → C as pending and show a gap.
4. Otherwise activate A → C.
5. After retiring a link, recheck the account's pending links one at a time and activate any that no longer form a loop. Each activation can affect the next check.

Check rules 3 and 5 inside the step transaction with one `shortestPath((c)-[:AGR_NEXT*]->(a))` query. Do not follow links with one request each, because the transaction holds the library lock that Stop and Cancel also need.

Checked on 2026-12-13 with Neo4j 2026.11.0 on the target Mac, using a synthetic chain of 100,000 items over the Query API, without the app, its lock or other data.

| Query | Time |
| --- | --- |
| `shortestPath` between items about 50,000 links apart, or on two 50,000-item chains that do not meet | 13–14 ms |
| Follow one link per request | 8 ms per link, or about 7 minutes for 50,000 |
| Next 48 rows with `[:AGR_NEXT*1..49]` | 7 ms |
| Last item of a segment 50,000 links away | 53 ms |

Delivery repeats this through the real step commit, and also with 100 pending links, which rule 5 checks one by one.

### Schema version 5

| Index | Use |
| --- | --- |
| `AGRSource (account_id, viewer_item)` | Find an item by its Google Photos ID. |
| `AGRMedia (account_id, filename)` | Find viewer items that an imported file may match. |
| `AGRMedia (account_id, viewer_head, id)` | List the first item of each segment. |
| `AGRMedia (account_id, viewer_position, id)` | Page the items without a verified position. |

- An item is `linked` in `viewer_position` exactly when it has an active link, and `unverified` otherwise. A visited item without a link stays `unverified`, because nothing is known about its place.
- An item has `viewer_head` exactly when it has an active successor and no active predecessor. The value is the time that became true.
- Recompute both for every item whose links changed in the step, including displaced ones. Every import since schema version 2 has written `unverified`, so no backfill is needed. Set it on new viewer records too.
- Add no node labels. The library check rejects a label it does not know.
- Accept versions 1 to 4 through the backed-up upgrade. Also resume an interrupted version 4 upgrade, whether or not version 4 was published. The current code carries forward only a pending version 3. Skip the capture backfill when the source is version 4.

### Google Photos order

- Offer it for one account. With **All accounts** selected, ask the owner to choose one.
- Show segments by `viewer_head`, newest first, then by media ID. Put a labeled gap between segments and state that their relative order is unknown. Show the unverified items last in their own group.
- Make the cursor position an enum of the capture position and a viewer position of group, segment head and media ID. Read 48 rows by following links from the last row in one query, ordered by path length.
- Recheck the last row's segment before continuing. If its link was retired, reload around the selected item.
- Find a segment's last item by following its links in one query when paging backward into it. The measurements above show no need to store it.
- Keep retained rows in page order. `BrowseController` currently sorts them by capture time after each page, which would scramble this order.
- Support single selection, Command-click and Command–A. Limit a Shift selection to the retained rows and store it as individual IDs, because the current range compares capture times.
- On an order change, keep the current item and focus, and clear range and account-wide selections.

## Interface

- Reuse the import history, progress and job controls for updates. These parts assume Import today:
  - `JobController` holds one history, one open job and one issue list. Keep one of each per kind, so opening an update does not replace the open import.
  - `MainWindow.runJob` sends **View progress** to Import, and `selectedJob` is empty outside Import, which disables the Job menu. Choose both by kind.
  - `JobText` titles every job `Import` and tells the owner to start a new import for a reason it does not know. Add text for the update title, the `updating` phase and every new reason and issue.
  - The missing-thumbnail problem suggests an import. Suggest an update for an item that has only a viewer source.
- Progress shows the account, starting item, last saved item and the added, matched and failed counts. The total is unknown, so use an indeterminate indicator without a percentage.
- Leave out the call limit, descriptions and follow-up controls. [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [P1-M14](milestone-14-photo-titles-and-descriptions-architecture.md) and [P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs) add them.
- If the library needs an upgrade, point to the existing upgrade screen in Import.
- Add the new labels to [UX terms](../ux-terms.md) and **Open Item** to the [action catalog](../ux-actions.md#action-catalog).

## Delivery and handoffs

Each step ends with passing tests.

1. **Job kinds.** Change the core job types, storage, history and Problems. Test a queue with both kinds and every new reason with the in-memory store. Existing import tests keep passing.
2. **Schema.** Add version 5 and its upgrades. Extend the upgrade fixture with `4-populated` and an interrupted version 4 upgrade, both before and after version 4 was published.
3. **Rules.** Qualify the Takeout ID, store it and the sidecar title during import, then write the matching, import reuse, capture-time and link rules as pure functions with their tests.
4. **Step commit.** Add `updates.rs` and a disposable Neo4j test, `disposable_neo4j_updates_the_library`, using the existing `Fault` points. Cover replay, a lost reply, two accounts, each link rule and a Takeout import after an update with one, no and several matches, and [measure long chains](#link-rules). Add it to the [test data table](../contribution-guide.md#test-data).
5. **Runner.** Run jobs against a scripted `ViewerSource`. Cover every outcome, Stop during each request, a late reply after Stop, no registered viewer, and quitting while a request is waiting. Then connect the viewer controller and test it on the local pages, including a second account under `/u/1`.
6. **Browse order.** Add the read queries, cursor and controller changes, then the order choice.
7. **Interface.** Add setup, confirmation, history and progress with a stub controller in the Qt Quick tests. For live checks, fill a disposable library through the step-commit fixture with finished and stopped updates, then open the app on it. This shows history, progress and Google Photos order while **Start update** is disabled.
8. **Live route.** Qualify the page with the owner, write its script and enable **Start update**. If a check fails, record the blocker and leave it disabled.

P1-M11 uses the viewer source's item ID for [suppression](milestone-11-removal-and-reimport-architecture.md#suppression-and-allow-reimport), where a suppressed item still advances the checkpoint. P1-M14 uses `rendition_digest` to verify an image that it fetches again.
