# P1-M14 — Photo Titles and Descriptions Architecture

Status: Planned

This handoff records the existing architecture contracts. Complete the implementation design after the [owner chooses a JPEG compatibility path](milestone-14-photo-titles-and-descriptions-overview.md#owner-decision).

## Existing contracts

- [Takeout ingestion](milestone-06-takeout-ingestion-architecture.md#commit-and-recover) and [viewer updates](milestone-10-update-library-architecture.md#job-and-viewer-boundary) provide verified rendition inputs. Full-resolution files are outside the app's retention scope. The viewer job can supply synthetic input while live qualification is pending.
- [P1-M13](milestone-13-recoverable-ai-tasks-and-call-limits-architecture.md) provides task leases, attempt settlement and revision-checked publication. The [generated text contract](../software-architecture.md#generated-media-text) commits title and description together, retains the versions cited by evidence and exposes the current description revision to [P1-M15](milestone-15-analyze-architecture.md).
- [P1-M11](milestone-11-removal-and-reimport-architecture.md#removal-and-cleanup) requires removal to purge the item's text versions and task evidence, fence late results and retain only the accounting data needed to settle a call.

## Design pending owner decision

Specify the connector and JPEG qualification work first. Then document input preprocessing, source reacquisition on resume, task and schema sequencing, and Browse delivery. Use the [completion checklist](milestone-14-photo-titles-and-descriptions-overview.md#completion-checklist) to verify the selected path and both ingestion adapters.
