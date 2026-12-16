# P1-M14 — Photo Titles and Descriptions

Status: Planned

Generate titles and descriptions for photos during Import and Update library. Make the saved descriptions available to Browse and eligible for Analyze.

## Owner decision

On 2026-12-16 the owner qualified the installed local Qwen digest for JPEG input in alt-ai P4-M1, which resolves the compatibility decision. The connector keeps its exact digest check. [Owner-approved constraints](../product-behavior.md#owner-approved-constraints) · [Compatibility evidence](../archive/research/p1-m1/local-ai-and-qt.md#local-compatibility-result)

## Scope and prerequisites

- Follow the existing [Describe behavior](../product-behavior.md#ai-processing) and [versioned text contract](../software-architecture.md#generated-media-text). Use [P1-M12 backend settings](milestone-12-settings-and-ai-backends-overview.md), [P1-M13 task recovery](milestone-13-recoverable-ai-tasks-and-call-limits-overview.md), and the [architecture handoff](milestone-14-photo-titles-and-descriptions-architecture.md).
- Deliver photo titles and descriptions. Opening-frame descriptions, photo search, visual indexing, and automatic Analyze follow-up have their own [milestones](phase-1.md#milestones).

## Completion checklist

- [ ] Record the owner decision and qualify the selected JPEG path with synthetic inputs on the target Mac. Verify that unavailable or unqualified capabilities are visible and that the app uses the assigned profile for each of the two tasks.
- [ ] Verify Import and Update library produce versioned titles and descriptions from verified photo inputs. Show the title in Browse rows, and the title, description and source caption distinctly in item details. Two items with the same title both keep it unchanged and stay separate items. Show no filename. Use the capture time while generated text is absent.
- [ ] Resume after Stop and restart, reconcile an uncertain publication, and verify Cancel preserves the descriptions already committed. Verify a failed photo is reported, other eligible work can finish, and a later import or update that includes the failed photo can retry it.
- [ ] Verify a saved description makes the item eligible for Analyze and that triple publication starts only when Analyze runs. Remove the item and verify current and superseded text, evidence and any reusable result content are purged.
- [ ] Verify the storage changes on a disposable library and exercise Browse and job progress on the target Mac. Run the applicable [required validation](../contribution-guide.md#required-validation).
