# P1-M19 — Graph Exploration Architecture

Status: Planned

Add read-only neighbourhood and evidence queries to the core and a Graph destination in the main window. The worker delivers bounded subgraphs through queued CXX-Qt calls. The QML view renders them and mirrors the selection in an accessible list.

## Core queries

- Add a neighbourhood contract: a focus node ID, relation types, direction, a per-type page size and a cursor tied to the library revision. Return node summaries (kind, display name, media preview reference) and relation summaries (predicate, effective claim ID, provisional flag, owner-controlled flag, competing count).
- Read effective claims through the materialized current links only. Read observed `NEXT` edges and computed photo similarity from the shared P1-M18 neighbor query as separate relation kinds.
- Add an evidence contract for one claim: the claim version chain, cited text spans in the exact `GeneratedText` version, frame offsets, owner inputs and producing task. Render text as plain text and keep it out of logs.
- Use fixed, parameterized Cypher with relation types chosen from the controlled predicate list, never from model text. [Local library](../software-architecture.md#local-library)

## Desktop delivery

- Mount **Graph** in the main window. Draw the bounded subgraph with a deterministic layout in a Qt Quick item, so layout and hit testing stay testable without a web view. Cap nodes per view and offer explicit expansion per relation type.
- Pair the view with a **Relationships** list for the selected node. Selection in either updates the same details and evidence pane.
- Route **Show in Graph** and **Show in Browse** by item ID through the existing main window navigation. In Browse, clear the date tree selection, reveal the item across all accounts and set its account in Google Photos order.
- Show the waiting-for-analysis count with **Go to Analyze**, reusing the P1-M15 route.

## Validation

Cover cursor, bound and relation-kind rules in Rust. Use a disposable Neo4j fixture with effective, retired, provisional, owner-controlled and competing claims, Next chains with gaps, computed photo similarity and multi-version descriptions. Run Qt Quick tests for selection sync and keyboard traversal, and Peekaboo for the native Graph and cross-links. Record large-graph rendering timing as a P1-M27 input.
