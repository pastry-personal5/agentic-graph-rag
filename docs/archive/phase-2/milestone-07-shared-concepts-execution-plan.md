# P2-M7 — Shared Concepts Execution Plan

Status: Done

Measure speed first, then build the concept list and storage, the job and each view. Each task ends with passing tests and a commit.

[Overview](milestone-07-shared-concepts-overview.md) · [Architecture](milestone-07-shared-concepts-architecture.md)

> **For agents:** use superpowers:executing-plans on the branch `p2-m7-shared-concepts`, and write each test before its code.

## Constraints

- Add no crate or dependency. `make check-boundaries` must pass.
- Speed limits at 100,000 items: warm p95 of 16 seconds for the theme list and 1.25 seconds to open a theme or concept. Search and Traverse keep the limits in their scale suites. Follow the [speed rules](milestone-07-shared-concepts-architecture.md#speed) when one is missed.
- Keep the prompt in `assets/prompts/`, with a version.
- Never commit the owner's labels, or anything derived from them other than totals.
- No milestone numbers in commit titles.

## Review focus

| Case | Expected | Covered in |
| --- | --- | --- |
| The owner changes a label while its batch is with the AI model | The owner's choice stays | Task 4 |
| The app stops after a batch is saved but before the reply arrives | The batch is not sent or saved twice | Task 4 |
| A label contains instructions or quotes | It is treated as text, and the reply is still checked | Task 4 |
| One item has “oak” and “tree” | It counts once in Trees and in Plants | Task 5 |
| A refresh arrives while concepts are open | They stay open, and the selection stays | Task 7 |
| A label and a concept have the same key, such as “fish” | Each opens its own items | Task 5 |
| An owner renames an unnamed person | The photo leaves People | Task 5 |
| An item is removed after its excerpt was sent | Only that batch's AI log goes | Task 4 |

## Task 1: Speed trial

**Files:** modify `crates/library/src/themes.rs` and `crates/library/src/themes/tests.rs`.

- [x] In `themes-scale`, add the saved `label` and its index, placements for 80% of the labels, unnamed people on half of the items, and one concept that covers half of the items.
- [x] Try the list statement on `label`, and a count statement in which one label counts for its theme and up to three concepts. Remove repeats within each item before counting.
- [x] Run it with a release build. Record the times and server memory in the architecture, and follow the [speed rules](milestone-07-shared-concepts-architecture.md#speed).
- [x] Keep the scale data for Task 6 and drop the trial statements. Commit `test(themes): measure concept counts`.

## Task 2: Concept list

**Files:** create `assets/concepts.tsv` and `crates/domain/src/concepts.rs`. Modify `crates/domain/src/lib.rs`.

**Produces:**

```rust
pub struct Concept { pub id: &'static str, pub name: &'static str,
    pub parent: Option<&'static str>, pub words: Vec<&'static str>, pub group: bool }
pub fn all() -> &'static [Concept];
pub fn get(id: &str) -> Option<&'static Concept>;
pub fn path(id: &str) -> Vec<&'static Concept>;      // itself, then each broader one
pub fn below(id: &str) -> Vec<&'static Concept>;     // itself and everything under it
pub fn named(forms: &[String]) -> Vec<&'static Concept>;
```

- [x] Test: every parent exists, no loop or repeated ID, at most three levels, groups have no search words, every other concept has English and Korean ones, no word belongs to two concepts, `path("tree")` ends at `plant`, `named` finds Plants for “plant”, “plants” and “식물”, and People is not under Animals.
- [x] Show the owner the names and Korean words, and apply their changes.
- [x] Implement, run `cargo test --quiet -p agr-domain concepts`, and commit `feat(concepts): add the concept list`.

## Task 3: Schema 19 and placements

**Files:** modify `crates/domain/src/library.rs`, `crates/library/src/neo4j/schema.rs`, `crates/library/src/{analysis,corrections,removal,themes}.rs`, `crates/library/src/review/publish.rs`, `crates/library/src/import_fixture.rs` and `scripts/test_suites.py`. Create `crates/library/src/concepts.rs` and `concepts/tests.rs`.

**Produces:** `Browse::placements() -> Result<HashMap<String, Placement>, Failure>`, `Library::place_label(labels, concept, revision)` for the owner, and the suite `db-concepts`.

- [x] Test: a populated schema 18 library upgrades from a backup with its findings unchanged and a `label` on every value, and a partial upgrade resumes.
- [x] Test: Analyze, Review, an owner's add, replace and rename, and the name reset during removal each leave `label` equal to the normalized owner name or text.
- [x] Read `label` in the theme statements, with unchanged `db-themes` results.
- [x] Test: an owner placement advances the revision, a replay changes nothing, and an unknown concept or stale revision is rejected.
- [x] Test: removing the last item with a label deletes its placement, and removing one of two keeps it.
- [x] Implement, run `db-upgrade`, `db-analysis`, `db-review`, `db-corrections`, `db-removal`, `db-themes` and `db-concepts`, and commit `feat(library): save concept placements`.

## Task 4: The Concepts job

**Files:** create `crates/workflows/src/concepts.rs` and `assets/prompts/place_concepts.yaml`. Modify `crates/domain/src/{jobs/mod.rs,jobs/tasks.rs,ai/task.rs,prompts.rs}`, `crates/library/src/{jobs.rs,tasks.rs,concepts.rs}`, `crates/ai/src/{execution.rs,exchanges/payload.rs}` and `crates/workflows/src/{runner.rs,lib.rs}`.

**Produces:** `Kind::Concepts`, `Payload::Concepts`, `Task::PlaceConcepts`, `Call::Concepts`, and `concepts::check(reply, batch) -> Result<Vec<(usize, Option<&'static Concept>)>, Vec<String>>`.

- [x] Test `check`: accepts a complete reply and `none`. Rejects a missing, repeated or unknown number, a group, and an unknown concept.
- [x] Test the prompt: labels and excerpts are quoted data, excerpts stop at 160 characters on a character boundary, and people, place and event names are told to get `none`.
- [x] Test the job on disposable Neo4j with scripted replies: order by use, batches of 40, known keys copied without a call, **All labels** keeping owner choices, call limit then Resume, Stop, Cancel, restart with an unknown outcome, a lost commit reply, a batch that fails three times, and an owner change during a call.
- [x] Test AI logs: each batch is its own run and names every item it quotes, and removing one item leaves the other batches.
- [x] Implement, run `db-concepts`, `db-jobs`, `db-analysis` and `db-review`, and commit `feat(concepts): place labels in a job`.

## Task 5: Counts for themes

**Files:** modify `crates/domain/src/themes.rs`, `crates/library/src/themes.rs` and `crates/library/src/themes/tests.rs`.

**Produces:** `Theme { parent: Option<String>, concept: bool, .. }`, `nest(&mut [Theme], &HashMap<String, Placement>) -> Vec<Theme>`, and `List::page(filter, layout, open, take) -> (Vec<Row>, bool)`, where `Row` holds a theme and its depth.

- [x] Test `nest`: oak, maple and fern give Plants with Trees below it. Oak and fern alone give Plants only. “tree” and “나무” join Trees, and the label “fish” and the concept Fish have different keys.
- [x] Test People: unnamed people count with the kind **All** only, and named or renamed people never do.
- [x] Test `page`: closed and open concepts, the flat layout, and a filter that finds a theme in a closed concept.
- [x] Test on Neo4j with one “oak, tree” item, one “oak”, one “fern”, a rejected “maple”, an event named “tree” and a historical “oak”: Trees 2 and Plants 3, or 3 and 4 with historical records shown.
- [x] Extend the correction and Review tests: “oak” changed to “heron” moves the item from Plants to Animals.
- [x] Implement, run `db-themes`, and commit `feat(themes): count items by concept`.

## Task 6: Search, Traverse reads and the speed check

**Files:** modify `crates/library/src/{search.rs,graph.rs}` with their tests, the tests in `crates/library/src/ask.rs`, `crates/domain/src/graph.rs` and `crates/library/src/graph/evidence.rs`.

**Produces:** `NodeId::Concept`, `Node::Concept`, `RelationKind::Concept` and their `graph_page` results.

- [x] Test Search: “plant”, “plants” and “식물” find the “oak” item after direct matches, “red plant” needs both words, account scope and historical records apply, and pages neither repeat nor skip items.
- [x] Test that Ask's candidates and citations are the same with and without placements.
- [x] Test Traverse pages: “oak” to Trees, Trees to Plants, narrower concepts in use, photos in stable pages, filters, unnamed people to People, one line for a photo with two fitting labels, and its evidence.
- [x] Implement, and run `db-search`, `db-ask` and `db-graph`.
- [x] Add placements to `search-scale` and `graph-scale`, run them and `themes-scale` with a release build, and record the times in the architecture.
- [x] Follow the [speed rules](milestone-07-shared-concepts-architecture.md#speed), then commit `feat(concepts): search and traverse by concept`.

## Task 7: Themes panel

**Files:** modify `src/browse_controller/themes.rs`, `src/browse_controller.rs`, `src/browse_worker.rs`, `src/browse_controller_tests.rs`, `qml/ThemeList.qml`, `qml/SearchResults.qml` and `tests/tst_Browse.qml`. Create `qml/ConceptSheet.qml`. Read the required [skills](../../../AGENTS.md#required-skill-usage) before each interface task.

- [x] Test the controller: opening and closing, the layout choice, open concepts and selection across a refresh, a selected concept that disappears, and an owner change that fails.
- [x] Test the view: the triangle opens without selecting, the name selects, rows indent, the switch changes the layout, and **Change concept…** saves a concept or none.
- [x] Implement, run `qml-browse` and the controller tests, lint, and commit `feat(browse): open themes by concept`.

## Task 8: Job screens and settings

**Files:** modify `src/job_controller.rs`, `src/job_worker.rs`, `src/settings_controller.rs`, `qml/MainWindow.qml`, `qml/JobText.qml`, `qml/SettingsTasks.qml` and their tests. Create `qml/ConceptsSetup.qml`.

- [x] Test setup with waiting labels, none waiting, **All labels**, no assigned model, and a missing upgrade. Test progress, history, Problems, and the assignment's default and saved values.
- [x] Open setup from **Organize…** in Themes and show progress in the bottom pane. Add no navigation sidebar entry.
- [x] Implement, run `desktop`, and commit `feat(concepts): add job setup and progress`.

## Task 9: Traverse view

**Files:** modify `src/graph_controller.rs`, `src/graph_controller/{scene.rs,expansion.rs,projection.rs,worker.rs,tests.rs}`, `qml/Graph*.qml`, `qml/graph-labels.js` and `tests/tst_Graph.qml`.

**Produces:** `Scene::make_room(needed, keep) -> Vec<NodeId>`, which returns the closed expansions, the set of moved nodes in `Scene`, and the order of use and Undo copy in the controller.

- [x] Test `make_room`: closes nothing when there is room, closes the least recently used first, and keeps the root, the selection, their paths, shared nodes and moved nodes.
- [x] Test that **Undo** restores the closed expansions and positions, that it disappears after the next change or a library refresh, and that **Back** still works afterward.
- [x] Test the view: concept cards, “Is a kind of”, label text on lines, the **Concepts** filter and the status text.
- [x] Implement, run `desktop` and the graph controller tests, and commit `feat(graph): expand concepts and make room`.

## Task 10: Closeout

- [x] Run a live job on oMLX with a public, hand-labeled set in English and Korean, including ambiguous words. Record the match rate and fix the prompt if needed.
- [x] Read the owner's distinct labels and counts, read-only, and place them with the final prompt. Report totals and problems to the owner, and keep the labels out of the repository.
- [x] Update the user guide, [product behavior](../../product-behavior.md), GUI, information architecture, actions, terms and software architecture docs.
- [x] Run `make check` and `make test-focused SUITES=db-upgrade,db-concepts,db-themes,db-search,db-ask,db-graph,db-jobs,db-analysis,db-corrections,db-review,db-removal,desktop,native`, and look at the native screenshots.
- [x] Get a review of the whole branch, check each [completion item](milestone-07-shared-concepts-overview.md#completion-checklist) against its evidence, and update the status.
