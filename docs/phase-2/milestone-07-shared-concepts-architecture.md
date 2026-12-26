# P2-M7 — Shared Concepts Architecture

Status: Active

Keep a short concept tree in the app and save one placement per label in Neo4j. A new AI job writes placements, and Browse, Basic Search and Traverse read them.

[Overview](milestone-07-shared-concepts-overview.md) · [Execution plan](milestone-07-shared-concepts-execution-plan.md) · [Research](milestone-07-shared-concepts-research.md)

## Approach

```text
Analyze ──▶ findings: “oak”, “tree”, “나무”
                 │
Concepts job ────┤  40 labels per AI call, each label once
                 ▼
Neo4j        placement: oak → tree     (saved, by AI or the owner)
App          tree → plant              (concept list, fixed)
                 │
                 ├──▶ Browse by theme    Plants ▸ Trees ▸ oak
                 ├──▶ Basic Search       “plant” or “식물” finds the oak photo
                 └──▶ Traverse           oak ─▶ Trees ─▶ Plants
```

Only placements are saved. The tree itself stays in the app, so changing a parent needs no library upgrade, and Traverse builds its concept nodes from the tree.

## Current behavior this builds on

| Fact | Consequence |
| --- | --- |
| Analyze usually gives each finding its own value node. | Place labels, not nodes, and find photos by label. |
| `Browse::themes` reads every label before dropping those that one item has. | One oak photo and one maple photo can form Trees. |
| The theme list's warm p95 is 3,795 ms, and the limit is 4,000 ms. In a rough trial, a saved and indexed label cut the list to about 1.3 seconds. [Measurements](../archive/phase-2/milestone-20-theme-browser-architecture.md#measurements) | Save the label. Measure before building anything else. |
| Analyze saves unnamed people as `depicts` findings of type `people` with the value “people”. Themes read only the types `theme`, `activity` and `thing`. | People needs its own rule. Without one it would be almost empty. |
| Theme keys are folded words, so the label “fish” has the key `fish`. | A concept's key needs a prefix, such as `concept:fish`, or the two collide. |
| `count_items` maps each label to one theme. | A label now counts for its theme, its concept and every broader concept. |
| AI tasks are keyed by job, item and category, and expect a media item. The task store treats any job with `analysis` progress that isn't a Review as Analyze. | A batch uses its own item ID, such as `labels:12`. `lease`, `reserve` and settlement need a branch for this job. |
| Removing an item deletes every AI log run that names it. | Name every item whose excerpt was sent, and give each batch its own run, or one removal would delete the logs of the whole job. |
| Ask builds its own statement and shares no query with Basic Search. | Ask needs no change, only a test. |
| `Scene::insert` refuses nodes beyond 60. Traverse has no Undo, no record of which nodes the owner moved, and no order of use. | All three are new. |
| A newer library revision resets the Traverse graph and its history. | Each published batch does this, as Analyze already does for each item. |

## Concept list

`assets/concepts.tsv` holds the ID, name, parent, and the English and Korean search words of each concept, embedded with `include_str!`. A test rejects unknown parents, loops, repeated IDs, and a search word that two concepts share. The owner reviews the names and the Korean words before the job is built.

| Top level | Below it |
| --- | --- |
| People | — |
| Plants | Trees, Flowers |
| Animals | Birds, Fish, Insects, Reptiles, Mammals (Dogs, Cats) |
| Food and drink | Fruit, Vegetables, Drinks, Desserts, Meals |
| Vehicles | Cars, Boats, Aircraft, Bicycles, Trains |
| Buildings and roads (group) | Buildings (Houses), Rooms, Bridges, Roads |
| Nature (group) | Water, Mountains, Beaches, Weather, Sky events |
| Clothing and accessories | Footwear, Hats, Jewelry |
| Household (group) | Furniture, Tableware, Containers, Home appliances, Electronics, Tools, Toys, Books |
| Activities (group) | Sports (Sports equipment), Games, Music (Musical instruments), Dance, Travel, Celebrations, Ceremonies |
| Art | — |

The AI model can't choose a group. It uses the most specific concept that fits, or “none”. A placement whose concept is no longer on the list counts as unplaced.

**Unnamed people.** A `people` finding whose label is “people” belongs to People without a placement or an AI call. A named person, or one the owner renamed, has another label and stays out.

## Saved data

Schema 19 adds:

| Where | Properties |
| --- | --- |
| `AGRClaimValue` | `label`: the owner's name or the text, in lowercase and normalized, as `Browse::themes` computes it today. Indexed. |
| `AGRConceptLabel` | `label` (unique), `concept` or none, `origin` (`ai` or `owner`), `attempt`, `prompt_version` |
| `AGRConceptWork` | `job_id`, `batch`, `labels`. The labels frozen for one batch, unique by job and batch. A label's number is its place in the list, and a settled label is left empty. |

