# P2-M24 — Review

Status: Active

Let the owner start an evidence-based review of analyzed photos and videos. Review corrects graph triples automatically, records every change and supports undo for one change or a whole review.

[Architecture](milestone-24-review-architecture.md) · [Execution plan](milestone-24-review-execution-plan.md) · [Phase 2](phase-2.md#p2-m24--review)

Continued from [P1-M25](../archive/phase-1/phase-1.md#p1-m25--review).

## Owner decisions

- **Person identity.** On 2026-12-20 the owner approved independent person identification and confirmation of identity findings by Review under evidence rules. Apply the existing requirements for corroborating identity evidence, preserve uncertainty when evidence is insufficient, and keep owner decisions authoritative. Automatic merges of people remain prohibited.
- **Image source.** On 2026-12-23 the owner chose saved previews. Photos use the retained 512-pixel thumbnail. Describe also saves a 512-pixel preview of each sampled video frame, at most eight per video. Review marks findings uncertain when they depend on detail that a preview cannot show. Videos described earlier gain previews when their export is imported again. Reopening the export and saving larger previews were not chosen.
- **Kinds of change.** On 2026-12-23 the owner approved listing **Marked uncertain** and **Identity confirmed** in Changes, with undo, beside Corrected, Removed, Added and Merged.
- **Error limit.** On 2026-12-24 the owner accepted the [stage 1 measurement](milestone-24-review-execution-plan.md#stage-1-evidence) and set the limit at zero wrong removals or corrections on that labeled set. Measure again when the prompt or the assigned model changes. The prompt has changed five times since, up to version 8, and the set, now 66 scenes, had none in three runs. This holds at High effort only. [Evidence](milestone-24-review-execution-plan.md#stage-11-evidence)
- **Delivery order.** On 2026-12-24 the owner chose to build P2-M24 before P2-M20, P2-M21 and P2-M23. The Themes, web evidence and shortcut registry checks passed when P2-M20, P2-M21 and P2-M23 were built.
- **Closing.** On 2026-12-25 the owner decided that this milestone stays open until they have used Review on their own library. Accuracy on real photographs is checked with the owner's own photos, person identity is measured now with a real model, and the real mouse may be used for the one native check that needs scrolling. [Remaining work](milestone-24-review-execution-plan.md#remaining-work)
- **Review limits and removal.** On 2026-12-24 the owner decided that a merge stays when a nearby photo it quoted is removed, without its quotes and reason. An item gets up to three more checks when its findings or evidence change under the same analysis, beside the one for a newer analysis. Reviews on Ollama get 4,096 reply tokens, or 8,192 with thinking, and a 16,384-token context.

## Scope

- Review **Not reviewed**, **All analyzed items** or items selected in Browse and Search. The first two accept an account and capture dates.
- Use the assigned review model with one image per request, saved evidence and up to three nearby descriptions. Make no web searches.
- Correct, remove, add and merge triples, mark uncertain ones and confirm supported identities. Leave titles and descriptions unchanged.
- Show history, progress, call usage, Problems and a paged **Changes** list with evidence and undo.
- Keep fixes through repeated analyses of unchanged items, and let owner corrections win.
- Provide the exact-item scope that P2-M25 needs.

**Out of scope:** new web research, merges of people or themes, aliases that apply a merge to photos analyzed later, and review of historical records.

**Prerequisites:** all delivered. P1-M13 metered tasks, P1-M15 Analyze, P1-M20 claim slots and owner corrections, P2-M18 video evidence, P2-M21 saved web evidence, P2-M22 visibility and P2-M23 action registry.

## Completion checklist

- [x] The exact model and image shape passed the measured image checks.
- [x] Setup counts separate eligible items, items waiting for analysis, items without imagery and unknown dates. The first run freezes the ordered work set, and a repeated start cannot change its scope.
- [x] Photos and videos are checked with verified imagery. A missing image leaves the item unchanged and not reviewed, with a Problem. A video publishes only after every saved frame has a valid reply.
- [x] Every verdict, the frame combination rule, identity rules and disagreements with the owner behave as specified. Unsupported changes and merges of people are rejected.
- [x] Each successful item records its reviewed analysis, including one with no fixes. Interrupted, replayed or stale work cannot publish twice.
- [x] Reanalysis of an unchanged item keeps corrections, removals, additions and merges when a finding cites the same or an overlapping passage. The same value from a separate passage is a new occurrence. Changed media, descriptions or cited neighbors release a fix.
- [x] Undo of one change and of a whole review preserves newer edits, restores merged links and event locations, reports what it skipped, and survives restart and reanalysis.
- [x] Review uses the ordinary queue, call limits, Stop, Resume and Cancel, and saved changes remain.
- [x] Status, Browse, Search, Themes, Traverse and Ask show review fixes and their evidence correctly, and a removed finding never looks current. Their suites passed on 2026-12-25 with the P2-M7 concept views included. `db-themes` covers corrected, removed, added, merged and uncertain findings, the undo of each, and concept counts after a fix.
- [x] Upgrade, canonical merge, removal and frame preview cleanup pass on disposable fixtures.
- [x] Starting a review, reviewing selected search results, opening a change from Traverse and Browse, and undoing a whole review work in the real app. [Evidence](milestone-24-review-execution-plan.md#stage-10-evidence)
- [x] A real model confirms no wrong person on the labeled identity scenes. [Evidence](milestone-24-review-execution-plan.md#stage-11-evidence)
- [ ] The owner has reviewed some of their own photos and videos and found no wrong removal or correction.
- [ ] Focused tests, aggregate checks and native UI evidence are recorded under the [validation rules](../contribution-guide.md#required-validation).
