# UX GUI

Status: Active

This document defines the current interface and records owner-approved GUI behavior separately under a planned heading. Product scope is in [product-behavior.md](product-behavior.md); component vocabulary is in [ux-terms.md](ux-terms.md).

## Current

There is no implemented GUI yet.

## Planned

- Select the Google account and its Takeout export for the first import. Show the active source account and checkpoint in import progress. Start subsequent updates from the open item in that account's Google Photos web viewer. Allow either import to be paused, resumed or stopped. Analysis that continues after Stop can be paused separately. [Import workflow](product-behavior.md#import-and-timeline-order)
- Show the source account in item details and import history. Filter library results by account. Show separate account timelines in Google Photos order.
- Review possible account moves or copies in batches. Show the source and destination accounts, the evidence behind each match and ambiguous candidates for individual review. Show confirmed move history in item details. Hide historical records by default and offer a filter to show them. [Bulk movement](product-behavior.md#bulk-movement-between-accounts)
- Browse by capture date and time or by Google Photos order. Preserve the selected item on switching and show unknown capture times, unverified viewer positions and gaps in the relevant view. [Timeline rules](product-behavior.md#import-and-timeline-order)
- Search for photos, inspect and correct the graph, explore nodes and edges, and ask natural-language questions with supporting photos.
- Remove an item from the local library, list removed items and undo a removal. [Removal rules](product-behavior.md#import-and-timeline-order)
- Show conflicting AI findings separately from the owner's authoritative corrections.

### Settings

- Select a backend for each of the three [AI tasks](product-behavior.md#ai-processing). A single button applies one backend to all three. Do not prompt again when sending task data to the configured backend.
- Configure text and visual web search providers.
- Set a [shared call limit per import](product-behavior.md#ai-processing). Show usage and which tasks are paused.

