# P2-M22 — Confirm Moves and Copies

Status: Planned

Add **Confirm moves and copies** so the owner can confirm, in batches, items that were moved or copied between Google accounts. Preserve both records' histories and hide historical move sources by default.

Plan: [Architecture](milestone-22-confirm-moves-and-copies-architecture.md)

Continued from [P1-M23](../archive/phase-1/phase-1.md#p1-m23--confirm-moves-and-copies).

## Owner decisions

- A destination account's import can surface likely matches from the source account for batch review. Keep both accounts' source metadata. Identical files already share one record. [Bulk movement between accounts](../product-behavior.md#bulk-movement-between-accounts)
- A match or a missing item in a partial source pass alone leaves the transfer unconfirmed. A confirmed move marks the source historical and preserves its metadata and edit history. A confirmed copy keeps both records current.
- Browse, Search, similarity and answers hide historical records by default, including counts. A filter shows them. Keep **Historical record** visible on such an item.
- Google Photos order for each account continues to come from that account's viewer observations.

## Scope

Candidate generation after Import and Update library, paged batch review narrowed by source account and destination import, confirmation as move or copy, the historical filter in Browse, Search, Graph, similarity and Ask, and move history in item details.

## Completion checklist

- [ ] On disposable Neo4j, generate candidates from exact digests, and from capture time, dimensions and P1-M18 similarity for recompressed or edited media. Verify per-item limits, paging, and that missing inputs, multiple plausible matches and weak matches stay unresolved.
- [ ] Confirm moves and copies in batches. Verify recheck of both accounts, revisions and decision key at commit, bounded transactions with receipts, resume after interruption without duplicate history, and individual review for competing sources or conflicting history.
- [ ] Verify the historical filter across Browse orders (with gaps where hidden records interrupt a chain), Search, similarity, Graph and Ask, including counts. Verify removal deletes movement records naming the item and preserves assets a surviving record references. Verify the schema upgrade with backup.
- [ ] In the macOS app with synthetic two-account data, verify batch review, Cancel as default, move history in details and the filter toggles. Run applicable [required validation](../contribution-guide.md#required-validation), [Qt Quick checks](../contribution-guide.md#qt-quick-validation) and [Peekaboo checks](../contribution-guide.md#gui-verification-with-peekaboo).
