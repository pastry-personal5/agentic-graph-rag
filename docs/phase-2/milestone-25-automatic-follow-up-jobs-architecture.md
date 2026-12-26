# P2-M25 — Automatic Follow-up Jobs Architecture

Status: Active

Save the option with the first run, and create an ordinary Analyze or Review job in the transaction that marks that run **Done**. The library already records which run produced each result, so no new record of results is needed.

[Overview](milestone-25-automatic-follow-up-jobs-overview.md) · [Execution plan](milestone-25-automatic-follow-up-jobs-execution-plan.md)

## Starting point

Checked against the code on 2026-12-26.

| Fact | Consequence |
| --- | --- |
| A current description's ID is the key of the task that wrote it, `job\|item\|category`, for [photos and videos](../../crates/library/src/describe.rs). | The items an import or update described can be read from saved data. |
| [Analyze publication](../../crates/library/src/analysis.rs) marks the work row `done` and sets `analysis_task` on the item to `job\|item\|build_triples`. | So can the items an analysis finished. |
| Import and Update library reach **Done** through [`jobs::finish`](../../crates/library/src/jobs.rs). Analyze uses `finish_analysis`, which Review and Organize labels also call. | Two places call the new code, and it acts only when the run has a follow-up. |
| All three completions already recover from a lost commit reply by reading the saved state. | A follow-up in the same transaction needs no recovery code of its own. |
| `Jobs::add` takes the AI profile snapshot before its transaction. `jobs::finish` receives no AI service. | The callers must pass the child's snapshot. |
| The queue claims its next job from the library after each run. An update runs outside the queue, and `UpdateEnded` refreshes the job list without waking the queue. | Import and Analyze need no wake-up. **Without a wake-up, a follow-up from Update library would sit in the queue** until something else woke it. |
| `ReviewScope::Selected` saves rows with an exact analysis. Analyze has no exact scope. | Review reuses its scope. Analyze needs one extra condition. |
| Update library has no start retry: a repeated request ID is refused. Resume uses the saved session and ignores the values in the bar. | The option is read from the saved session on resume. |
| A finished import or update already shows **Go to Analyze** for its waiting items. | Hide it while a follow-up covers them, or the owner may start the same work twice. |

## Saved data

Add these optional properties to `AGRJob` and `AGRUpdateSession`. A missing value means no follow-up, so earlier jobs keep their behavior.

| Property | On | Meaning |
| --- | --- | --- |
| `follow_up_limit` | First run | The option is on, with this call limit. |
| `follow_up_items` | First run | Items eligible when it reached **Done**. Zero means no job was added. Missing until then. |
| `follow_up_of`, `follow_up_of_kind` | Follow-up | ID and kind of the first run. |

The follow-up's ID is the first run's ID plus `-follow-up`. The existing unique constraint on job IDs then rules out a second one, and each run can find the other without a lookup index. History deletion only hides a job, so these values survive it.

No constraint, index or label is added. Keep `SCHEMA_VERSION` at 19.

## Types

- Add `follow_up: Option<u32>`, the limit, to `Payload::Import`, `Payload::Update` and `Payload::Analyze`. The payload decides the kind of follow-up, so an invalid pair cannot be expressed. Validate the limit with `ai::call_limit`, as for **Call limit**.
- Write it in `jobs::properties`, which all three starts share, and read it in `jobs::job`.
- Add the eligible count and the origin to `Job` for the views.
- Include the option in the import start binding only when it is on. A pending retry from an earlier version then keeps its binding. An Analyze retry already returns the saved payload.

## Which items qualify

| First run | Follow-up | Items |
| --- | --- | --- |
| Import, Update library | Analyze | The run's `done` description tasks whose key is still the item's `current_description_id`, and which wait for analysis. |
| Analyze | Review | The run's `done` work rows whose task is still the item's `analysis_task`, and which are not reviewed. |

Also apply the existing `SCOPE` and `DESCRIBED` rules, and `ANALYZED` for Review. Items without a new description, failed items and results of other runs don't match. Results saved before a Stop do, because a resumed run keeps its ID.

The existing `waiting_analysis` count is close but not exact: it also counts an item that a later run described again. Reach the item through its text, as that count does, because `current_description_id` has no index and a merge can move the text to another item. Put the exact condition in one constant and use it for the enrollment count and the Analyze work list. Leave the displayed count as it is.

## Adding the follow-up

