# P1-M7 — Job Queue and Import Controls Architecture

Status: Planned

Put the queue and its transition rules in the Rust core. The desktop coordinates workers and gives Qt Quick a bounded view of committed jobs, events and issues.

## Queue and persistence

- Represent job ID, kind, account scope, immutable start parameters, state and reason, queue sequence, generation, checkpoint, counts and timestamps in the core contract. Keep Import's source binding and inventory cursor in its P1-M6 session and link the job to that session. Persist the job and its binding together. Use the [library schema and recovery rules](../software-architecture.md#writes-and-recovery).
- Under the verified library write lock, validate commands against the current job state and library identity. Start appends, Resume inserts at the front, and claiming takes the head of the queue only when none is running. If a claimed job needs owner action, stop it with the reason and free the slot. Give retried commands stable request keys. Stop and Cancel fence the running generation. Complete invalidation of its worker and resolve any outstanding commit before releasing the slot. Delayed callbacks carry library, job and generation identity.
- Extend the P1-M6 commit boundary to cover the running job generation, expected session cursor, job progress and receipt. Finalization also settles the job and account readiness in that transaction. Receipt resolution can report a past commit after Stop or Cancel. Publishing a new commit always requires the current running generation. Follow the existing filesystem-before-graph lock order for asset publication and recovery. [P1-M6 commit contract](milestone-06-takeout-ingestion-architecture.md#commit-and-recover)
- On reopen, reconcile receipts and move leftover Running and Queued jobs to Stopped with the app-closed reason before accepting a Start or Resume request. When the owner quits normally, quiesce dispatch and persist the same outcome. Disable dispatch when the library is unavailable, its identity changes or a commit remains unresolved. Reconnect to the same verified library before recovering its queue.
- Map missing or changed source to Stopped with a recovery action. Resume rechecks the original binding and uses the last durable cursor. Map damage that prevents reliable enumeration to Failed. When enumeration finishes, show Done with counts and issues, including a clear no-usable-media result when applicable. An empty or all-rejected export leaves account readiness as established by P1-M6. Keep skipped entries distinct from warnings on imported entries.

## Desktop integration

1. Connect the import adapter to a desktop worker through one-batch execution. Keep archive inspection, thumbnail work and graph I/O off the Qt thread. Publish committed snapshots through queued CXX-Qt delivery.
2. Add Import setup and bounded history in the existing panes. Keep an accepted picker selection through cancellation and validate the full account and source binding before dispatch. Use indeterminate progress during inventory and committed counts once a total is known.
3. Populate the bottom pane from job IDs and durable state. Page history, Activity and Problems. Link related entries to the job, deduplicate import issues by their persisted work identity, and resolve recoverable blocks when the underlying condition clears. Keep private source details in the library and show sanitized diagnostic summaries in logs.
4. Reuse [canonical actions](../ux-actions.md#action-catalog) and the [job control layout](../ux-gui.md#job-controls). The cancel sheet captures the intended job ID and uses **Keep job** as its default. Recheck availability on confirmation. If a focused control disappears after a state change, move focus to an available control or the same job row.
