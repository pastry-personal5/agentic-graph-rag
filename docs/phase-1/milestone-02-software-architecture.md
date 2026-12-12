# P1-M2 — Architecture evaluation and delivery

Status: Done

The [software architecture](../software-architecture.md) defines module and interface contracts. This plan explains how to choose the storage approach, review the design against [P1-M1](milestone-01-research-overview.md) and sequence delivery.

## Storage comparison

Use the same workload for both designs. A pass visits about 100,000 photos serially, background jobs enrich them asynchronously and the owner can change a fact while an answer is being generated. Most edits touch a small set of facts. A query can involve the whole collection.

| Operation | Embedded [Oxigraph](https://docs.rs/oxigraph/latest/oxigraph/store/struct.Store.html) and local scan | Local [Neo4j](https://neo4j.com/docs/operations-manual/current/installation/osx/) and [vector index](https://neo4j.com/docs/cypher-manual/current/indexes/search-indexes/vector-indexes/) |
|---|---|---|
| Import or replay | A Rust transaction updates RDF named graphs for observations, current facts and progress. The application enforces unique source keys. | A database transaction matches source nodes and writes relationships and checkpoint nodes. Requires a running service and local connection. |
| Correct one boat | A claim resource identifies the occurrence and its evidence. Recompute affected effective triples. | Use a claim node for the occurrence, with evidence links and current value. Both designs need explicit precedence. |
| Retrieve | Query effective triples with SPARQL and score eligible vectors exactly. The app maintains the mapping from committed revisions to vectors. | Cypher can query relationships and indexed vectors in the same system. Approximate top results can omit eligible matches. Measure recall after filtering. |
| Remove a photo | Unlink private evidence and vector references atomically. Reclaim unreferenced files after commit. | Remove private nodes, relationships and the indexed vector property. Reclaim external thumbnails separately. |
| Restore | Reopen a consistent store backup with its referenced assets and rebuild memory indexes. | Restore the service database plus thumbnails, verify index readiness and reconnect. [Community Edition limits](../software-architecture.md#local-library) apply. |

**Decision.** The initial recommendation favored an embedded database to simplify deployment. The owner chose a separately installed local Neo4j service with integrated vector search. Keeping embeddings and the revisions they describe in one transaction simplifies correction, removal and restore. The desktop app must handle service downtime and index readiness. Use exact scoring as a reference for recall and for small filtered sets.

The [measured baseline](../archive/research/p1-m1/timeline-and-scale.md#exact-similarity-lookup-on-the-target-mac) was 31.25 ms median and 31.65 ms p95 over 31 warm synthetic Node queries. At 100,000 × 512 × 4 bytes, one vector set occupies about 195 MiB before IDs and indexes. At 32 KiB per thumbnail, budget about 3.05 GiB for thumbnails alone. Avoid materializing nearly five billion pairs. These figures exclude graph storage, encoding, cold reads and contention. Neither database was benchmarked in this design review.

## Delivery order

1. **P1-M3 scaffold.** Build the core independently of Qt. Connect a minimal QML view to the search use case through the Qt bridge. Wire the use case to an in-memory query adapter at startup. Exercise a queued page completion, cancellation after changing selection, and closing the receiver. Follow the [validation rules](../contribution-guide.md#required-validation) and obtain approval before adding dependencies or changing build tools.
2. **Persistence and source.** Seed a disposable Neo4j database with synthetic Takeout exports from two accounts. Verify sidecar matching, interrupted batches and capture-time paging. Apply scripted viewer updates to the seeded database and verify identity reconciliation, account switching, resume and Google Photos paging. Measure cold open, import throughput, peak memory, disk growth, backup and restore on the target Mac with 100,000 synthetic items. Verify real export formats, live viewer account identity and opening-frame access separately.
3. **Enrichment.** Start with deterministic provider replies and a controllable clock. Exercise out-of-order completions, stale writes, uncertain dispatch and source loss. Qualify each real connector and its billing behavior separately. Revisit [Qwen JPEG compatibility](../archive/research/p1-m1/local-ai-and-qt.md#local-compatibility-result) with the owner when implementing local descriptions.
4. **Retrieval and inspection.** Measure cold and warm p50/p95 to the first useful page while importing. Compare visual precision at five and theme precision and recall on held-out labeled examples against text and graph retrieval. Keep copies and bursts in one split. Compare Neo4j recall at ten against exact results on the same eligible items, including narrow filters and videos. Record memory use and update cost. Check selection, edits, cited IDs and responsiveness under delayed results.

Only the scaffold is assigned to P1-M3. Later steps describe dependencies between capabilities and leave future milestone planning open.

### Boundary verification

| Where | What to verify |
|---|---|
| Core domain | Exercise deterministic timeline, claim authority and allowance rules with small synthetic records. Include cycles within a run, reordering across runs, conflicting evidence and an attempt settled twice. |
| Core application | Execute use cases against in-memory ports and scripted replies. Assert typed outcomes, recorded calls and state transitions after interruption, cancellation and stale revisions. |
| Neo4j adapter | Reuse the storage contract cases with a disposable database. Verify rollback at each atomic boundary, replay after a lost acknowledgement, concurrent reservation attempts, an expired transaction and stable paging while an import commits. Exercise service outages, index readiness and filtered vector search on Community Edition here. |
| Qt bridge | Verify that a search initiated in QML shows the returned page on the GUI thread and drops a delayed result after a new selection or receiver shutdown. |

Check the dependency direction when reviewing the scaffold. The core manifest and imports should be sufficient to build the domain and use cases without Qt, Neo4j or provider SDKs. Adapter tests cover translation and integration behavior. Application tests exercise the same use cases regardless of the concrete adapter.

## Design walkthroughs

These are paper traces against synthetic inputs. They define expected behavior for later integration tests.

### Takeout and incremental updates

| Action | Capture date and time, oldest first | Google Photos order |
|---|---|---|
| Import an export containing A at 09:00Z, B at 10:00Z and C at 11:00Z on the same date | A, B, C | All three await viewer verification |
| Resume after a lost acknowledgement for the final batch | A, B, C with the same media IDs and jobs | Still unverified |
| Match viewer items to the imported records and verify C → A → B | A, B, C with the same media IDs | C → A → B |
| Observe that B's capture time was changed to 08:00Z, with the same viewer links | B, A, C | C → A → B |
| Verify C → B in a later pass | B, A, C | C → B, with A still in the library and its current position unverified |

Repeat with equal capture instants, a missing offset and ambiguous matches across sources. Paging uses stable IDs for equal instants, reports unknown timing separately and preserves each ambiguous source observation without merging records. An incremental pass starting mid-library makes no claim about unvisited segments.

### Multiple Google accounts

Import two exports with the same filename and identical media bytes. Each item retains its own media ID and source account. An all-account capture-time query includes both. An account filter returns only the selected account's record. The same opaque viewer item ID in both accounts resolves through two account-scoped mappings. A viewer Next link in one account affects only that account's timeline.

Pause the first account after a verified step and switch the viewer to the second account. Resuming the first pass reports an account mismatch and preserves its checkpoint. A delayed callback after the switch cannot apply a link or advance progress. The first account's pass can resume only after verifying the original account and checkpoint item. Start a separate pass for the second account with its own checkpoint and call allowance.

### One import step across layers

The Qt bridge invokes the import use case with the current import generation. The timeline source adapter runs Next in WebEngine and returns a verified A → C observation. The use case calls the import store once. The Neo4j adapter locks the library, checks the command receipt, loads the current checkpoint and collects the link facts required by the domain rule. If the rule accepts the observation, the adapter commits the new link, checkpoint, pending jobs and receipt together. Only then can the use case request the next step and the bridge show progress. A newer generation causes the same command to return a stale result without applying the link.

### Timeline and deferred work

| Input | Expected committed state |
|---|---|
| The viewer confirms A → V → C, where V is a video | Three items, two active edges and checkpoint C. Opening frames support V without becoming timeline items. If decoding fails, V remains with a waiting job. |
| A new run starts at A. Next verifies C. The process exits before the replacement commits | The original edges and new run's checkpoint A survive. On resume, a viewer open at X cannot establish A → X. |
| Reopen A, verify C again and commit. Lose the acknowledgement | Active A → C, checkpoint C, V and its evidence retained. The receipt prevents a duplicate step. A late result from the interrupted generation cannot restore A → V. |
| The viewer next reports C → A in the same run | A was already visited. Reject the cycle, keep checkpoint C and surface a break. |
| An earlier run left P → Q → R. The owner moves R to the front. A new run starts at R and verifies R → P, P → Q, then the end at Q | R → P is held as pending with a gap and checkpoint P. P → Q already matches. The end at Q retires Q → R and activates R → P in the same commit, giving R → P → Q. |
| A waiting description needs more than the retained thumbnail | Reopen the verified input or remain pending. An image for X cannot satisfy V's job. |

### Call limit and restart

Set a limit of three. One paid description settles. An image search times out after dispatch. A second photo requesting that same lookup joins the pending work. A text search reserves the remaining unit. At this point one unit is used and two are reserved. A fourth distinct call waits. Local indexing continues.

After restart, confirmation that the text request was never sent frees one unit. Admit the waiting call. A late completion for the image search moves its reservation to used once, even if its photo was corrected. The total is two used and one reserved. A new import has its own allowance.

### Correcting an answer in flight

Apply the [eight-record fixture](../archive/research/p1-m1/graph-answers-and-corrections.md#r12-can-the-owner-verify-an-answer) to “Which photos show a kayak at Pine Pier on May 4?”

1. Start generation with Q1 and Q2. Q7 currently says boat. Keep the question ID and evidence versions.
2. The owner corrects Q2 to canoe and Q7 to kayak. The writer changes the affected slots and invalidates the old answer. A repeated AI claim for Q2 stays in conflicts.
3. The old completion still cites two photos. Reject it because Q2's evidence changed. Rerun the full filter, which also finds Q7 even if it was absent from visual candidates.
4. Return **Q1 and Q7** with their date, place and subject evidence. Q7 cites the owner edit. Q3 lacks a confirmed place and Q6 lacks a confirmed local date. Q4, Q5 and Q8 fail the date, place and subject filters respectively. If the owner has moved to a new question, discard the previous view update.
