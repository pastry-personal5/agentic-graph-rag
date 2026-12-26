# P2-M30 — Next transitions in Status architecture

Status: Active

Read existing slideshow links through the Status coverage snapshot and display the result in both Status views.

[Overview and checklist](milestone-30-status-next-transitions-overview.md)

Count active `AGR_NEXT` relationships between `AGRSource` viewer occurrences in the same account. Each relationship contributes once, including when its media is shared with another account or Browse hides a historical copy. Sum the account counts for the library total. Retired `AGR_NEXT_PAST` and unresolved `AGR_NEXT_PENDING` relationships stay outside the total. Existing libraries supply counts from their stored links without a migration or a new slideshow run.

Add the count in `crates/library/src/status.rs` under the same revision fence as the other Status counts. Aggregate all accounts in one relationship query. Extend the typed coverage counts in `crates/domain/src/status.rs`, then reuse the sortable metric column and Library card in `qml/StatusDashboard.qml`.
