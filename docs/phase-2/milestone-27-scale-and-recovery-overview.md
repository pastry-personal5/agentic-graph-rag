# P2-M27 — Scale and Recovery

Status: Planned

Qualify the complete delivered library at the target size of approximately 100,000 canonical media items. Measure production import and retrieval paths on the owner's Mac using synthetic data, then demonstrate that an offline backup restores the graph, assets and recoverable job state.

[Architecture](milestone-27-scale-and-recovery-architecture.md) · [Execution plan](milestone-27-scale-and-recovery-execution-plan.md) · [Phase 2](phase-2.md#p2-m27--scale-and-recovery)

Continued from [P1-M27](../archive/phase-1/phase-1.md#p1-m27--scale-and-recovery).

## Scope

- Establish a reproducible synthetic corpus spanning accounts, shared copies, unknown dates, photo and video descriptions, high-degree relationships, visual vectors, corrections, Review changes, removal markers and automatic follow-ups.
- Measure full import and resume, foreground update steps, queue operations, Browse, Search, Traverse, similarity, themes, cited answers and Review history using the delivered readers and deterministic provider responses. Reuse prior scale evidence for unchanged paths and retest affected ones.
- Record elapsed time, throughput, memory, staging and persistent disk usage, query plans, response latency and index readiness. Investigate missed budgets and regressions in bounded, reviewable changes.
- Extend the existing offline backup procedure to capture graph and required private files from the same quiesced library revision. Restore into a separate disposable installation and verify identity, integrity and recovery before resuming work.
- Demonstrate interrupted and repeated backup/restore attempts, missing assets, invalid manifests, stale results, unknown paid-call outcomes and stopped follow-up children.
- Document a recovery walkthrough and unresolved performance limits for P2-M28. Full-size live Google Photos, AI inference and final live indexing remain covered by the existing P2-M28 deferral.

## Completion checklist

- [ ] Record the machine, software versions, deterministic fixture seed and composition, canonical media and source counts, baseline and repeatable commands.
- [ ] Import approximately 100,000 synthetic canonical items through production ingestion and verify replay after a checkpoint interruption without missing or duplicated records.
- [ ] Measure import resource peaks, update steps and job operations, including P2-M24 and P2-M25 work sets and change history.
- [ ] Record cold and warm first/continuation page timings, correctness, query plans and comparison with existing Browse, Search, Traverse and similarity budgets. Measure theme and answer retrieval against their delivered contracts.
- [ ] Record index build/rebuild time, exact-reference similarity recall and bounded graph rendering behavior. Investigate regressions or document the owner's approved disposition.
- [ ] A consistent backup records database and required asset checksums, library and schema identity, visible revision and applicable recovery state in private storage.
- [ ] Restore the backup into an isolated installation and verify record identities, checksums, evidence, account orders, owner edits, review undo, vectors, removal markers and queue/accounting state before enabling normal dispatch.
- [ ] Resume representative stopped work and verify no duplicate imports, changes, attempts or follow-up enrollment. Record failure and replay scenarios with an unchanged source fixture.
- [ ] Update the recovery user guide and record measured evidence, validation reports and P2-M28 handoff. Leave unresolved or unverified items unchecked.
