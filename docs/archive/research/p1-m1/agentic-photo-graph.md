# Agent-generated triples and graph management

Status: Archived

P1-M1 research, 2026-12-12. A useful photo graph needs to answer “What do we know?”, “Where did that come from?” and “What should change when I correct it?” This is a paper exercise with synthetic records. The storage engine and automation policy remain open.

## R5. How an agent could build grounded triples

An [RDF triple](https://www.w3.org/TR/rdf11-concepts/) expresses a subject, predicate and object. A description is evidence that a model produced text. A claim about the world needs its own support. In the [P17 example](google-photos.md#r2-what-a-photo-can-tell-us), a known capture instant and an inferred activity have different authority.

### Worked example

The following names are illustrative. P17 is a local photo identifier, not a URL. D1 is a versioned model description. T1 is a source observation. C1 identifies a claim so it can be reviewed and independently withdrawn.

| Subject | Predicate | Object | Basis and disposition |
|---|---|---|---|
| P17 | hasTimeObservation | T1 | Imported record with source reference |
| T1 | recordedInstant | 2025-05-03T23:15:00Z | Picker creation time, typed as a timestamp |
| P17 | hasDescription | D1 | Completed, parsed local model output in this example |
| D1 | caption | “Two kayaks beside a wooden pier.” | Exact synthetic text with language, input digest and run ID linked to D1 |
| P17 | depicts | Kayak | C1, proposed from “Two kayaks” in D1. Eligible for the accepted graph after review. |
| P17 | hasTheme | Paddling | A suggestion based on the object. No assertion that people are paddling. |
| P17 | capturedIn | Busan | Reject. No coordinates or owner statement support the city. |

The rows describe a decision log. Only accepted assertions enter ordinary graph answers. A rejected city must never be inserted as a positive fact. With RDF, the claim record can reference its subject, predicate and object as data in a separate review graph. A named graph alone does not explain why a claim was made. Link the record to its source, run and reviewer using concepts from [PROV-O](https://www.w3.org/TR/prov-o/).

### Where the agent adds value

1. **Read observations.** Deterministic parsing supplies IDs, times, coordinates and camera details. The agent gets evidence references and permitted fields. Text in images, filenames and captions is untrusted data and cannot authorize actions.
2. **Choose the next question.** For a vague caption, the agent can request a permitted detail, look up an existing concept or inspect candidate neighbors. For P17 it searches for an existing kayak concept before proposing a new entity. A nearby photo with a place label can prompt review, without filling in P17's GPS. This adapts the action-and-observation pattern of [ReAct](https://arxiv.org/abs/2210.03629).
3. **Propose a bounded set.** Each proposal carries the photo and revision, predicate from a controlled vocabulary, typed object or candidate ID, source evidence and supporting span or field, run ID and uncertainty. If two candidate entities remain plausible, ask for review or abstain. Impose a time and call budget and stop when no new evidence is available.
4. **Validate outside the model.** Reject malformed output, mismatched IDs, unsupported predicates, invalid coordinate ranges and incompatible types. Verify evidence references against the supplied record. [SHACL](https://www.w3.org/TR/shacl/) illustrates structural constraints. Shape checks cannot tell whether the photo really depicts a kayak. Two model turns using the same caption are one evidence chain.
5. **Make the decision explicit.** Separate proposed, accepted, rejected and superseded claims. Keep owner corrections authoritative. Limit the agent to typed proposals and read-only lookups. The application validates the current revision and applies an allowed transaction. No model-authored database commands are needed.

If model output is incomplete, cancelled, uncertain or invalid, retain the source record and record the failed attempt without publishing its candidate triples. A new extraction must respect prior rejections and be distinguishable from an identical retry.

## R6. Which graph database fits?

| Criterion | Embedded RDF with Oxigraph | Property graph with Neo4j |
|---|---|---|
| Representation | Store triples in named graphs and query them with [SPARQL](https://www.w3.org/TR/sparql11-query/). Claim resources carry per-assertion history. | [Nodes and relationships](https://neo4j.com/docs/getting-started/appendix/graphdb-concepts/) can both have properties. Represent claims as nodes when several sources or reviewers need independent links. |
| Local operation | The [Rust Store](https://docs.rs/oxigraph/latest/oxigraph/store/struct.Store.html) supports persistent RocksDB storage and atomic transactions. Keep transactions bounded because pending changes consume memory. Verify native build, backup and recovery costs on this Mac. | A [local DBMS installation](https://neo4j.com/docs/operations-manual/current/installation/osx/) adds service startup, access control, upgrades and backup to the desktop workflow. Evaluate edition and distribution terms before adoption. |
| Similarity | Pair the graph with a rebuildable vector index keyed by photo revision. Measure whether two stores are worth the synchronization work. | [Vector indexes](https://neo4j.com/docs/cypher-manual/current/indexes/search-indexes/vector-indexes/) can retrieve approximate neighbors within the database. Test recall and filtering with the same photos. |
| Main tradeoff | Direct fit for triples and in-process Rust access. More work to manage claims and vector search together. | Convenient relationship properties and integrated vector retrieval. More operational work for a single-user Mac. |

**First comparison for M2.** Evaluate embedded RDF first if a self-contained Mac application and explicit triples are the priorities. Compare with a local property graph if integrated vector filtering outweighs the service cost. Use identical import, correction, deletion and restore cases. Measure cold start, import time, disk use, peak memory, search latency and retrieval recall. Neither option has been installed, benchmarked or selected.

### Managing P17 over time

| Action | Expected change | What the owner should see |
|---|---|---|
| Import | Resolve a source key to P17, record T1 and D1, and stage C1. Use a unique source key per owner and provider, with versioned evidence. | The photo has a date, a generated caption and a proposed object. The exact location is unknown. |
| Accept and query | Accept C1. Resolve the question “Which May 4 photos show kayaks?” against local dates with known offsets, then accepted object claims. | P17 appears with links to T1, the original's offset and the supporting description. Unknown local dates are reported separately. |
| Repeat | Replay the same source and image revision with the same extraction settings. Reuse the evidence and decision by stable key. | One photo, one active claim and no duplicate review item. A different rendition can add evidence without replacing owner text. |
| Correct | The owner identifies the boats as canoes. Supersede C1 and add the owner-backed canoe assertion in one transaction. Reassess dependent themes and caption-derived search entries. | P17 leaves the confirmed kayak results and enters the canoe results. D1 remains labeled as superseded evidence while retention permits. A pixel-only vector can remain unchanged. |
| Retry or interrupt | Reject stale writes based on the old revision. If the index is behind, filter stale hits against the current graph and rebuild from committed revisions. | A late response or restart cannot silently restore the kayak claim. |
| Remove locally | Remove P17's associations, private descriptions, pending claims, vectors, cached previews and otherwise unreferenced evidence. Recompute affected group summaries. Track cleanup in backups under the retention policy. | No P17 search hits. Shared concepts and other photos survive. Local removal does not delete the Google Photos original. |

### Retrieval and evaluation

For a specific question, combine [visual and theme candidates](photo-similarity.md) with graph filters, then retrieve only the evidence behind the surviving claims. Return photo references, distinguish observations from suggestions and say when evidence is missing. If answering “Which trips involved paddling?”, group confirmed results by accepted events. Do not infer a trip merely because several photos contain boats.

[GraphRAG research](https://arxiv.org/abs/2404.16130) evaluates collection-level questions on text using graph communities and summaries. A personal photo collection needs its own comparison. Start with direct graph retrieval and caption search. Compare any extra summarization against those baselines for answer coverage, unsupported claims and whether cited photos actually support each answer.

For a later controlled trial, compare a single extraction pass with an agent allowed bounded lookups on the same labeled photos. Count correct supported triples, missed facts, unsupported claims, conflicting changes after owner edits, review load and model calls per photo. Include misleading sign text, an ambiguous place, a duplicate import and a cancelled request. A higher triple count alone is not evidence of better results.
