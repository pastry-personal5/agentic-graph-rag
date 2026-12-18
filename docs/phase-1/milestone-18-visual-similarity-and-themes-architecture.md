# P1-M18 — Visual Similarity and Themes Architecture

Status: Planned

Add a local encoder port, an embedding store with one Neo4j vector index per encoder version, and read-only similarity and theme queries. The Rust core owns vector validation and ranking. The desktop worker delivers pages through queued CXX-Qt calls, as Search does.

## Encoding

- Add an encoder port in the core with a fixed preprocessing version and output dimension. Implement it in the desktop crate with the model chosen in the [research note](milestone-18-visual-similarity-and-themes-overview.md#open-choices). Run it in the local computation pool so it cannot block viewer or provider work.
- Encode the verified photo rendition and each P1-M16 sampled frame. Reject non-finite, zero and wrong-dimension vectors before the write. Key reuse by pixel digest, encoder and preprocessing version, so pixel-only vectors survive text and claim changes.
- Encode new items in Import and Update library after their files are verified. Backfill existing items with an **Index** job in the shared queue, with Stop, Resume and Cancel and zero metered units.

## Storage

- Store one `Embedding` node per input revision, encoder and preprocessing version, labelled by encoder version, linked to its media or frame. Record dimensions, metric, source account ID and a current flag, and declare the account ID and flag as vector index filter properties. [Records and invariants](../software-architecture.md#records-and-invariants)
- Create the index in the next schema version, with an upgrade under the existing backup rule. Query only after commit and index readiness. An unavailable index disables similarity and leaves the rest of the library usable. Rebuild a failed index from stored vectors.
- Extend removal cleanup to delete the item's embeddings, and keep an embedding that a surviving record still references. [Removal and reimport](milestone-11-removal-and-reimport-architecture.md)

## Similarity and theme queries

- Query with Cypher 25 `SEARCH`, filtered by current flag and optional account. Retrieve extra candidates, drop self and stale revisions, collapse frame hits per video by best score, rank by score then media ID, and widen until a page fills or candidates run out. Score small eligible sets exactly. Page with the score and ID as cursor, tied to the library revision as in [Search](milestone-17-photo-search-architecture.md#library-reader-and-paging).
- Compute themes from effective claims and current text first, then add visual neighbours as supporting candidates. Apply hard filters before truncation. Label groupings without claim support as tentative. Invalidate theme results when a dependent description or claim changes.

## Desktop delivery

- Enable **Find similar photos** above the selected item in Search and in Browse details. Show results in the Search list pane with the source item named, reusing the Search details pane, previews and selection.
- Distinguish indexing in progress with partial coverage, no similar items, an unavailable index and a failed read, with **Retry** for failures.

## Validation

Cover vector validation, ranking, collapse and cursor rules in Rust. Use a disposable Neo4j fixture with synthetic images of known visual groups for the index, filters, readiness, removal, rebuild and upgrade. Run Qt Quick and Peekaboo checks for both entry points. Leave timing at approximately 100,000 items to P1-M27 and P1-M64.
