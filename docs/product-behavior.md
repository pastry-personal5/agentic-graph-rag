# Product behavior

Status: Active

The goal for v2.0.0 is to let the owner build and manage a graph of their Google Photos library on their current Mac. The design target is approximately 100,000 photos. This document records the owner's current project decisions and deferred choices.

## Owner-approved constraints

- **Photo capture place.** P1-M34 adds an optional place from the Geoapify Free plan to the saved photo title and description. It looks up embedded GPS from the verified photo and uses a persistent geography-aware cache capped at 128 GB per library. Read `GEOAPIFY_API_KEY` first and fall back to `config.backend.geoapify.api_key` in the private global configuration. If a required place lookup is blocked, save the valid texts and stop the job automatically. Resume retries the pending place before continuing. P2-M18 extends this to videos and, for Takeout imports, uses the GPS in the sidecar metadata: `geoData` first, then the location embedded in the verified file, then `geoDataExif`. [P1-M34 plan](archive/phase-1/milestone-34-photo-capture-place-overview.md#owner-decisions) · [P2-M18 owner decisions](archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md#owner-decisions)

- **Platform.** Target the owner's Apple silicon Mac (`arm64`) running macOS 27.2.1. Use Rust with CXX-Qt, Qt Quick, and QML. Use one Cargo workspace with these layered crates: `agr-domain`, `agr-platform`, `agr-places`, `agr-takeout`, `agr-ai`, `agr-media`, `agr-library`, `agr-workflows`, and the `agr-desktop` root that builds the app. Only `agr-media` and `agr-desktop` link Qt; every other crate builds and runs its tests without Qt. `make check-boundaries` enforces the dependency direction. Adding, removing or merging a crate, or changing which crates may depend on which, needs owner approval. The owner requested this layout on 2026-12-18. [Runtime boundaries](software-architecture.md#runtime-boundaries)
- **Embedded browser.** Use Qt WebEngine for the Google Photos browser. The owner approved this dependency on 2026-12-13. Link it dynamically from the Homebrew Qt installation under LGPL-3.0. Its separate helper process is under GPL-3.0 with the Qt exception. [P1-M9 plan](archive/phase-1/milestone-09-google-photos-browser-architecture.md)
- **AI connectors.** Use [alt-ai](https://github.com/pastry-personal5/alt-ai) to list Codex models and to check which tasks each backend supports. The owner approved this dependency and its `tokio` runtime on 2026-12-16, and `tokio`'s `rt-multi-thread` feature for the Settings worker on 2026-12-17. The app pins alt-ai v6.1.0 with the P2-M2 qualification policy and per-task reasoning controls. Photo title and description requests preserve compatible JPEG, PNG, or WebP formats, prefer WebP for HEIC, and resize when needed. The assigned model and request shape determine which formats can be sent. Newly prepared Describe images use a 2,180-pixel maximum long edge across backends. [P1-M12 plan](archive/phase-1/milestone-12-settings-and-ai-backends-architecture.md#codex-model-discovery) · [Photo input preparation](archive/phase-1/milestone-15-analyze-architecture.md#photo-input-fallback)
- **Relaxed AI qualification.** On 2026-12-21 the owner approved [P2-M2](archive/phase-2/milestone-02-relaxed-ai-qualification-overview.md) across all AI backends. Use alt-ai's opt-in one-shot policy to attempt available request paths even when exact model, effort or digest qualification is missing. Keep connector restrictions, provider authorization, tool access, and validated outputs. Send the exact model ID selected by the owner, including oMLX preset suffixes.
- **Preferences storage.** Store Settings preferences in SQLite through `rusqlite` 0.44 with its `bundled` feature (MIT; SQLite is public domain). The owner approved this dependency on 2026-12-17. `PRAGMA user_version` versions the schema. On 2026-12-17 the owner dropped compatibility with `preferences.json`: the app starts a new database and deletes the old file. [P2-M17 plan](archive/phase-2/milestone-17-sqlite-preferences-architecture.md)
- **Live updates.** The owner opens the starting photo in the embedded Google Photos browser and starts the app-controlled slideshow. **Update library** downloads the stored file for each verified photo at the quality available in Google Photos, processes one slide at a time, and records verified neighbors in main-timeline order. [Live viewer qualification](archive/phase-1/milestone-10-update-library-architecture.md#live-viewer-qualification)
- **No duplicates across sources.** If an import contains an item that **Update library** already added, skip adding it again and attach the export's details to the existing record. The owner decided this on 2026-12-13. [Item matching](archive/phase-1/milestone-10-update-library-architecture.md#match-viewer-items)
- **Visual similarity.** The owner chose on 2026-12-19 to index retained photo thumbnails locally using a manually started Index job accessible from the navigation sidebar. Import and Update library make photos eligible for a later job. Similarity ranks near-duplicates and broadly similar photos together. The owner approved the local DINOv2 ViT-S/14 Core ML encoder and raw cosine cutoff 0.268864 on 2026-12-19. Indexing is independent of Describe and consumes zero metered units. Videos are deferred, and theme browsing moves to P2-M20. [P1-M18 decisions](archive/phase-1/milestone-18-visual-similarity-overview.md#owner-decisions) · [Theme Browser](archive/phase-2/milestone-20-theme-browser-overview.md)
- **Theme browsing.** On 2026-12-23 the owner approved **Browse by theme** as a view in Browse. Group photos and videos by the labels of effective theme, activity and thing findings that at least two items share. Keep findings that Review marked uncertain. Leave events out, and leave text and visual matches to Basic Search and **Find similar photos**. On 2026-12-24 the owner chose to read themes on demand, with a warm p95 of at most 4 seconds for the list and 1.25 seconds to open a theme at 100,000 items. On 2026-12-26, with shared concepts, the owner set the limit for the list to 16 seconds. [P2-M20 owner decisions](archive/phase-2/milestone-20-theme-browser-overview.md#owner-decisions)
- **Shared concepts.** On 2026-12-25 the owner chose a separate AI job that places each distinct theme, activity and thing label, in any language, under a short reviewed list of concepts. Browse by theme, Basic Search and Traverse use the placements, and Ask doesn't yet. Generic people labels and the unnamed people that Analyze finds go under People, and named people stay out. Search words are in English and Korean. The owner can change a placement, have the job place all other labels again, switch the Themes list between a tree and a flat list, and expand concepts in Traverse, which closes nodes that are no longer needed and offers a one-step **Undo**. The owner accepted a slower theme list for this, and the measured limit is 7 seconds. [Owner decisions](phase-2/milestone-07-shared-concepts-overview.md#owner-decisions)
- **Moves and copies.** On 2026-12-23 the owner approved confirming identical files as moves or copies, with a move hiding only the source account's copy, and **Undo** for one or many decisions. One **Show historical records** command in a **View** menu applies to every view. Removing a move's destination makes its hidden source current again. A later sighting in the old account leaves the decision in place and shows a notice. [P2-M22 owner decisions](archive/phase-2/milestone-22-confirm-moves-and-copies-overview.md#owner-decisions)
- **Database.** Use a separately installed local Neo4j service with integrated vector search. Use exact scoring as a reference for recall. [Local library](software-architecture.md#local-library) · [Search](software-architecture.md#search-exploration-and-answers)
- **Local configuration.** Read the Neo4j settings and password from `config/global_config.yaml` in the folder where the app starts. The file is plain text, ignored by Git, and must be private to the owner. The owner approved this in place of Keychain and `connection.json` on 2026-12-13, with the `serde-saphyr` YAML reader. [Connection settings](user-guide.md#customize-the-connection)
- **Interface.** Use a dark-only appearance for app-owned surfaces and a minimum main and Settings window size of 1500 × 900 logical pixels. The **Statistics** window can be as small as 720 × 480, and **Activity Details** 900 × 640. Use a navigation sidebar, an optional list pane, and a full-width bottom pane for Activity, Jobs, and Problems. **Ask** is part of **Search**. Use American English in UI text, docs, and identifiers. [GUI specification](ux-gui.md)
- **One record per photo.** Keep one record for byte-identical files, whichever accounts hold them, and report copies in different accounts after an import or update. The owner decided this on 2026-12-13. [Plan](archive/phase-1/milestone-28-one-record-per-photo-overview.md)
- **Unconfirmed starts.** While a job's start is unconfirmed, its call limit can't change and a retry reuses the same request, so an export is never imported twice. The owner decided this on 2026-12-17.
- **Merged items keep their AI tasks.** When an import merges a viewer-only item into the imported one, its unfinished AI tasks move to the kept item. A task the kept item already has is dropped without a Problem. The owner decided this on 2026-12-17.
- **Title and description assignments.** The owner chose on 2026-12-18 to generate a photo's title and description with one AI request. Settings has one assignment for both texts for each media kind. [P1-M14 plan](archive/phase-1/milestone-14-photo-titles-and-descriptions-overview.md#owner-decision)
- **Describe assignments and image dimensions.** On 2026-12-22 the owner requested independent AI backend, model, and reasoning effort settings for photo and video title and description generation, and a shared maximum long edge of 2,180 pixels with proportional scaling. [P2-M5](phase-2/milestone-05-media-describe-overview.md#owner-requirements) defines this policy and the recovery contract for existing frame manifests.
- **Task-level thinking.** On 2026-12-22 the owner requested upgrading the app to alt-ai 6.1.0 and adding Off to the **Reasoning Effort** dropdown under **Settings → AI Task**. Off disables thinking for the selected task where the connector and model support it. [P2-M5 plan](phase-2/milestone-05-media-describe-architecture.md#per-task-off-reasoning-effort)
- **Opening video frames.** The owner chose up to eight distinct frames, one per second starting at `0:00`. Send one single-image request per usable frame through the pinned alt-ai connector and assemble one title and description from the responses. When the opening yields no usable frame, keep the video in Browse, record one Problem, and continue. Show supporting timestamps next to video findings. P2-M18 qualifies oMLX first and delivers Takeout ingestion. A follow-up adds live Update library video descriptions. Existing videos receive descriptions when an eligible workflow encounters them again. [P2-M18 owner decisions](archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md#owner-decisions)
- **Original photos for Describe.** The owner chose on 2026-12-17 to generate photo titles and descriptions from the original Takeout file or the verified stored file downloaded by Update library at the quality Google Photos provides. Retained thumbnails serve Browse. **Activity Details** reads an imported photo from its export again to show it, and keeps only a temporary private copy. [P1-M14 plan](archive/phase-1/milestone-14-photo-titles-and-descriptions-overview.md#owner-decision)
- **Prompts.** Don't hard-code AI prompts in the codebase. Keep each prompt and the metadata it needs, such as its version and input variables, in a YAML file under `assets/prompts/`, and track those files in Git. The app embeds them at build time and reads them with `serde-saphyr` and `serde` derive. The owner decided this and approved the `serde` dependency on 2026-12-18.
- **Analyze repairs mismatched claims.** When an extracted claim lacks a literal match, its quote is ambiguous, or its event-place link lacks a valid subject, the next attempt sends the model its reply and each problem so it can correct them. If repair ends unsuccessfully, Analyze can publish earlier verified claims after rechecking the current evidence. An exact quote that occurs once in its cited input can be located locally, even if the model supplied an incorrect numeric offset. A generic `people` claim can cite any exact passage of the photo's text. Analyze ignores an extra `value_prefix` on generic people and capture-date citations. The owner decided the original repair behavior on 2026-12-18 and the event-link and offset changes on 2026-12-22. [Extraction and evidence](archive/phase-1/milestone-15-analyze-architecture.md#extraction-and-evidence) · [P2-M29](archive/phase-2/milestone-29-analyze-response-repair-overview.md)
- **People across photos.** The owner approved provisional identity inference on 2026-12-18. Describe can record a readable name and identifying detail explicitly associated with a person shown. Analyze can link the person across the cited photos when saved text for each photo independently supports the same name or distinctive identifier and a separate distinguishing detail. Use generic people otherwise. [Extraction and evidence](archive/phase-1/milestone-15-analyze-architecture.md#extraction-and-evidence)
- **Review person identity.** On 2026-12-20 the owner approved Review independently identifying people and confirming identity findings under evidence rules. Use corroborated, verified evidence and keep unsupported identity findings provisional or generic. Honor owner corrections and prohibit automatic merges of people. [P2-M24 plan](phase-2/milestone-24-review-overview.md#owner-decisions)
- **Review images and changes.** On 2026-12-23 the owner chose saved 512-pixel previews for Review: the retained thumbnail for photos and a preview of each sampled frame for videos. **Marked uncertain** and **Identity confirmed** appear in Changes with undo. [P2-M24 owner decisions](phase-2/milestone-24-review-overview.md#owner-decisions)
- **Owner corrections.** The owner approved shared entity rename, occurrence-specific separation, and a dedicated picker for conflicting owner edits during canonical merge on 2026-12-20. [P1-M20 decisions](archive/phase-1/milestone-20-owner-corrections-overview.md#entity-edits-and-merge-decisions)
- **Filenames.** Don't show the filenames of library items in the interface. Keep them in the library for matching. The owner decided this on 2026-12-13.
- **Accessibility scope.** VoiceOver support and verification are out of scope for this project. Follow the GUI requirements for keyboard navigation, focus, contrast, macOS appearance and motion settings, and accessible control properties. [GUI specification](ux-gui.md#keyboard-and-accessibility)
- **Test scope.** Accessibility tests, keyboard navigation tests and long-running live tests are exempt until P2-M28. On 2026-12-21, the owner also exempted live Ollama qualification tests throughout Phases 1 and 2, including P2-M28. Keep deterministic backend-independent regression coverage. Skip disposable Neo4j tests in milestones unrelated to what they cover. [Test scope by milestone](contribution-guide.md#test-scope-by-milestone)
- **P1-M37 refactoring.** The owner requested modular code and test suites, clear boundaries and useful abstractions, quick and selective validation for AI coding agents, reduced test-related token usage, and accurate, consistent documentation on 2026-12-18. Backward compatibility may be broken during this milestone. The iteration and completion test selection rules are in the [contribution guide](contribution-guide.md#required-validation). [P1-M37 plan](archive/phase-1/milestone-37-refactoring-overview.md#owner-direction)
- **Project rules.** License project code under Apache-2.0 and use compatible dependencies. Obtain owner approval before changing an agreed decision, changing dependencies or build tools, deleting user data, or broadly restructuring the repository. [License](../LICENSE) · [Contributor instructions](../AGENTS.md#agent-workflow)
- **Delivery.** Use numbered phases and milestones. Phase 1 starts with Research, Software Architecture, and Scaffolding, in that order. Only P1-M1 and P1-M2 are exempt from all the required formatting, Clippy, and test checks. [Phase 1 milestones](archive/phase-1/phase-1.md#milestones) · [Definition of done](development-process.md#definition-of-done)

## Deferred owner decisions

Resolve these with the owner before building on them.

| Decision | When to revisit |
| --- | --- |
| Whether and how to add visual web search, which sends a photo or crop to find matches | After v2.0.0. The owner deferred it on 2026-12-24. [Research so far](archive/phase-2/milestone-21-web-search-providers-research.md#visual-candidates) |
| Whether to build a signed `.app` bundle, including the Qt WebEngine helper and license notices | Before distributing the app or running it outside Cargo. |
| Pull request conventions | When the first pull request is opened. |

## Intended capabilities

- Build one library from multiple Google accounts. Use **Import Photos** to add each account's initial library from a Google Takeout export and **Update library** to apply incremental changes from its signed-in Google Photos browser. [Import and timeline order](#import-and-timeline-order)
- Write a title and description for each photo or video, identify visual similarities and themes, and capture available dates, times and locations.
- Use **Analyze** to build a connected graph from those descriptions when the owner chooses. [AI processing](#ai-processing)
- Use **Organize labels** to place themes, activities and things under shared concepts, such as “oak” under Trees and Plants. [User guide](user-guide.md#organize-labels-into-concepts)
- Use **Review** to check and automatically fix the triples for a chosen set of photos and videos. [Review](#review)
- Start, stop, resume and cancel import, Index, analyze, review and label jobs from one queue. Control the foreground update slideshow from the browser. [Jobs and the job queue](#jobs-and-the-job-queue)
- Analyze videos using their opening frames. Keep each video as one timeline item and identify which frames support a finding.
- Manage metadata, descriptions and subject–predicate–object triples in a graph database. [AI processing](#ai-processing)
- Inspect and correct the graph, search for photos, find similar photos and explore nodes and edges interactively.
- Ask natural-language questions and see the photos that support the answer.
- Choose AI backends in [Settings](ux-gui.md#settings).

## AI processing

AI processing has three steps that the owner starts separately.

| Step | Started from | AI output |
|------|--------------|-----------|
| Describe | **Import Photos** for photos and videos. **Update library** for photos, with videos planned as a follow-up to P2-M18. | A title and a description for each eligible item. |
| Analyze | **Analyze** | Subject–predicate–object triples that connect items, places, events, activities and things. |
| Review | **Review** | Fixes to those triples, each with a reason. [Review](#review) |

**Describe.** The app uses the configured photo title and description assignment to write both texts in one request from the verified original file. The video assignment generates one response per sampled opening frame and assembles the saved texts locally. Keep the original filename and any Google Photos caption separately. Show the generated title and description once they exist. When the photo shows a clearly readable brand label, include its original characters and a reliable romanization in the description where available. Several items can have the same generated title. Keep it as written, without a number or a new AI call to make it unique. Until then, identify an item by its preview and capture time. This step saves source metadata such as dates and locations and publishes no AI triples. Described items appear in **Browse** and are eligible for Analyze. Text search and local visual indexing are planned separately. [P2-M18 rollout](archive/phase-2/milestone-18-video-descriptions-and-evidence-overview.md#scope-and-prerequisites)

**Analyze.** The graph extraction agent reads the saved title and description and the validated original capture date. For photos, it also reads bounded evidence from nearby photos. For videos in P2-M18, it cites frame-linked observations from the selected video's description. It can also look things up on the web, as described below. Beyond listing what an item shows, it connects entities to each other and across items when the evidence supports it.

```text
photo 17     ── depicts ────────▶ kayak
photo 17     ── taken during ──▶ kayak trip
photo 18     ── taken during ──▶ kayak trip
kayak trip   ── took place at ─▶ Seongsan
```

Each triple links back to its supporting evidence, including the relevant frame offsets for video findings. Uncertain connections stay provisional. An item with limited evidence can yield one triple or none.

Describe people using details supported by the photo, such as visible clothing, posture, and actions. Analyze can infer the same person across nearby photos from corroborating saved text and keeps those findings provisional.

An item waits for analysis when it has a description and either has never been analyzed or its description has changed since. When starting an analyze job, the owner chooses **Waiting items** or **All items**, for one account or all accounts. **All items** also analyzes completed items again, for example after switching to a better backend. New findings replace earlier AI findings for an item only once its analysis succeeds, and the item then counts as not reviewed. Fixes made by a review stay in place while the media and its description are unchanged. If the new analysis disagrees with a fix, show the disagreement beside it. Once the media or description changes, the fix no longer holds and the new findings replace it.

In **Settings → AI backends**, the owner can add, edit, and remove **Codex App Server - Remote**, **Claude Code print mode - Remote**, **Ollama native chat - Local**, and **oMLX Chat Completions - Local** configurations in a table. The names follow alt-ai's [connector names](https://github.com/pastry-personal5/alt-ai/blob/main/docs/connector-names.md). Each configuration has an editable alias. Codex also has a **Profile Home** folder the owner can type or choose with the macOS folder picker. For Ollama and oMLX, the owner sets the host on this Mac, the port, and whether the model may think. oMLX needs a literal loopback IP address. All oMLX backends share one API key: `OMLX_API_KEY` if set, otherwise `config.ai_backend.omlx.api_key` in `config/global_config.yaml`, otherwise none. Settings never shows the key. P1-M32 removed Qwen Code ACP: saved rows of that type were deleted and their tasks left with no backend. [P1-M32 plan](archive/phase-1/milestone-32-ai-connectors-and-settings-polish-overview.md) [AI backends layout](ux-settings-information-architecture.md#ai-backends-layout)

The owner can assign a saved backend and model to each AI task category in **Task assignments**. Photo titles and descriptions share one card, video titles and descriptions share another, and graph extraction, graph review, and question answering each have their own card. For Codex and oMLX Qwen4, the owner chooses a supported reasoning effort per task. Qwen4 offers Low, High, and Extra High and uses High for assignments with no saved effort. Turning off **Allow thinking** overrides the selected effort for requests while preserving the saved task setting. Selecting a remote backend authorizes sending the data needed for its task. Backend modes with file or command access are off by default and require the owner to enable them. [AI settings](ux-settings-information-architecture.md#ai-task-layout)

The owner requested on 2026-12-21 that [P2-M1](archive/phase-2/milestone-01-ai-task-settings-polish-overview.md#owner-decisions) reorganize AI Task into individual **Task assignments** cards with a backend/model tree, reasoning effort dropdown and status text, followed by **Copy task assignment**. Selecting a source task by radio button and applying its backend and model updates every task assignment. Reasoning effort continues to follow each task's model selection rules.

Agents build and publish graph triples automatically without waiting for the owner's approval. The owner can inspect and correct the results. Owner corrections remain authoritative on subsequent runs. Show conflicting AI findings separately and preserve the corrected value.

When building facts for a photo, the agent may read details from nearby photos and use them in web searches.

During analysis, agents search the web when it adds useful context to a photo and reuse results for recurring subjects. The owner decided the following on 2026-12-24 for [P2-M21](archive/phase-2/milestone-21-web-research-overview.md#owner-decisions).

- Searches are text only. They go to Tavily, which may use the search text to improve its services, or to Wikipedia's free search when Tavily can't be used. The agent looks up at most two subjects for each photo or video in one analysis.
- A search can add confirmed names, where a subject is located, who made it, and short background notes. Each keeps its web source. None of them says where or when a photo was taken.
- Searches may include people's names. A web result can't identify a person in a photo by itself.
- Evidence is the excerpts that the search returns. The app doesn't open result pages.
- Visual search is a [deferred decision](#deferred-owner-decisions).

**Settings → AI Task** holds the default call limit, initially 10,000 and at most 10,000,000. The owner decided these values on 2026-12-16. Setup for each job shows that default, an estimate of the calls needed and a field to change the limit for that job alone. Say when the number of calls cannot be estimated yet. A later change to the default affects only new jobs. Each call to a Codex or Claude Code backend and each web search consumes one unit from that job's allowance. Calls to Ollama native chat - Local and oMLX Chat Completions - Local consume none. The owner decided this on 2026-12-17. A call whose outcome is unknown when the library reopens counts as used. Stopping and resuming preserve the count. At the limit, the job finishes the work that needs no metered call, then stops and shows the reason. The owner can raise that job's limit and resume it. Questions asked separately are outside the allowance. If the graph changes while an answer is being written, regenerate it once. If it changes again, show the matching photos without a written answer.

**Settings > AI backends > Throttling** sets the **Sleep interval** after each AI call for photo title and description generation or Analyze. **Auto** sleeps half the time the call took. A number sleeps that many whole seconds, from 0 to 3,600; 0, the default, turns throttling off. Each of a job's parallel requests has its own sleep. Stopping a job ends the sleep. A change applies to the next run of a job. The owner requested this on 2026-12-18. **Parallel requests** sets how many calls a job sends at once for the same work, from 1 to 4. The default is 1. A running import uses a change from its next batch, and Analyze when a job starts or resumes. The owner requested this on 2026-12-24.

## Review

The owner starts a review on a set of photos and videos. An AI agent checks each item's triples and fixes them without asking. A review can take a long time, so it runs as a [job](#jobs-and-the-job-queue) and shows its progress.

**Choosing the set.** Start from either place.

- In **Review**, choose **Not reviewed** or **All analyzed items**, then narrow the set by account and capture date. Items with an unknown capture date are left out when a date is set.
- In **Browse** or **Search**, select items and choose **Review selected…**, or choose **Review…** in an item's details.

Only analyzed items can be reviewed. Show how many selected items are left out because they are waiting for analysis. An item counts as reviewed until it is analyzed again.

**Checking.** For each item, the agent looks at a saved preview of the photo or of each sampled video frame. It compares each triple with the image, saved title and description, metadata, nearby photos and saved web findings. It makes no new web searches. An image alone never changes a place or event. That needs a saved text other than the item's own description: a photo's title or a nearby description. A video has neither, so a review leaves its places and events as they are. If the image is unavailable, leave the item unchanged and not reviewed, and list it as failed.

**Fixing.** The agent applies fixes as it goes.

| Fix | Example |
|-----|---------|
| **Corrected** | `photo 21 has theme City streets` becomes `Coastal landscapes`. |
| **Removed** | `photo 30 taken during Jeju trip` has no supporting evidence. |
| **Added** | `photo 12 has theme Gardens` was missing. |
| **Merged** | `Trip to Jeju` and `Jeju trip` become one event. |
| **Marked uncertain** | `photo 18 depicts Heron` stays, but the evidence is insufficient. |
| **Identity confirmed** | A provisional name for a person gains the required evidence. |

- Keep every owner correction. If the evidence disagrees with one, show the disagreement and leave the corrected value in place.
- Review may independently identify people and confirm identity findings when verified evidence supports them. Follow the [identity evidence rules](phase-2/milestone-24-review-architecture.md#person-identity).
- Merge only events, activities, places and things of the same kind, and only with evidence that they are the same. Never merge people. A merge can change the links of items outside the set, so show how many items it affects.
- When evidence is insufficient to decide, leave the triple as it is and mark it uncertain.
- Review changes triples only. It leaves the title and description as they are, and the reason for a fix says when the image contradicts them.

**Changes and undo.** Each review keeps a list of its changes with the values before and after, the reason and the evidence. The owner can undo one change or the whole review. An undone change counts as the owner's decision, so later analyses and reviews do not repeat it. If a newer correction, analysis of changed media or review has since replaced a value, keep the newer value and explain why that change can no longer be undone. Stopping or canceling a review keeps the fixes already made, and they can still be undone.

## Jobs and the job queue

Each import, Index, analysis, review and bulk removal is a **job**. Jobs run one at a time and enter the queue at the end when started or at the front when resumed. **Update library** uses a separate foreground session.

```text
Start ──▶ Queued ──▶ Running ──▶ Done or Failed
            ▲           │
     Resume │           │ Stop, call limit or lost account
            └─ Stopped ◀┘

Cancel: Queued, Running or Stopped ──▶ Canceled
```

| Control | Available when | Effect |
|---------|----------------|--------|
| **Start** | Setup is complete | Adds the job to the queue. |
| **Stop** | Running | Keeps the job's checkpoint and call count, then lets the next queued job run. |
| **Resume** | Stopped | Puts the job at the front of the queue, ahead of jobs resumed earlier. |
| **Cancel** | Queued, running or stopped | Ends the job permanently after confirmation. Everything it has already saved stays in the library, and unfinished items are left for a later job. |

- A job that needs the owner becomes **Stopped** and shows the reason. Examples are a call limit, a lost sign-in, a different Google account or an unavailable backend. The next queued job can then run.
- Quitting the app stops the running job and every queued job. Nothing runs at the next launch until the owner resumes or starts a job.
- A problem with one item leaves the job running. List the item in **Problems** and show the number of failed items when the job is **Done**. An item whose analysis failed keeps waiting for analysis, and one whose review failed stays not reviewed. A later import or update that includes an item without a description tries it again.
- **Failed** means the job cannot continue, for example because its export is damaged. Saved results stay, and the owner can start a new job.
- An Index, analyze or review job fixes its list of items when it first starts running. Items that arrive later wait for another job. A job that organizes labels fixes its list of labels in the same way.

### Starting the next step automatically

Import and Update library offer **Analyze new items when done**, and Analyze offers **Review when done**. Both are off for every new run.

- When the first job or update session is **Done**, add one follow-up job to the end of the queue. It covers only the items described or analyzed by that run. Skip the follow-up when there are none. An item that was removed, left the first run's account, was described again, or was already analyzed or reviewed before the follow-up reaches it is left out.
- A stopped, failed or canceled run starts no follow-up. If a stopped run is resumed and finishes, its follow-up starts then.
- The follow-up is an ordinary job with its own controls, history and call limit. When the option is on, setup shows a separate limit for the follow-up, filled with the default. It starts no further step, so an import never leads to a review on its own.

## Browse, Search, and Graph

**Browse** shows the timeline in the list pane and the selected item in the content pane. In **Search**, item actions sit above the preview and the details sit beside or below it, depending on the pane width. The **Traverse** destination supports direct selection of media nodes and bitmap links between the graph and the corresponding item in Browse. [Search and Browse GUI](ux-gui.md#search-browse-and-graph) · [Graph GUI specification](ux-graph-gui.md)

The shared toolbar opens the embedded Google Photos browser. The **Settings** gear sits at the bottom of the navigation sidebar. Settings uses a left sidebar with bitmap category icons and can group related controls into cards. The **Keyboard Shortcuts** editor lets the owner add or remove bindings and reset each action to its factory defaults. [Main window layout](ux-gui.md#main-window-layout) · [Settings layout](ux-settings-information-architecture.md) · [Keyboard Shortcuts](ux-gui.md#keyboard-shortcuts)

## Status

The owner chose on 2026-12-20 to add a **Status** destination above Settings with Overall and Per-account views. Count locally held photos and videos as items. Each account counts its own distinct items, including shared items, and the dashboard shows a separate unique library total. Waiting counts each item with any incomplete applicable stage once. Described requires title, description, and a settled or intentionally skipped capture place. Analyzed includes current successful analysis with zero supported triples. Indexed covers photos under the existing Index rules. Account-scoped bitmap shortcuts open existing setup views so the owner can start the next operation. On import start, record the counts of photo and video file entries from the verified Takeout inventory before ingesting media. Status shows the latest recorded scan for each account separately from its local item coverage. Show the current effective Analyze triple count and a separate count of triples supported by web-search evidence once P2-M21 delivers it. [P2-M19 owner decisions](archive/phase-2/milestone-19-status-overview.md#owner-decisions)

## Local data

The owner requested on 2026-12-21 that P1-M42 persist AI backend requests and responses locally for investigation of Analyze failures and poor Ask answer quality. Keep request and response content without additional redaction in a separate local database with automatic seven-day retention, correlated with attempts and workflow outcomes. Original photo files need not be stored. Use recent exchanges to identify root causes and provide data for future reinforcement learning (RL), including reinforcement learning from human feedback (RLHF) or related methods. [P1-M42 plan](archive/phase-1/milestone-42-ai-request-response-storage-overview.md#owner-decisions)

Store the full text of AI-generated titles, descriptions and any scripts generated for photos or videos in the local graph database. Keep each version tied to its media item and producing AI run so evidence remains readable after restart. Keep the change list of each review locally. Removing an item from the local library removes its generated text and review changes along with its other private evidence. Keep search vectors and thumbnails on the owner's Mac. Full-resolution copies are outside the requested retention scope. [Generated media text storage](software-architecture.md#generated-media-text)

## Import and timeline order

In **Import Photos**, the owner enters the Google account and uses the system picker to select one Takeout export as ZIP or TGZ archive parts or an extracted folder. Record the source account on every imported photo or video. Show the account in item details and in the history of each job. The source account identifies the library the item came from. Shared media may have a different original owner. [Import controls](ux-gui.md#importing-and-updating-the-library)

The owner can enter a Gmail name without `@gmail.com` or a full email address. The app supplies the Gmail suffix internally and omits it in its account labels. Other email domains remain visible. **Recent Accounts…** opens a dialog that lists accounts from accepted imports in visible Import History, most recently used first. Tab or Right Arrow accepts a displayed completion. Deleting the last visible import history entry for an account removes its suggestion. Removing an account from recents suppresses its existing import records from both the list and completion. Clear all suppresses all existing account suggestions for the current library. A later accepted import makes its account recent again. **Recent Folders…** opens a matching dialog. It remembers successfully checked extracted Takeout folders in local SQLite app preferences, most recently selected first. The owner can remove individual suggestions or clear either list while preserving job history, media, export files and the current setup.

**Settings → Import → Look up capture places** is on by default. Turning it off disables Geoapify lookups for new Takeout jobs. Takeout photos and videos use the sidecar `geoData` location, then the location embedded in the verified file, then the sidecar `geoDataExif` location. Sidecar locations, including ones Google Photos estimated or the owner edited, are sent to Geoapify. **Update library** sends only embedded photo locations. An import stopped by a required lookup can **Resume** when eligible or **Continue without capture places**. Continuing skips the pending and remaining lookups for that job and preserves saved places and descriptions. [Import settings](ux-settings-information-architecture.md#import-settings-layout)

Keep one media record for byte-identical files, even across accounts or when their dates or captions disagree. Record every account that holds the item and keep each account's source values. Also reuse an item that **Update library** added first when exactly one [matches the imported file](archive/phase-1/milestone-10-update-library-architecture.md#match-viewer-items). Keep other ambiguous matches separate and report them. Retain source provenance and thumbnails for photos and videos. Leave Trash and Locked Folder items out of the import and report each skipped folder. [Takeout ingestion](archive/phase-1/milestone-06-takeout-ingestion-overview.md)

After an account's initial import, open a photo in its main Google Photos timeline, set **Slideshow interval** in the browser bar, and select **Start slideshow**. The factory default is 15 seconds. The app waits for the selected interval and the save to finish before advancing. Reconcile verified slides for that account and record order only across verified adjacent transitions. If the browser switches accounts or closes, stop the update. Each photo uses the shared library writer. If the writer is busy when starting or resuming, the owner retries from the browser. To resume a stopped update, reopen the saved photo under the original account and explicitly resume while the browser is visible. [Slideshow controls](archive/phase-1/milestone-10-update-library-architecture.md#interface) [Viewer access and reliability](archive/research/p1-m1/google-photos.md#what-worked-in-bu)

Offer both orders over the same library.

- **Capture date and time** follows the effective capture timestamps across all accounts. A capture date tree selects accounts, years, months, days and items without a capture time, and the timeline shows the union of the selected nodes. An item's date is its local capture time, or its capture instant in the Mac's time zone. Show items with missing or incomparable timestamps separately.
- **Google Photos order** follows each account's verified Next relationships from its main viewer timeline. Show gaps and items whose order is still unverified. Keep each account's timeline independent. Takeout archive order, album order and capture time provide no evidence of viewer adjacency. [Takeout and viewing order](archive/research/p1-m1/timeline-and-scale.md#google-takeout-and-viewing-order)

If a later pass observes A → C where the viewer previously showed A → B → C, replace the old sequence with A → C. Keep B and its information in the graph until the owner removes it. Later imports and updates skip known source keys for a removed item. **Allow reimport** in **Removed items** clears those markers. **Reimport previously removed photos**, checked by default in **Import Photos**, also lets that Takeout job import eligible photos removed before the job was accepted. The owner can also remove selected date tree nodes or selected items in one **Remove** job. The job removes each whole item, as **Remove from library…** does, including its copies from other accounts and its analysis and corrections. It removes only the items counted when the owner confirmed, one at a time, so **Stop**, **Resume** and **Cancel** apply between items and each removed item appears in **Removed items** on its own. A later run can then add the item again without its earlier corrections. A capture-time correction can change chronological placement and leaves observed viewer links intact.

### Bulk movement between accounts

When the owner moves or copies many photos or videos in Google Photos, the destination account's import can surface likely matches from the source account for batch review. The owner records confirmed transfers in **Confirm moves and copies**. Keep both accounts' source metadata. For files that are not identical, the destination record links back to the source record. Identical files share [one record](archive/phase-1/milestone-28-one-record-per-photo-architecture.md#effects-on-later-milestones), and the owner can confirm their movement too.

A match on the destination account and a missing item in a partial source pass leave the transfer unconfirmed. A confirmed move marks the source account's copy as historical and preserves its metadata and edit history. The item stays current in any other account that still holds it. The owner can undo a decision. Browsing, search and answers hide historical records by default, and a filter shows them. A confirmed copy leaves both records current. Google Photos order for each account continues to come from that account's viewer observations. The app records movement that happened in Google Photos.