Add one function, `follow_up::enroll`, in a new `crates/library/src/follow_up.rs`. `jobs::finish` and `finish_analysis` call it after `Event::Finish` is accepted and before the commit, so the generation check has already rejected a stale run.

1. Return when the run has no `follow_up`.
2. Count the qualifying items and save `follow_up_items`. Return when it is zero.
3. Build a `Request` with the derived ID, the saved limit and no follow-up, then create the job with `Job::new`, `queued` and `create`, as `Jobs::add` does. It joins the end of the queue.
4. Save the origin and the AI profile snapshot. Extract the profile step from `Jobs::add` so both use it. Without an assigned backend there is no snapshot, and the job waits as any job does.

**Analyze.** Use `Payload::Analyze` with the first run's account, `all: false` and the count as the estimate. When the job first runs, `analysis::freeze` adds the condition above if `follow_up_of` is set. Nothing is stored for each item before then, so removal and merge need no new code. The existing `current` check covers changes after that.

**Review.** Use `ReviewScope::Selected` with no items in the payload, and write the `chosen` rows with one server-side statement, each with its `analysis` and `exact: true`. This keeps a list of up to 100,000 IDs out of the request. Set `analysis_all` to false on the job so an item reviewed in the meantime is skipped, not paid for twice. Copy the analysis's account to `analysis_account` so an item that left that account is skipped too. Freezing, merge, removal and exact-analysis skips are P2-M24's code. Set `estimated_calls` from the existing count of saved images.

## Queue and notices

- After a run settles as **Done** with a follow-up, send `Notice::Changed` for the new job, so its history list shows it while it waits behind other jobs. Do this in `JobQueue::run_next` and in `publish_update`.
- Wake the queue when `UpdateEnded` arrives.
- App close, Stop, Resume, Cancel and limit changes need no change.

## Desktop

Follow the [job controls specification](../ux-gui.md#job-controls) and the [UX terms](../ux-terms.md).

- Put the checkbox and limit in one new component, `FollowUpOption.qml`, built on `CallLimitField`, and use it in `ImportSetup`, `SlideshowBar` and `AnalyzeSetup`. `CallLimitField` needs a settable title and object name.
- Lock both values while a start is unconfirmed. Start stays disabled while the follow-up limit is invalid.
- **Estimate.** Use `ai::estimate` with the follow-up's task. For Import and Update library the item count is unknown, so the result is unknown or, for an unmetered backend, no metered calls. For Analyze use its item count: a review needs at least one call per item.
- **Web search.** Show the line from Analyze setup under **Analyze new items when done**. The follow-up obeys the same switch.
- **Update library.** Say that analysis starts when the slideshow reaches the end, and that stopping it starts nothing. Most sessions are stopped by hand, so the owner must see this before starting. The bar is one row and already full: give the option a second row and check it at the minimum window width. Hide it on resume, where the saved choice applies.
- **First run's progress.** Show the planned follow-up and its limit. After **Done**, show the number of items and **View progress** for the new job, or that there was nothing to analyze or review. Hide **Go to Analyze** in `JobCalls` and `SlideshowBar` when a follow-up was added.
- **Follow-up's progress and title.** Name the run it came from, with **View progress**. A follow-up review would otherwise read “Selected items”.

## Affected modules

| Module | Change |
| --- | --- |
| `crates/domain/src/jobs/mod.rs`, `queue.rs` | Payload field, origin, eligible count and the extra notice. |
| New `crates/library/src/follow_up.rs`; `jobs.rs`, `imports.rs`, `updates.rs`, `analysis.rs` | Enrollment, saved properties, profile step and the Analyze work list. |
| `src/job_worker.rs`, `job_worker/foreground.rs`, `job_controller.rs`, `job_controller/presentation.rs`, `viewer_controller.rs`, `settings_controller.rs` | Start requests, estimates, wake-up and job rows. |
| New `qml/FollowUpOption.qml`; `CallLimitField`, `ImportSetup`, `SlideshowBar`, `GooglePhotosBrowser`, `AnalyzeSetup`, `JobCalls`, `JobText` and the progress views | Setup, links and wording. |
| `scripts/test_suites.py` | `db-follow-up`. |

No new crate, dependency, migration or AI task is needed.

## Related milestones

- **P2-M21** sets the web search switch that a follow-up analysis obeys.
- **P2-M24** supplies the review scope.
- **P2-M27** restores a library with a follow-up that has not run and one that is partly done, and measures enrollment at 100,000 items. Creating the review rows holds the write lock once, as freezing a job's work list does today.
