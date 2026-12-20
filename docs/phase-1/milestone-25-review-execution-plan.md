# P1-M25 — Review Execution Plan

Status: Planned

Deliver the durable work set and evidence validation first, followed by publication, undo and the Review destination. Use a scripted backend for most coverage and qualify the actual visual backend in a short live check.

[Overview](milestone-25-review-overview.md) · [Architecture](milestone-25-review-architecture.md)

## Stages

- [ ] **1. Predecessor contracts.** Verify M20 effective slots and owner decisions, M21 saved web evidence, M16 frame references, M23 historical filtering and M24 command routing. Document the current schema and upgrade start version. Confirm Review input quality and exact backend model with one synthetic photo and a short synthetic video. Retain the existing backend permission checks.
- [ ] **2. Scope and jobs.** Implement Review kind, payload, count query, frozen ordered work set and task planning in domain, library and workflows. Verify both filter options, account copies, date bounds, unknown dates, selections, zero eligible items, existing analysis with no claims, reanalysis and removal before execution. Exercise Stop, Resume, Cancel, restart and limits through existing queue fixtures.
- [ ] **3. Review evidence.** Add the versioned prompt, bounded context, image and video-frame acquisition and typed verdict validation. Use scripted responses covering all verdicts, unmet evidence, malformed references, owner conflicts, adequate and missing imagery, stale revisions, independent identity findings and prohibited person merges. Qualify complete verdict coverage and bounded repair.
- [ ] **4. Atomic changes and history.** Add the additive schema migration, publication and change paging. Exercise each fix, deterministic merge survivor, fan-out across items, owner name/separation conflicts, complete no-change reviews, commit-reply loss, stopped and canceled leases and retry exhaustion on stale input. Verify exactly one recorded result per successful task, no half-published merge and correct invalidation of effective reads.
- [ ] **5. Undo and lifecycle.** Implement individual and reverse-order whole-review undo with receipts and persisted progress. Cover a later conflicting owner edit or review, repeated Analyze with unchanged inputs, changed descriptions, newly added claims after a merge, interrupted undo, removed media and canonical merges. Include a test in which canceled review work has committed changes that remain undoable.
- [ ] **6. Desktop workflow.** Add setup, history, progress, Changes and undo confirmation, cross-links from Browse, Search and Traverse, and M24 canonical action handlers. Register Review cases in the suite catalog. Test matching counts, waiting items, explicit selection, current job routing, page retention, evidence links, failed undo and refreshed findings.
- [ ] **7. Verification and closeout.** Run `make test-quick`, focused new Review suites plus `db-analysis,db-jobs,db-upgrade,db-removal,db-search,db-graph` and changed desktop suites. Run any additional affected M20–M23 suites. Build and lint QML, run a short live visual review using the qualified profile and follow the [Peekaboo workflow](../contribution-guide.md#gui-verification-with-peekaboo). Run `make check`, document the exact results and pending M64 coverage, and update product architecture, user guide, UX and changelog.

## M26 handoff

Expose an exact-ID Review scope accepting analysis revisions from the completed Analyze job. Test that a later execution rechecks eligibility, preserves owner decisions and reports items that no longer match. Use the existing queue and independent call allowance.
