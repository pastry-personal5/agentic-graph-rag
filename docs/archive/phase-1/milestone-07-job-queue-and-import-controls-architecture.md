# P1-M7 — Job Queue and Import Controls Architecture

Status: Done

The Rust core owns the queue and reaches storage and import work through two ports. Neo4j holds the job records. The Qt controller and QML send commands and show committed snapshots, and make no queue decisions.

## Layers

```mermaid
flowchart LR
    QML[QML views] --> Controller[Job controller]
    Controller --> Queue[JobQueue in the core]
    Queue --> Store[JobStore port]
    Queue --> Runner[JobRunner port]
    Neo4j[Neo4j adapter] -. implements .-> Store
    Takeout[Takeout import adapter] -. implements .-> Runner
```

| Layer | Owns | Must not |
| --- | --- | --- |
| `JobQueue` in the core | Commands, dispatch order, cancellation, outcome mapping, recovery on open, and the actions each job allows | Use Qt, Neo4j, file or thread types |
| `JobStore` port | Atomic job reads and writes. The Neo4j adapter calls the core's transition function inside its transaction. | Decide transitions itself |
| `JobRunner` port | Running one claimed job until it finishes, is canceled or fails, and reporting its phase | Change queue order or claim jobs |
| Job controller | Turning QML calls into queue commands, and queue snapshots into Qt rows on the Qt thread | Hold queue state, choose the next job or check transitions |
| QML | Layout, focus and text | Work out positions, states or available actions |