- **Writing `label`.** Set it in the same statement as the text or owner name: Analyze publication, Review publication, an owner's add or replace, an owner's rename, and the name reset during removal. The upgrade fills in existing values in batches and can resume.
- **Readers.** Themes read `label` instead of computing it. Search and Traverse find the photos of a concept through its index.
- **Freshness.** Publishing placements or an owner change advances the visible library revision, which refreshes open views.
- **New spellings.** “Oaks” follows “oak” in Browse at once, since themes share a key. Search and Traverse include it after the next job.
- **Privacy.** A label comes from saved text. Removing an item also deletes the placement and work rows of labels that no other item has.

## The Concepts job

| Step | Behavior |
| --- | --- |
| Setup | Choose **Waiting labels** or **All labels**. Show how many there are, the batches they need, the assigned model and the call limit. **Start** is off when there is nothing to place. |
| Freeze | On its first run, the job saves its labels, most used first, in batches of 40. **All labels** leaves out those the owner has placed. |
| Known words | For waiting labels, copy the placement of a label with the same theme key, without a call. An owner's choice wins over an AI one and stays the owner's. |
| Call | One text request for each batch: the concept list, then for each label a number, its text, its kind and one excerpt of at most 160 characters. |
| Check | The reply must name each label number once, with a listed concept or `none`. Otherwise the call is retried, up to three attempts in all. |
| Publish | Save the batch in one transaction with the attempt's receipt. Skip labels that the owner has placed meanwhile. |
| Failure | Leave the batch's labels as they were and record one Problem. The job goes on. |

