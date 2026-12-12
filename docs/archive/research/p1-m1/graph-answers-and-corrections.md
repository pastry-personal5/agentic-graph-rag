# Graph answers, corrections and exploration

Status: Archived

P1-M1 follow-up, 2026-12-12. The owner wants agents to publish automatically and preserve corrections. The same precedence rule needs to govern the graph, photo search, answers and citations.

## R11. How can an agent publish while preserving corrections?

The [interview decision](../../../product-behavior.md#ai-processing) supersedes the approval-first example in the [original graph study](agentic-photo-graph.md). A completed, supported AI assertion can become searchable immediately. Conflicting AI evidence remains available separately.

### A correction applies to a specific claim

Suppose an agent labels the foreground boat in photo P17 a kayak. The owner corrects it to a canoe. A second boat in the background might still be a kayak. Giving the owner priority over every object label for P17 would suppress that legitimate match.

| Evidence | Suggested treatment |
|---|---|
| Source field or owner-supplied fact | Keep the original observation and its origin. An explicit owner correction controls the corresponding displayed and searchable value. |
| AI finding with supporting evidence | Publish automatically with source references and the photo revision. A replay of the same finding should not create a second result. |
| Later AI disagreement | Preserve the competing evidence under the affected claim. Show it separately, without reverting the owner correction. |
| Reused web evidence | Link the public fact to its subject. Require a separate, photo-specific link from that subject to each image. |
| Derived text, themes and answers | Re-evaluate outputs that depended on the corrected claim. A stale caption or vector hit may suggest a candidate but cannot override current evidence. |

For a single-valued field the claim can be tied to a photo and field. For multiple objects or themes, retain the identity of the specific assertion being edited. [W3C PROV-O](https://www.w3.org/TR/prov-o/) provides vocabulary for sources, derivation, revisions and invalidation. Which store represents those relationships remains open.

### Synthetic correction check

An in-memory exercise permuted four events for one foreground boat. The owner supplied “canoe”, two distinct model runs supplied “kayak”, and a retry repeated the first run's evidence ID. The exercise kept the owner value separate, keyed model evidence by run and grouped identical conflicting values.

All **24 event orders** ended with canoe as the effective label, two distinct AI evidence records and one conflicting label. This checks precedence and replay in a simple model. It does not prove persistence under a crash, correct object matching or concurrent database isolation.

## R12. Can the owner verify an answer?

[MemexQA](https://pubmed.ncbi.nlm.nih.gov/30624212/) studies questions about personal photo sequences with supporting photos. [ALCE](https://aclanthology.org/2023.emnlp-main.398/) evaluates whether citations support generated answers. Both motivate checking the returned photos independently of the wording of an answer.

### A query that exposes stale results

**Question.** Which photos show a kayak at Pine Pier on May 4? The following eight fictional records share a year. Dates are known local dates unless marked unknown.

| ID | Date | Place | AI label | Owner correction | Expected result |
|---|---|---|---|---|---|
| Q1 | May 4 | Pine Pier | Kayak | — | Include |
| Q2 | May 4 | Pine Pier | Kayak | Canoe | Exclude despite old caption |
| Q3 | May 4 | Unknown | Kayak | — | Unresolved place |
| Q4 | May 5 | Pine Pier | Kayak | — | Exclude by date |
| Q5 | May 4 | Bay | Kayak | — | Exclude by place |
| Q6 | Unknown | Pine Pier | Kayak | — | Unresolved local date |
| Q7 | May 4 | Pine Pier | Boat | Kayak | Include despite generic caption |
| Q8 | May 4 | Pine Pier | Canoe | — | Exclude by subject |

Filtering the eight rows by date, place and raw AI label returned Q1 and Q2. Applying owner corrections before filtering returned Q1 and Q7, exactly the expected pair. Both passes returned **two photos**. Checking the count alone would have hidden both errors. This is a deterministic fixture, not an evaluation of a language model.

**Example answer.** “Two photos match, Q1 and Q7. Q7 uses your correction. Q3 has no confirmed place and Q6 has no confirmed local date.”

The answer should open each supporting photo and show the evidence for the object, date and place. A web page about Pine Pier can support a description of the pier. It cannot substitute for a missing location on Q3. If a correction arrives while an answer is being prepared, check the evidence revision before showing the result.

### Interactive exploration in Qt Quick

The complete graph is a poor default viewport. With 20 distinct new neighbors per node, expanding two levels can expose 421 nodes including the starting photo. Expanding three can expose 8,421. Real graphs overlap, and broad themes can have far more than 20 neighbors.

| Interaction | Candidate behavior for P1-M2 | Why |
|---|---|---|
| Browse photos | Use a window of thumbnail rows keyed by stable photo IDs. Reset transient state when reusing a tile. | [Qt GridView](https://doc.qt.io/qt-6/qml-qtquick-gridview.html) can pool delegates. [Repeater](https://doc.qt.io/qt-6/qml-qtquick-repeater.html) constructs all its delegates up front. |
| Open a match | Load a bounded image size and reuse the existing thumbnail when sufficient. | [Image.sourceSize](https://doc.qt.io/qt-6/qml-qtquick-image.html) limits decoded pixels. 200 decoded 256 × 256 RGBA thumbnails require about 50 MiB, versus 24.4 GiB for 100,000, before overhead. |
| Explore a node | Start with the selected photo and one neighborhood. Expand by relationship and page high-degree nodes. Preserve the selected ID across filters. | Next, visually similar, same theme and same event answer different questions. A hidden edge should remain discoverable through a count or expansion control. |
| Correct a result while work continues | Compute graph queries and layout off the GUI thread. Apply bounded result batches on the model's thread, correlated with selection and graph revision. | [Qt item models](https://doc.qt.io/qt-6/qabstractitemmodel.html) have thread affinity. The [Qt Quick scene graph](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph.html) has a separate rendering lifecycle. |

**Useful later checks.** Scroll while thumbnail loads finish out of order. Change focus during a neighborhood query. Correct Q2 while an answer is streaming. Confirm the visible selection, graph, answer and cited photo IDs agree. The arithmetic above does not measure frame rate or establish a rendering limit.