- The core crate has no Qt dependency, so the compiler keeps UI code out of the queue.
- A snapshot gives each job its state, reason, queue position, progress and available actions. QML enables controls from those actions. The queue checks every command again when it arrives.
- The queue reports changes through a callback supplied at startup. It works the same with no window or controller attached.
- `src/main.rs` connects the adapters and supplies the threads. [P1-M10](milestone-10-update-library-architecture.md#session-storage-and-writer-coordination) connects slideshow updates directly to the browser and library writer.

## Affected modules

| Area | Change |
| --- | --- |
| `crates/domain` | Add a `jobs` module with `JobQueue`, the `JobStore` and `JobRunner` ports, job states, stop and failure reasons, and the [transition table](../../software-architecture.md#job-queue) as pure functions. Extend `library.rs` with schema version 3 and its upgrade checks. |
| `src/local_library` | Implement `JobStore` with job records, commands and queries. Fence import writes by job and generation in `imports.rs`. Upgrade populated libraries in `neo4j.rs` and `writable.rs`. |
| `src/takeout_import` | Implement `JobRunner` for imports. Split the cheap selection checks from `Source::open`. Add a cancellation flag. |
| Desktop | Add a thin job controller beside `LibraryController`, and the open panel adapter. Build the queue and start and join its threads in `src/main.rs`. |
| `qml` | Add Import setup, history and progress, job rows, the cancel sheet and the library upgrade screen. Replace the fixed Jobs text and single-problem count in `BottomPane.qml`. Route the job actions through `MainWindow.run` and `MainMenu.qml`. Register new files in `build.rs`, and add AppKit to its framework list. |

Remove the three `expect(dead_code)` attributes that name P1-M7. Delete or use whatever Clippy then reports as unused.

## Job records

Store one `AGRJob` node for each job.

| Field | Rule |
| --- | --- |
| ID | The desktop generates it before sending Start, so repeating Start finds the same job. |
| Kind | `import`. Later milestones add kinds. |
| Account | The address as entered and its lookup key. Import creates the account record only when its session starts. |
| Selection | Folder or archives, with absolute paths. Private to the library and never logged. |
| State and reason | From the core `jobs` module. |
| Sequence | Signed. Start takes one after every queued job, and Resume takes one before them. |
| Generation | Advances whenever the job leaves Running. |
| Times | Created, first started and settled. |

- Use the job ID as the `request_id` of the import session. That links the two records without another property, and repeating a session start returns the same session.
- Read an import's checkpoint, total and counts from its session. Do not copy them to the job. P1-M10 stores its own checkpoint.
- Add a unique constraint on the job ID, an index on state and sequence for the queue, and an index on kind, creation time and ID for history.
- Leave out the call limit and follow-up fields. Their milestones can add unindexed properties without a schema change.
- P1-M6 sessions without a job exist only in test libraries. Leave them unchanged and out of history. Importing the same export again reuses their media.

### Schema version 3

The P1-M6 upgrade accepts only a version 1 library with a single node. Extend it as follows.

- Accept version 1 and version 2 as sources. For version 2, allow data under the version 2 labels, require its 15 definitions to be online, and reject anything else.
- Record the source version in the upgrade intent and resume only a matching one. The app has never offered the 1 → 2 upgrade, so no intent from it needs support.
- Publish version 3 by checking the library ID and source version under the library lock. Keep the single-node check for version 1 only.
- Keep the [offline backup rule](../../software-architecture.md#writes-and-recovery) for both sources. Hold the queue lock during the upgrade.

`LibraryController` currently reports `ready` when an upgrade is required. Expose that flag. In Import, replace setup with an upgrade screen that explains how to stop Neo4j, create the dump, make it readable only by the owner and restart Neo4j. The owner then chooses the dump and confirms that it came from this library. Other destinations stay available.

## Run the queue

### One owner per library

Hold an exclusive `queue.lock` in the library's private root for as long as the app has the library open for jobs. A process that cannot take it shows that another copy of the app is using the queue and neither recovers nor runs jobs. The existing lock in the Neo4j data directory cannot serve here, because each batch takes and releases it.

After taking the lock, work in this order.

1. Take the graph lock, which waits out any commit in progress. On the first open in this process, move Running and Queued jobs to Stopped with the reason `app_closed`.
2. Accept commands and show the jobs.
3. Run P1-M6's `recover` once, off the Qt thread and before the first dispatch. It reads every thumbnail, so do not repeat it on the 15-second readiness check.

### Commands

Run Start, Stop, Resume, Cancel and selection changes off the Qt thread and separately from the import worker, so a long batch cannot delay them. Each command takes the graph lock, checks the state and generation the owner acted on, applies the core transition and commits. After a lost reply, read the job again under the lock instead of repeating the command blindly.

`JobQueue` claims the lowest sequence when no job is Running and passes the job to its runner on the worker thread. Claiming uses the same lock and check.

### Run an import

Start stores the job without hashing the export, so a queued import does not compete with the running one for the disk. The import runner does the rest once the job is claimed.

| Phase | Work | Progress |
| --- | --- | --- |
| Checking export | Open and inventory the source. Start the session, or resume it if one exists. | Indeterminate |
| Importing | Run batches from the saved cursor. | Cursor out of total |
| Verifying export | Repair thumbnails this export can supply, recheck the source and finish. | Indeterminate |

- After claiming, look up the session by job ID, which needs a public read in `imports.rs`. If one exists, call `resume`, so a different export returns `SourceChanged`. Otherwise call `start`.
- When the saved cursor equals the total, skip to Verifying export. `run_batch` rejects that cursor as stale. This covers an empty export and a job stopped after its last batch.
- Use fixed keys, `batch-<cursor>` and `finish`, and one batch size, so a retry names the same work.
- Pass the job ID and generation to `start_import`, `commit_batch`, `finish_import` and `repair_thumbnail`. Under the graph lock, first return a matching receipt or existing session. Otherwise require the job to be Running in that generation before writing. Add one typed outcome, `NotRunning`, for a rejected write.
- `finish_import` settles the job as Done in the same transaction as the session and account readiness.
- Keep the P1-M6 lock order of filesystem before graph.

### Stop, Cancel and quit

Stop and Cancel commit the new state first, which fences the worker, and then set its cancellation flag. Check the flag between entries and for each block read while hashing, copying or verifying the source. One native decoder call cannot be interrupted, and AVFoundation limits each request to 30 seconds. The slot stays occupied until the worker returns, so the next job waits for at most the block read, decoder call or graph request in progress.

Discard an uncommitted batch. Resume inventories the source again, as P1-M6 requires, and continues from the saved cursor.

On quit, stop dispatch, set the flag and join the worker after the window closes. Write no job state. The next open handles a normal quit and a crash the same way.

### Outcomes

`ImportError` and `Failure` belong to the desktop crate. The import runner translates them into typed core outcomes, and `JobQueue` maps those to the states below.

| Result | Job state | Next action |
| --- | --- | --- |
| `NotRunning`, or the cancellation flag was set | Unchanged | None. The command that stopped the job already recorded its state. |
| `SourceUnavailable`, `SourceChanged`, `MissingPart`, `RepeatedPart`, `MixedExport`, `UnsupportedSource` | Stopped with that reason | Restore the export or choose it again, then Resume. |
| `SourceDamaged`, `LimitExceeded`, `AccountConflict`, `InvalidAccount`, `UnsupportedInventory` | Failed with that reason | Start a new import. |
| `StaleCursor`, `BatchKeyConflict`, `RequestConflict`, `UnknownSession`, `WrongAccount` | Failed as an internal error | Start a new import. The queue's own checks should prevent these. |
| `Library(Storage)` | Stopped with that reason | Free space or fix access, then Resume. |
| `Unresolved` | Running | Repeat the same request with the prepared batch. Start no other work until it settles. |
| Any other library failure | Running until the library returns | Suspend dispatch and use the existing library recovery. |
| Finished with usable media | Done with counts and issues | None |
| Finished without usable media | Done, stating that nothing could be imported | Account readiness stays as it was. |

When the same library returns during the same app session, reopen the import connection. Settle the interrupted job from its session and receipts. If it did not finish, move it to Stopped with the reason `library_unavailable`. Queued jobs keep their places and dispatch continues. If the library ID differs, drop all job views and leave both libraries' jobs unchanged.

A passive readiness check clears the controller's library for a moment. Suspend dispatch only when a check settles on a failure. Every commit already verifies the library ID.

## Interface

### Import setup

- Use one `NSOpenPanel` that allows folders and multiple files, called on the main thread from the existing Objective-C++ code. Qt's `FileDialog` and `FolderDialog` each offer only one of these.
- After a choice, check it off the Qt thread without hashing. Verify the Google Photos directory for a folder, or the file type and part numbers for archives. Reject a folder combined with files. Reuse the checks at the top of `Source::open` so setup and the worker agree.
- Enable **Start import** when the address is valid and those checks pass. Full verification happens when the job runs.
- For a job stopped by a source problem, show **Choose Export…** in its progress view and store the new selection on the stopped job. Once a session exists, its fingerprint decides whether the replacement matches.
- Enable **Resume** for a source problem when every selected path can be opened. An export that still differs stops again with the same reason and writes nothing.
- macOS can withhold access to a saved path after a relaunch. Treat that as an unavailable source. Choosing the export again restores access.

### History and progress

- Page Import history by creation time and job ID, 50 rows at a time. Show the account, state and start time.
- Show added, reused and skipped entries and the checkpoint in progress. Label failed entries as part of the issue list, because that count overlaps skipped without matching it. Page issues with `import_issues` and add the stored path to its rows so the owner can identify a file. Render addresses, paths and filenames as plain text.
- Update rows in place by job ID so focus, selection and scroll position survive. Drop replies for a closed receiver, another library or an older request, as the existing controllers do.

### Activity, Jobs and Problems

- **Activity** stays an in-memory log of up to 200 entries, as in P1-M5. Add an entry for each committed state change and link it to its job. Import history is the durable record.
- **Jobs** lists the Running job, then Queued jobs with their positions, then Stopped jobs with their reasons.
- **Problems** is derived from committed state. It needs no records of its own.

| Problems row | Cleared when |
| --- | --- |
| The existing library block | The library is ready. |
| A job Stopped for any reason other than the owner's Stop or `app_closed` | The job is resumed or canceled. |
| An account's most recent Done or Failed import, if it Failed or has failed entries | A newer import for that account is Done or Failed. |
| Missing thumbnails, as one count for the library | An import of an export that contains them repairs them. |

A failed entry has the issue code `damaged_entry`, `media_too_large`, `unsafe_entry` or `unsupported_media`. Count failed entries by code, because the session's skipped count also includes items from Trash and Locked Folder. Every other import issue, including `completeness_unknown`, is a notice and appears only in the import's progress view. Without this split, every import would leave a permanent problem.

### Controls

Reuse the [canonical actions](../../ux-actions.md#action-catalog) and the [job control rules](../../ux-gui.md#job-controls). The cancel sheet keeps the job ID it was opened for, uses **Keep job** as its default and checks the state again on confirmation. If the job settled in the meantime, close the sheet and show the result. When a focused control disappears, move focus to another control for that job or to its row.

## Delivery and verification

Follow the [required skills](../../../AGENTS.md#required-skill-usage). Each step ends with passing tests.

1. **Core queue.** Add `JobQueue`, its ports, the transition table and outcome mapping. Test them in the core crate with an in-memory store and a scripted runner. Cover each allowed and rejected transition, available actions, two resumed jobs, Stop and Cancel during a run, recovery on open, and every `Interruption`.
2. **Schema and upgrade.** Add version 3 and both upgrade sources. Extend `disposable_neo4j_upgrades_a_previous_library` with empty and populated version 2 libraries.
3. **Job store and fences.** Implement `JobStore` in Neo4j with commands, claiming, reopening and fenced import writes. Add a disposable Neo4j test, `disposable_neo4j_runs_the_job_queue`, that uses the existing `Fault` points. Cover the commit races, a second queue owner, `app_closed` and a lost library. Give each session in `disposable_neo4j_imports_and_recovers` a Running job from the fixture and keep that test passing. Add no unfenced write path for it.
4. **Import runner and wiring.** Implement `JobRunner` with the cancellation flag, and connect the queue, threads and quit. Test cancellation while hashing, copying and verifying. Add the controller and test its delivery as `verify_queued_delivery` does.
5. **Interface.** Add the upgrade screen, setup, history, progress, job rows, cancel sheet and Problems. Qt Quick tests supply snapshots through a substitute controller and cover controls for each set of available actions, focus recovery, the Problems count and passive updates.
6. **Acceptance.** Run `make check`, the Qt Quick tests and `qmllint`. Use Peekaboo with a disposable library for the [completion checklist](milestone-07-job-queue-and-import-controls-overview.md#completion-checklist). Update the [user guide](../../user-guide.md), [UX terms](../../ux-terms.md) for the upgrade screen, and the [test instructions](../../contribution-guide.md#test-data) in the same change.

## Decisions made during implementation

- `src/job_worker.rs` holds the command thread and the runner thread and has no Qt types. `src/job_controller.rs` only converts its updates to Qt properties.
- The library worker and the job worker share one verified connection. A change of library ID starts a new epoch, and the controller drops updates from an older one.
- A job stopped by a source problem shows **Resume** disabled until every selected path opens, next to **Choose Export…**.
- A live job's failed count comes from the runner, so the interface does not query issues after every batch.
- A command holds the same lock as a claim until its result is recorded. Otherwise a resumed job could start first and be canceled by the command that resumed it.
- The queue shows at most 100 unfinished jobs at once. Page that list if owners reach the limit.
