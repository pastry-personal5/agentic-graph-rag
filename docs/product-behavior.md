# Product behavior

Status: Active

The goal for v1.0.0 is to let the owner build and manage a graph of their Google Photos library on their current Mac. The design target is approximately 100,000 photos.

## Intended capabilities

- Import from multiple Google accounts into one library. Seed each account from its Google Takeout export, then use its signed-in Google Photos viewer for incremental updates. [Import and timeline order](#import-and-timeline-order)
- Describe photos, identify visual similarities and themes, and capture available dates, times and locations.
- Analyze videos using their opening frames. Keep each video as one timeline item and identify which frames support a finding. Decide the frame count during implementation.
- Manage metadata and descriptions in a graph database. Use an AI agent to build subject–predicate–object triples from the evidence.
- Inspect and correct the graph, search for photos, find similar photos and explore nodes and edges interactively.
- Ask natural-language questions and see the photos that support the answer.
- Choose AI backends in [Settings](ux-gui.md#planned).

## AI processing

The owner can assign different backends to photo descriptions, graph extraction and question answering. Selecting a remote backend authorizes sending the data needed for its assigned task without an additional confirmation prompt.

Agents build and publish graph triples automatically without waiting for owner review. The owner can inspect and correct the results. Owner corrections remain authoritative on subsequent runs. Show conflicting AI findings separately and preserve the corrected value.

Agents search the web when it adds useful context to a photo and reuse results for recurring subjects. They may send crops or whole images to a visual search provider without a per-search prompt. Text and visual search providers are independently configurable.

The owner sets a call limit per import in Settings. Each paid AI call and each web search consumes one unit from the same allowance. Pause and resume preserve the count. At the limit, pause affected tasks and continue unmetered work. Questions asked separately are outside the import allowance.

## Local data

Retain the graph, metadata, descriptions, search vectors and thumbnails on the owner's Mac. Full-resolution copies are outside the requested retention scope.

## Import and timeline order

The owner associates each Google Takeout export with its Google account before importing. Record the source account on every imported photo or video and show it in item details and import history. The source account describes the library the item came from. Shared media may have a different original owner.

After an account's initial import, open an item in that account's Google Photos web viewer to start an incremental pass. Follow Next in the main timeline until the owner stops or the viewer reaches the end. Reconcile observed items within that account and apply changes within the visited range. Support pause and resume for both import types. After Stop, analysis of items already imported continues within the same call limit unless the owner pauses it. If the viewer switches accounts, pause the pass until the original account is available again. [Viewer access and reliability](archive/research/p1-m1/google-photos.md#what-worked-in-bu)

Offer both orders over the same library.

- **Capture date and time** follows the effective capture timestamps across all accounts or within a selected account. Show items with missing or incomparable timestamps separately.
- **Google Photos order** follows each account's verified Next relationships from its main viewer timeline. Show gaps and items whose order is still unverified. Keep each account's timeline independent. Takeout archive order, album order and capture time provide no evidence of viewer adjacency. [Takeout and viewing order](archive/research/p1-m1/timeline-and-scale.md#google-takeout-and-viewing-order)

If a later pass observes A → C where the viewer previously showed A → B → C, replace the old sequence with A → C. Keep B and its information in the graph until the owner removes it. Later imports skip a removed item unless the owner undoes the removal, which allows it to be imported again without its earlier corrections. A capture-time correction can change chronological placement and leaves observed viewer links intact.

### Bulk movement between accounts

When the owner moves or copies many photos or videos in Google Photos, the destination account's import can surface likely matches from the source account for batch review. The owner can record confirmed moves or copies. Both account records retain their source metadata, and the destination record links back to the source record.

A match on the destination account and a missing item in a partial source pass leave the transfer unconfirmed. A confirmed move marks the source record as historical and preserves its metadata and edit history. Browsing, search and answers hide historical records by default, and a filter shows them. A confirmed copy leaves both records current. Google Photos order for each account continues to come from that account's viewer observations. The app records movement that happened in Google Photos.
