# P1-M10 — Update Library Architecture

Status: Planned

Add Update library as a second job kind in the shared queue. The core owns the job, matching and order rules, the desktop supplies viewer observations, and Neo4j commits each step atomically.

## Live viewer qualification

Build and accept the application, storage and GUI against a fixture viewer first. The live route has two separate blockers.

**Permission.** Checked on 2026-12-13, Google's terms prohibit automated access that violates machine-readable instructions, and the Google Photos robots file disallows `/photo/` for every user agent. Its silence about `/u/<n>/photo/` does not grant permission. The owner's own sign-in covers browsing only. Pressing **Next** or fetching media from a job needs an [owner decision](../product-behavior.md#deferred-owner-decisions) based on a documented permitted route. [Google Terms of Service](https://policies.google.com/terms?hl=en&gl=KR) · [Google Photos robots.txt](https://photos.google.com/robots.txt) · [Viewer research](../archive/research/p1-m1/google-photos.md#what-worked-in-bu)

Until then, keep **Start update** disabled in the app and explain that updates from Google Photos are not available yet. Only tests can supply the fixture viewer. Do not add a setting, environment variable or command-line argument that enables the live route.

**Page behavior.** Once a route is permitted, qualify these points with the owner before writing the live script. Record sanitized structure only.

| Question | If the answer is no |
| --- | --- |
| Does the page render and move between items while the browser is closed? | Test keeping the view visible beneath the opaque workspace. If that also fails, report to the owner, because updates would then need the browser open. |
| Does **Next** change the route within one document, and is the end of the timeline distinct from a missing control? | Stop and report. Order cannot be verified. |
| Does an item keep the same ID across sessions? | Stop and report. Saved positions and mappings depend on it. |
| Which fields does the Info panel expose, and does it include the filename, original dimensions and a time offset? | Match with Takeout item IDs alone. |
| Which exact HTTPS origins serve images, and can the page script fetch from them without a redirect? | Keep the item without a thumbnail. |

## Affected modules

P1-M7 expected the queue to stay unchanged. Its scheduling does, but its job type, storage and Problems query assume an import.

| Area | Change |
| --- | --- |
| `crates/agentic-graph-rag-core/src/jobs` | Job kinds, the update payload and progress, new stop reasons, and kind-aware actions. |
| `crates/agentic-graph-rag-core/src/update.rs` | The `ViewerSource` port, item matching and link rules as pure functions. |
| `crates/agentic-graph-rag-core/src/import` | The viewer item ID in a sidecar, the `Viewer` origin and its capture-time rank. |
| `crates/agentic-graph-rag-core/src/browse.rs` | Positions and cursors for Google Photos order. |
| `src/local_library` | `updates.rs` for step commits. Changes to `jobs.rs`, `imports.rs`, `browse.rs`, `neo4j.rs` and `writable.rs`. |
| `src/library_update` | The update runner and the desktop side of `ViewerSource`. |
| `src/job_worker.rs`, `src/job_controller.rs` | History by kind, and the update commands and rows. |
| P1-M9 viewer controller and browser | Job requests, account confirmation and, once permitted, the live page script. |
| `qml` | Update setup, history and progress, and the order choice in `BrowseTimeline.qml`. Reuse the job controls, rows and cancel sheet. |

Reuse `Writable::stage`, `media::read`, `publish_thumbnail` and the thumbnail recipe for images. No new dependency is needed.

## Job and viewer boundary

### Job kinds

- Replace the job's `selection` with a payload that is either an import selection or an update's `{ account_id, start_item }`. Both kinds keep the account address and lookup key.
- Store `kind` from the payload. Read existing records as imports. Today one record without export paths fails the whole Jobs read and makes the queue unavailable, so parse by kind and test a queue that holds both.
- Keep one `JobRunner` for the queue. It passes each job to the import or update runner by kind.
- Offer **Choose Export…** for import source problems only.
- Filter history by kind with the existing `agr_job_history` index. Select the latest finished job per account **and kind**, so a finished update cannot hide a failed import in Problems.
- Keep the update's checkpoint on its `AGRJob` record. It holds the last committed step and item, the first item of the current unbroken run, and the added, matched and failed counts. Only a step commit writes these fields. A state change must not overwrite them.

### Setup

**New update** opens setup and **Start update** queues the job. Enable **Start update** when all of these hold.

1. P1-M9 reports a [verified item](milestone-09-google-photos-browser-architecture.md#viewer-states), or `account_unclear` for a settled item in the main timeline and the owner has confirmed the account.
2. That account has `imported = true`, which an import sets when it finishes with at least one usable entry. Check it again when the job is claimed.

Show the address, the item's media kind and a preview. Use the retained thumbnail when the item is already matched, and otherwise show **Open in Google Photos** as text. Name each missing prerequisite beside the button.

**Confirming an unclear account.** The owner picks one imported account. Keep the choice in memory, bound to the current page document. It expires when a page loads, the page process is lost or the library changes, and a different address read from the page always wins. Because opening an item loads a new document, a job cannot open its own item under a confirmation. It runs only if the item it needs is already open in the confirmed document. Otherwise it stops with `account_unclear`. The stopped job then offers **Open Item**, which loads its saved item in the browser. The owner confirms the account there and selects **Resume**.

### Viewer requests

The runner works on the job thread and the page lives on the Qt thread. `ViewerSource` hides that split.

| Request | Verified reply |
| --- | --- |
| Open an item | Account, item ID, media kind and document |
| Read the open item | Filename, caption, dimensions, displayed time with any offset, and location, each optional |
| Fetch its image | Bytes of the displayed image or video poster |
| Next from an item | The next item, or a verified end |

- Send one request at a time, tagged with the job ID, generation, step and P1-M9's document and route epochs. Queue it to the Qt thread and wait on a channel.
- Wake at least every 250 ms to check the job's cancel flag, and give up after 30 seconds. Quitting destroys the page before it joins the job thread, so an unbounded wait would hang the app. A closed channel means the app is quitting. End the run as `NotRunning` and write no job state, so the next open records `app_closed`.
- Accept **Next** only if the origin was the expected item, the document is unchanged, the route changed once, and P1-M9's two equal replies confirm the destination and account.
- After a lost reply, reopen the last committed item and request **Next** again. Never assume that a press had no effect.
- Any route change the job did not request means the owner moved the page. Stop the job.
- Load the browser without showing it if a job needs it before the owner has opened it.
- Reject an image whose origin is not on the qualified list, that redirects, or that exceeds 16 MiB. Never store or log its address.

### Run

1. Check the account and prerequisite. If a step is already committed, open its item, verify the item and account, and go to step 4 without committing it again. Otherwise open the starting item.
2. Read the item. Fetch its image only if the matched record has no intact thumbnail, so most known items need no download.
3. Commit the step. The first step adds no link.
4. Request **Next** and repeat from step 2 until the timeline ends.

### Outcomes

Saved steps stay in every case. The runner `Outcome` carries only import interruptions today, so add variants that stop or fail a job with one of these reasons.

| Result | Job state and reason | What the owner can do |
| --- | --- | --- |
| Verified end | Done | None |
| Initial import is missing | Failed, `import_incomplete` | Import the account, then start a new update. |
| Another account is signed in | Stopped, `viewer_account` | Switch to the named account, then Resume. |
| Signed out | Stopped, `signed_out` | Sign in, then Resume. |
| Account cannot be identified | Stopped, `account_unclear` | **Open Item**, confirm the account, then Resume. |
| The owner moved the page | Stopped, `viewer_moved` | Resume. |
| Page failed, timed out, or had no usable **Next** control | Stopped, `viewer_unavailable` | Check the connection, then Resume. |
| The saved item no longer opens in the main timeline | Stopped, `item_unavailable` | Try Resume, or cancel and start a new update from another item. |
| **Next** returned an item already visited by this job | Failed, `repeated_item` | Start a new update. |
| Storage or library failure | As for an [import](milestone-07-job-queue-and-import-controls-architecture.md#outcomes) | As for an import |

An item whose details or image cannot be read is not a job failure. Commit its ID and position, count it as failed and list it in **Problems**. A later update that visits it tries again.

Always allow **Resume** for a stopped update. The runner checks the account and item when the job is claimed, because the queue cannot read page state safely from its own threads.

## Match viewer items

Display images differ from Takeout originals, so their digests cannot match. Resolve an item within its account in this order.

1. **Seen before.** A viewer source with this item ID already points to a record.
2. **Takeout item ID.** Exactly one record has a Takeout source with this ID.
3. **Corroborated match.** Exactly one record has the same filename and dimensions, and its capture time falls in the displayed minute. If the page shows no offset, search from 14 hours before to 14 hours after the displayed time and still require one result. All three fields must be present.
4. **New record.** If more than one record fits rule 2 or 3, also add an `ambiguous_media` issue.

Rules 2 and 3 skip a record that already belongs to another viewer item. Two identical uploads share one Takeout record but hold two positions in Google Photos, so the second becomes its own record. Otherwise the step would link a record to itself.

**Qualify the Takeout ID first.** Some export parsers define a `url` field in the sidecar. P1-M6 neither recorded nor reads it, and no reviewed source confirms its format. Before step 3 of the [delivery order](#delivery-and-handoffs), check the field in the owner's export and report only its presence, path shape and uniqueness. Compare a few IDs with the item IDs shown by P1-M9 as the owner opens those items.

- If they agree, parse the ID with P1-M9's item rule and store it on the Takeout source as `viewer_item`. Importing the same export again fills it for existing sources, even though it adds no media. Leave the inventory version unchanged, because matching and work order do not change. Tell the owner to repeat the import before the first update.
- If they disagree or the field is absent, omit rule 2. Every item that fails rule 3 becomes a second record for media already imported. Report the expected duplicate rate to the owner before enabling live updates.

A later Takeout import still matches by digest, so it adds a second record for an item first seen in the viewer. Changing that needs an owner decision because it changes the [reuse rule](../product-behavior.md#import-and-timeline-order).

## Step commit and Browse

### Commit one step

Publish any thumbnail under the filesystem lock, then take the graph lock, as P1-M6 does. In one transaction:

1. Look up the receipt `update:<job ID>:<item ID>`. The same step number is a replay and returns the stored result. A different step number is a repeated item. This unique key is also the durable list of visited items.
2. Require the job to be Running in this generation, with the expected previous step and item.
3. Resolve the item and write its source, observation, thumbnail and issues. Reuse `AGRSource` with the item ID in `viewer_item`, and write an observation only when its values changed.
4. Apply the link rules and update segment markers.
5. Advance the checkpoint and counts, write the receipt, and advance the library revision if visible data changed.

At a verified end, retire the last item's old successor and mark the job Done in the same transaction. Resolve a lost reply by reading the receipt, or the job state at the end, under the graph lock.

### Viewer metadata

- Store the image digest as `rendition_digest`. Leave `digest` empty so that Takeout matching never compares the two. Give new records a `summary`, because Browse details require one for any record with a time.
- Treat a displayed time with an offset as an instant with one-minute precision. Without an offset, keep it as a local time.
- Fill in a missing capture time from the viewer. Replace a Takeout instant only if the viewer shows an offset and a different minute. Keep that value until a newer viewer observation replaces it.
- Keep stored capture ranks as they are and add the viewer evidence beside them. Exclude it from import compatibility checks, since its precision would cause false conflicts.
- Keep the displayed location as evidence. Use it only if the record has no location, and never label it as camera GPS.
- Update `capture_unknown` with the capture time. When the viewer value is the effective one, record its observation key on the media record. Item details read that key before the stored ranks and show **Google Photos** as the origin.

### Link rules

Use one `AGR_NEXT` relationship for an active link, `AGR_NEXT_PENDING` for a pending one and `AGR_NEXT_PAST` for a retired one. Each records its job, step and time. For an observed A → C:

1. If A → C is already active, change nothing.
2. Otherwise retire A's other successor and C's other predecessor, and drop pending links that leave A or enter C. Keep all media.
3. If C already leads to A, hold A → C as pending and show a gap. Start a new unbroken run at C.
4. Otherwise activate A → C.
5. After retiring a link, recheck the account's pending links and activate any that no longer form a loop.

For rule 3, the job's current run is already unbroken from its first item to A, and the receipt check excludes items the job visited. Search only backward from the run's first item and forward from C, one link at a time in turn, until either side ends or they meet. Measure this with 100,000 synthetic links, including a start near the middle.

### Schema version 5

| Index | Use |
| --- | --- |
| `AGRSource (account_id, viewer_item)` | Find an item by its Google Photos ID. |
| `AGRMedia (account_id, viewer_head, id)` | List the first item of each segment. |
| `AGRMedia (account_id, viewer_position, id)` | Page the items without a verified position. |

- Set `viewer_head` to the time an item became the first of its segment, and remove it when the item gains a predecessor.
- `viewer_position` is already `unverified` on every imported item. Set it to `linked` for a visited item and back to `unverified` when an item loses its last active link. No backfill is needed.
- Add no node labels. The library check rejects a label it does not know.
- Accept versions 1 to 4 through the backed-up upgrade. Also resume an interrupted version 4 upgrade, whether or not version 4 was published. The current code carries forward only a pending version 3.

### Google Photos order

- Offer it for one account. With **All accounts** selected, ask the owner to choose one.
- Show segments by `viewer_head`, newest first, then by media ID. Put a labeled gap between segments and state that their relative order is unknown. Show the unverified items last in their own group.
- Make the cursor position an enum of the capture position and a viewer position of group, segment head and media ID. Page 48 rows by following links from the last row.
- Recheck the last row's segment before continuing. If its link was retired, reload around the selected item.
- Find a segment's last item by following its links when paging backward into it. Measure this on the 100,000-item chain before storing anything extra.
- Keep retained rows in page order. `BrowseController` currently sorts them by capture time after each page, which would scramble this order.
- Support single selection, Command-click and Command–A. Limit a Shift selection to the retained rows and store it as individual IDs, because the current range compares capture times.
- On an order change, keep the current item and focus, and clear range and account-wide selections.

## Interface

- Reuse the import history, progress and job controls for updates. Route **View progress** by job kind.
- Progress shows the account, starting item, last saved item and the added, matched and failed counts. The total is unknown, so use an indeterminate indicator without a percentage.
- Leave out the call limit, descriptions and follow-up controls. [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md), [P1-M14](milestone-14-photo-titles-and-descriptions-architecture.md) and [P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs) add them.
- If the library needs an upgrade, point to the existing upgrade screen in Import.
- Add the new labels to [UX terms](../ux-terms.md) and **Open Item** to the [action catalog](../ux-actions.md#action-catalog).

## Delivery and handoffs

Each step ends with passing tests.

1. **Job kinds.** Change the core job types, storage, history and Problems. Test a queue with both kinds and every new reason with the in-memory store. Existing import tests keep passing.
2. **Schema.** Add version 5 and its upgrades. Extend the upgrade fixture with `4-populated` and an interrupted version 4 upgrade.
3. **Rules.** Qualify the Takeout ID, then write the matching, capture-time and link rules as pure functions with their tests.
4. **Step commit.** Add `updates.rs` and a disposable Neo4j test, `disposable_neo4j_updates_the_library`, using the existing `Fault` points. Cover replay, a lost reply, two accounts and each link rule, and measure long chains. Add it to the [test data table](../contribution-guide.md#test-data).
5. **Runner.** Run jobs against a scripted `ViewerSource`. Cover every outcome, Stop during each request, and quitting while a request is waiting.
6. **Browse order.** Add the read queries, cursor and controller changes, then the order choice.
7. **Interface.** Add setup, confirmation, history and progress with a stub controller in the Qt Quick tests. For live checks, fill a disposable library through the step-commit fixture with finished and stopped updates, then open the app on it. This shows history, progress and Google Photos order while **Start update** is disabled.
8. **Live route.** Only after the owner's decision, qualify the page and write its script. Otherwise record the blocker and leave **Start update** disabled.

P1-M11 uses the viewer source's item ID for [suppression](milestone-11-removal-and-reimport-architecture.md#suppression-and-allow-reimport), where a suppressed item still advances the checkpoint. P1-M14 uses `rendition_digest` to verify an image that it fetches again.
