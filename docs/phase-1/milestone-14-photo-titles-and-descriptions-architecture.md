# P1-M14 — Photo Titles and Descriptions Architecture

Status: Planned

This handoff records the existing architecture contracts. The [owner resolved the JPEG compatibility path](milestone-14-photo-titles-and-descriptions-overview.md#owner-decision) on 2026-12-16. Complete the implementation design on that basis.

## Existing contracts

- [Takeout ingestion](milestone-06-takeout-ingestion-architecture.md#commit-and-recover) and [viewer updates](milestone-10-update-library-architecture.md#session-and-viewer-boundary) provide verified rendition inputs. Full-resolution files are outside the app's retention scope. The viewer session can supply synthetic input while live qualification is pending.
- Resolve separate photo title and photo description assignments through [P1-M12](milestone-12-settings-and-ai-backends-architecture.md#task-assignments). Keep validated results for the same input revision available across a stop or restart, then publish the pair together. Retry the missing output when its attempt state permits it.
- [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md) provides task leases, attempt settlement and revision-checked publication. The [generated text contract](../software-architecture.md#generated-media-text) commits title and description together, retains the versions cited by evidence and exposes the current description revision to [P1-M15](milestone-15-analyze-architecture.md).
- P1-M13 left this work to P1-M14, the first milestone with an enabled category. [Changelog](changelog.md)
  - Freeze the profile of each enabled category at setup, and persist it with the job and its limit in one transaction.
  - Plan tasks with `TaskStore::plan` during Import and Update library. Run `Dispatcher` with `dispatch_profile` before the job finishes, and map its outcome to the queue's `Outcome`.
  - Publish titles and descriptions inside `Jobs::publish`, under the fence that is already there.
  - Let update sessions edit their call limit once they can stop at it.
- [P1-M11](milestone-11-removal-and-reimport-architecture.md#removal-and-cleanup) requires removal to purge the item's text versions and task evidence, fence late results and retain only the accounting data needed to settle a call.

## Design pending owner decision

Specify the connector and JPEG qualification work first. Then document input preprocessing, source reacquisition on resume, task and schema sequencing, and Browse delivery. Use the [completion checklist](milestone-14-photo-titles-and-descriptions-overview.md#completion-checklist) to verify the selected path and both ingestion adapters.
