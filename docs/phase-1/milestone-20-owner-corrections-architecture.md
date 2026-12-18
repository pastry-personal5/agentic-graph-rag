# P1-M20 — Owner Corrections Architecture

Status: Planned

Add an owner-correction command to the single library writer, an owner-input evidence record, and a correction sheet in the app. Extend Analyze publication to honour owner-controlled slots and record competing findings.

## Correction command

- Accept typed inputs only: media ID, expected edit revision, and one of field edit, claim replace, claim reject, claim add, entity rename or entity separate. Validate values in Rust with the existing predicate list and value types.
- Under the library write lock, check the command key and expected revisions. Store the owner input as immutable evidence. For a claim, create a new version in the same slot with the owner input as support, link the predecessor and move the current link. Mark the slot owner-controlled. Bump the edit and visible revisions and commit with a receipt. [Writes and recovery](../software-architecture.md#writes-and-recovery)
- In the same commit, invalidate dependent themes, text matches and cached answers, and mark in-flight tasks whose inputs changed as stale. [Analysis and publication](../software-architecture.md#analysis-and-publication)
- Store field edits separately from generated text and imported captions. Title precedence and Search read the owner edit first.

## Publication changes

- At Analyze publication, skip owner-controlled slots. Record a disagreeing AI value as a competing finding grouped by value with its evidence, outside ordinary answers. Hold a new occurrence that could be the corrected object as unresolved.
- Record the owner decision so P1-M25 Review can reject changes to owner-controlled slots.
- Extend removal cleanup to delete owner inputs, owner claim versions and decisions for the item, preserving shared entities. [Removal and reimport](milestone-11-removal-and-reimport-architecture.md)
- Add the owner-control flag and decision records in the next schema version, with upgrade and backup.

## Desktop delivery

- Enable **Correct details…** above the selected item in Search, Browse details and Graph details. Use a window-attached sheet with field editors and a claim list per slot: replace, reject and add. Make Cancel the default.
- Mark owner values as authoritative and list competing AI findings beneath them in **Findings** and Graph details.

## Validation

Cover command validation, slot control and competing grouping in Rust. Use a disposable Neo4j fixture for correction during analysis, rerun with **All items**, invalidation, removal and upgrade. Run Qt Quick tests for the sheet and Peekaboo for the native flow from each entry point.
