# P1-M2 — Software Architecture

Status: Done

Design a local application that can turn the owner's [photo library](../../product-behavior.md) into an editable graph and answer questions with verifiable photo evidence. Use the [P1-M1 findings](milestone-01-research-overview.md#follow-up-research-after-the-owner-interview) and the owner interview to resolve the storage and processing choices.

## Scope

Deliver the [software architecture](../../software-architecture.md), [decision record](changelog.md#entries) and [implementation sequence](#delivery-order). Review the design against synthetic cases. Leave application code, dependency changes, personal data access, live provider qualification and performance measurements to later milestones.

The owner chose the database deployment, integrated vector search, video analysis, configurable search providers and call accounting. The Rust module boundaries, Query API transport, thumbnail storage and recovery procedures are design recommendations. The implementation still needs to qualify the encoder, video sampling, providers and live viewer.

## Delivery order

1. **P1-M3 scaffold.** Build the core independently of Qt. Connect a minimal QML view to the search use case through the Qt bridge. Wire the use case to an in-memory query adapter at startup. Exercise a queued page completion, cancellation after changing selection, and closing the receiver. Follow the [validation rules](../../contribution-guide.md#required-validation) and obtain approval before adding dependencies or changing build tools.
2. **Persistence and source.** Seed a disposable Neo4j database with synthetic Takeout exports from two accounts. Verify sidecar matching, interrupted batches and capture-time paging. Apply scripted viewer updates to the seeded database and verify identity reconciliation, account switching, resume and Google Photos paging. Measure cold open, import throughput, peak memory, disk growth, backup and restore on the target Mac with 100,000 synthetic items. Verify real export formats, live viewer account identity and opening-frame access separately.
3. **Enrichment.** Start with deterministic provider replies and a controllable clock. Verify the [description and triple extraction cases](#import-enrichment-acceptance-cases). Exercise out-of-order completions, stale writes, uncertain dispatch and source loss. Qualify each real connector and its billing behavior separately. Revisit [Qwen JPEG compatibility](../research/p1-m1/local-ai-and-qt.md#local-compatibility-result) with the owner when implementing local descriptions.
4. **Retrieval and inspection.** Measure cold and warm p50/p95 to the first useful page while importing. Compare visual precision at five and theme precision and recall on held-out labeled examples against text and graph retrieval. Keep copies and bursts in one split. Compare Neo4j recall at ten against exact results on the same eligible items, including narrow filters and videos. Record memory use and update cost. Check selection, edits, cited IDs and responsiveness under delayed results.

The [Phase 1 plan](phase-1.md#milestones) assigns these capabilities and checks to individual milestones.

## Review revision

- [x] Specify how the owner chooses a review set, what Review checks and fixes, and how undo works. [Product behavior](../../product-behavior.md#review)
- [x] Design evidence gathering, validation, merges, atomic commits and undo. [Review and repair](../../software-architecture.md#review-and-repair)
- [x] Define the Review destination, multiple selection, progress and change list in the [GUI specification](../../ux-gui.md#reviewing-the-graph), [information architecture](../../ux-information-architecture.md), [terms](../../ux-terms.md) and [action catalog](../../ux-actions.md#action-catalog).
- [x] Add [acceptance cases](#review-acceptance-cases) and schedule [Review](phase-1.md#p1-m25--review).
- [x] Add Review and multiple selection to the [offline prototype](../prototypes/index.html) and verify them in a browser. Headless Chrome at 1500 × 900 checked pointer and keyboard selection, the filters, items left out because they wait for analysis, progress, fixes shown in Graph, single and whole-review undo, undone fixes staying undone, and repeat analysis replacing fixes, with no page errors.
- [x] Verify links, anchors and whitespace in the affected documentation. Local links and anchors resolved, apart from the two existing filename templates in the [development process](../../development-process.md). The prototype's shortcut list matched the action catalog, and `git diff --check` passed.

### Review acceptance cases

Use deterministic providers and synthetic items that have been analyzed.

| Event | Expected result |
|---|---|
| Review an item with one wrong, one unsupported, one missing and one correct triple | The first three are corrected, removed and added in one commit with a change record each. The correct triple is untouched and the item counts as reviewed. |
| The description says kayak and the image shows a canoe | The triple becomes `depicts canoe`, supported by the new image observation. The description is unchanged and the reason names the conflict. |
| The evidence disagrees with an owner correction | The corrected value stays effective and the disagreement is recorded. |
| Two event entities describe one trip, and one is also linked from an item outside the set | The entities merge, the outside item links to the survivor and the change reports both items. Undo restores both entities and their original links. A claim added after the merge stays with the survivor. |
| The agent proposes merging two people, or returns an unknown claim ID | The proposal is rejected and no partial change is published for it. |
| Analyze a reviewed item again with its media and description unchanged | The fixes stay effective, a disagreement is recorded beside them and the item counts as not reviewed. |
| Change the description of a reviewed item, then analyze it | The earlier fixes are released and the new findings take effect. Undone changes stay undone. |
| Undo a change, then analyze and review the item again | Neither job restores the undone value. |
| Correct a value that Review changed, then undo the whole review | The owner's newer value stays and is reported as skipped. The other changes are undone. |
| Stop during an item, then resume | Completed items are not reviewed again. The interrupted item commits all of its changes or none. |
| The image for an item cannot be read | The item fails with the reason, stays not reviewed and the job continues. |

### Follow-up decisions

- [x] Specify that review fixes survive a repeat analysis, how follow-up jobs start, and per-job call limits. [Product behavior](../../product-behavior.md#starting-the-next-step-automatically) · [Review and repair](../../software-architecture.md#review-and-repair)
- [x] Rename the transfer screen to **Confirm moves and copies** across the docs and prototype.
- [x] Show the follow-up checkbox, per-job call limits and retained fixes in the [offline prototype](../prototypes/index.html) and verify them in a browser. Headless Chrome checked the low-limit warning, default reset, a follow-up review of the same items, no follow-up from a stopped import until it is resumed and done, and fixes kept after a repeat analysis, with no page errors.

## Jobs and Analyze revision

This revision supersedes triple extraction during Import and Update library and the earlier Pause and Stop behavior.

- [x] Specify Analyze as a separate owner-started step and limit Import and Update library to a title and description. [AI processing](../../product-behavior.md#ai-processing)
- [x] Specify the job states, controls and single queue, including limits, failures and app restart. [Product behavior](../../product-behavior.md#jobs-and-the-job-queue) · [Job queue design](../../software-architecture.md#job-queue)
- [x] Define Analyze, the Jobs tab and the job controls in the [GUI specification](../../ux-gui.md#job-controls), [information architecture](../../ux-information-architecture.md), [terms](../../ux-terms.md#jobs) and [action catalog](../../ux-actions.md#action-catalog).
- [x] Update the [acceptance cases](#import-enrichment-acceptance-cases) for the two steps and the queue.
- [x] Add Analyze, the queue and the job controls to the [offline prototype](../prototypes/index.html) and verify them in a browser. Headless Chrome at 1500 × 900 checked the sidebar order, queue order, stop and resume, cancel confirmation, account mismatch, call limit recovery, waiting and all-item analysis, and the graph before and after analysis, with no page errors.
- [x] Verify links, anchors and whitespace in the affected documentation. Local links and anchors resolved, apart from two existing filename templates in the [development process](../../development-process.md). The prototype's shortcut list matched the action catalog, and `git diff --check` passed.

## Import enrichment revision

- [x] Specify that Import and Update library generate an AI description for each photo or video and use that description to extract multiple supported triples for the item. [Product behavior](../../product-behavior.md#ai-processing) · [Analysis and publication](../../software-architecture.md#analysis-and-publication)
- [x] Add implementation acceptance cases for a photo and a video, including description provenance and supporting frame offsets. [Acceptance cases](#import-enrichment-acceptance-cases)
- [x] Verify links and whitespace in the affected documentation. All new local links and anchors resolved, and `git diff --check` passed.

### Import enrichment acceptance cases

Use deterministic responses. Run **Import** or **Update library** to save the title and description, then run **Analyze**, and verify the [analysis and publication contract](../../software-architecture.md#analysis-and-publication).

| Input | Expected result |
|---|---|
| Photo or video after Import or Update library, before Analyze | The item has a saved title and description and is waiting for analysis. No AI triple exists for it and no extraction call was made. |
| Photo with a generated description of a kayak and a life jacket | Extraction receives the stored description and publishes `photo depicts kayak` and `photo depicts life jacket`, each linked to its supporting description span and the producing backend run. |
| Video with sampled frames showing a cyclist and a bridge | Extraction receives the generated video description and publishes `video depicts cyclist` and `video depicts bridge` under the same video record, with the supporting description span and frame offsets for each triple. |
| Two photos from one kayak trip, with supporting time, place and descriptions | Analysis links both photos to one trip entity and connects the trip to its place, with evidence for each triple. Without that support, the photos stay unconnected or the link is provisional. |
| **All items** on an analyzed photo with an owner correction | New AI claims replace the earlier AI claims in one commit. The correction stays effective. Stopping before that commit leaves the earlier claims in place. |
| An unavailable, stale or sparse description | An item without a valid description of the current media revision is left out of the job. A sparse valid description yields only the triples it supports, which may be zero or one. |
| Photo description and video description with a generated script | Restart after saving the text and verify that Neo4j returns the full text, media IDs and producing tasks. Analyze the item without repeating description generation. Reload the resulting claims and resolve their saved description spans and supporting video frame offsets. Regenerate a description, then verify that evidence history still resolves and a late extraction from the prior description cannot publish. Remove the item and verify all of its text versions are gone. |

### Job queue acceptance cases

Use a controllable clock and deterministic providers.

| Event | Expected result |
|---|---|
| Start an import, an analysis and an update in quick succession | Only the import runs. The others run afterward in that order, never two at once. |
| Stop the import, then resume it | The analysis runs next. The import then runs before the waiting update and continues from its checkpoint with its call count and no duplicate items. |
| Cancel while a paid call is in flight | The job becomes canceled. The call is still counted, its late result is discarded and earlier commits remain. |
| Reach the call limit | Unmetered work finishes, the job stops with the limit as its reason and the next job runs. Resume is rejected until that job's limit is raised. Changing the default in Settings has no effect on it. |
| Finish an import that has a follow-up, with two other jobs queued | One analyze job for the items the import described joins the end of the queue with the follow-up limit chosen in setup. Replaying the final commit adds no second job. |
| Stop, fail or cancel a job that has a follow-up | No follow-up is created. Resuming the stopped job to completion creates it once. |
| The process exits with one job running and one queued | Both reopen as stopped. Dispatched calls are reconciled and nothing is sent until the owner acts. |
| An import adds items while an analysis is queued, then another import adds more after the analysis has run | The analysis covers items ready when it first started. Later items remain waiting. |

## Clean Architecture revision

- [x] Specify source dependency direction, module ownership and the composition root. [Runtime boundaries](../../software-architecture.md#runtime-boundaries)
- [x] Define typed use-case interfaces and transaction boundaries for import, enrichment, correction and retrieval. [Use cases and ports](../../software-architecture.md#use-cases-and-ports) · [Writes and recovery](../../software-architecture.md#writes-and-recovery)
- [x] Trace requests through the revised boundaries and define how to verify them. [Design walkthroughs](milestone-02-software-architecture.md#design-walkthroughs) · [Boundary verification](milestone-02-software-architecture.md#boundary-verification)
- [x] Verify that the redesign preserves the owner decisions and that affected documentation links resolve. The link check passed across the documentation tree.

## Completion checklist

- [x] Record the [owner interview](changelog.md#entries) and distinguish decisions from recommendations in scope above.
- [x] [Compare graph stores and similarity methods](milestone-02-software-architecture.md#storage-comparison) at 100,000 photos, including correction, removal and restore.
- [x] Assign [Rust, Qt and adapter responsibilities](../../software-architecture.md#runtime-boundaries) and trace commands, worker results and cancellation.
- [x] Trace [verified import, changed links, interrupted writes, resume and delayed image work](milestone-02-software-architecture.md#timeline-and-deferred-work).
- [x] Specify [automatic publication, corrections, web reuse and backend checks](../../software-architecture.md#analysis-and-publication) and trace [usage recovery](milestone-02-software-architecture.md#call-limit-and-restart).
- [x] [Walk through a question before and after correction](milestone-02-software-architecture.md#correcting-an-answer-in-flight), verifying Q1 and Q7 replace Q1 and Q2.
- [x] Define the [scaffold boundary and later verification](#delivery-order). Verified local links, headings and index coverage, with P1-M2 done and P1-M3 planned.

## Import and ordering revision

- [x] Specify the Takeout-first workflow, viewer change detection and source reconciliation. [Import and recovery](../../software-architecture.md#import-and-recovery)
- [x] Define independent capture-time and Google Photos queries over the same records. [Independent library orders](../../software-architecture.md#independent-library-orders)
- [x] Trace an initial export and incremental updates that change each order independently. [Takeout and incremental updates](milestone-02-software-architecture.md#takeout-and-incremental-updates)
- [x] Define Google account provenance, account-scoped imports and timeline isolation. [Source accounts](../../software-architecture.md#source-accounts) · [Multiple Google accounts](milestone-02-software-architecture.md#multiple-google-accounts)

## Architecture review revision

- [x] Match the storage design to the installed Community Edition and the current Neo4j documentation. [Local library](../../software-architecture.md#local-library) · [Writes and recovery](../../software-architecture.md#writes-and-recovery)
- [x] Keep paging stable while an import commits. [Independent library orders](../../software-architecture.md#independent-library-orders)
- [x] Trace a reordered timeline across runs and separate it from a cycle within one run. [Timeline and deferred work](milestone-02-software-architecture.md#timeline-and-deferred-work)
- [x] Let committed items finish analysis after Stop and define accounting for paid question calls. [Incremental changes](../../software-architecture.md#incremental-changes-from-the-web-viewer) · [Dispatch](../../software-architecture.md#dispatch-and-publication-are-separate-operations)

## Security review revision

- [x] Define trust boundaries for local accounts, imports, the signed-in viewer, displayed text, agents and credentials. [Trust boundaries](../../software-architecture.md#trust-boundaries)
- [x] Limit what injected text can reach through agent reads, searches and backend tools. [Analysis and publication](../../software-architecture.md#analysis-and-publication)
- [x] Compare the Neo4j design with the installed service. Both listeners are on loopback. Data and log files were readable by other local accounts until their top-level directories were restricted to the owner on 2026-12-12. HTTPS is off and file access from `LOAD CSV` is on. [Local library](../../software-architecture.md#local-library) defines the required checks.
- [x] Record the owner's decisions on answer retries, nearby photos and backend modes. [Changelog](changelog.md#entries)
- [x] List the security cases to test during implementation. [Boundary verification](milestone-02-software-architecture.md#boundary-verification)

## UX terminology review

- [x] Standardize component names, UI labels and accessible names. Checked that the UI labels match the glossary and verified all 40 identifier pairs. [UX terms](../../ux-terms.md)
- [x] Reconcile component placement and workflow descriptions with the current product behavior. Reviewed the two Search modes, account-specific timeline orders, Takeout imports and incremental updates, and run controls. [Information architecture](../../ux-information-architecture.md) · [GUI specification](../../ux-gui.md)
- [x] Update active references. Verified 203 local Markdown links and their section anchors, and checked the diff for whitespace errors.

## Planning separation

- [x] Keep the delivery sequence in this overview and verify that the architecture documents contain no phase or milestone plans.
- [x] Verify that links to the delivery sequence resolve and the documentation diff passes the whitespace check.

## macOS UX review

- [x] Document the dark-only appearance and the macOS interaction and accessibility requirements, with [Apple and Qt guidance](../../ux-gui.md).
- [x] Align the [layouts](../../ux-information-architecture.md), workflows and [canonical labels](../../ux-terms.md). Reviewed focus and selection when returning from Google Photos and photo evidence, background progress, and removal and reimport.
- [x] Verify 52 canonical identifier pairs, the UI labels used in the specifications, 209 local links and section anchors, and Markdown whitespace. [GUI acceptance checks](../../ux-gui.md#gui-acceptance-checks) are for implementation on the target Mac.

## Bottom pane revision

- [x] Define Activity, Progress and Problems, including keyboard navigation, collapse behavior and focus across destinations. [Bottom pane](../../ux-gui.md#bottom-pane)
- [x] Verify the tab order and labels across the GUI specification, layout and glossary, along with the bottom pane links, all 55 glossary identifier pairs and Markdown whitespace.
- [x] Verify that the layout, GUI specification and glossary place the bottom pane across the entire main window, beneath all three middle-row regions. The GUI acceptance checks cover resizing with the pane expanded and collapsed.
- [x] Specify the top-edge resize divider and verify its placement and accessible name across the layout, glossary and GUI specification. The GUI acceptance checks cover pointer and keyboard resizing and height restoration.

## HTML UX prototype

- [x] Open the [prototype](../prototypes/index.html) locally. Verified Search, Browse, Graph, Import, Update library and Settings in headless Chrome using the synthetic scenarios.
- [x] Verify pane sizing, keyboard navigation, focus restoration, and background progress across destinations. Chrome checks covered pointer and keyboard resizing, cited evidence, account switching, continued analysis after Stop, and removal and reimport.
- [x] Link the prototype and its [walkthrough](../prototypes/README.md) from the documentation index. Verified the documentation links and local assets.

## Settings layout revision

- [x] Document the separate Settings window layout, category labels, and placement of existing preferences. [Settings information architecture](../../ux-settings-information-architecture.md)
- [x] Specify bitmap icons, keyboard navigation, and when to group controls in cards. [GUI specification](../../ux-gui.md#settings)
- [x] Verify 135 local links and anchors, 61 glossary identifier pairs, and consistent Settings labels and placement across the layout, glossary, and GUI specification.

## Keyboard Shortcuts revision

- [x] Define the app action catalog with stable IDs, scope, explanations, and factory defaults. [App actions](../../ux-actions.md)
- [x] Specify the Keyboard Shortcuts category, table, editing, conflict handling, and per-action reset. [GUI specification](../../ux-gui.md#keyboard-shortcuts) · [Table layout](../../ux-settings-information-architecture.md#keyboard-shortcuts-layout)
- [x] Verify 26 unique action IDs and names, both existing factory shortcuts, the column labels, and local documentation links and anchors.

## HTML Settings prototype revision

- [x] Mirror the Settings sidebar, bitmap icons, preference layout, and 26-action shortcut table in the [offline prototype](../prototypes/index.html). Compared every table action with the catalog.
- [x] Verify shortcut editing, empty and multiple bindings, conflict handling, reset, persistence, contextual action dispatch, keyboard focus, and larger text in headless Chrome. Existing application walkthroughs also passed.
- [x] Update the [prototype walkthrough](../prototypes/README.md) and verify local scripts, bitmap assets, and documentation links.

## Canonical action reference

- [x] Define command identity, shortcut availability, and target resolution. [Canonical app actions](../../ux-actions.md)
- [x] Verify the action reference's local links and compare all 26 action IDs, names, explanations, and factory defaults with the prototype.

## Shortcut controls and Search photo layout

- [x] Verify all six shortcut headers and the bitmap controls in headless Chrome. Added two shortcuts, removed one by keyboard, checked focus and persistence after reload, then tested an empty list, reset, conflicts and larger text.
- [x] Check Search with multiple results and pane widths. At 1500 × 900 the actions appeared above the photo and Findings and Metadata stacked on the right. Historical records retained their label and move history without a generic Photo badge.
- [x] Update the GUI plan and walkthrough. Verified 141 local links and anchors, 67 unique component identifier pairs and three 48 × 48 shortcut button bitmaps. The prototype walkthroughs passed in Chrome.

## Graph and Import controls revision

- [x] Specify how to select media in Graph and open the same item in Browse or Graph using bitmap icon links. [GUI specification](../../ux-gui.md#search-browse-and-graph)
- [x] Specify and prototype the Google account text field and system file picker in Import. [Import controls](../../ux-gui.md#importing-and-updating-the-library) · [Prototype walkthrough](../prototypes/README.md)
- [x] Verify the prototype workflows and affected documentation links. Headless Chrome showed eight directly selectable Graph nodes, kept the selected photo on the round trip through Browse, adjusted Browse filters for an excluded historical item, opened a single-file chooser, and started a synthetic run with the chosen ZIP filename. JavaScript syntax, local links and whitespace checks passed.

## Generated media text storage revision

- [x] Define durable storage for AI descriptions and scripts, including revisions, provenance, extraction links, and removal. [Generated media text](../../software-architecture.md#generated-media-text)
- [x] Add an acceptance case that reloads generated text and its evidence links after restart. [Acceptance cases](#import-enrichment-acceptance-cases)

The [validation exemption](../../development-process.md#definition-of-done) applies. The walkthroughs are design reviews. No live viewer, Neo4j or AI integration ran.
