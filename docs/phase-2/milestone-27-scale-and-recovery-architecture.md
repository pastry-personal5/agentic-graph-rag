# P2-M27 — Scale and Recovery Architecture

Status: Planned

Use deterministic fixtures and the existing production readers and job paths to measure the delivered v2.0.0 feature set at target scale. Pair the offline Neo4j dump with a verified private asset manifest and qualify restoration on a separate service.

[Overview](milestone-27-scale-and-recovery-overview.md) · [Execution plan](milestone-27-scale-and-recovery-execution-plan.md)

## Corpus and instrumentation

Reuse the disposable Neo4j runner, the synthetic import fixtures in `crates/workflows/src/tests`, and the scale cases in `src/library_tests`. Keep corpus generation and measurement tooling in the existing test and script boundaries. No new database, AI service or dependency is proposed.

Use a fixed seed and an independent expected inventory of stable IDs, source keys, account membership, evidence links and query answers. Generate roughly 100,000 distinct canonical items across several synthetic accounts with overlap, skewed dates, JPEG and representative other supported formats, a smaller video cohort, sidecars, missing metadata and repeated names. Include verified account-specific Next links, transfer decisions with historical copies and records, high-degree entities, provisional and authoritative claims, review changes and undo decisions, removed items, metered attempts and follow-up parent/child records. Publish the actual distribution and sizes with the report.

Run a true import from synthetic Takeout data to exercise archive scanning, staging, decoding, thumbnails, idempotent batches and scripted Describe. For graph/vector-heavy cases, use controlled bulk fixture seeding where necessary and report that timing separately from production import throughput. Include realistic description lengths and representative vector distributions. Verify exact reference queries independently of production ranking.

