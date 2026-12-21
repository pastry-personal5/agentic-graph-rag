# P2-M24 — Review

Status: Planned

Let the owner start an evidence-based review of analyzed photos and videos. Review automatically corrects graph triples, records every change and supports individual and whole-review undo.

[Architecture](milestone-24-review-architecture.md) · [Execution plan](milestone-24-review-execution-plan.md) · [Phase 2](phase-2.md#p2-m24--review)

Continued from [P1-M25](../archive/phase-1/phase-1.md#p1-m25--review).

## Owner decision

On 2026-12-20 the owner approved independent person identification and confirmation of identity findings by Review under evidence rules. Apply the existing requirements for corroborating identity evidence, preserve uncertainty when evidence is insufficient, and keep owner decisions authoritative. Automatic merges of people remain prohibited.

## Scope and prerequisites

- Build on M13 recoverable metered tasks, M14 and P2-M18 visual evidence, M15 Analyze, M20 claim slots and owner corrections, P2-M21 saved web evidence, and P2-M23 command routing.
- Select **Not reviewed**, **All analyzed items** or explicitly selected items from Browse and Search. Support account and capture-date filters for the first two choices.
- Use the assigned graph review backend with qualified visual inputs, saved evidence and bounded nearby context. Review makes no new web searches.
- Apply corrected, removed, added and merged triples and record uncertain or competing findings. Keep generated titles and descriptions intact.
- Show a review history, progress, call usage, Problems and a paged **Changes** list with evidence links. Allow undo with the existing owner correction precedence and preserve valid fixes across repeated analyses.
- Expose the Review task and exact committed-analysis eligibility to P2-M25 for automatic follow-up jobs.

## Completion checklist

- [ ] Filter and selection counts distinguish eligible items, items waiting for analysis and dates with unknown capture times. The job freezes its ordered work set on first run.
- [ ] Photo and video review uses adequate, verified visual inputs. Missing visual input leaves the item unchanged and not reviewed with a Problem.
- [ ] An evidence-backed review publishes all supported fix types, uncertainty, person identity findings under the owner's rules and owner-correction disagreements. Unsupported changes and people merges are rejected.
- [ ] Each successful item, including one requiring no fixes, records its reviewed analysis revision. Interrupted or stale attempts cannot publish changes twice.
- [ ] Reanalysis retains applicable fixes and exposes conflicts. Changed media or descriptions release superseded fixes while owner corrections and undo decisions retain precedence.
- [ ] Per-change and whole-review undo preserve newer edits, restore merge links appropriately, report skipped changes and persist across restart.
- [ ] Review uses the ordinary queue, call limits, Stop, Resume and Cancel with committed changes retained. History, Problems, Browse, Search and Traverse reflect the committed state.
- [ ] Migration, shared media merges, removal, evidence retention and retrieval invalidation are verified with disposable fixtures.
- [ ] Focused tests, exact backend qualification, aggregate checks and native UI evidence are recorded under the [validation rules](../contribution-guide.md#required-validation).
