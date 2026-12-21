# P1-M19 — Graph Presentation Research

Status: Done

Research conducted on 2026-12-19 for the Traverse destination. Compare prior graph exploration interfaces, reusable rendering and layout libraries, and the cost of a small native implementation for the owner's Mac. The recommendation and qualification procedure inform the [M19 architecture](milestone-19-graph-exploration-architecture.md).

## Research questions and local requirements

- How can someone start from a recognizable photo, follow a relationship to an entity or another photo, understand its evidence, and return without losing context?
- Which existing components can provide node and edge drawing, selection, zoom, pan, and incremental layout? Which pieces still need app-specific implementation?
- What is the smallest implementation that can render mixed media and entity nodes, preserve parallel claims and account-specific Next observations, and accommodate additional relation kinds such as computed similarity when M18 follows?
- Can it run entirely locally in the current Rust/CXX-Qt/Qt Quick application on Apple silicon, using private thumbnails and the existing Relationships list and evidence pane?

The library can contain approximately 100,000 photos and many more relationships. The initial visible bound is 60 nodes and 120 relationships. Ordinary views should start well below that bound. Test high-degree nodes using paged expansion. The [P1-M1 graph exploration analysis](../research/p1-m1/graph-answers-and-corrections.md#interactive-exploration-in-qt-quick) already identified the expansion and decoded-thumbnail costs. Keep graph query size and rendering size independent.

## Prior art and interaction ideas

| Prior art | What to reuse in Traverse |
| --- | --- |
| [Neo4j Bloom scene interactions](https://neo4j.com/docs/bloom-user-guide/current/bloom-visual-tour/bloom-scene-interactions/) | On-demand expansion by relationship, direction and node type, result limits, inspect selected records. Use a visible expansion action for the selected node and keep its relation groups in the inspector. Bloom is a useful behavioral reference for exploring property graphs. |
| [Obsidian local graph](https://obsidian.md/help/plugins/graph) | A neighborhood centered on an active item, with filtering, zoom, pan, connection highlighting and variable label visibility. Start from one media item or entity, highlight incident edges on selection, and reveal labels and thumbnails at useful zoom levels. |
| [Van Ham and Perer, 2009](https://perer.org/papers/adamPerer-DOIGraphs-InfoVis2009.pdf) | Their context-subgraph exploration method motivates starting from a result and expanding selectively. The existing Search and Browse entry points supply the starting media. Type/direction pages supply the expansion; graph-wide interest ranking is optional future research. |
| [Real-Time Visual Navigation in Huge Image Sets Using Similarity Graphs, 2018](https://visual-computing.com/publications/real-time-visual-navigation-in-huge-image-sets-using-similarity-graphs) | A zoomable image map retrieving successive subsets while keeping previously displayed image locations recognizable. M19 can show actual thumbnails and keep the focus and previously placed nodes stable. A similarity-only visual map could later complement Search if the owner needs it. |
| [Ghoniem, Fekete and Castagliola, 2005](https://mohammad.ghoniem.info/research/ivs-usability-2005.pdf) | Their readability experiment found that matrix views generally became easier to use than node-link diagrams as tested graphs grew and became dense, while following paths favored node-link diagrams. Keep the Relationships list useful for exact lookup even when edges overlap. Qualify the scene limits using the photo graph’s own exploration tasks. |
| [Archambault and Purchase, 2013](https://doi.org/10.1016/j.ijhcs.2013.08.004) | Dynamic-layout orientation benefits depend on the task. Specifically test whether retaining positions helps the owner follow a media-to-entity path, expand one node, and locate the earlier focus again. |

Borrow these interaction patterns with the project's existing dark macOS UI and native controls. Future ideas for separate qualification include a two-item path view, a high-degree entity's related photo grid, a matrix for dense comparisons, or a mini-map when a larger viewport needs orientation. A 3D graph, global force-directed cloud, shortest-path queries, saved scenes, and arbitrary graph editing would need their own scope and acceptance criteria. The owner selected two layout modes for the bounded Traverse neighborhood: Radial and Force-directed.

## Candidate presentation libraries

The graph renderer is responsible for viewport transforms, node and edge drawing, hit testing, visual selection, and local display positions. The layout component supplies positions and edge-routing hints. The app's library reader retains responsibility for all graph data and evidence, revisions and eligibility.

| Candidate | Reusable capability | Fit and adoption cost |
| --- | --- | --- |
| [Qt Quick Shapes](https://doc.qt.io/qt-6/qtquick-shapes-qmlmodule.html) with native QML delegates | Stroke styles, lines, quadratic/cubic paths and GPU-rendered shapes alongside standard Qt Quick images, text and input handlers. | **Recommended baseline.** Uses existing Qt Declarative. Implement relation routing, layout, viewport and hit testing locally. Reuse thumbnail provider, view state and controls. Moving path points costs geometry work, so transform the graph as a whole during pan and zoom. |
| [QuickQanava](https://cneben.github.io/QuickQanava/index.html), BSD-3 | Native Qt/QML directed graph display, custom node delegates, [curved edges](https://cneben.github.io/QuickQanava/edges.html), [graph navigation and topology models](https://cneben.github.io/QuickQanava/graph.html). | **Best external native candidate.** The [2.5.0 release](https://github.com/cneben/QuickQanava/releases) uses static QML modules and has preliminary tree layout support. The [integration guide](https://cneben.github.io/QuickQanava/installation.html) uses CMake; qualify the pinned version with Cargo/CXX-Qt, current Homebrew Qt on arm64, registration and lint/test tooling. Check read-only controls, true parallel edges, mixed directed and undirected styling, and whether stable expansion positions can be supplied. |
| [Cytoscape.js](https://js.cytoscape.org/), MIT | Comprehensive browser-based node-link visualization with graph events, image backgrounds, edge styling, pan, zoom, and built-in and extension layouts, including preset positions, breadth-first, concentric and force-directed layouts. | **Best complete web candidate.** Could save graph interaction and layout development, but requires a local WebEngine graph page and a native state/asset/event bridge. Qualify parallel edge picking, private images, typography, keyboard/focus, start time and memory. Keep graph content and all dependencies local. |
| [Neo4j Visualization Library](https://neo4j.com/docs/api/nvl/current/) (NVL) | The browser-based graph engine behind Bloom, including layout and separate interaction handlers. It accepts supplied nodes and relationships. | Closely matched to the underlying database domain. Neo4j [describes use with a Neo4j license](https://neo4j.com/blog/graph-database/neo4j-graph-visualization-library/). The owner dropped NVL evaluation from M19 on 2026-12-19. Retained here as prior research. |
| [Sigma.js](https://github.com/jacomyal/sigma.js), MIT | WebGL network rendering on Graphology, aimed at large graphs. | Useful for a future larger visual analysis surface. Its large-graph throughput is a lower priority at the initial 60-node view bound. Custom photo cards, edge labels and native bridge work still need evaluation. |
| [Qt Graphs](https://doc.qt.io/qt-6/qtgraphs-index.html) | Numeric 2D/3D charts, including scatter, line and surface series. | Its chart model does not supply a network topology viewer. Qt also lists commercial/GPLv3 licensing for this module. Use Qt Quick drawing primitives for the current scope. |
| [Qt Quick scene graph](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph.html) / `QSGGeometryNode` | Custom batched geometry in a native Qt Quick item. | A possible optimization for dense edge rendering after profiling. Requires additional native render-thread and lifecycle code. Start with Shapes before implementing this. |

QuickQanava is worth a direct comparison because it could supply the interactive graph canvas and edge handling inside the current Qt Quick UI. The project would still need its own bounded paging, deterministic layout policy, evidence semantics and controller. Check its feature surface and real build integration before selecting it. The native baseline has fewer integration dependencies and gives precise control over thumbnail delegates and relation styles. At the owner’s request, directly evaluate QuickQanava alongside the native baseline. Use Cytoscape.js as an additional comparison if needed.

New dependencies, build-tool changes and changes to agreed constraints require [owner approval](../../product-behavior.md#owner-approved-constraints). The browser candidate would use the already installed Qt WebEngine runtime with a separate local graph page and would need qualification of its trust boundaries. The local probe used only installed Qt components.

## Candidate layout engines and algorithms

| Layout | Strength | Trade-off and initial use |
| --- | --- | --- |
| Focus-centered, deterministic rings and relation groups | Clear root and hop-based exploration. Stable positions can be allocated as pages arrive. | Start with this. Arrange first-hop nodes in sectors or rows by relation kind, expanding into available slots using stable IDs and measured node bounds. Keep an already placed node once it is encountered again. |
| Layered directed layout, such as Sugiyama-style ranking or [Graphviz dot](https://graphviz.org/docs/layouts/dot/) | Useful for directional dependencies, event-to-place relationships and paths. | The mixed network contains cycles and undirected resemblance. A global hierarchy may suggest a misleading ordering. Consider for a focused directed path view. |
| Force-directed layout with constrained positions | Naturally exposes cross-links, clusters and cycles. | Qualify this required alternate layout alongside Radial. Seed with existing coordinates, constrain the anchor and existing nodes during expansion, cap iterations and preserve the viewport. Provide pointer dragging in this mode and an explicit Rearrange action to release existing positions, including manually moved nodes, for a fresh bounded layout. A generic spring distance has no factual or similarity meaning. |
| [Graphviz neato](https://graphviz.org/docs/layouts/neato/), [EPL-2.0](https://graphviz.org/license/) | A mature layout engine with [pinned node positions](https://graphviz.org/docs/attrs/pin/) and [JSON output](https://graphviz.org/docs/outputs/json/) carrying node positions and edge splines. | Can supply geometry to native Qt Quick without moving the UI to the web. Overlap removal and coordinate translation can affect pinned locations. Qualify incremental layouts, units, edge identity, executable/library distribution and dependency approval. Use synthetic labels and opaque IDs in any external layout pilot. |
| [D3 force](https://d3js.org/d3-force/simulation), [ISC](https://github.com/d3/d3-force/blob/main/LICENSE) | Reusable force simulation with manually advanced iterations and fixed positions, independent of DOM drawing. | A layout-only JS option. Qualify packaged dependencies and a suitable isolated evaluation runtime. It still needs collision geometry for photo cards and label routing. Cytoscape.js offers its own layouts if the web option is selected. |
| [Rust force_graph](https://docs.rs/crate/force_graph/latest), [MIT](https://github.com/t-mw/force-graph-rs) | A Rust force-directed implementation based on petgraph, with documented Apple silicon builds. | Potential Qt-free worker layout. Inspect API, fixed-node support, iteration control, rectangle collision, determinism and maintenance before adoption. The smaller community and extra dependency make it secondary to the deterministic baseline. |

Keep layout coordinates per mode, viewport position and expansion history ephemeral and keyed by stable projected IDs. Restore the remembered positions when switching back to a mode, and keep hidden branch positions until collapse, revision invalidation or explicit rearrangement. Persist the selected mode and filters with the existing private desktop view settings. Use a single filtered graph and relationship selection across modes. Apply only results for the current graph request and scene revision. Pin existing positions during ordinary expansion. Allow an explicit fit or refocus to change framing. Use plain text labels and the current private thumbnail provider; layout can receive only node bounds, IDs and edge types. Geometry computations must not create or change graph claims.

## Information architecture and GUI review — 2026-12-19

The job of Traverse is to start from recognizable media, follow a connection and inspect its evidence. The project `qt-ui-design` and `apple-design` guidance and the [archived prototype](../prototypes/README.md) informed the [revised workspace](../../ux-graph-information-architecture.md#traverse-workspace) and [GUI specification](../../ux-graph-gui.md#exploring-the-graph). Review findings and design responses:

| Priority | Finding in the prototype or draft plan | Design response |
| --- | --- | --- |
| Critical | Canvas scaling could shrink graph target controls and relationship text, while selection and focus need distinct cues. | Screen-space 30-point controls and edge hit tolerance, full-size inspector actions and rows, root label, selection outline and separate focus ring. Specify color and contrast roles from the current palette. |
| Warning | The archived prototype uses a dense dotted stage with a large collection of photo buttons and repeated card headings. The initial M19 plan leaves toolbar placement and the inspector scroll behavior underspecified. | Give a bounded photo-centered canvas most width, one local toolbar, one compact zoom/fit group and a single right inspector. Use flat neutral surfaces, predictable photo cards and a continuous inspector. |
| Warning | Evidence at the end of long relationship pages creates excessive travel between the claim and its source. | Use separate Relationships and Evidence tabs with a pinned node header. Automatically switch to Evidence when an edge is selected, preserve the current list selection and scrolling, and return to Relationships on new node selection. Show source quote and media first, with secondary provenance in disclosures. |
| Warning | Filters, capacity and waiting-analysis messages can compete for attention or obscure why a node has no edges. | Group filters in one anchored popover. Put capacity feedback beside expansion and waiting-analysis coverage above the canvas. Distinguish an isolated node and filtered neighborhood. |
| Opportunity | The most recognizable material is the owner's photography. | Use consistent thumbnail/poster cards in the graph and small previews for evidence. Simple entity shapes with colored category icons, readable neutral edge labels and the existing accent let the media retain visual priority. |

The contrast figures are computed from the current `ScaffoldWindow.qml` palette and proposed graph stroke role. Scene dimensions and type sizes are starting values for the native prototype; rendered label collisions, control fit, text scaling and motion still need qualification.

## Proposed native presentation

A photo graph is most useful when a recognizable media item anchors the explanation. Show photo cards with thumbnails and a concise title or capture time, rooted at the center. Show entity nodes as neutral labeled compact shapes that identify type with both colored category icons and category text, using the existing theme. Video nodes have posters and a video marker. Make the active root and the selected node or edge apparent, including in Graph details. When M18 adds similarity, a photo linked by both an observed Next relationship and a similarity relationship gets one media node and distinct selectable edge paths.

Illustrative arrangement for an initial photo focus in M19:

```text
          [Jeju trip] ── took place at ──> [Jeju]
                ▲
                │ taken during
 [Previous] ──> [Current photo] ── Next ──> [Next photo]
                     │
                     └── depicts ─────────> [Kayak]
```

The example uses a compact semantic arrangement, with labels at useful zoom. Give observed Next and other directed claims arrowheads. M18 adds an undirected dashed similarity stroke and displays numeric scores in details or on the selected edge. Show every readable relationship label where space permits, prioritize selected and hovered labels in crowded areas, and provide a small legend when multiple kinds appear. Keep full labels in the Relationships list. Route several edges between the same pair with deterministic offsets, using direction, kind and relation ID to order them. Define an edge pick tolerance in screen coordinates, and resolve ambiguous picks using the list.

Prefer larger, recognizable thumbnail cards at normal zoom. At lower zoom, hide secondary labels and use simple markers while retaining selection and edge type distinctions. During pan and zoom transform the viewport, avoiding per-node geometry updates. Preserve the viewport during expansion; Fit graph remains explicit. Do not encode confidence, rank or actual time intervals in arbitrary spatial distances. When a selected node has too many relationships to display, retain the current page and expose expansion or refocus controls. Keep preview decoding bounded to the visible scene's needs. Use the [GUI specification](../../ux-graph-gui.md#exploring-the-graph) media and entity bounds, screen-space node action strip and inspector hierarchy on both candidate renderers.

## Local feasibility probe — 2026-12-19

The installed Qt version is 6.11.2 on arm64 macOS 27.2.1. The [standalone QML probe](../../../scripts/graph-research/tst_GraphShapes.qml) uses 60 native rectangle delegates in a fixed grid, 120 quadratic Shape paths with solid and dashed strokes, 30 media delegates using one repository synthetic thumbnail, 30 text entities, and pointer selection before and after scaling the entire graph to 0.75. It supplies synthetic geometry and requires no Neo4j, app build or external package.

```sh
qmllint scripts/graph-research/tst_GraphShapes.qml
QT_QPA_PLATFORM=offscreen qmltestrunner -input scripts/graph-research
```

Both commands passed. The Qt Quick probe confirmed delegate counts, one selected photo's image readiness, selection of node 42, and selection of node 19 after zoom. The runner reported three passing functions including setup and cleanup. Earlier offscreen attempts to await actual rendered frames timed out, including with the software backend. The successful probe establishes QML component and input feasibility only. Actual GPU frames, visual quality, layout behavior and performance remain unverified. The probe uses one shared image, so it cannot measure unique-thumbnail decode or texture memory costs.

Graphviz's `dot` and `neato` executables were absent from the current PATH. QuickQanava and Cytoscape.js have yet to be built or benchmarked locally. Their capabilities and licenses are based on upstream documentation and repository inspection.

## Qualification plan

Use the same projected synthetic graph and scripted interaction sequence for each candidate. Keep the Neo4j queries and evidence controller outside the comparison. M19 qualifies claims and Next using existing library records; M18 extends the selected presentation with similarity-specific tests.

1. Start with a native Qt Quick Shapes scene, replacing the probe's fixed grid with the layout proposed above. Build a 12-node first view, a 60-node/120-edge mixed graph, and a high-degree fixture with several pages. Include photo/video thumbnails with distinct image content, long multilingual labels, cycles, same-label entities with different IDs, multiple Next/claim edges between a pair, and a shared entity.
2. Evaluate a pinned **QuickQanava** release as an isolated native prototype. Confirm build and module registration with the current Qt and Cargo/CXX-Qt tooling, native preview delegates, stable IDs, read-only operation, correct partial updates, edge selection, pan/zoom, and preservation of previously placed nodes. Compare the amount of integration and custom code required with native Shapes.
3. Qualify the deterministic Radial arrangement and seeded Force-directed layout on the same fixture for both renderer candidates. Both modes must preserve existing positions during ordinary expansion. Exercise dragging and explicit Rearrange in Force-directed mode, including release of manual positions, and switching layouts with restoration of the original positions while a node and edge are selected. Measure node rectangle overlaps, edge crossing count, edge/label clipping, layout time, selected-node displacement, and repeatability from identical state. For ordinary expansion, target zero displacement of placed nodes and no loss of visible selection. For the initial view, target zero overlapping node rectangles and no obscured selected labels. Evaluate these alongside readability of actual paths; crossing counts alone do not settle layout quality.
4. On the target Mac with the native window at 1500 × 900 and the bottom pane collapsed, normally expanded and maximally expanded, verify the toolbar and resizable inspector stay usable. With the bottom pane expanded, record first-scene latency excluding database reads, expansion and refocus latency, memory growth over repeated navigation, and frame times during pan/zoom with Qt's profiling tools. Initial budgets to qualify are 100 ms for direct interaction feedback, 250 ms for bounded layout/application of a cached page, and a p95 frame time near 16.7 ms on a 60 Hz display during viewport manipulation. Measure cold/warm texture loading independently. The [one-second query budget](milestone-19-graph-exploration-architecture.md#delivery-and-validation) is separate.
5. Walk through concrete tasks on each candidate. Open a photo, distinguish observed Next from claims, follow a claim to an entity and its supporting photo, expand a shared entity across pages, choose a parallel edge, verify it opens Evidence and that a new node returns to Relationships, double-click a node to focus the right-hand details, use both expansion controls and collapse, confirm no viewport shift during expansion, apply a partial expansion at capacity and resume it after collapse, filter relationship types and entity categories and restore hidden branches, switch layouts with preserved positions, drag and rearrange, return to the first focus with viewport and selection restored, and resolve an unavailable thumbnail or stale result. Record task results, screenshots, code/integration cost, license and maintenance evidence. Keep the graph list and evidence links usable at each step.
6. Select the simplest qualified presentation and implementations of both requested layouts. Record the selection and evidence before integrating the production graph presentation. Renderer-independent domain and library reads can proceed while qualification is underway. Obtain owner approval if the selection introduces a dependency or changes an agreed constraint. Record the full-size live deferral to P1-M64 and supply the synthetic rendering and layout measurements to P1-M27. Implement keyboard and accessibility behavior under the existing GUI requirements, with the [owner-approved test exemptions](../../contribution-guide.md#test-scope-by-milestone).

## Recommendation

Use native Shapes with deterministic Radial and bounded Force-directed layouts as the baseline for evaluating QuickQanava. Evaluate it early enough to benefit from its graph presentation and interaction components if it qualifies. Keep native item delegates and the existing Graph details pane even if the edge implementation changes. Consider Graphviz or a Rust force layout for layout computation only if the native layout needs them. Compare Cytoscape.js if another browser-based option is needed. A browser-based presentation can use the same graph data contracts, subject to the project approval and trust boundaries.

## Renderer decision and measurements

Use native Qt Quick Shapes for Traverse. Both renderers drew the same synthetic 60-node, 120-edge directed graph on the target Mac using Qt 6.11.2 offscreen. The probe measured synchronous scene creation with fixed positions and plain delegates.

| Renderer | 60 nodes and 120 edges | Integration |
| --- | ---: | --- |
| Native Qt Quick Shapes | 2 ms | Uses the existing Qt installation and Cargo/CXX-Qt QML module. |
| QuickQanava 2.50 | 13 ms | Built the BSD-3-Clause static module after removing an incompatible `qt_wrap_cpp` invocation in the isolated checkout. The sample needed explicit source and `qrc:/` QML import paths. |

QuickQanava accepted multiple directed edges between the same pair of nodes, exposed node positions, and provided custom delegates and graph navigation. It would add static module registration and packaging to the existing build. Native Shapes leaves edge routing, hit testing and label placement in the app, and lets both layouts share the same canvas and inspector. The dependency stayed in the isolated comparison checkout. [QuickQanava 2.50 source](https://github.com/cneben/QuickQanava/tree/56bdf78d5b1d41fb60ae3b8ea2292df45787ecff)

The isolated renderer harnesses also ran in 1500 × 900 native Cocoa windows. Both created 12 nodes and 12 relationships, expanded to 60 nodes and 120 relationships, then manipulated the viewport for approximately two seconds. The timings from Qt's render callbacks were recovered from the interrupted qualification run.

| Renderer | First rendered scene | Render after expansion | Viewport frames | p95 frame interval | Maximum interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| Native Qt Quick Shapes | 168 ms | 19 ms | 116 | 18 ms | 32 ms |
| QuickQanava 2.50 | 348 ms | 36 ms | 117 | 18 ms | 34 ms |

First rendered scene includes window initialization. Expansion measures the model update through the next render callback. These synthetic timings use fixed geometry and simple delegates. Both approaches came close to the 16.7 ms frame interval target, and native Shapes had lower creation and expansion latency. The samples do not quantify cold decoding of distinct thumbnails, memory growth over long sessions, or production input-to-render latency.

The integrated Radial and Force-directed layouts share the typed scene and preserve separate positions. Deterministic tests verify repeatability, spacing, fixed existing nodes during expansion, and release of manual positions on rearrangement. On the 60-node, 120-edge integrated layout fixture, Radial took 3.1 ms and Force-directed took 51.1 ms, both below the 250 ms cached-page layout budget. The resumed native app walkthrough verified graph selection, expansion, refocus, Back, filters, viewport fit, and evidence links on the selected renderer.

On a disposable schema-12 Neo4j library with 100,000 synthetic media items and a shared high-degree entity, first entity pages took 149–162 ms warm and 769 ms cold. Continuations took 179–182 ms warm and 299 ms cold. Observed Next took 120–132 ms warm and 368 ms cold. The profiled first page returned 12 results plus one lookahead, with 3,286 bytes of relationship values. The busiest operator emitted 100,000 rows and the plan recorded 1,200,081 database hits. These measurements meet the initial one-second warm page budget. [Traverse scale fixture](../../../crates/library/src/graph/tests.rs)