Reuse [M17 Search evidence](../archive/phase-1/milestone-17-photo-search-overview.md#implementation-evidence), [M18 retrieval research](../archive/phase-1/milestone-18-photo-similarity-research.md) and [M19 graph evidence](../archive/phase-1/milestone-19-graph-exploration-overview.md#implementation-and-validation-evidence) as baselines. Record cold start separately from warmed repeated runs, release/debug build, OS, CPU, memory, Neo4j version and heap/page-cache settings, schema, storage device/free space, fixture seed and revisions. Measure wall time, throughput, peak resident memory for app and service, staging high-water bytes, durable bytes per item, response bytes and errors. Save compact aggregate results and private detailed suite reports.

## Measurement scenarios and budgets

| Path | Measurements and acceptance |
| --- | --- |
| Import and update | Full synthetic multipart import, interrupt/resume and replay, overlapping account import and representative foreground Update steps. Record time, bytes, scan counts, staging and throughput. Check exact canonical/source counts and bounded resource use. |
| Browse | First and deep continuation pages, date tree counts, all/single account and observed order, unknown times, item details and thumbnails. Compare to prior measurements and verify indexed stable paging. |
| Search | Selective, broad, multi-term and zero-match queries and continuations. Preserve M17's one-second warm response budget and exact matching semantics. |
| Similarity | Global, sparse and dense scoped queries, first through fifth pages, exact reference and index readiness. Preserve M18 mean recall of at least 95% at 48 and 240 and warm p95 at most one second. |
| Traverse | Initial and expanded high-degree neighborhoods, independent relationship continuations, evidence details and layout/rendering at 60 nodes and 120 edges. Preserve M19's warm one-second page target and request/scene bounds. |
| Status | Measure initial and repeated coverage reads, navigation during refresh, and retries across committed writes. Use the [P2-M19 measurements](../archive/phase-2/milestone-19-status-overview.md#closeout-qualification) to test proposed targets of a warm p95 of one second at steady state and 2.5 seconds for a refresh that retries once. Verify count accuracy and stable selection and scroll position. |
| Themes and Ask | Apply the delivered P2-M20 and P1-M22 retrieval contracts, with the [P2-M7 limits](../archive/phase-2/milestone-07-shared-concepts-architecture.md#finished-reads) for themes and concepts. Measure bounded candidate retrieval, citation verification, evidence staleness and scripted answer latency separately from live provider response time. |
| Write workflows | Measure Analyze, Review, Undo, automatic follow-up enrollment, removal and job history operations, including shared/high-degree data and concurrent read traffic. Verify queue and writer invariants, receipts and invalidations. |
| Storage and recovery | Record index population cost, asset and graph sizes, backup size and time, restore time, integrity checks and restart/resume latency. |

For paths without an existing performance target, use measured baselines to identify regressions and propose budgets for owner review. Preserve published prior budgets and existing retrieval correctness when optimizing. Inspect query plans and resource growth at representative subscales and the target size, and retest changes against the same fixture. Keep the full-size run deterministic. Real Google Photos and provider calls at target scale remain deferred to P2-M28.

## Consistent offline backup

Extend the existing `scripts/backup-neo4j.sh` procedure and library asset inventory capability. The current script dumps databases only. Follow the [offline backup contract](../software-architecture.md#writes-and-recovery) and preserve the owner's control over the separately installed service.

1. Stop accepting new work, quiesce the job queue and foreground session, settle or record outstanding attempts, and verify no other writer or pending upgrade can modify the library. Capture the verified library ID, schema, visible revision, expected database and referenced private-asset inventory.
2. Keep the app closed during the dump and asset copy. The owner stops the service for a real backup. Test automation manages only its disposable instance. Create an owner-only temporary backup directory on the selected storage and check capacity before copying.
3. Use the installed Neo4j offline dump path for the graph and include every required durable asset for the captured library ID. Include retained thumbnails and any persisted evidence files required by features delivered through P2-M26, plus durable local metadata needed to recover jobs. Inventory the place and web caches and classify which entries are needed by stored evidence and which are reconstructible. Use relative paths, verified checksums and private file permissions.
4. Manifest the library ID, schema, visible revision, backup format version, Neo4j version, database/archive names, file sizes and checksums, with a reference inventory and relevant recovery counts. Keep private asset names and manifest contents local. Exclude transient staging and locks, browser session secrets, credentials, raw logs and unreferenced originals. Treat SQLite Settings as a separately optional private preferences backup, with its own version and consistent closed-file copy. Never export global configuration passwords.
5. Verify checksums and completeness before renaming the staged backup directory to a completed backup. Failed or interrupted attempts must remain distinguishable from completed backups. A backup never modifies the source graph or its assets.

## Isolated restore and verification

Use a second disposable Neo4j installation with distinct service configuration, ports, data root and application data directory. The operator supplies compatible local connection settings. Validate the manifest before loading, reject unexpected paths or incompatible versions, and ensure the restore destination is the intended empty isolated target. For an older supported schema, restore using the compatible version before exercising the existing upgrade protocol.

Load the dump while that service is stopped and restore the matching asset paths under its private library root. Verify permissions, file checksums, expected library identity, schema and reference completeness before opening the restored library with dispatch disabled. Start the isolated service and wait for required constraints and indexes to become ready, qualifying vector readiness separately. Use the existing library open and recovery checks for pending attempts, staging/orphan reconciliation and stopped jobs.

Compare independent before/after inventories and representative queries, including all current and historical claim versions, owner edits, review change and undo decisions, media digests, account membership, Next links, transfer decisions, historical state of copies and records, vector profiles, source suppression and completed enrollment outcomes. Verify that pending unknown-outcome attempts count as used and that queued or running parent and child jobs obey the existing explicit-resume policy. Before resuming, verify the selected export or other source is still available. Exercise one stopped import, one analysis or review and one enrolled follow-up to prove checkpoint recovery and no duplicate receipts.

Inject interrupted staging, corrupted archive or manifest, missing referenced file, wrong library ID, superseded schema and restore reply loss. Verify recoverable failures preserve the source fixture and prevent activation of an incomplete backup. If an asset is missing after a verified restore, use existing repair or source-wait behavior and surface the missing reference. Never dispatch paid calls in the qualification environment.

## Operational handoff

Update the [user guide](../user-guide.md#open-your-library) with the qualified backup and restore commands, required source availability, disk and privacy requirements, expected service coordination, integrity checks and recovery results. An older backup can contain removed media and predate charged calls. Before any real-library replacement, present these differences and obtain the owner's explicit decision. P2-M27 ends with an isolated, proven recovery procedure and measured synthetic budgets. P2-M28 performs the full live acceptance run.
