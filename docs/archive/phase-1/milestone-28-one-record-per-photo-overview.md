# P1-M28 — One Record per Photo

Status: Done

Store each byte-identical photo or video once, however many Google accounts hold it. After an import, list the items that other accounts also hold so the owner can clean up in Google Photos. Deliver this before [P1-M10](milestone-10-update-library-overview.md), which builds on its records.

## What the owner sees

A finished import gains a **Duplicates** section in **Import progress**.

```text
Duplicates
12 items in this export are also in another account.

[preview]  2023-11-14 22:13:20 UTC
           a@example.com, b@example.com
[preview]  Video
           a@example.com, c@example.com
                                              Show more
```

- Each entry names an item as Browse does: by its AI-generated title once it has one, otherwise by capture time, or **Photo** or **Video**. It never shows a filename.
- If the accounts recorded different dates or captions, the entry says so. Item details show each account's values.
- With no matches, the section says **No copies found in other accounts.** With one imported account, it says that there is no other account to compare.
- The section states that it reflects imported exports and cannot see later deletions in Google Photos.

Browse shows the item once under **All accounts**, and under each account that holds it. Rows and details list every account.

## Rules

- **Identical** means the same SHA-256 digest of the original file. Filenames, dates and AI titles never decide it. Different photos can share a title.
- **Never keep two records for identical files**, including when their dates or captions disagree. Keep every account's values with their source.
- **Report only copies in different accounts.** Takeout can save one photo in both a year folder and an album folder, so a repeat inside one export is not proof of a second copy in Google Photos. Store it once and leave it out of the list.
- **Update library** distinguishes a downloaded Google Photos file from a verified Takeout original. P1-M10 lists likely copies in other accounts separately and never merges them automatically.
- **The app never deletes anything in Google Photos.**

## Scope

In scope: import matching, the **Duplicates** section, Browse by account, and a one-time upgrade that merges identical records already in the library.

Out of scope: edited or recompressed copies, deleting from Google Photos, exporting the list to a file, and copies found by updates, which belong to P1-M10.

## Completion checklist

- [x] **Import.** Import identical files into two accounts, in either order and within one batch. One record exists, and both accounts' sources, dates and captions remain. Repeat with conflicting dates and captions, and with a repeated import, a stopped and resumed import, and a lost commit reply.
- [x] **Report.** Verify the count, paging, three accounts, an album copy within one account, no matches and a single account. Importing the same export again still shows its list. No filename or path appears, and the log contains no private values.
- [x] **Browse.** Verify each account filter, **All accounts**, selection, Shift ranges, counts and paging with items that several accounts hold. An item never appears twice in one view.
- [x] **Upgrade.** On a disposable library, merge records within and across accounts after a backup. Interrupt each step and resume. No source, observation, issue or usable thumbnail is lost, and no digest has two records afterwards. Verify upgrades from every earlier schema version.
- [x] **Scale.** On 100,000 synthetic items, record the time for the upgrade, a Browse page by account and a report page. Check that the queries use the planned indexes.
- [x] **App.** Check the **Duplicates** section and Browse on the target Mac with synthetic data, and run the [required validation](../../contribution-guide.md#required-validation).

## Acceptance evidence

Recorded on 2026-12-13 on the target Mac with Neo4j 2026.11.0, disposable databases and synthetic data.

| Check | Result |
|---|---|
| Import, report and Browse | The ignored Neo4j tests for imports, the job queue and Browse passed. They cover the cases above. |
| Upgrade | The upgrade test passed from `1`, `2`, `2-populated`, `2-pending-v3`, `3-populated` and `4-duplicates`, with an interruption after the copies, after one batch of merges and after publishing. The `4-duplicates` run also passed again on `84f016a` with a fresh offline dump. |
| Scale: upgrade | 100,000 version 4 records with 10,000 cross-account duplicates took 15.0 s and left 90,000 records. |
| Scale: Browse | The first page took 94 ms for the large account, 4 ms for the small one and 50 ms for all accounts. Page 400 took under 8 ms. |
| Scale: report | A list of 10,000 items took about 150 ms for each page once Neo4j had warmed up. **Cold pages exceeded the planned 400 ms:** up to 517 ms in the test, and 0.8 s for the first page after a restart of Neo4j. The list loads off the interface thread. Both queries use `agr_source_export`. |
| Required validation | On the committed M28 snapshot (`84f016a`), `make check` passed with 76 Rust tests and six ignored disposable-database tests. The desktop debug build and QML lint passed. Qt Quick passed 62 tests with the local viewer fixture server. The single skip is a P1-M64 accessibility check. |
| App | On the target Mac, selected an offline dump in the native backup picker, confirmed it, and upgraded a disposable schema 4 library from the upgrade page. Selected two synthetic ZIP exports in the native export picker and ran both imports. **Duplicates** showed no cross-account copies after the first import and one after the second, with both accounts and a metadata conflict notice. Browse showed one shared row under either account and under **All accounts**. Item details retained each account's date and caption. The thumbnail rendered in Browse and in **Duplicates** after switching between them. The live build used temporary fixture storage and logs. A scan of its app log found none of the synthetic account addresses, filenames, captions or capture dates tested. |

The owner's library has not been upgraded. That upgrade requires an owner-created offline backup and confirmation in the app.

## Plan

[Architecture](milestone-28-one-record-per-photo-architecture.md) · [Implementation plan](milestone-28-one-record-per-photo-plan.md)
