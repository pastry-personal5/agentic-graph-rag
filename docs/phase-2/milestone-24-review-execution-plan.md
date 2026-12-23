# P2-M24 — Review Execution Plan

Status: Planned

Settle imagery and model quality first, then make fixes survive reanalysis before building the interface. Use a scripted backend for most coverage and one short live check.

[Overview](milestone-24-review-overview.md) · [Architecture](milestone-24-review-architecture.md)

## Stages

- [ ] **1. Contracts and image checks.** Confirm that the P2-M20 to P2-M23 contracts are delivered, and record the schema version to upgrade from. Run the assigned model on a labeled synthetic set on 512-pixel previews, covering supported claims, wrong claims, missing claims, small details and unreadable text. Record wrong removals and wrong corrections separately, and agree on a limit with the owner before continuing.
- [ ] **2. Frame previews.** Save, verify, restore and remove previews. Test a new video, backfill from the same export, a digest mismatch, a missing export, a description that never publishes, canonical merge, removal and shared files.
- [ ] **3. Scope and jobs.** Add the job kind, both scopes, counts, estimate, frozen work and child frame tasks. Test account copies, day bounds in the chosen time zone, unknown dates, historical items, zero eligible items, an analysis with no claims, removal and reanalysis before execution, and a repeated start with another scope. Exercise Stop, Resume, Cancel, restart and call limits, including a limit reached between two frames.
- [ ] **4. Checking and publication.** Add the prompt, validator, frame combination and atomic publication with change records. Script every verdict, frames that do not show a claim, a video capture date, conflicting frames, missing or repeated verdicts, unknown handles, owner conflicts, identity cases and prohibited merges. Test event corrections with location claims, merge survivor rules, the merge bound, a lost commit reply and input that changes once and twice.
- [ ] **5. Holds and lifecycle.** Extend reconciliation, the event cascades, removal and canonical merge. Reanalyze after each kind of fix with the same quote, an overlapping quote, a separate passage, a changed description and a changed neighbor. Include an added claim that Analyze later finds itself, a new location for a corrected and a removed event, a merge followed by reanalysis of both items, and a canonical merge with unfinished review work.
- [ ] **6. Undo.** Add undo for one change and for a review. Test each kind, a newer owner edit, a newer review, a partly superseded merge, a canceled job, interruption between chunks, a repeated command, and reanalysis after undo. Verify that a later review cannot repeat an undone merge in either direction.
- [ ] **7. Readers.** Apply the [reader changes](milestone-24-review-architecture.md#reader-changes). Test Status totals, the removed label, **View change**, and an Ask citation of a photo and a video review observation.
- [ ] **8. Desktop.** Add setup, history, progress, Changes, undo and the links from Browse, Search and Traverse. Test counts and empty states, waiting items, selected items, position retention while rows arrive, unavailable undo and the confirmation sheet.
- [ ] **9. Closeout.** Run the checks below, then update the product behavior, software architecture, user guide, UX documents, action catalog and changelog.

## Validation

- `make test-quick`
- `make test-focused SUITES=db-review,db-analysis,db-corrections,db-describe,db-import,db-import-repair,db-jobs,db-upgrade,db-removal,db-status,db-browse,db-search,db-graph,db-ask` and P2-M20's `db-themes`
- `make test-focused SUITES=qml-review,qml-browse,qml-search,qml-graph,qml-status,qml-settings,qml-shell`
- A short live review of one synthetic photo and one short synthetic video with the qualified oMLX profile
- Build, QML lint and the [Peekaboo workflow](../contribution-guide.md#gui-verification-with-peekaboo)
- `make check`

`db-review` and `qml-review` are new. Record exact results and anything deferred to P2-M28.

## P2-M25 handoff

Provide the selected scope with an expected analysis task for each item. Test that a later run rechecks eligibility, skips an item whose analysis has changed, preserves owner decisions and reports the skipped items. Use the existing queue and an independent call allowance.
