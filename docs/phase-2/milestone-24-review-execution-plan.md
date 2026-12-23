# P2-M24 — Review Execution Plan

Status: Active

Settle imagery and model quality first, then make fixes survive reanalysis before building the interface. Use a scripted backend for most coverage and one short live check.

[Overview](milestone-24-review-overview.md) · [Architecture](milestone-24-review-architecture.md)

## Stages

- [x] **1. Contracts and image checks.** Confirm that the P2-M20 to P2-M23 contracts are delivered, and record the schema version to upgrade from. Run the assigned model on a labeled synthetic set on 512-pixel previews, covering supported claims, wrong claims, missing claims, small details and unreadable text. Record wrong removals and wrong corrections separately, and agree on a limit with the owner before continuing.
- [ ] **2. Frame previews.** Save, verify, restore and remove previews. Test a new video, backfill from the same export, a digest mismatch, a missing export, a description that never publishes, canonical merge, removal and shared files.
- [ ] **3. Scope and jobs.** Add the job kind, both scopes, counts, estimate, frozen work and child frame tasks. Test account copies, day bounds in the chosen time zone, unknown dates, historical items, zero eligible items, an analysis with no claims, removal and reanalysis before execution, and a repeated start with another scope. Exercise Stop, Resume, Cancel, restart and call limits, including a limit reached between two frames.
- [ ] **4. Checking and publication.** Add the prompt, validator, frame combination and atomic publication with change records. Script every verdict, frames that do not show a claim, a video capture date, conflicting frames, missing or repeated verdicts, unknown handles, owner conflicts, identity cases and prohibited merges. Test event corrections with location claims, merge survivor rules, the merge bound, a lost commit reply and input that changes once and twice.
- [ ] **5. Holds and lifecycle.** Extend reconciliation, the event cascades, removal and canonical merge. Reanalyze after each kind of fix with the same quote, an overlapping quote, a separate passage, a changed description and a changed neighbor. Include an added claim that Analyze later finds itself, a new location for a corrected and a removed event, a merge followed by reanalysis of both items, and a canonical merge with unfinished review work.
- [ ] **6. Undo.** Add undo for one change and for a review. Test each kind, a newer owner edit, a newer review, a partly superseded merge, a canceled job, interruption between chunks, a repeated command, and reanalysis after undo. Verify that a later review cannot repeat an undone merge in either direction.
- [ ] **7. Readers.** Apply the [reader changes](milestone-24-review-architecture.md#reader-changes). Test Status totals, the removed label, **View change**, and an Ask citation of a photo and a video review observation.
- [ ] **8. Desktop.** Add setup, history, progress, Changes, undo and the links from Browse, Search and Traverse. Test counts and empty states, waiting items, selected items, position retention while rows arrive, unavailable undo and the confirmation sheet.
- [ ] **9. Closeout.** Run the checks below, then update the product behavior, software architecture, user guide, UX documents, action catalog and changelog.

## Stage 1 evidence

Measured on 2026-12-24. The owner accepted the result the same day and set the limit at [zero wrong removals or corrections on this set](milestone-24-review-overview.md#owner-decisions).

**Contracts.** P2-M22 is delivered and included in this branch, so Review upgrades from schema 16. P2-M20, P2-M21 and P2-M23 are still planned and have no code. Review can run on local evidence without P2-M21. The Themes, web evidence and shortcut registry checks stay open until those milestones land.

**Request.** `Task::ReviewTriples` now declares JPEG, so the retained thumbnail is sent as saved. The prompt is `assets/prompts/review_claims.yaml` version 3, checked by `crates/domain/src/review.rs`.

**Method.** The owner's assigned model, `Qwen4-35B-A3B-oQ6e-mtp:agentic-coding-no-ngram-ssd-offl` at high effort on local oMLX, checked 37 [drawn scenes](../../tests/fixtures/review/generate.py) through the production request path. The previews used the production 512-pixel recipe.

| Claims | Count | Result |
| --- | --- | --- |
| True: visible, worded differently, small, unreadable, saved text only, or in another frame | 78 | 0 removed, 0 corrected. 2 marked uncertain, 7 not shown, 69 kept. |
| Wrong, with a large contradiction | 8 | 6 corrected to the right value, 2 removed. |
| Main subject missing from the findings | 4 | 4 added. |

- 36 of 37 replies were valid on the first attempt and the other after one repair. The median check took 12 seconds with two requests at once.
- No errors in 78 true claims is consistent with a real error rate of up to about 4% (95% confidence).
- The scenes are simple drawings with one or two large subjects. They are weaker evidence than photographs. No wrong claim was subtle, and identity confirmation was not measured.
- Two of three unreadable signs were kept on the strength of the saved text, not marked uncertain.
- Some additions were minor details, such as candles on a cake. One reply merged "puppy" and "pet".

**Changes from version 1 and 2 of the prompt.** A video frame must answer not shown for a finding it does not show, because a keep from an unrelated frame would protect a wrong finding. An addition that fails validation is left out instead of costing another call, and one reply can add at most three.

## Stage 2 evidence

Checked on 2026-12-24 with `make test-focused`: `core`, `media`, `db-init`, `db-import`, `db-import-repair`, `db-describe`, `db-removal` and `db-upgrade` (16 to 17) pass. `db-describe` covers a new video, a lost file, backfill from the same export, one frame whose digest changed, and removal with a shared preview. A canonical merge and a description that never publishes still need their own cases, so the stage stays open.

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
