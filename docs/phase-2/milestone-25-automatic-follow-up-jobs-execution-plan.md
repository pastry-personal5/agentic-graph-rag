# P2-M25 — Automatic Follow-up Jobs Execution Plan

Status: Planned

Implement provenance and atomic enrollment before enabling the setup checkboxes. Test the same completion protocol through each of the three parent types.

[Overview](milestone-25-automatic-follow-up-jobs-overview.md) · [Architecture](milestone-25-automatic-follow-up-jobs-architecture.md)

## Stages

- [ ] **1. Payload and schema.** Extend the job and session payloads, request equality and persistence. Test old populated records, absent defaults, invalid parent/child pair, default and maximum limits and unconfirmed start retries. Reuse exact-scope Review from P2-M24 and extend Analyze.
- [ ] **2. Result membership.** Persist successful Describe and Analyze revisions with parent identity. Cover shared copies, multiple checkpoints, retry, re-description, partial failures, skipped unchanged items, merge, removal and changed revisions. Verify that scope paging and counts stay bounded.
- [ ] **3. Atomic enrollment.** Extend import, update and Analyze finish transactions. Verify child order behind existing queued work, zero-result outcome, concurrent acceptance, repeated completion, transaction failure and commit reply loss. Inject faults before completion and after durable commit, then verify parent state, child identity and provenance after reopen.
- [ ] **4. Queue lifecycle.** Exercise opt-in and opt-out for all three parent types, Stop/Resume/Cancel/Failed, Done with failed items, update session release, stale completion, independent call limits and assignment waits. Verify normal app-close recovery, one-level chaining, manual Review after an automatic Analyze, history hiding and child scope revalidation. Use focused queue, accounting and disposable job fixtures.
- [ ] **5. Desktop presentation.** Add controls in Import, Update and Analyze using shared call-limit components. Test estimates and unknown estimates, per-job override persistence, setup retry, parent/child progress links, no eligible results and origin display for both child kinds. Build, lint and run affected Qt Quick suites. Verify the rendered flows with Peekaboo on disposable data.
- [ ] **6. Closeout.** Run `make test-quick`, `make test-focused SUITES=db-jobs,db-receipts,db-update,db-restart,db-describe,db-analysis,db-removal,db-upgrade,db-history`, the P2-M24 Review suite and affected desktop checks. Run `make check`. Record evidence, update architecture, user guide, product behavior, UX and changelog, and pass the recovery fixture to P2-M27.
