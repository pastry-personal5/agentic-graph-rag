# P2-M27 — Scale and Recovery Execution Plan

Status: Planned

Establish repeatable scale evidence, then prove a consistent backup and restore on an isolated copy of the target-size corpus. Reuse earlier measurements and production readers so changes can be compared across the phase.

[Overview](milestone-27-scale-and-recovery-overview.md) · [Architecture](milestone-27-scale-and-recovery-architecture.md)

## Stages

- [ ] **1. Inventory and baseline.** Review Phase 1 import, Browse, Search, similarity, and Traverse measurements, plus the delivered Phase 2 workflows. Record target Mac and service configuration, schema, disk capacity and corpus distribution. Run `make test-list` and select existing scale and integration suites.
- [ ] **2. Corpus.** Extend deterministic fixtures with an independent expected record inventory and representative sources/assets. Run smaller stages before the target-size synthetic import. Measure real import throughput, memory, staging and storage, interrupt at a committed checkpoint and resume. Reimport overlapping data and check account copy, suppression, receipt and capture-order invariants.
- [ ] **3. Retrieval and write measurements.** Run `make test-focused SUITES=scale,search-scale,graph-scale,similarity-scale,status-scale,themes-scale,transfers-scale,import-items-scale` individually or in their isolated runner mode. Extend cases for deep Browse paging, Ask retrieval, Review changes, child enrollment and mixed reads/writes. Record cold/warm latency distributions, index size and build times, query plans, exact recall and graph scene measurements. Address verified regressions in focused changes and rerun the same workloads.
- [ ] **4. Backup.** Implement the manifest and durable file inventory alongside the existing offline script. Create a private backup from the quiesced target corpus with known stopped work, partial review, an unknown attempt and an enrolled follow-up. Verify file hashes, graph identity and revision, backup size and duration. Interrupt copying and repeat, checking staged output cannot pass as complete.
- [ ] **5. Restore.** Load the verified backup into a fresh isolated instance and separate app data root. Check manifest, permissions, constraints, indexes, counts, IDs, evidence and representative retrieval results before dispatch. Measure restore duration and index readiness. Reopen, verify restart stops and accounting, resume selected work using scripted providers and reconcile results against the independent inventory.
- [ ] **6. Fault matrix.** Exercise corruption, missing file, wrong schema or destination, interrupted restore, stale task callback, removed media in a historical backup and duplicate follow-up completion. Confirm failed recovery never modifies the original fixture and preserves a retryable backup. Exercise the existing missing-asset repair path.
- [ ] **7. Closeout.** Run `make test-quick`, `make check` and affected disposable integration and recovery suites, including migration, removal, review and follow-ups. If desktop behavior changes, build/lint QML and perform short native verification. Add scale and restore measurements to the overview, update the recovery user guide and changelog, and record remaining P2-M28 live acceptance items. Obtain owner agreement for any missed existing performance target before closing it.
