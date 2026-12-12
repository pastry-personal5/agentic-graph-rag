# P1-M7 — Job Queue and Import Controls

Status: Done

Run account-bound Takeout imports from the main window through a durable queue. The queue runs one job at a time and keeps committed work when the owner stops or cancels a job or quits the app.

## Scope

- Add Import setup, history and progress, using the system picker and the ingestion contract from [P1-M6](milestone-06-takeout-ingestion-overview.md).
- Connect Activity, Jobs and Problems to committed job state. Make Stop, Resume, Cancel job… and View progress work wherever the current state permits them.
- Deliver the shared queue with Import as its only job kind. Update library joins in [P1-M10](milestone-10-update-library-overview.md).
- Add the library upgrade screen that [P1-M6 left to this milestone](milestone-06-takeout-ingestion-architecture.md#decisions-made-during-implementation). Storing jobs needs a new schema version, so every existing library goes through it once.

### Out of scope

The GUI specification describes the finished app. Leave these parts out of Import until their milestones, with no disabled placeholders.

| Left out | Added in |
| --- | --- |
| **Call limit**, its estimate and call usage | [P1-M13](phase-1.md#p1-m13--recoverable-ai-tasks-and-call-limits) |
| Descriptions written, items waiting for analysis and **Go to Analyze** | [P1-M14](phase-1.md#p1-m14--photo-titles-and-descriptions) and [P1-M15](phase-1.md#p1-m15--analyze) |
| **Confirm moves and copies** | [P1-M23](phase-1.md#p1-m23--confirm-moves-and-copies) |
| **Analyze new items when done** and **Follow-up call limit** | [P1-M26](phase-1.md#p1-m26--automatic-follow-up-jobs) |

## Implementation prerequisites

Complete the [main window shell](milestone-05-main-window-shell-overview.md) and [Takeout ingestion](milestone-06-takeout-ingestion-overview.md). Use the [architecture plan](milestone-07-job-queue-and-import-controls-architecture.md), the [job rules](../product-behavior.md#jobs-and-the-job-queue), and the [required validation](../contribution-guide.md#required-validation).

The owner approved two choices on 2026-12-12.

- **Export picker.** Use the macOS open panel, which adds the AppKit system framework to `build.rs`. Qt Quick has separate file and folder dialogs, and the specification asks for one **Choose Export…** button. [Import setup](milestone-07-job-queue-and-import-controls-architecture.md#import-setup)
- **Clearing problems.** A newer finished import for the same account clears the older one's problems. There is no Dismiss action. [Problems](milestone-07-job-queue-and-import-controls-architecture.md#activity-jobs-and-problems)

## Completion checklist

- [x] **Separation.** The queue's order, stop, resume, cancel and recovery tests pass in the core crate alone, without Qt, Neo4j or a window. The controller and QML contain no transition, ordering or dispatch logic.
- [x] **Upgrade.** Upgrade a P1-M4 library and a populated P1-M6 library from the app, each with an offline backup. Interrupt each upgrade after a partial schema and after a lost version reply, then finish it. Verify that the library ID, media, sessions and receipts are unchanged. Without a usable backup, the library still opens and imports stay blocked with an explanation.
- [x] **Setup.** On the target Mac, start imports with an extracted folder and multipart archives. Canceling the picker preserves the prior selection. An invalid account, a missing part, mixed archives and an unrelated folder each explain what to fix before the job is queued.
- [x] **Queue order.** Queue three imports. Stop the first and verify the second starts. Resume the first and verify it runs ahead of the third without interrupting the second. Only one job is ever Running.
- [x] **Stop response.** Stop a job while it checks a large export, while it prepares a batch and while it verifies the finished export. The state changes without waiting for the batch to finish, the next job starts within the [stated bound](milestone-07-job-queue-and-import-controls-architecture.md#stop-cancel-and-quit), and the stopped job commits nothing more.
- [x] **Quit and crash.** Quit with one job running and another queued, then reopen. Repeat with a forced exit. Both jobs are Stopped because the app closed, and each resumes from its checkpoint only after owner action. A job stopped before its first batch also resumes.
- [x] **Cancel.** Dismiss and confirm cancellation for queued, running and stopped jobs. Confirmed cancellation keeps committed media and issues, prevents resume and lets the next job run.
- [x] **Interrupted commits.** Interrupt before commit, after commit with a lost reply, and during finalization. Repeat with Stop and Cancel racing a commit. After reopening, verify counts, issues, media IDs and checkpoint. A job is Done exactly when its import session is finished.
- [x] **One queue owner.** Open the same library from a second app process. It starts no job and leaves the first process's running job alone.
- [x] **Lost library.** Stop Neo4j during an import with another job queued, then restart it. The interrupted job is Stopped with the reason, the queued job runs, and no committed work is lost or repeated.
- [x] **Outcomes.** Verify a moved export that is chosen again, a changed export, a damaged export, an empty or all-rejected export, and an import with individual entry failures. The state, reason and next action distinguish them.
- [x] **Problems.** An import whose only issues are notices adds nothing to Problems. Entries that could not be imported add one row for the job with their count, and its progress view lists them. Resuming, canceling or a newer finished import clears the matching row.
- [x] **Passive updates.** While another destination has focus, progress and problems update without changing focus, selection or scroll position. View progress opens the correct history entry. Repeat the job controls by keyboard.
- [x] **Private data.** Account addresses, export paths and filenames appear in the library and the interface, never in logs.
- [x] **Validation.** Run the required Cargo, Qt Quick and Peekaboo checks and the four disposable Neo4j tests for initialization, import, the job queue and upgrade. Accessibility tests are [deferred to P1-M64](../contribution-guide.md#test-scope-by-milestone). Record the evidence here.

## Acceptance evidence

Implemented on 2026-12-12 and accepted on 2026-12-13. All checks used synthetic data.

| Check | Result | Covers |
| --- | --- | --- |
| `cargo test --package agentic-graph-rag-core` | 27 passed | Transitions, queue order, resume order, recovery on open, outcome mapping and Problems rules without Qt or Neo4j. |
| `disposable_neo4j_runs_the_job_queue` | Passed in 10.8 s. Stop returned in 39 ms and the next job was importing after 121 ms. | Lost replies, fenced writes, a Stop that loses to a finished import, moved, changed and empty exports, a lost library, reopening during an open commit, a second queue owner in the same process, and clearing Problems. |
| `disposable_neo4j_imports_and_recovers` | Passed in 15.5 s | The P1-M6 import cases with every write fenced by a running job. |
| `disposable_neo4j_recovers_planned_initialization` | Passed uninterrupted and with each of the three interruptions | A new library at schema version 3, and recovery before the schema, after a partial schema and after a lost commit reply. |
| `disposable_neo4j_upgrades_a_previous_library` | Passed from versions 1, 2 and populated 2 | Backup checks, partial schema, a lost version reply and unchanged contents. |
| Cancellation test in `source_tests.rs` | Passed | Cancellation while hashing, copying and verifying. |
| Controller delivery test | Passed | Stale library epochs, superseded selection checks, repeated Start, and closed and destroyed receivers. |
| `qmltestrunner -input tests` | 36 passed, 2 skipped for P1-M64 | Controls for each state, focus recovery, the cancel sheet, setup, upgrade, history paging, the Problems count and passive updates with a substitute controller. |
| `make check`, `qmllint` | 54 passed, 5 ignored. No lint findings. | Required validation. |

### Target Mac

Checked in the running app on 2026-12-13 with Peekaboo, synthetic exports and disposable Neo4j instances.

- **Upgrade.** An empty version 1 library and a populated version 2 library upgraded from the app with an offline backup and kept their library IDs. The populated library's contents were unchanged. An unusable backup was rejected with an explanation and left the schema at version 2.
- **Setup.** A folder and a two-part ZIP export imported. An invalid address, an unrelated folder, a missing part and mixed archives were each explained. Canceling the picker kept the selection.
- **Queue and Stop.** With three jobs, a resumed job ran ahead of the waiting one without interrupting the running one. Jobs stopped while checking, importing and verifying, and each resumed. The next job ran 0.25 s after a Stop during checking.
- **Cancel.** Dismissed, and confirmed for queued, stopped and running jobs. A canceled import kept its 22,050 committed items, and the next job ran.
- **Quit, crash and outage.** After a normal quit and a forced exit, the running and queued jobs reopened as Stopped and ran only after Resume. When Neo4j stopped during an import, that job stopped with the reason and the queued job ran after the restart. One import went through a Stop, a crash, a quit and an outage and finished with 60,000 items and no duplicates.
- **Second process.** It reported that another copy of the app runs the jobs, started none, and left the running job alone.
- **Outcomes and Problems.** Moved, changed, damaged, empty, all-rejected and partly failed exports each showed their own state, reason and action. Notices added no problem, and a newer import cleared the older row.
- **Passive updates and keyboard.** Focus, selection and the open tab stayed put during updates. Tab reached the job list, Return opened a job's progress, and the Job menu stopped and resumed it. The macOS **Keyboard navigation** setting was off on this Mac, so Tab reaching every button was checked only offscreen.
- **Logs.** Every distinct line in the app's logs holds only a level, component and event code.

The live checks found five defects, all fixed:

- A resumed job could start before the Resume command returned. The command then canceled the new run, and the job stayed Running with nothing working on it. The queue now holds off the next claim until a command is recorded. A core test reproduces the race, and eight quick Stop and Resume cycles in the app then finished normally.
- One press could open two stacked export pickers.
- The upgrade error disappeared at the next readiness check.
- The upgrade error stayed after another backup was chosen.
- A focused job row had no key to open it.
