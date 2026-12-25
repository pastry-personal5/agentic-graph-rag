# P2-M7 — Shared Concepts Research

Status: Done

This research looks for an existing general hierarchy, such as tree → plant, that the library could use without growing its Neo4j database much. Sources were checked and Open English WordNet was measured on 2026-12-25. The owner later chose an AI model and a short concept list instead of WordNet, so this is background for the [architecture](milestone-07-shared-concepts-architecture.md).

## Findings so far

- **Good prior art exists.** Castanet builds a small hierarchy for one collection by cutting it out of WordNet. That is close to what this milestone needs.
- **Leading candidate:** [Open English WordNet](#open-english-wordnet). It is small, works offline, allows reuse with attribution, and contains tree → plant.
- **Neo4j can stay almost the same size.** Keep the hierarchy in a separate read-only file of about 5 MB, and save at most the concepts the library uses. [Options](#keeping-neo4j-small)
- **The hard part is choosing the right meaning of a word.** WordNet lists the wood before the tree for “oak”. [Problems](#problems-to-solve)

## The problem

Analyze usually gives each finding its own value node, so most “tree” nodes lead to one photo. It [shares a node](../../crates/domain/src/evidence.rs) only when a nearby photo's text supports the same activity, thing or theme. No link says that a tree is a plant.

[Browse by theme](../archive/phase-2/milestone-20-theme-browser-architecture.md#theme-membership) already treats “tree” and “trees” as one label, on demand. It has no broader concepts.

## Prior art

| Work | What it does | What it suggests here |
| --- | --- | --- |
| [Castanet](https://aclanthology.org/N07-1031.pdf) (2007) | Looks up a collection's words in WordNet, keeps only their paths, then removes levels with too few children and the most abstract top levels. In its study, 85% of 34 information architects said they would use it. | The closest match. The authors also applied it to art history image descriptions. They list spelling variants, words with several meanings and missing words as open problems. |
| [Visual Concept Ontology](https://arxiv.org/pdf/1412.6082) (2014) | Condenses parts of WordNet into a smaller hierarchy for describing general images. | WordNet needs trimming before people see it. |
| [Flickr tag study](https://arxiv.org/pdf/1411.6909) (2014) | Reports that ImageNet's WordNet categories poorly cover personal photo subjects such as family, travel, festival and summer. | Expect gaps in activities and themes. |
| [digiKam tags](https://docs.digikam.org/en/left_sidebar/tags_view.html) | Lets the user build a tag tree, with one parent per tag. | A photo app precedent, but the tree is made by hand. |
| [neosemantics](https://neo4j.com/labs/neosemantics/5.14/inference/) | A Neo4j plugin that imports a hierarchy and finds items in a category and its subcategories at query time. | Shows that photos don't need a saved link to every broader concept. It adds a server plugin. A plain Cypher path query could do the same. |
| [Wikontic](https://arxiv.org/abs/2512.00590) (2025) | Uses Wikidata's types and relations to guide a language model that builds a graph from text. | Recent work also pairs extraction with an outside hierarchy. |
| [Chain-of-Layer](https://arxiv.org/abs/2402.07386) and [TaxoLLaMA](https://arxiv.org/abs/2403.09207) (2024) | Use language models to build or extend hierarchies. | A possible way to place words that WordNet lacks. |

Castanet was read in full. The other rows rest on search summaries and need a full read before the design relies on them.

## Candidate hierarchies

| Source | Size | Reuse terms | Fit |
| --- | --- | --- | --- |
| [Open English WordNet 2026](https://en-word.net/downloads) | 71,880 noun concepts, 9.4 MB download | [CC BY 4.0 plus the WordNet License](https://github.com/globalwordnet/english-wordnet/blob/main/LICENSE.md) | **Best first candidate.** Broad, but deep and sometimes technical. |
| [Open Images](https://storage.googleapis.com/openimages/web/factsfigures_v7.html) hierarchy | 600 object classes, 86 KB | Annotations are CC BY 4.0. Terms for the hierarchy file itself are unconfirmed. | Made for photos and easy to read, but too small alone. No activities or themes to speak of. |
| [Wikidata](https://www.wikidata.org/wiki/Wikidata:Licensing) | About [4.5 million classes](https://ceur-ws.org/Vol-4348/paper98.pdf) | CC0 | Many languages, but [known errors and inconsistencies](https://arxiv.org/html/2511.04926v2) in its hierarchy. Better for looking up single concepts than for import. |
| [YAGO 4.5](https://yago-knowledge.org/downloads/yago-4-5) | About [133,000 classes and 49 million individuals](https://ceur-ws.org/Vol-4348/paper98.pdf) | CC BY-SA | A cleaner version of Wikidata's hierarchy. Still larger than needed. |
| [ConceptNet](https://conceptnet.io) | About 34 million statements of all kinds, from a search summary. [Downloads](https://github.com/commonsense/conceptnet5/wiki/Downloads) | CC BY-SA 4.0 | Has everyday relations beyond “is a”. Large and less strict. |

### Open English WordNet

The first listed meaning of each word gives these paths, shortened here:

| Word | Path |
| --- | --- |
| tree | woody plant → vascular plant → **plant** → organism → … → entity |
| human | hominid → primate → placental → mammal → vertebrate → chordate → **animal** → organism → … |
| person | organism → living thing → … (never reaches animal) |
| heron | wading bird → aquatic bird → bird → vertebrate → chordate → animal → … |
| kayak | canoe → small boat → boat → vessel → craft → vehicle → … |

“Human → animal” therefore holds for “human” but not for “person” or “people”, which Analyze uses. Open Images also keeps Person apart from Animal. That may suit a photo library better, and is an owner choice.

### Korean

The library accepts findings in any language, so “나무” should reach the same concept as “tree”.

[Open Multilingual Wordnet data](https://github.com/omwn/omw-data) has no full Korean wordnet, but includes Korean words from Wiktionary (CC BY-SA) and CLDR. Together they hold 8,684 words for 6,506 concepts. In a spot check of 18 common words, 16 were present, including 나무, 개, 카약 and 해변. 참나무 (oak) and 등산 (hiking) were missing. These files use older WordNet 3.0 IDs, so they need mapping to the current edition.

KorLex is larger, but its [published listing](https://globalwordnet.github.io/resources/wordnets-in-the-world) offers online browsing only.

## Keeping Neo4j small

**Test.** The Open Images class names stood in for a photo library's labels. Of 601 names, 516 matched a WordNet word exactly.

| What is kept | Concepts |
| --- | --- |
| All WordNet nouns | 71,880 (with 74,252 broader links) |
| The 516 matched labels and everything above them | 1,093 (with 1,157 links) |
| The same, without levels that have a single child | 676 |

All noun concepts, links and words fit in a **4.8 MB** SQLite file, without definitions. Finding everything above a word took about 0.01 ms on average on this Mac.

| Option | Added to Neo4j | Trade-off |
| --- | --- | --- |
| **A. Separate file only** | Nothing | The app looks up broader concepts itself and passes the matching labels to Neo4j. “Animal” could expand to a long list of labels. |
| **B. Separate file, and save only used concepts** | About one node per distinct concept in use, plus the levels above | Graph queries stay simple. Saved concepts must follow changes to findings. |
| **C. Import everything** | About 72,000 nodes and 74,000 links | Simple to load, but nearly all of it would never touch a photo. |
| **D. Second Neo4j database** | — | Not available. [Community Edition allows one standard database](https://neo4j.com/docs/operations-manual/current/database-administration/). |

Ways to keep any option small:

- Link each **distinct label** to a concept once, not each photo.
- Save only the direct link upward. Work out “tree photo → plant” when asked.
- Leave definitions, examples and unused words in the file.
- Drop levels such as “whole”, “physical entity” and “entity”, which mean little to a person browsing photos.

**Suggested direction:** start with A, and move to B only if queries or owner edits need saved concepts. This matches the owner's choice to [read themes on demand](../product-behavior.md#owner-approved-constraints). SQLite is already a project dependency.

## Problems to solve

- **Several meanings.** The first meaning is often wrong for photos: “oak” is wood, “sunset” is an hour of the day and “crane” is a machine. Castanet picks the meaning that best fits the rest of the collection. A model could also choose once per label, using the photo's description.
- **Awkward levels.** “Placental” and “chordate” are correct but unhelpful. A short list of preferred names, perhaps from Open Images, could hide them.
- **Missing words.** Phrases such as “bicycle helmet” and “ceiling fan” have no exact match. Trying the last word, “helmet” or “fan”, may help.
- **Several parents.** 2,324 noun concepts have more than one, so this is a network, not a strict tree.
- **Very common concepts.** “Plant” could reach thousands of photos. Traverse shows at most 60 nodes.
- **What stays out.** Particular people, events and places must not be joined by name alone.

## Outcome

The [owner decisions](milestone-07-shared-concepts-overview.md#owner-decisions) replaced WordNet with an AI job and a short concept list, so the open questions about WordNet's meanings, terms and Korean words no longer apply. The [speed trial](milestone-07-shared-concepts-execution-plan.md#task-1-speed-trial) and the live checks in the [closeout](milestone-07-shared-concepts-execution-plan.md#task-10-closeout) cover the rest.
