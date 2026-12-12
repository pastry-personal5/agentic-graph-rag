# P1-M7 — Job Queue and Import Controls

Status: Planned

Run account-bound Takeout imports from the main window through a durable queue. The queue runs one job at a time and keeps committed work when the owner stops or cancels a job or quits the app.

## Scope

- Add Import setup, history and progress, using the system picker and the ingestion contract from [P1-M6](milestone-06-takeout-ingestion-overview.md).
- Connect Activity, Jobs and Problems to the same persisted job state. Make Stop, Resume, Cancel job… and View progress work wherever the current state permits them.
- Deliver the shared queue with Import as its first job kind. Update library joins in [P1-M10](milestone-10-update-library-overview.md). Call limits, descriptions, Analyze, Review and automatic follow-up jobs have their own [milestones](phase-1.md#milestones).

## Implementation prerequisites

Complete the [main window shell](milestone-05-main-window-shell-overview.md) and [Takeout ingestion](milestone-06-takeout-ingestion-overview.md). Use the [architecture plan](milestone-07-job-queue-and-import-controls-architecture.md), the [job rules](../product-behavior.md#jobs-and-the-job-queue), and the [required validation](../contribution-guide.md#required-validation).

## Completion checklist

- [ ] On the target Mac, start imports with an extracted folder and multipart archives. Canceling the picker preserves the prior selection. Invalid setup explains what is missing.
- [ ] Queue three imports. Stop the first, verify the second starts, then resume the first ahead of the third without interrupting the second. Quit with a job running and another queued, then reopen. Verify both are stopped and resume from their checkpoints only after owner action.
- [ ] Dismiss and confirm cancellation for queued, running and stopped jobs. Confirmed cancellation keeps committed media and issues, prevents resume and permits the next job to run.
- [ ] Interrupt before commit, after commit with a lost reply, and during finalization. Verify counts, source issues, media IDs and checkpoint on reopen. A late result cannot publish after the job leaves Running.
- [ ] Verify source reselection and restoration, a damaged export, an empty or all-rejected export, and a successful import with individual entry failures. The state and reason distinguish these outcomes.
- [ ] While another destination has focus, verify progress and problems update without changing focus, selection or scroll position. View progress opens the correct history entry. Run the required Cargo, Qt Quick and Peekaboo checks.
