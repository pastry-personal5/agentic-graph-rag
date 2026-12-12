# P1-M7 — Job Queue and Import Controls

Status: Planned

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

- [ ] **Separation.** The queue's order, stop, resume, cancel and recovery tests pass in the core crate alone, without Qt, Neo4j or a window. The controller and QML contain no transition, ordering or dispatch logic.
- [ ] **Upgrade.** Upgrade a P1-M4 library and a populated P1-M6 library from the app, each with an offline backup. Interrupt each upgrade after a partial schema and after a lost version reply, then finish it. Verify that the library ID, media, sessions and receipts are unchanged. Without a usable backup, the library still opens and imports stay blocked with an explanation.
- [ ] **Setup.** On the target Mac, start imports with an extracted folder and multipart archives. Canceling the picker preserves the prior selection. An invalid account, a missing part, mixed archives and an unrelated folder each explain what to fix before the job is queued.
- [ ] **Queue order.** Queue three imports. Stop the first and verify the second starts. Resume the first and verify it runs ahead of the third without interrupting the second. Only one job is ever Running.
- [ ] **Stop response.** Stop a job while it checks a large export, while it prepares a batch and while it verifies the finished export. The state changes without waiting for the batch to finish, the next job starts within the [stated bound](milestone-07-job-queue-and-import-controls-architecture.md#stop-cancel-and-quit), and the stopped job commits nothing more.
- [ ] **Quit and crash.** Quit with one job running and another queued, then reopen. Repeat with a forced exit. Both jobs are Stopped because the app closed, and each resumes from its checkpoint only after owner action. A job stopped before its first batch also resumes.
- [ ] **Cancel.** Dismiss and confirm cancellation for queued, running and stopped jobs. Confirmed cancellation keeps committed media and issues, prevents resume and lets the next job run.
- [ ] **Interrupted commits.** Interrupt before commit, after commit with a lost reply, and during finalization. Repeat with Stop and Cancel racing a commit. After reopening, verify counts, issues, media IDs and checkpoint. A job is Done exactly when its import session is finished.
- [ ] **One queue owner.** Open the same library from a second app process. It starts no job and leaves the first process's running job alone.
- [ ] **Lost library.** Stop Neo4j during an import with another job queued, then restart it. The interrupted job is Stopped with the reason, the queued job runs, and no committed work is lost or repeated.
- [ ] **Outcomes.** Verify a moved export that is chosen again, a changed export, a damaged export, an empty or all-rejected export, and an import with individual entry failures. The state, reason and next action distinguish them.
- [ ] **Problems.** An import whose only issues are notices adds nothing to Problems. Entries that could not be imported add one row for the job with their count, and its progress view lists them. Resuming, canceling or a newer finished import clears the matching row.
- [ ] **Passive updates.** While another destination has focus, progress and problems update without changing focus, selection or scroll position. View progress opens the correct history entry. Repeat the job controls by keyboard.
- [ ] **Private data.** Account addresses, export paths and filenames appear in the library and the interface, never in logs.
- [ ] **Validation.** Run the required Cargo, Qt Quick and Peekaboo checks and the disposable Neo4j tests. Record the evidence here.
