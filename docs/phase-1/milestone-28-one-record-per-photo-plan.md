# P1-M28 — One Record per Photo Implementation Plan

Status: Done

The [overview](milestone-28-one-record-per-photo-overview.md#acceptance-evidence) records the completed acceptance checks. The original implementation steps are preserved below.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Store each byte-identical file once across accounts, merge existing duplicates in an upgrade, and list the copies that an import finds.

**Architecture:** `AGRMedia` holds the photo and `AGRCopy` holds its membership in one account. Import matches by digest alone. Browse pages one account through `AGRCopy`. The report is a query over committed sources and copies.

**Tech Stack:** Rust, CXX-Qt, Qt Quick/QML, Neo4j Community 2026.11.0 over the HTTP Query API.

**Spec:** [Overview](milestone-28-one-record-per-photo-overview.md) · [Architecture](milestone-28-one-record-per-photo-architecture.md)

## Global Constraints

- Run no build from this branch against the owner's library before Task 3 passes. Upgrading the real library needs the owner's own backup and go-ahead.
- Schema version 5. Append definitions and never remove or reorder earlier ones.
- Identical means an equal `AGRMedia.digest`. Never decide it by filename, date or title.
- Send no filename or path of a library item to QML. Log no address, date, path or digest.
- Add no dependency. Keep `INVENTORY_VERSION` unchanged.
- Run Neo4j tests only on fresh disposable instances, as described under [test data](../contribution-guide.md#test-data). Every command below that says `--ignored` needs one.
- Read the project-local `qt-qml` and `qt-qml-test` skills before changing QML or its tests.
- Commit only this milestone's files. Other uncommitted work may share the folder.

## Review Focus

1. One photo in a year folder and an album folder of the same export: stored once and absent from the report. Task 4.
2. An upgrade interrupted after some records were merged: it resumes and loses nothing. Task 3.
3. A newer export of the same account that overlaps an older one: no duplicate is reported. Task 4.
4. Accounts that recorded different dates for one photo: it appears once, at the same place in each view. Task 2.
5. Another account's import stopped halfway: the report lists only files already committed. Task 4.

## Problems found while planning

- An interrupted upgrade could not have resumed. The library check would have mistaken its half-finished records for someone else's data. Covered in Task 3, Step 1.
- Previews work in only one view at a time. Browse and the **Duplicates** list would have cleared each other's images. Covered in Task 5, Steps 1 and 4.

## Files

| File | Responsibility |
| --- | --- |
| `crates/agentic-graph-rag-core/src/import/metadata.rs` | Reuse rule, summary merge, per-account values |
| `crates/agentic-graph-rag-core/src/{library,browse}.rs` | Schema version, row and report contracts |
| `src/local_library/neo4j.rs`, `writable.rs` | Definitions, upgrade checks and order |
| `src/local_library/merge.rs` (new) | Upgrade steps that create copies and merge records |
| `src/local_library/imports.rs`, `browse.rs` | Write and read copies |
| `src/local_library/duplicates.rs` (new) | Report query |
| `src/browse_images.{rs,cpp,h}` | Previews for two views at once |
| `src/job_worker.rs`, `src/job_controller.rs` | Load the report and send it to QML |
| `qml/ImportDuplicates.qml` (new), `qml/ImportProgress.qml`, `qml/MainWindow.qml` | **Duplicates** section |
| `qml/BrowseRow.qml`, `BrowseDetails.qml`, `LibraryUpgrade.qml`, `JobText.qml` | Several accounts per item, and changed text |

---

### Task 1: Matching rules in the core crate

**Files:** Modify and test `crates/agentic-graph-rag-core/src/import/metadata.rs`.

**Interfaces (produces):**

```rust
impl Summary {
    /// Union the evidence. Returns whether `other` now supplies
    /// [instant, local time, place, caption].
    pub fn merge(&mut self, other: &Self) -> [bool; 4];
}
pub struct AccountValues {
    pub address: String,
    pub instant_ms: Option<i64>,
    pub local_time: Option<String>,
    pub caption: Option<String>,
}
/// One entry per account, sorted by address, or nothing when they agree.
/// Each item is (address, source key, that source's observations).
pub fn account_values(sources: &[(String, String, Vec<Observation>)]) -> Vec<AccountValues>;
```

- [ ] **Step 1: Change the tests.** In `reuses_one_compatible_match_and_keeps_conflicts_apart_at_any_batch_size`, rename it to `reuses_one_record_and_reports_new_conflicts_at_any_batch_size` and expect:

```rust
let expected = [
    ("m0".into(), None),
    ("m0".into(), None),
    ("m0".into(), None),
    ("m0".into(), Some(Issue::ObservationConflict)),
    ("m0".into(), None), // Its values are already recorded.
];
```

Add:

```rust
#[test]
fn merged_summaries_do_not_depend_on_order() {
    let (mut a, mut b) = (Summary::default(), Summary::default());
    a.absorb("k2", &[embedded(9_000)]);
    b.absorb("k1", &[captioned(8, "b")]);
    let (mut ab, mut ba) = (a.clone(), b.clone());
    assert_eq!(ab.merge(&b), [true, false, false, true]);
    assert_eq!(ba.merge(&a), [false; 4]);
    assert_eq!(ab, ba);
}

#[test]
fn account_values_appear_only_when_accounts_differ() {
    let source = |address: &str, key: &str, seen| (address.to_owned(), key.to_owned(), vec![seen]);
    assert!(account_values(&[source("a", "1", sidecar(5)), source("b", "2", embedded(5_250))]).is_empty());
    assert!(account_values(&[source("a", "1", captioned(5, "x")), source("b", "2", sidecar(5))]).is_empty());
    let found = account_values(&[source("b", "2", sidecar(6)), source("a", "1", sidecar(5))]);
    assert_eq!(found.iter().map(|v| (v.address.as_str(), v.instant_ms)).collect::<Vec<_>>(),
        [("a", Some(5_000)), ("b", Some(6_000))]);
}
```

- [ ] **Step 2:** Run `cargo test --package agentic-graph-rag-core metadata`. Expect these tests to fail.
- [ ] **Step 3: Implement.**
  - `resolve` reuses the first candidate whenever one exists, and returns `ObservationConflict` with `created: false` if the new values are incompatible. Remove its `AmbiguousMedia` branch. Keep the issue code, which P1-M10 uses.
  - `compatible` becomes one-sided: for each field, agree if either side is empty or every new value is already stored. Otherwise a recorded conflict would be reported again for each later copy.
  - `merge` compares winners with the same rank and source-key order as `wins`. Keep `places` sorted after a merge so that the order of merging does not matter.
  - `account_values` absorbs each account's sources into its own `Summary`. Accounts differ when two of them have unequal instants in whole seconds, local times, or captions after newline normalization. A missing value is not a difference.
- [ ] **Step 4:** Update any other test in the file that expected a second record, then run the same command. Expect PASS.
- [ ] **Step 5:** Commit `feat(import): keep one record for identical files`.

### Task 2: Copies in import and Browse

**Files:** Modify `crates/agentic-graph-rag-core/src/{library,browse}.rs`, `src/local_library/{neo4j,imports,browse}.rs`, `src/browse_controller.rs`, `qml/{BrowseRow,BrowseDetails,JobText}.qml`. Test `src/takeout_import/fixture_tests.rs`, the tests in `src/local_library/browse.rs`, `src/browse_controller_tests.rs`, `tests/tst_Browse.qml`.

**Interfaces:**
- Consumes: `account_values`, `AccountValues`.
- Produces: `Row.accounts: Vec<AccountOption>`, sorted by address, replacing `Row.account`. `Details.account_values: Vec<AccountValues>`. `pub(super) const ROW` and `pub(super) fn read_row` in `local_library::browse`. In `imports.rs`, `pub(super) fn sync_copies(transaction: &Transaction<'_>, account_id: &str, media_ids: &[String]) -> Result<(), Failure>`.
- JSON rows carry `"accounts": ["a@…", "b@…"]` instead of `"account"`. Details carry `"accountValues": [{"account", "instant", "localTime", "caption"}]`.

- [ ] **Step 1: Schema.** Set `SCHEMA_VERSION` to 5 and `DEFINITIONS` in `library.rs` to `[2, 15, 18, 20, 25]`. Append to `neo4j.rs`:

```rust
unique("agr_copy_key", "AGRCopy", &["key"]),
index("agr_copy_capture", "AGRCopy", &["account_id", "capture_ms", "media_id"]),
index("agr_copy_unknown", "AGRCopy", &["account_id", "capture_unknown", "media_id"]),
index("agr_media_bytes", "AGRMedia", &["digest"]),
index("agr_source_export", "AGRSource", &["account_id", "fingerprint"]),
```

- [ ] **Step 2: Change the import fixture tests.**
  - `media_by_path` matches media through the source only.
  - `formats_and_accounts`: assert `created + reused == 5` for each account, and that all three accounts have the same five media IDs, where the test now expects 15. Its values no longer depend on the account.
  - `identity`: assert `created + reused == 7` for each account, two distinct media IDs among the seven paths, and two `observation_conflict` notices for the first account and none for the others.
  - Change other fixture queries that use `AGRMedia.account_id` to go through `AGRCopy`.
  - Add these to `verify_integrity`, each expecting 0:

```cypher
MATCH (m:AGRMedia) WHERE m.digest IS NOT NULL WITH m.digest AS d, count(*) AS c WHERE c > 1 RETURN count(d)
MATCH (s:AGRSource)-[:AGR_SOURCE_OF]->(m) WHERE COUNT { (m)<-[:AGR_COPY_OF]-(:AGRCopy {account_id: s.account_id}) } <> 1 RETURN count(s)
MATCH (c:AGRCopy)-[:AGR_COPY_OF]->(m) WHERE c.media_id <> m.id OR c.key <> m.id + ':' + c.account_id OR coalesce(c.capture_ms, -1) <> coalesce(m.capture_ms, -1) OR coalesce(c.capture_unknown, false) <> coalesce(m.capture_unknown, false) RETURN count(c)
```

- [ ] **Step 3:** In the Browse fixture test, give media copies instead of `account_id`, with every third item held by both accounts. Assert that traversing each account and all accounts returns every expected item exactly once in both directions, that a shared item has the same `Position` in all three views, that `count` agrees, and that `find_row` finds it under either account. Expect the indexes `agr_copy_capture` and `agr_copy_unknown` for one account.
- [ ] **Step 4:** Change `tests/tst_Browse.qml` and the controller tests to `accounts`. Add a Browse test that a row and the details show `a@example.invalid, b@example.invalid`, and that different `accountValues` add one labeled line per account.
- [ ] **Step 5:** Run `cargo test --quiet disposable_neo4j_imports_and_recovers -- --ignored`, `cargo test --quiet disposable_neo4j_browses_capture_time -- --ignored`, and `qmltestrunner -input tests/tst_Browse.qml`. Expect failures on the new assertions.
- [ ] **Step 6: Implement import.** `write_items` looks up candidates by digest only and writes no `account_id` on media. `sync_copies` merges the account's `AGRCopy` by key with its `AGR_COPY_OF` relationship, then sets `capture_ms` and `capture_unknown` on **every** copy of the given media from the media record. Call it for all media that gained a source or changed, after the media writes and before the receipt. `repairable` filters by the source's `account_id`.
- [ ] **Step 7: Implement Browse.** One-account statements match `AGRCopy` with index hints on its definitions, order by `media_id`, apply the limit, then follow `AGR_COPY_OF`. `ROW` collects every account of the item. `locate` returns `OutsideAccount` when no copy belongs to the scope. Replace the account test in `accounts`, `count` and `count_base` in the same way.
- [ ] **Step 8: Text.** Label the details line **Source account**, or **Source accounts** for more than one. In `JobText.qml`, the `observation_conflict` text becomes `qsTr("The date, location or caption differs from another copy of this file. All values were kept")`.
- [ ] **Step 9:** Run the commands in step 5 again on fresh instances, then `cargo test --quiet disposable_neo4j_runs_the_job_queue -- --ignored` and `make check`. Expect PASS.
- [ ] **Step 10:** Commit `feat(library): share one record between accounts`.

### Task 3: Upgrade that merges existing duplicates

**Files:** Create `src/local_library/merge.rs`. Modify `src/local_library/{mod,neo4j,writable}.rs`, `crates/agentic-graph-rag-core/src/library.rs`, `qml/LibraryUpgrade.qml`. Test `src/local_library/import_fixture.rs` and the tests in `library.rs`.

**Interfaces:**
- Consumes: `Summary::merge`.
- Produces: `Store::lock_version(&self, id: &str, version: u64) -> Result<Transaction<'_>, Failure>`, which `lock` now calls with `SCHEMA_VERSION`. `Inspection.upgrade_graph_data: bool`. In `merge.rs`, `pub(super) fn merge_duplicates(store: &Store<'_>, id: &str, from: u64) -> Result<(), Failure>`. Test faults `Fault::CopiesCreated` and `Fault::DuplicatesMerged`.

- [ ] **Step 1: Core test.** An interrupted upgrade leaves `AGRCopy` records while the stored version is still 4. The current check counts only version 4 labels, so it would refuse to resume. Test that `check_upgrade(id, true)` accepts `other_graph_data: true, upgrade_graph_data: false`, that `check_upgrade(id, false)` rejects it as `Occupied`, and that `upgrade_graph_data: true` is always rejected.
- [ ] **Step 2: Fixture test.** Add the source `4-duplicates`. Build it with schema 4 definitions and records as version 4 wrote them, with summaries:
  - 300 digests that accounts `a` and `b` both hold, with different captions;
  - one digest with three records in account `a`, two of them with conflicting dates;
  - one digest whose record with the smallest ID has no thumbnail while another has one;
  - one open `thumbnail:<media ID>` issue on a record that the merge deletes;
  - 520 records that share no digest.

  Give the 520 records of `3-populated` distinct digests too, and leave `account_id` out of its before-and-after comparison. Interrupt at `CopiesCreated` and then at `DuplicateMerged`, resuming each time. Afterwards assert:
  - no digest has two records, and the source, observation and import-issue counts are unchanged;
  - the integrity queries from Task 2 return 0;
  - each survivor has the smallest ID of its group and the effective values that `Summary::merge` selects;
  - no media record has `account_id`, and Browse pages each account once through.
- [ ] **Step 3:** Run `cargo test --package agentic-graph-rag-core library`, and the upgrade test twice with `AGR_FIXTURE_FROM=4-duplicates` as the contribution guide describes. Expect FAIL.
- [ ] **Step 4: Checks.** Set `upgrade_graph_data` by comparing the node count with the labels of **all** definitions. `check_upgrade` uses it in place of `other_graph_data` when there is an intent. Accept a pending intent to any earlier version from 3 on, in `upgrade_intent` and in `upgrade`, provided that the stored version equals its `from` or its `to`.
- [ ] **Step 5: Implement `merge_duplicates`,** called after `backfill_capture_unknown` and before `publish_upgrade`. Run the backfill only when `from < 4`. Every part must be safe to repeat.
  1. In batches of 512 by media ID, merge a copy for each record that still has an `account_id`. Then raise `CopiesCreated`.
  2. Read up to 200 digests with several records and merge them in one `lock_version` transaction. Issues have no media index, so a transaction per digest would scan them once for each. For each digest: keep the smallest ID. Fold the other summaries in with `merge`, and take each field that it reports from that record. `capture_unknown` is true only if no instant remains. Move the sources and issues. Merge one copy per account onto the survivor and delete the others. Take the four thumbnail properties together if the survivor has none. Keep at most one `thumbnail:` issue, with the survivor's ID in its key, resolved if a thumbnail exists. Delete the emptied records. Raise `DuplicatesMerged` after each commit. Repeat until no digest is left.
  3. Return `Failure::Protocol` if any digest still has two records, any record with a source has no copy, or a source has no media record.
  4. Remove `account_id` from media in batches of 512.
- [ ] **Step 6: Text.** In `LibraryUpgrade.qml`, replace the introduction with `qsTr("This upgrade keeps one item for each identical photo or video and lists every account that holds it. Dates and captions from each account are kept. To undo it, restore the backup. Nothing changes in Google Photos. Browse and imports need the upgrade.")`.
- [ ] **Step 7:** Run the upgrade test from `1`, `2`, `2-populated`, `2-pending-v3`, `3-populated` and `4-duplicates`, then `cargo test --quiet disposable_neo4j_recovers_planned_initialization -- --ignored` and `make check`. Expect PASS. Add `4-duplicates` to the contribution guide.
- [ ] **Step 8:** Commit `feat(library): merge identical records during upgrade`.

### Task 4: Duplicates report query

**Files:** Create `src/local_library/duplicates.rs`. Modify `crates/agentic-graph-rag-core/src/browse.rs`, `src/local_library/mod.rs`. Test `src/takeout_import/fixture_tests.rs`.

**Interfaces (produces):**

```rust
// core browse.rs
pub struct Duplicate { pub row: Row, pub values: Vec<AccountValues> }
pub struct Duplicates {
    pub rows: Vec<Duplicate>,
    pub total: u64,
    /// Other accounts with items in the library.
    pub other_accounts: u64,
}
// Writable
pub fn duplicates(&self, job_id: &str, after: Option<&Position>, limit: usize) -> Result<Option<Duplicates>, Failure>;
```

- [ ] **Step 1: Test.** Add `duplicates(library, root)` to `disposable_neo4j_imports_and_recovers`, with image bytes and accounts that no other case uses. Assert:
  - the first account's finished import has `total == 0` before the others are imported;
  - one photo in two folders of one export does not count;
  - a second, overlapping export of the same account does not count;
  - with files in two and in three accounts, rows list all of their addresses, and pages of two return every item once, newest first with unknown times last;
  - importing the same export again as a new job returns the same list;
  - conflicting captions fill `values`, and equal ones leave it empty;
  - a half-finished import in another account adds only its committed files;
  - an unfinished import returns `None`.
- [ ] **Step 2:** Run `cargo test --quiet disposable_neo4j_imports_and_recovers -- --ignored`. Expect FAIL.
- [ ] **Step 3: Implement.** Find the import by `request_id` with `state = 'finished'`. Match its sources by `account_id` and `fingerprint`, take the distinct media that have a copy in another account, and page by `Position`. Reuse `ROW` and `read_row`. Read the observations of one page in a second query and pass them to `account_values`.
- [ ] **Step 4:** Run the test again on a fresh instance. Expect PASS.
- [ ] **Step 5:** Commit `feat(import): find copies in other accounts`.

### Task 5: Duplicates section

**Files:** Modify `src/browse_images.{rs,cpp,h}`, `src/browse_controller.rs`, `src/job_worker.rs`, `src/job_controller.rs`, `qml/ImportProgress.qml`, `qml/MainWindow.qml`, `build.rs`, `tests/StubJobs.qml`. Create `qml/ImportDuplicates.qml`. Test `tests/tst_ImportJobs.qml` and the tests in `src/job_controller.rs` and `src/browse_images.rs`.

**Interfaces:**
- Consumes: `Writable::duplicates`.
- Produces: `browse_images::next_epoch() -> u64` and `browse_images::release(epoch: u64)`. `Command::Duplicates { id, after: Option<Position> }` and `Update::Duplicates { epoch, id, page: Option<Duplicates>, first: bool }`. The `JobController` property `duplicates` and the method `moreDuplicates()`.
- The JSON is `{"ready": bool, "total": n, "otherAccounts": n, "more": bool, "rows": [{"id", "kind", "instant", "localTime", "image", "accounts": [], "differs": bool}]}`.

- [ ] **Step 1: Preview test.** The provider serves only one view at a time, so Browse and the report would clear each other's previews. Extend `verify_provider`: register one asset under each of two epochs and load both, release one, then assert that it returns nothing while the other still loads.
- [ ] **Step 2: QML tests** in `tst_ImportJobs.qml`, with a finished job:
  - Two rows, one with an instant and one video without a time: the titles are the time and `Video`, the second lines are the joined addresses, and the summary is `2 items in this export are also in another account.` A total of 1 reads `1 item in this export is also in another account.`
  - `total: 0, otherAccounts: 1` shows `No copies found in other accounts.`
  - `otherAccounts: 0` shows `There is no other imported account to compare.`
  - `differs: true` shows `The accounts recorded different dates or captions.`
  - **Show more** calls `moreDuplicates`. The section is hidden for a job that is not done, or while `ready` is false.
  - No text contains a `filename` value added to the fixture row.
- [ ] **Step 3:** Run `cargo test browse_images` and `qmltestrunner -input tests/tst_ImportJobs.qml`. Expect FAIL.
- [ ] **Step 4: Previews.** Hold registered assets by epoch, and take epochs from one shared counter. Remove `activeEpoch` from the C++ provider, because the registration check covers it. Clear the image cache on release. Browse takes a new epoch where it now increments its own.
- [ ] **Step 5: Controller.** Load the first page, at most 48 rows, when the owner opens a finished import, and again when any import finishes while one is open. Only imports change the library today, so that covers every change. Ignore replies for another job or epoch. Register the previews of the retained rows, and release them when another job opens or the library closes.
- [ ] **Step 6: QML.** Build `ImportDuplicates.qml` from `BrowseCapture`, `ShellButton` and the 44-pixel preview style of `BrowseRow`. Place it above **Could not be imported**. Render all values as plain text, give each row an accessible name of its title and accounts, and end with `qsTr("This list reflects imported exports. It cannot see photos you delete later in Google Photos.")`. Register the file in `build.rs`.
- [ ] **Step 7:** Run the commands in step 3 again, then `make check`, `make dev-build`, `qmllint -I target/cxxqt/qml_modules qml/*.qml` and `qmltestrunner -input tests`. Expect PASS.
- [ ] **Step 8:** Commit `feat(import): show copies in other accounts`.

### Task 6: Scale, live check and documentation

- [ ] **Step 1:** On a disposable instance, build 100,000 synthetic version 4 records with 10,000 cross-account duplicates. Record the upgrade time, a first and a deep Browse page for one account, and a first and a last report page. Check the query plans for the new indexes. If a page takes longer than 400 ms, stop and report it before changing the design.
- [ ] **Step 2:** Follow the [Peekaboo workflow](../contribution-guide.md#gui-verification-with-peekaboo) with synthetic exports of two accounts. Check the upgrade page, the **Duplicates** section with previews while Browse has also been opened, and Browse for each account and all accounts.
- [ ] **Step 3:** Update `docs/software-architecture.md` (source accounts, first import, storage table), `docs/ux-gui.md`, `docs/ux-terms.md`, `docs/user-guide.md` and the changelog. In the user guide, explain that deleting in Google Photos is the owner's own step, and that they should check the photo in the account they keep first.
- [ ] **Step 4:** Check off the [overview checklist](milestone-28-one-record-per-photo-overview.md#completion-checklist) with evidence, and set the milestone status. Leave anything without evidence unchecked.
- [ ] **Step 5:** Commit `docs: record the one-record-per-photo evidence`.
- [ ] **Step 6:** Ask the owner before upgrading the real library. They make the backup and start the upgrade in the app.
