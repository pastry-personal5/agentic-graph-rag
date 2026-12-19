# P1-M23 — Confirm Moves and Copies Architecture

Status: Planned

Build cross-account candidates as a separate step after account-local identity reconciliation, record owner-confirmed movement as a directional relationship, and add a historical-record filter to every read path. [Bulk movement between accounts](../software-architecture.md#bulk-movement-between-accounts)

## Candidates

- After an Import or Update library commit, build candidates from newly observed destination records against other accounts. Index rendition digests for exact lookup and treat a digest match as identical bytes only when renditions are comparable.
- For recompressed or edited media, use capture time, dimensions and, for indexed photos, P1-M18 visual similarity as hints. Limit candidates per item. Keep missing inputs, multiple plausible matches and weak matches unresolved. Candidate generation makes no AI calls.
- Store candidate pairs with match evidence and the originating import.

## Confirmation

- Page review results by source account and destination import. Snapshot the reviewed revisions.
- Record a confirmed move or copy between two existing media IDs with source and destination accounts, supporting observations, owner decision and a stable decision key. At commit, recheck both accounts, revisions and the key. Commit in bounded transactions with receipts so an interrupted batch resumes without duplicate history.
- Ask for individual review when a destination has competing sources or a decision conflicts with existing movement history.
- On a move, mark the source historical and keep its account, evidence and owner edits. On a copy, keep both current. Keep viewer `NEXT` observations account-scoped and update adjacency only from new viewer observations.
- Reuse derived results only when complete task inputs match. Pixel-only embeddings carry over for the same pixels and encoder. Claims and corrections stay on the record they describe.
- Extend removal cleanup to delete movement records that name the item and keep assets a surviving record references. Add the records in the next schema version.

## Historical filter

- Add a `historical` predicate to Browse, Search (P1-M17), similarity (P1-M18, as a vector index filter or post-filter), Graph (P1-M19) and Ask (P1-M22) queries, defaulting to hidden and applied to counts. Show a gap where a hidden record interrupts an observed chain.
- Add the filter control near each result list and the question field, showing the active value.

## Desktop delivery

Add **Confirm moves and copies** with a paged candidate list, side-by-side previews and metadata, **Move**, **Copy** and **Not a match** per pair or selection, and a batch confirmation sheet with Cancel as default. Show confirmed move history and **Historical record** in item details.

## Validation

Use a synthetic two-account disposable Neo4j fixture with identical, recompressed and edited transfers, a partial source pass, competing sources and conflicting history. Run Qt Quick and Peekaboo checks for the review flow and each filter.
