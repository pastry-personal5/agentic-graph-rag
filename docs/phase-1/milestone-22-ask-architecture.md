# P1-M22 — Ask Architecture

Status: Planned

Answer a question in three steps: the backend proposes a typed query plan, Rust validates and runs it against the library, and the backend writes an answer from the selected evidence only. Rust then verifies every citation before display.

## Query plan

- Define a typed plan in the core: subject and theme terms, entity references, predicate filters, date and place ranges, account, media kind, an optional similarity anchor, and an aggregate (list, count, earliest, latest). Reject unknown fields and values outside the controlled predicate list.
- Run filters and counts with fixed, parameterized Cypher. Enumerate exhaustive matches from the graph and use P1-M17 text matching and P1-M18 similarity only to rank. Report filters that could not be resolved separately.

## Answer generation

- Send the backend only the selected evidence keyed by media, claim version and observation IDs. Require a reference for every assertion. Treat evidence text as untrusted.
- Dispatch through the question path: commit an attempt under the question's request ID with no reservation, and never resend an uncertain call. [Dispatch and publication](../software-architecture.md#dispatch-and-publication-are-separate-operations)
- Resolve citations to current media IDs, exact claim versions and observations. Drop the answer and abstain if an assertion is uncited or a reference is unknown.
- Track the evidence versions used. Before display, recheck them. If changed, refresh results and regenerate once. If they change again, show the current evidence page without generated text.
- Cache answers by normalized question, plan and evidence versions. Corrections, analysis and removal invalidate them in the same commit. Removal deletes cached answers that cite the item. Add the records in the next schema version.

## Desktop delivery

- Add the **Ask** mode beside **Find photos** in Search. Show the answer with inline citation links and the supporting photos below. Opening a citation shows the photo and the cited evidence; going back restores scroll position and focus.
- Show progress, abstention with supporting photos, unresolved filters, unavailable backend and failure, each with its next action.

## Validation

Use a deterministic answer backend for plan, citation and refresh tests. Run disposable Neo4j fixtures for exhaustive enumeration, invalidation and removal. Qualify the prompt on oMLX through the pinned connector. Run Qt Quick and Peekaboo checks for the Ask mode.
