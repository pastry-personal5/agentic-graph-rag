# P2-M7 — Shared Concepts

Status: Done

Connect photos and videos through shared concepts, such as one “Trees” that leads to every tree photo, and place each concept under broader ones, such as Trees → Plants. An AI job places each label once, and Browse by theme, Basic Search and Traverse use the result.

[Architecture](milestone-07-shared-concepts-architecture.md) · [Execution plan](milestone-07-shared-concepts-execution-plan.md) · [Research](milestone-07-shared-concepts-research.md) · [Phase 2](../../phase-2/phase-2.md#p2-m7--shared-concepts)

## Owner decisions

The owner decided these on 2026-12-25.

| Subject | Decision |
| --- | --- |
| Where concepts appear | Browse by theme, Basic Search and Traverse. Ask stays as it is for now. |
| Choosing a concept | An AI model places each distinct label, in a separate job that the owner starts, like Index. |
| Levels | A short, reviewed list of concepts. The AI model picks from it or answers “none”. |
| Languages | Labels in any language. No WordNet or other word data is included. |
| People | Generic labels such as “man” and “children” go under a separate People concept, never under Animals. It also collects the unnamed people that Analyze finds. Named people stay out. |
| Search words | English and Korean, so “plant” and “식물” both find a photo labeled only “oak”. |
| Wrong placements | The owner can change a label's concept, and later jobs keep that choice. |
| Placing labels again | Setup offers **Waiting labels** or **All labels**, for example after a switch to a better model. |
| Themes list | The owner can switch between a tree and a flat list. The tree is the default, and the app remembers the last choice. |
| Same name | A label that is just the concept's name, such as “tree” in Trees, joins the concept's row. |
| Traverse | Concepts appear when the owner expands a node. When new nodes don't fit in the 60-node limit, the app closes the least recently used expansions first and offers a one-step **Undo**. [Rules](milestone-07-shared-concepts-architecture.md#closing-expansions) |
| Labels in Traverse | An expanded concept shows its photos directly, with the label, such as “oak”, on the connecting line. A node for each label would use up the limit. |
| Speed | If the theme list can't meet 4 seconds with concepts, accept a longer wait. On 2026-12-26 the owner set the limit to 16 seconds. |
| Order | Build this next, before P2-M25. It takes schema 19. |
| Context for the AI model | Send one excerpt of at most 160 characters from a saved description with each label, so that the model can tell a crane at a harbor from a crane in a marsh. |
| Real labels | Development may read distinct theme, activity and thing labels with their item counts from the owner's library. No photos, descriptions, people or places, and nothing written to the repository. |

## Scope

- About 55 concepts and a few groups, up to three levels deep. [Concept list](milestone-07-shared-concepts-architecture.md#concept-list)
- A **Concepts** job with setup, call limit, progress, Stop, Resume, Cancel and history.
- An **Organize labels** task assignment in Settings.
- **Change concept…** for a theme.
- A saved, indexed label on each finding's value, which also speeds up the theme list.
- Schema 19, with an upgrade that needs a backup, like earlier ones.

**Out of scope:** Ask, editing the concept list in the app, automatic start after Analyze, joining events or places by name, and identifying people.

**Prerequisites:** P2-M20 Theme Browser and P2-M24 Review, both delivered.

## Completion checklist

- [x] A Concepts job places labels in batches, most used first. Stop, Resume, Cancel, the call limit and a restart lose no saved placement and repeat no settled call.
- [x] **All labels** places earlier AI choices again and keeps every owner choice.
- [x] A reply with an unknown concept or label is rejected, and a batch that keeps failing leaves its labels as they were.
- [x] With “oak”, “maple” and “fern” photos in the library, the oak photo appears under Trees and Plants in Browse by theme. A photo labeled “oak” and “tree” counts once. Every count equals the number of listed items.
- [x] A label that is just a concept's name has no row of its own.
- [x] People holds photos with unnamed people and generic labels such as “children”. No named person appears in it.
- [x] Rejected findings, events, places and hidden historical records add nothing to a concept. Corrections and Review fixes move items.
- [x] The tree and flat list show the same themes, and the choice survives a restart.
- [x] **Change concept…** moves or clears a label everywhere, and a later job keeps it.
- [x] A Basic Search for “plant” or “식물” finds a photo labeled only “oak”, ranked after direct matches. Ask gives the same results as before.
- [x] In Traverse, expanding “oak” shows Trees, and expanding Trees shows Plants and a page of photos. Expanding again at the 60-node limit closes unneeded expansions and never the root, the selection or the path between them. **Undo** brings them back.
- [x] Removing the last item with a label also removes its placement, and removing any item removes the AI logs that hold its excerpt.
- [x] A schema 18 library upgrades from a backup with its data unchanged and every value labeled.
- [x] At 100,000 items, the theme list meets the limit of 16 seconds. Opening a theme or concept takes 1.25 seconds, and Search and Traverse keep their existing limits.
- [x] A live run on oMLX places a labeled test set, with the match rate recorded.
- [x] `make check`, the suites in the [execution plan](milestone-07-shared-concepts-execution-plan.md#task-10-closeout) and the affected docs are complete.

## Evidence

Recorded on 2026-12-25 and 2026-12-26.

| Check | Result |
| --- | --- |
| Theme list at 100,000 items | p95 of 6.8 s, 8.4 s and 5.8 s over the whole list in three runs of the same reads. Counting in two parts on 2026-12-26 gave 6.3 s. All are within the limit of 16 s. |
| Opening a theme or concept at 100,000 items | p95 of 0.3, 0.5 and 0.3 s for a common theme, and 1.1, 2.2 and 1.0 s for the largest concept. The second run missed the limit of 1.25 s. On 2026-12-26 they took 0.3 s and 1.1 s. |
| First run of a job with 360,022 labels | 4.2 s to save the labels and 0.1 s to cancel |
| Search and Traverse at 100,000 items | Within their existing limits |
| Live job on oMLX (Qwen4-35B-A3B-oQ6e-mtp) | 112 of 115 public, hand-labeled words placed as expected. Five of the words appear with two meanings each |
| Owner's labels, read-only and with the final prompt | 906 distinct labels. 570 got a concept, which covers 72% of their uses, and 336 fit none. The excerpts were left out. |
| Validation on 2026-12-26 | `make check` passed with 701 tests, the 11 database suites in the [execution plan](milestone-07-shared-concepts-execution-plan.md#task-10-closeout) with 44, and the four native suites, whose screenshots were reviewed |
| **Change concept…** for a concept, in the live app | On a disposable library, “배” moved from Boats to Water and got its own row, and “보트” stayed in Boats |

The owner approved closing the milestone on 2026-12-26.
