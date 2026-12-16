# P1-M11 — Removal and Reimport

Status: Planned

Remove a shared item, every account copy and its private evidence from the local library. Suppress later observations that match its known source keys until the owner chooses Allow reimport.

[Execution plan](milestone-11-removal-and-reimport-execution-plan.md)

## Scope

- Finish **Remove from library…** and its confirmation sheet in Browse item details, and **Allow reimport** in **Removed items**.
- Remove the item's local data across all accounts and both Browse orders, preserve shared assets still in use, and leave a gap in observed Google Photos order.
- Apply account-scoped suppression to Takeout import and viewer updates. Later milestones extend cleanup as they add generated text, vectors, claims, movement records and review history.

## Implementation prerequisites

[P1-M29 Refactoring](milestone-29-refactoring-overview.md) is done. Verify and finish the existing schema 7 removal implementation from its [handoff](milestone-29-refactoring-overview.md#p1-m11-handoff), which lists the writer, asset recovery and fixture entry points. [P1-M10](milestone-10-update-library-overview.md#december-16-owner-run) qualified live playback and Takeout IDs on test accounts. All owner-run tests are exempt for M11. Use deterministic automated tests for Browse, both ingestion paths, and race cases. The implementer runs the applicable native GUI checks with synthetic or disposable data. [Architecture plan](milestone-11-removal-and-reimport-architecture.md) · [Browse confirmation requirements](../ux-gui.md#search-browse-and-graph)

## Completion checklist

- [ ] **Confirmation and refresh.** Use Qt Quick pointer tests to dismiss and confirm removal, and check the safe default, focus recovery and wording about affected accounts, local data, Google Photos and older backups. Automate selection, library and revision changes with the confirmation open, and complete an in-flight removal with Import open. Verify that stale targets cannot be removed, Browse drops retired rows and previews, and Duplicates, likely-copy reports and Problems refresh. Record applicable implementer-run native GUI checks separately.
- [ ] **All-account removal.** Remove a shared photo and video across the fixture cases, including repeated viewer occurrences of one record. In each account with an A → B → C sequence for the target, removal leaves separate segments. Old pending links cannot bridge the gap. Verify purge of copies, observations, item-specific diagnostics and unreferenced assets, with unrelated items, shared thumbnails and historical counts preserved.
- [ ] **Suppression.** Repeat the same Takeout export, import a different export bearing a marked qualified viewer ID, and play through a marked slide with unavailable media bytes. Verify progress and suppression counts, isolation across accounts, conflicting binding behavior and absence of a new record, issue or bridging edge. Resume from a removed checkpoint while its remote anchor remains available. Verify the documented limit for an observation with no known or derivable key.
- [ ] **Concurrency and recovery.** Cover both commit orders for each ingestion path, a mixed Takeout batch, Allow reimport during preparation, stale thumbnail repair, lost replies and interruption before asset cleanup. Verify that counters settle once, cleanup retries after reopening, and old work cannot revive a retired ID.
- [ ] **Allow reimport.** Validate Removed items paging and selection by group, including same-time entries. Allow a group and observe its source in a new import or update. Verify a fresh ID and evidence when no current match exists, and verify ordinary reuse when one does. Remove the reimported item again and replay the first Allow command. Verify that the later group and its markers survive.
- [ ] **Schema and validation.** Verify fresh schema 7 initialization, a backed-up populated schema 6 upgrade with interrupted publication, and reopen of an existing schema 7 library with markers and receipts. Run the focused post-M29 fixtures and applicable project checks. Record the revision, commands, results and any blocked or deferred checks. [Validation plan](milestone-11-removal-and-reimport-architecture.md#validation)

## Acceptance evidence so far

These results predate the P1-M29 handoff. Use them to identify what to rerun and what still needs coverage. [P1-M10 fixture runs](milestone-10-update-library-overview.md#acceptance-evidence-so-far)

### Post-M29 baseline (stage 1)

Stage 1 re-established the baseline at `a56cda3` on 2026-12-16. Every module path and successor selector of the M29 handoff exists, and the only code change since the handoff revision is the password-buffer fix `dff154d`. The [execution plan](milestone-11-removal-and-reimport-execution-plan.md#stage-1-baseline) records the traced Remove, Allow reimport, Takeout batch, foreground step and repair write paths, the baseline results, and the map from each stage 6 case to existing assertions and coverage gaps. In summary: `cargo fmt` and `cargo clippy` are clean, `cargo test --quiet` passed with 60 desktop and 48 core tests, and `qmllint` reported no warnings. The Qt Quick suite passed 84 tests with the 1 documented P1-M64 skip while the browser fixture server ran. All removal, Takeout, viewer, Browse-capture, schema-initialization and schema-upgrade disposable fixtures passed on fresh private instances. The baseline also confirmed the worker gap where a failed Browse reload after a settled Allow reimport replaces the settled result with an error; stage 5 owns that fix.

### Stage 2 verification

Stage 2 verified the removal transaction, Allow reimport and asset recovery on `cffe4bc` with no production code change. The [execution plan](milestone-11-removal-and-reimport-execution-plan.md#stage-2-verification) records the audit of receipt order, the single-transaction purge and marker creation, edge and pending-evidence invalidation, the asset lock order and repair revalidation. The shared-removal fixture now proves a preserved order gap for each account, retired-edge removal, invalidated stale pending evidence, position recomputation, no-write probes for reused bindings, missing targets and interrupted commits, and passed on a fresh instance.

- On December 16, the extended Qt Quick Browse test passed offscreen against the pre-M29 baseline at `7dde358`. It verified the confirmation's two accounts and wording, focus restoration and selection preservation after Cancel, and targeting one of two removal groups with the same timestamp. The focused Browse controller and core viewer tests also passed. The aggregate offscreen run passed 58 checks with 17 skips. The sandbox blocked the browser fixture server's loopback bind. `make check` stopped at the existing video-frame extraction test, which also failed when run alone in the same environment.
- A disposable Neo4j fixture removed two records with a conflicting viewer ID, starting with the viewer record. Allowing reimport of the Takeout record left the original viewer marker in place.
- The desktop controller checks verified that removal clears the viewer preview and that late responses cannot restore a removed path or duplicate row. The Qt Quick suite passed 71 tests with one P1-M64 skip, including a removal that completes while Import is open.
- Disposable Neo4j tests passed for all-account removal of a shared video with repeated viewer occurrences, replay and lost replies, unlinking active and pending edges, recovering removal markers after reopen, and protecting and reclaiming shared thumbnails. The fixtures also passed for suppression of known Takeout and viewer keys and for Allow reimport.
- The update fixture resumed a stopped job from the remote item after removing its local checkpoint occurrence. It advanced and finished without drawing a link across the removal gap.
- A populated schema 6 upgrade preserved its viewer occurrence and recovered after schema publication. The Qt Quick suite passed 65 tests with one documented accessibility deferral, including targeted confirmation, Cancel, and Allow reimport with a stub controller.
- Peekaboo found the synthetic app window. The macOS GUI session was locked, which prevented screenshot capture and actionable window inspection. Applicable native GUI checks remain unchecked.
- On December 14, the owner run used a disposable library with two completed Takeout imports. Peekaboo opened the confirmation sheet, verified its local-data, Google Photos and backup wording, and clicked **Cancel**. **Item details** still showed the photo. Confirming removal removed one photo and its source binding, preserved the other bindings, and showed an entry in **Removed items**.
- Repeating that account's import reported one suppressed photo and left its source binding absent. After **Allow reimport**, another repeat import reported one added item with zero suppressed. The original source key pointed to a fresh media ID and its removal marker was gone. The two exports contained no byte-identical shared photos, so the owner run did not exercise all-account removal or an order gap.

### Stage 3 completion

Stage 3 finished Takeout suppression on `31ff76b`. The [execution plan](milestone-11-removal-and-reimport-execution-plan.md#stage-3-completion) records the changes and the evidence. Batch commits now resolve the exact Takeout key and the viewer alias derived from the qualified sidecar ID against the session account's markers before matching media, carry the qualified ID through a failed decode, and apply the suppression revision gate after classification, so a fully marked batch settles against the current markers while a mixed stale batch retries. The suppression fixture proves the same-export and different-export suppression, the decode-failure, conflicting-binding, account-isolation, both retry directions and the Allow reimport settlements on a fresh instance. The import umbrella and the focused qualified-id update scenario passed with the change, and the job-queue fixture stays not applicable because the runner and job progress contracts are unchanged.
