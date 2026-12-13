# P1-M28 — One Record per Photo

Status: Planned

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
- **Update library cannot prove that files are identical**, because Google Photos shows it a resized image. P1-M10 lists likely copies in other accounts separately and never merges them automatically.
- **The app never deletes anything in Google Photos.**

## Scope

In scope: import matching, the **Duplicates** section, Browse by account, and a one-time upgrade that merges identical records already in the library.

Out of scope: edited or recompressed copies, deleting from Google Photos, exporting the list to a file, and copies found by updates, which belong to P1-M10.

## Completion checklist

- [ ] **Import.** Import identical files into two accounts, in either order and within one batch. One record exists, and both accounts' sources, dates and captions remain. Repeat with conflicting dates and captions, and with a repeated import, a stopped and resumed import, and a lost commit reply.
- [ ] **Report.** Verify the count, paging, three accounts, an album copy within one account, no matches and a single account. Importing the same export again still shows its list. No filename or path appears, and the log contains no private values.
- [ ] **Browse.** Verify each account filter, **All accounts**, selection, Shift ranges, counts and paging with items that several accounts hold. An item never appears twice in one view.
- [ ] **Upgrade.** On a disposable library, merge records within and across accounts after a backup. Interrupt each step and resume. No source, observation, issue or usable thumbnail is lost, and no digest has two records afterwards. Verify upgrades from every earlier schema version.
- [ ] **Scale.** On 100,000 synthetic items, record the time for the upgrade, a Browse page by account and a report page. Check that the queries use the planned indexes.
- [ ] **App.** Check the **Duplicates** section and Browse on the target Mac with synthetic data, and run the [required validation](../contribution-guide.md#required-validation).

## Plan

[Architecture](milestone-28-one-record-per-photo-architecture.md) · [Implementation plan](milestone-28-one-record-per-photo-plan.md)
