# P2-M25 — Automatic Follow-up Jobs Execution Plan

Status: Active

Build enrollment and its fault tests first, then the wake-up, then the setup options. Nothing is offered to the owner until the first two stages pass.

[Overview](milestone-25-automatic-follow-up-jobs-overview.md) · [Architecture](milestone-25-automatic-follow-up-jobs-architecture.md)

## Stages

Each stage leaves the app working and can be committed alone.

- [x] **1. Option and saved data.** Add the payload field, the properties, the origin and the start binding. Update every place that builds these payloads, including tests.
  - Domain and library tests: a job without the properties loads with no follow-up, a limit outside the allowed range is refused, an import retry with a different option is refused, and a binding without the option is unchanged.
- [x] **2. Enrollment.** Add `follow_up.rs`, the exact item condition, the Analyze work list and the review rows. Add `db-follow-up` with one scenario per first run.
  - Items: a described item, one with a failed description, an unchanged one, one shared by two accounts, one described again by a later run, and an earlier result of another run.
  - Outcomes: one follow-up behind existing queued jobs, none for zero items, none after Stop, Cancel or Failed, and one after Stop, Resume and **Done**.
  - Faults, for each first run: `BeforeCommit` leaves neither **Done** nor a follow-up, and a retry adds one. `CommitReplyLost` leaves one. A completion from an old generation adds none.
  - Between enrollment and the first run: remove an item, describe one again, analyze one by hand and review one by hand. Each is left out. Merge one: an analysis follows its text to the kept item, and a review skips it. The job still reaches **Done** when none remain.
- [x] **3. Queue.** Add the notice and the wake-up after an update.
  - A follow-up from Update library runs with no other command sent. This test must fail without the wake-up.
  - The first run and the follow-up count calls separately. A follow-up stopped at its limit resumes after the limit is raised.
  - A follow-up adds no job when it finishes. After a restart it is **Stopped**. Without an assigned backend it waits with the usual reason.
- [ ] **4. Desktop.** Read the [required skills](../../AGENTS.md#required-skill-usage) first. Add `FollowUpOption.qml`, the three setups, the progress links and the wording.
  - Qt Quick tests: off by default, limit shown only when on, invalid limit blocks Start, values locked during an unconfirmed start, known and unknown estimates, web search line, hidden on resume, links in both directions, the nothing-to-do message, and **Go to Analyze** hidden when a follow-up exists.
  - Native check on disposable data, following the [GUI workflow](../contribution-guide.md#gui-verification-with-peekaboo): the three setups with the option on, `SlideshowBar` at the minimum window width, and both progress views.
- [ ] **5. Closeout.** Run the checks below, record the evidence in the overview, and update the documents.

## Validation

- `make test-quick`
- `make test-focused SUITES=db-follow-up,db-jobs,db-receipts,db-describe,db-analysis,db-review,db-update,db-restart,db-removal,db-history`
- `make test-focused SUITES=qml-import,qml-analysis,qml-review,qml-update,qml-shell,browser`
- `make test-focused SUITES=native`
- Build, QML lint and `make check`

`db-upgrade` is not needed while the schema stays at 19. The follow-up sends the same AI requests as a job started by hand, so no live provider run is needed.

## Documents to update at closeout

- [Product behavior](../product-behavior.md#starting-the-next-step-automatically), [GUI specification](../ux-gui.md#job-controls) and [user guide](../user-guide.md): replace the “planned” wording.
- [UX terms](../ux-terms.md): add the progress labels that name the other run.
- [Software architecture](../software-architecture.md#job-queue): name `follow_up.rs`.
- [Phase 2](phase-2.md#p2-m25--automatic-follow-up-jobs), the changelog and the P2-M27 recovery fixture.