- **Excerpt.** Read it when the batch is sent, around the quote that a current finding with this label cites. Use the lowest item ID, so that a retry sends the same text. Never read historical records. Drop a label that no item has anymore.
- **All labels.** An old placement stays until its new one is published, so stopping halfway loses nothing.
- Add `Kind::Concepts`, `Payload::Concepts { all, estimated_labels, estimated_calls }` and `Task::PlaceConcepts` (`place_concepts`), shown as **Organize labels** in Settings. It sends text and needs no file or command access. Reuse `AnalysisProgress` for its counts.
- The prompt is `assets/prompts/place_concepts.yaml`. It treats labels and excerpts as data, sends generic people to People, and answers `none` for names of people, places and events.
- Metering, throttling, stopping and unknown outcomes follow the existing [task rules](../product-behavior.md#ai-processing). **Parallel requests** stays at one for this job.
- With 40 labels per call, 10,000 labels take 250 calls.

## Browse by theme

A concept is a `Theme` whose `labels` hold the labels of everything below it, so `theme_items` opens it without a new query.

1. **Read.** With the kind **All**, also accept unnamed people findings.
2. **Nest.** Before `rank`, add each placed theme's labels to its concept and every concept above it.
3. **Join.** A theme placed in a concept and named by one of its search words joins the concept's row, so Trees has no separate “tree” or “나무”. The flat list does the same.
4. **Trim.** Drop a concept with fewer than two themes in it, and attach its theme to the next concept up. Joined themes count here. People always stays.
5. **Count.** Count concepts together with themes that have several spellings. Remove repeats within each item, so that memory doesn't grow with items times concepts.
6. **Rank.** Keep entries with at least two items. A concept always has at least as many items as anything below it.

```text
Themes                [tree] [flat]
[All accounts            ▾]
[All                     ▾]
[Filter themes            ]
▾ Plants               2,340
   ▸ Trees             1,105
     fern                 38
▸ Animals              1,870
  garden                 410
```

- **Tree.** This is the default, and the app remembers the last choice. Concepts start closed, and open ones stay open across a refresh. A triangle opens a concept, and its name selects it. Right and Left Arrow open and close the current row.
- **Flat.** Themes and concepts share one list, sorted by item count.
- A filter searches every level and shows a flat result in both.
- **Change concept…** opens a small sheet with the concept tree and **No concept**. It changes every spelling of the theme. For a concept, it moves one of the labels that joined its row, such as “배” in Boats, and the sheet has a menu when there are several. It isn't offered for a concept without such labels.
- When labels wait, show how many, with **Organize…** to open the job's setup.
- Hide **Search for this theme** for a concept.

## Basic Search

Each concept has search words, such as “plant” and “식물”. A query word that matches one, in any form, also accepts items that have a finding with a label below that concept. “People” and “사람” also accept unnamed people findings.

- Every other query word must still match, so “red plant” needs both.
- Items found only through a concept rank last, where matches in findings already rank.
- A search word is a single word, because Search matches word by word.
- Pass each term's labels as a parameter next to its pattern, and compare them with `label` where the statement already reads findings.

## Traverse

Add `NodeId::Concept`, `Node::Concept`, `RelationKind::Concept` and `RelationId::Concept`.

| Expanding | Shows |
| --- | --- |
| A theme, activity, thing or unnamed people | Its concept, joined by “Is a kind of” |
| A concept | The broader concept, the narrower ones in use, and a page of photos and videos |

- A photo has one line to a concept. It carries the label, such as “oak”, and its evidence is that finding. If several labels fit, use the first in label order.
- The line needs its own ID. The finding's ID already belongs to the line from the photo to “oak”.
- A photo's own expansion looks as it does today. **Filters** gets a **Concepts** choice.

### Closing expansions

When an expansion doesn't fit in 60 nodes or 120 relationships, close earlier expansions before adding it.

- Close the least recently used expansion first, and stop once the new nodes fit. Expanding a node, loading more of it and selecting it count as use.
- Never close the root's expansion, the node being expanded, the selection, or an expansion on the path from the root to either.
- Keep a node that another open expansion still holds, and any node the owner has moved. **Rearrange** clears that record.
- Say what happened in the status row: “Closed 2 earlier expansions to make room.”
- **Undo** restores the graph and positions from before the expansion. Keep one copy of `Focus` for it, and drop the copy at the next change to the graph. **Back** is unchanged.
- If there is still too little room, show as many as fit, as today.

## Speed

Measure first, in a trial that adds the saved label, placements for most labels, unnamed people on half of the items, and one concept that covers half of the items to `themes-scale`. Later, add the same to `search-scale` and `graph-scale`.

| Result | What to do |
| --- | --- |
| The theme list takes at most 4 seconds | Keep the limit. |
| It takes longer | The owner accepts a longer wait. Record the measured time as the new limit, tell the owner, and go on. |
| It comes near the time at which a theme read is stopped, 10 seconds then | Stop and ask the owner. |
| Opening a theme or concept, Search or Traverse misses its limit | Stop and ask the owner. |

### Trial measurements

Measured on 2026-12-25 on the disposable server (512 MB heap) with 100,000 items, 1,050,000 findings, 360,023 distinct spellings and 288,018 placements. These are warm times of single statements, without the work in the app.

| Statement | Time | Server memory |
| --- | --- | --- |
| List, reading `label` | 2.3 s | 111 MB |
| All placements | 0.4 s | under 1 MB |
| Count themes with several spellings and concepts, with each label's keys as a parameter | 2.6 s | 0.5 MB |
| The same count, joining each label's placement in the database | 3.2 s | not measured |
| Items of one label with 50,000 items | 0.2 s | not measured |
| Items of a group that holds 123,000 labels | 1.3 s | not measured |

- The statements of the theme list take about 5.3 seconds together. That is over 4 seconds and well under 10, so the longer wait applies. Set the limit from the finished list in `themes-scale`.
- Computing the label in the list statement took 2.2 seconds, so the saved label doesn't speed up the list. It makes opening a theme fast, and Search and Traverse need it.
- Counting each item in its own subquery removes repeats without holding them. Grouping the list in the order of the `label` index ran out of the 358 MB that a transaction may use.
- The group is an extreme case, with two in five of all labels. Check the finished statement against 1.25 seconds.

### Finished reads

Measured on 2026-12-25 with release builds of `themes-scale`, `search-scale` and `graph-scale`, with 100,000 items and 288,018 placements. The whole read is timed, including the work in the app.

| Read | Warm p95 | Limit |
| --- | --- | --- |
| Theme list, all accounts and kinds | 6.8 s | **16 s**, set by the owner on 2026-12-26 |
| Theme list, one account | 2.5 s | 16 s |
| Theme list, one kind | 4.0 s | 16 s |
| Open a theme on half of the items | 0.31 s | 1.25 s |
| Open the largest concept, with 50,087 labels and 60,540 items | 1.09 s (1.44 s the first time) | 1.25 s |
| Search for a concept word, slowest of 4 runs | 1.2 s, or 1.4 s for two words | Limit of `search-scale` |
| Traverse a concept, slowest warm run | 0.35 s | Limit of `graph-scale` |

- Two later runs of the same reads differed: the whole list had a p95 of 8.4 s and 5.8 s, and the largest concept 2.2 s and 1.0 s. A busy computer probably explains the slow run, but nothing recorded its load.
- A job saves its labels when it first runs. With 360,022 labels that took 4.2 s, and canceling took 0.1 s. One row per label ran out of the 358 MB that a transaction may use at 185,000 labels, so each row holds a batch.
- On 2026-12-26 the count was split into two statements that run at the same time, each over half of the items. The whole list then had a p95 of 6.3 s, one account 2.8 s, one kind 3.5 s, and the largest concept 1.1 s. In one comparison the list took 5.9 to 6.4 s with one part, 5.3 s with two and 5.2 s with four. Eight parts failed on the 512 MB server, and so did splitting the list statement, so two leaves room.
- Counting items by concept takes about half of the list's time. The placements and the header counts are read while the list statement runs.
- The list is stopped after 20 seconds, which leaves 4 seconds over the limit. Opening a theme still stops after 10. A list that misses it shows **Themes could not be loaded** with a retry.
- Traverse finds a concept's photos from its labels, or by going through photos in order when the concept has more than 1,000 labels. Each way is slow in the other's case.

## Alternatives not taken

| Alternative | Why not |
| --- | --- |
| WordNet with fixed rules | The owner chose an AI model. In a prototype, fixed rules placed 382 of 601 public labels and got words such as “torch” wrong. |
| A concept node linked to every finding | Up to a million links to keep current after each analysis, correction and review. |
| One call per label | About 40 times the calls for the same answer. |
| Computing labels in each read, with indexes on the text and owner name | It leaves about 200 ms for concepts in the theme list. |
| Themes first, concepts when ready | The owner prefers a longer wait over rows that move. |
