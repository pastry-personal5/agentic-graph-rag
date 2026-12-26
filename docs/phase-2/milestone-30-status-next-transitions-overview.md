# P2-M30 — Next transitions in Status

Status: Active

Show how many verified Google Photos main slideshow transitions the library has saved, both across the library and for each account.

[Architecture](milestone-30-status-next-transitions-architecture.md)

## Completion checklist

- [x] Overall shows the library total and a sortable count for each account. Per-account shows the selected account’s count in the Library card.
- [x] Verify zero counts, independent account counts for shared items, and exclusion of retired and pending links on a disposable database.
- [ ] Verify both Status views through the applicable automated and native checks. Record the evidence and any blocked checks.

## Validation evidence

- `make test-focused SUITES=qml-status` passed all seven tests. They cover the total, account counts, sorting, and the empty-library zero. Report `target/test-runs/run-ntufcx8s/report.json`.
- `make check` passed formatting, Clippy, documentation links, architecture boundaries, and all 17 automated suites. Report `target/test-runs/run-n0clqo6l/report.json`.
- `make test-focused SUITES=db-status` passed against disposable Neo4j. Report `target/test-runs/run-fepbz8zd/report.json`.
- `make test-focused SUITES=native` could start the app outside the sandbox, but all four suites failed to save screenshots. Navigation stopped at Browse before opening Status. Report `target/test-runs/run-hfxf7a_z/report.json`.
- A background accessibility check on a disposable library found the Overall total and sort header and confirmed that the Per-account view was available.

## Review follow-up

The Status table uses the same column widths, spacing and padding for its header and rows. Numeric cells expose the metric name and displayed value to assistive technology. The revised layout test activates the Next transitions header in both directions with account counts that sort differently from Total. The database test also verifies that refresh sees a link retired during a read, and that an active link through a historical copy remains in the count.

- The revised Status Qt Quick suite passed all seven tests, with no `contentWidth` binding loops. Report `target/test-runs/run-mggq_5jg/report.json`.
- The revised database test passed against disposable Neo4j. Report `target/test-runs/run-ewbyal9l/report.json`.
- `make check` passed after the review fixes. Report `target/test-runs/run-ev8n4hc8/report.json`.
- All four native suites passed using Peekaboo’s classic capture engine. The Overall screenshot shows zero Next transitions on an empty library. Reports and screenshots are in `target/test-runs/run-_ge931a2/`.
- A separate native run with seeded links was blocked by the approval budget. Automated checks cover both views with nonzero counts. The seeded Per-account visual check remains open.
