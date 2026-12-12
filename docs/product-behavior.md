# Product behavior

Status: Active

The goal for v1.0.0 is to let the owner build and manage a graph of their Google Photos library on their current Mac. The design target is approximately 100,000 photos.

## Intended capabilities

- Build one library from multiple Google accounts. Use **Import** to add each account's initial library from a Google Takeout export and **Update library** to apply incremental changes from its signed-in Google Photos browser. [Import and timeline order](#import-and-timeline-order)
- Write a title and description for each photo or video, identify visual similarities and themes, and capture available dates, times and locations.
- Use **Analyze** to build a connected graph from those descriptions when the owner chooses. [AI processing](#ai-processing)
- Use **Review** to check and automatically fix the triples for a chosen set of photos and videos. [Review](#review)
- Start, stop, resume and cancel import, update, analyze and review jobs from one queue. [Jobs and the job queue](#jobs-and-the-job-queue)
- Analyze videos using their opening frames. Keep each video as one timeline item and identify which frames support a finding. Decide the frame count during implementation.
- Manage metadata, descriptions and subject–predicate–object triples in a graph database. [AI processing](#ai-processing)
- Inspect and correct the graph, search for photos, find similar photos and explore nodes and edges interactively.
- Ask natural-language questions and see the photos that support the answer.
- Choose AI backends in [Settings](ux-gui.md#settings).

## AI processing

AI processing has three steps that the owner starts separately.

| Step | Started from | AI output |
|------|--------------|-----------|
| Describe | **Import** or **Update library** | A title and a description for each photo or video. |
| Analyze | **Analyze** | Subject–predicate–object triples that connect items, places, events, activities and things. |
| Review | **Review** | Fixes to those triples, each with a reason. [Review](#review) |

**Describe.** The app uses the configured description backend to write both texts, from the image for a photo and from the sampled opening frames for a video. Keep the original filename and any Google Photos caption separately. Show the filename until a generated title exists. This step saves source metadata such as dates and locations and publishes no AI triples. Local indexing for visual similarity runs alongside it without AI calls. Described items are ready for **Browse** and text search before they are analyzed.

**Analyze.** The graph extraction agent starts from the saved title and description and can use the item's metadata, nearby photos and web searches. Beyond listing what an item shows, it connects entities to each other and across items when the evidence supports it.

```text
photo 17     ── depicts ────────▶ kayak
photo 17     ── taken during ──▶ kayak trip
photo 18     ── taken during ──▶ kayak trip
kayak trip   ── took place at ─▶ Seongsan
```

Each triple links back to its supporting evidence, including the relevant frame offsets for video findings. Uncertain connections stay provisional. For now, the app does not identify or name people. A finding can say “two people on a beach”. An item with limited evidence can yield one triple or none.

An item waits for analysis when it has a description and either has never been analyzed or its description has changed since. When starting an analyze job, the owner chooses **Waiting items** or **All items**, for one account or all accounts. **All items** also analyzes completed items again, for example after switching to a better backend. New findings replace earlier AI findings for an item only once its analysis succeeds, and the item then counts as not reviewed. Fixes made by a review stay in place while the media and its description are unchanged. If the new analysis disagrees with a fix, show the disagreement beside it. Once the media or description changes, the fix no longer holds and the new findings replace it.

The owner can assign different backends to media descriptions, graph extraction, graph review and question answering. Selecting a remote backend authorizes sending the data needed for its assigned task without an additional confirmation prompt.

Agents build and publish graph triples automatically without waiting for the owner's approval. The owner can inspect and correct the results. Owner corrections remain authoritative on subsequent runs. Show conflicting AI findings separately and preserve the corrected value.

When building facts for a photo, the agent may read details from nearby photos and use them in web searches.

During analysis, agents search the web when it adds useful context to a photo and reuse results for recurring subjects. They may send crops or whole images to a visual search provider without a per-search prompt. Text and visual search providers are independently configurable.

**Settings** holds the default call limit. Setup for each job shows that default, an estimate of the calls needed and a field to change the limit for that job alone. Say when the number of calls cannot be estimated yet. A later change to the default affects only new jobs. Each paid AI call and each web search consumes one unit from that job's allowance. Stopping and resuming preserve the count. At the limit, the job finishes the work that needs no metered call, then stops and shows the reason. The owner can raise that job's limit and resume it. Questions asked separately are outside the allowance. If the graph changes while an answer is being written, regenerate it once. If it changes again, show the matching photos without a written answer.

## Review

The owner starts a review on a set of photos and videos. An AI agent checks each item's triples and fixes them without asking. A review can take a long time, so it runs as a [job](#jobs-and-the-job-queue) and shows its progress.

**Choosing the set.** Start from either place.

- In **Review**, choose **Not reviewed** or **All analyzed items**, then narrow the set by account and capture date. Items with an unknown capture date are left out when a date is set.
- In **Browse** or **Search**, select one or more items and choose **Review…**.

Only analyzed items can be reviewed. Show how many selected items are left out because they are waiting for analysis. An item counts as reviewed until it is analyzed again.

**Checking.** For each item, the agent looks at the photo or the sampled video frames again. It compares each triple with the image, saved title and description, metadata, nearby photos and saved web findings. It makes no new web searches. If the image is unavailable, leave the item unchanged and not reviewed, and list it as failed.

**Fixing.** The agent applies fixes as it goes.

| Fix | Example |
|-----|---------|
| **Corrected** | `photo 21 has theme City streets` becomes `Coastal landscapes`. |
| **Removed** | `photo 30 taken during Jeju trip` has no supporting evidence. |
| **Added** | `photo 12 has theme Gardens` was missing. |
| **Merged** | `Trip to Jeju` and `Jeju trip` become one event. |

- Keep every owner correction. If the evidence disagrees with one, show the disagreement and leave the corrected value in place.
- Merge only events, activities, places and things of the same kind, and only with evidence that they are the same. Never merge people. A merge can change the links of items outside the set, so show how many items it affects.
- When evidence is insufficient to decide, leave the triple as it is and mark it uncertain.
- Review changes triples only. It leaves the title and description as they are, and the reason for a fix says when the image contradicts them.

**Changes and undo.** Each review keeps a list of its changes with the values before and after, the reason and the evidence. The owner can undo one change or the whole review. An undone change counts as the owner's decision, so later analyses and reviews do not repeat it. If a newer correction, analysis of changed media or review has since replaced a value, keep the newer value and explain why that change can no longer be undone. Stopping or canceling a review keeps the fixes already made, and they can still be undone.

## Jobs and the job queue

Each import, library update, analysis and review is a **job**. All jobs share one queue and run one at a time, in the order they were queued. Starting a job while another is running adds it to the end of the queue. A resumed job goes to the front.

```text
Start ──▶ Queued ──▶ Running ──▶ Done or Failed
            ▲           │
     Resume │           │ Stop, call limit or lost account
            └─ Stopped ◀┘

Cancel: Queued, Running or Stopped ──▶ Canceled
```

| Control | Available when | Effect |
|---------|----------------|--------|
| **Start** | Setup is complete | Adds the job to the queue. It runs immediately when nothing else is running. |
| **Stop** | Running | Keeps the job's checkpoint and call count, then lets the next queued job run. |
| **Resume** | Stopped | Puts the job at the front of the queue, ahead of jobs resumed earlier. It runs next, after any job already running, and continues from its checkpoint. |
| **Cancel** | Queued, running or stopped | Ends the job permanently after confirmation. Everything it has already saved stays in the library, and unfinished items are left for a later job. |

- A job that needs the owner becomes **Stopped** and shows the reason. Examples are a call limit, a lost sign-in, a different Google account or an unavailable backend. The next queued job can then run.
- Quitting the app stops the running job and every queued job. Nothing runs at the next launch until the owner resumes or starts a job.
- A problem with one item leaves the job running. List the item in **Problems** and show the number of failed items when the job is **Done**. An item whose analysis failed keeps waiting for analysis, and one whose review failed stays not reviewed. A later import or update that includes an item without a description tries it again.
- **Failed** means the job cannot continue, for example because its export is damaged. Saved results stay, and the owner can start a new job.
- An analyze or review job fixes its list of items when it first starts running. Items that arrive later wait for another job.

### Starting the next step automatically

Setup for Import and Update library offers **Analyze new items when done**. Setup for Analyze offers **Review when done**. Both are off by default.

- When the first job is **Done**, add one follow-up job to the end of the queue. It covers only the items that the first job described or analyzed. Skip the follow-up when there are none.
- A stopped, failed or canceled job starts no follow-up. If a stopped job is resumed and finishes, its follow-up starts then.
- The follow-up is an ordinary job with its own controls, history and call limit. When the option is on, setup shows a separate limit for the follow-up, filled with the default. It starts no further step, so an import never leads to a review on its own.

## Local data

Store the full text of AI-generated titles, descriptions and any scripts generated for photos or videos in the local graph database. Keep each version tied to its media item and producing AI run so evidence remains readable after restart. Keep the change list of each review locally. Removing an item from the local library removes its generated text and review changes along with its other private evidence. Keep search vectors and thumbnails on the owner's Mac. Full-resolution copies are outside the requested retention scope. [Generated media text storage](software-architecture.md#generated-media-text)

## Import and timeline order

The owner associates each Google Takeout export with its Google account before importing. Record the source account on every imported photo or video. Show the account in item details and in the history of each job. The source account identifies the library the item came from. Shared media may have a different original owner.

After an account's initial import, open an item in the Google Photos browser while signed in to that account. Start the job in **Update library**. Follow **Next** in the main Google Photos timeline until the owner stops or cancels the job or the viewer reaches the end. Reconcile observed items for that account and apply changes within the visited range. A queued update remembers its account and starting item and opens that item when its turn comes. If the browser switches accounts, stop the update. The owner can resume it once the original account is available again. [Job controls](#jobs-and-the-job-queue) [Viewer access and reliability](archive/research/p1-m1/google-photos.md#what-worked-in-bu)

Offer both orders over the same library.

- **Capture date and time** follows the effective capture timestamps across all accounts or within a selected account. Show items with missing or incomparable timestamps separately.
- **Google Photos order** follows each account's verified Next relationships from its main viewer timeline. Show gaps and items whose order is still unverified. Keep each account's timeline independent. Takeout archive order, album order and capture time provide no evidence of viewer adjacency. [Takeout and viewing order](archive/research/p1-m1/timeline-and-scale.md#google-takeout-and-viewing-order)

If a later pass observes A → C where the viewer previously showed A → B → C, replace the old sequence with A → C. Keep B and its information in the graph until the owner removes it. Later imports and updates skip a removed item until the owner selects **Allow reimport** in **Removed items**. A later run can then add the item again without its earlier corrections. A capture-time correction can change chronological placement and leaves observed viewer links intact.

### Bulk movement between accounts

When the owner moves or copies many photos or videos in Google Photos, the destination account's import can surface likely matches from the source account for batch review. The owner can record confirmed moves or copies. Both account records retain their source metadata, and the destination record links back to the source record.

A match on the destination account and a missing item in a partial source pass leave the transfer unconfirmed. A confirmed move marks the source record as historical and preserves its metadata and edit history. Browsing, search and answers hide historical records by default, and a filter shows them. A confirmed copy leaves both records current. Google Photos order for each account continues to come from that account's viewer observations. The app records movement that happened in Google Photos.
