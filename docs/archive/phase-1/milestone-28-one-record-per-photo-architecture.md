# P1-M28 — One Record per Photo Architecture

Status: Done

Separate what belongs to the photo from what belongs to an account, so that one media record can serve several accounts. The [overview](milestone-28-one-record-per-photo-overview.md) holds the rules and checklist.

## Approaches

| Approach | Result |
| --- | --- |
| **One record plus a small record per account** (chosen) | Browse by account keeps an indexed page query. Account-specific values have a place to live. Needs an upgrade. |
| One record with a list of account IDs | Fewer nodes, but a range index cannot seek one member of a list, so browsing one account would scan the library. |
| Keep one record per account and hide the extras | Smallest change, but keeps duplicates in the graph and would describe and analyze each photo more than once. |

## Records

| Record | Holds |
| --- | --- |
| `AGRMedia` | The photo: digest, kind, dimensions, thumbnail, effective capture time, caption and place. It loses `account_id`. |
| `AGRCopy` (new) | One per photo and account, joined by `AGR_COPY_OF`: `key` (`<media ID>:<account ID>`), `media_id`, `account_id`, and the photo's `capture_ms` and `capture_unknown` for indexed paging. |
| `AGRSource`, `AGRObservation` | Unchanged. They already carry each account's path, date, caption and place. |

An item has one effective capture time in every view, so moving between accounts does not reorder it or break a selection. The existing winner rule in `Summary::absorb` chooses it. That rule does not depend on import order. Whenever a commit changes the effective time, update all of the item's `AGRCopy` records in the same transaction.

AI titles, descriptions, findings and owner corrections attach to `AGRMedia`, so each photo is described and paid for once.

## Import

1. In `write_items`, look up candidates by digest alone, without the account.
2. Reuse the candidate whenever one exists. `Resolver::resolve` no longer creates a second record when observations conflict. Keep `observation_conflict` as a notice. `ambiguous_media` no longer comes from a digest match.
3. Create the missing `AGRCopy` in the batch transaction. The library write lock already prevents two imports from creating the same record.
4. Count a file that another account supplied as reused. The account still becomes eligible for updates, because reused files count as usable.

Source keys, receipts and the inventory version stay the same, so stopped imports resume after the upgrade. `repairable` finds its records through the source's account instead of the media record's.

## Duplicates report

Derive the report from committed records instead of storing a second copy of it. For a finished import, select the distinct items that have a source with the import's account and `fingerprint` and an `AGRCopy` in another account.

- Use the fingerprint, not `import_id`. A repeated import keeps the original source records, so its own ID would find nothing.
- The list stays current. Importing another account later can add entries to an earlier import's list, and removing an item takes it out.
- Page 48 rows by capture time and media ID, with unknown times last. Return the media ID, kind, thumbnail, capture values, account addresses and a flag for differing dates or captions.
- Load it when the owner opens a finished import, off the interface thread, and reload it when another import finishes. Later jobs that change the library must do the same. Reuse the Browse image provider for previews.
- Send no filename or path to QML. Keep addresses and dates out of logs.

## Browse

Page one account through `AGRCopy` and all accounts through `AGRMedia`. Rows carry a list of accounts instead of one. Change the account test in `find_row`, `details`, `count` and `accounts` to use `AGRCopy`. Details group observations by account when their values differ.

## Schema version 5

| Definition | Use |
| --- | --- |
| Unique `AGRCopy (key)` | One record per photo and account. |
| `AGRCopy (account_id, capture_ms, media_id)` | Browse one account by time. |
| `AGRCopy (account_id, capture_unknown, media_id)` | Browse one account's unknown times. |
| `AGRMedia (digest)` | Find identical files. |
| `AGRSource (account_id, fingerprint)` | List the items in one export. |

Append these to the definition list. Leave the three `AGRMedia` indexes that start with `account_id` in place but unused, because the library check expects every earlier definition.

### Upgrade

Use the existing upgrade, which requires the owner's backup and records its intent first. Between installing the definitions and publishing the version:

1. Run the capture backfill if the source is older than version 4.
2. Create an `AGRCopy` for every record from its `account_id`.
3. For each digest with several records, at most 200 digests in one transaction: keep the record with the smallest ID, and move the sources and issues of the others to it. Give it one copy per account and delete the rest. Merge the summaries, then take each effective value from the record whose source wins. Fill in a missing thumbnail. Delete the emptied records.
4. Check that no digest has two records, that every record has a copy, and that the source and observation counts are unchanged.
5. Remove `account_id` from the media records and publish version 5.

Every step can repeat after an interruption. The upgrade check must accept `AGRCopy` records under the old version while an upgrade is pending, or it would refuse to resume. No AI text or owner corrections exist yet, so there are none to reconcile. Do this before those milestones. The merge cannot be undone except by restoring the backup, and earlier app versions cannot open the upgraded library.

## Effects on later milestones

| Milestone | Change |
| --- | --- |
| [P1-M10](milestone-10-update-library-architecture.md) | Its schema becomes version 6. Google Photos order belongs to an account's viewer item, not to the shared photo, so links and position markers move off `AGRMedia`. Matching within an account goes through `AGRCopy`. If an import finds both a digest match and a viewer-only record for the same item, it joins them. Add likely copies in other accounts to the update's progress view. |
| [P1-M11](milestone-11-removal-and-reimport-architecture.md) | Removing an item removes it for every account that holds it, with removal markers for each account's source keys. |
| [P1-M14](milestone-14-photo-titles-and-descriptions-overview.md) | Titles and descriptions are made once per photo. The report shows the title. |
| P1-M18 and other searches by account | An embedding belongs to the canonical photo. P1-M18 filters using the current account copies of that photo. |
| [P1-M23](phase-1.md#p1-m23--confirm-moves-and-copies) | An identical file has no second record to link. Record a move or copy between accounts on its `AGRCopy` records, and keep the planned review for files that are not identical. |

Update each plan when its milestone is next worked on, before its code is written.

## Delivery order

1. Add the schema, the upgrade and its interruption tests.
2. Change import matching and Browse together, because neither works without the other.
3. Add the **Duplicates** section.
4. Update the [software architecture](../../software-architecture.md#source-accounts), [GUI design](../../ux-gui.md), [terms](../../ux-terms.md) and [user guide](../../user-guide.md) with the code.
