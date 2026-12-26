# P2-M25 — Automatic Follow-up Jobs

Status: Active

Offer a separate Analyze job after Import or Update library, and a Review job after Analyze. The owner turns it on during setup. A run that reaches **Done** adds at most one follow-up job, for its own results only.

[Architecture](milestone-25-automatic-follow-up-jobs-architecture.md) · [Execution plan](milestone-25-automatic-follow-up-jobs-execution-plan.md) · [Phase 2](phase-2.md#p2-m25--automatic-follow-up-jobs) · [Product rules](../product-behavior.md#starting-the-next-step-automatically)

Continued from [P1-M26](../archive/phase-1/phase-1.md#p1-m26--automatic-follow-up-jobs).

## Scope

- Add **Analyze new items when done** to Import and Update library, and **Review when done** to Analyze. Both are off for every new run.
- When the option is on, show a separate **Follow-up call limit**, filled with the default from Settings, with an estimate and warning like those of **Call limit**.
- Cover only items that the first run described or analyzed and whose result is still current. An item shared by several accounts counts once.
- Add the follow-up to the end of the queue in the transaction that marks the first run **Done**.
- Give the follow-up its own history, call count, AI profile and job controls. It never starts another follow-up.
- Link the two runs in progress views and history.

Out of scope: remembering the checkbox between runs, changing the option after a run starts, starting a follow-up from a run that did not reach **Done**, and follow-ups for Index, Review or Organize labels.

## Depends on

- The [selected Review scope](milestone-24-review-execution-plan.md#p2-m25-handoff) from P2-M24, which is delivered and tested. P2-M24 may stay open.
- Per-job call accounting from P1-M13 and the workflow boundaries from P1-M37.
- The library stays at schema 19, so the owner needs no backup or upgrade. [Saved data](milestone-25-automatic-follow-up-jobs-architecture.md#saved-data)

## Completion checklist

- [x] The three setups offer the option, the separate limit, and an estimate or the reason there is none. Import and Update library also show whether the follow-up searches the web.
- [x] A run that reaches **Done** adds one follow-up with exactly its current, eligible results. A run with none adds no job and says so.
- [x] Stopped, failed and canceled runs add nothing. A stopped run that is resumed and reaches **Done** adds one.
- [x] A failed commit leaves neither **Done** nor a follow-up. A lost reply or repeated completion leaves exactly one.
- [x] A follow-up from Update library starts without another owner action when nothing else is queued or running.
- [x] The follow-up uses its own limit and never starts another one.
- [x] Items that were removed, described again, or already analyzed or reviewed before the follow-up reaches them are left out. After a merge, an analysis covers the kept item only if it took over the new description, and a review skips the merged item. No other item is added.
- [x] After a restart, a queued follow-up is **Stopped** and waits for **Resume**, like any job.
- [x] Both progress views name the other run and open it, including after the import is deleted from Import History.
- [ ] Automated, disposable database and short native checks are recorded here.

## Evidence

Checked on 2026-12-26 with synthetic data.

- **Automated:** `make check` passed, with 801 tests and no failures. The build and QML lint were clean.
- **Disposable database:** `db-follow-up`, `db-jobs`, `db-receipts`, `db-describe`, `db-analysis`, `db-review`, `db-update`, `db-restart`, `db-removal`, `db-history` and `db-concepts` passed, 47 tests in all. `db-concepts` was added because its jobs finish through the same code as Analyze.
- **Native:** the `native` suite passed all four cases. On a disposable library with seeded jobs, Import and Analyze setup were viewed with the option on at the 1500-pixel minimum window width. The links between an import, its analysis and its review opened the right run in both directions, and an import without results said that no job was added. This check found that an added review lost its account and was titled **All accounts**, which is fixed.
- **Not checked in the live app:** a start with the option from the browser bar of Update library, and the progress view of an update. Both need a signed-in Google Photos account with an imported photo. Qt Quick tests cover the option, and [P2-M31](milestone-31-compact-slideshow-bar-overview.md#evidence) viewed it in the live app before sign-in.
- **Not measured:** the time to add a follow-up at 100,000 items. [P2-M27](phase-2.md#p2-m27--scale-and-recovery) covers it.
