pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml" as App
import "../qml/graph-labels.js" as GraphLabels

Item {
    id: host
    width: 1180
    height: 650

    Component {
        id: fixture
        Item {
            id: pane

            width: host.width
            height: host.height
            property alias controller: controller
            property string browseTarget: ""
            property string guidanceRoute: ""
            property bool forceLayout: false
            property string filterSettings: "{}"
            readonly property var harbor: ({key: "media:harbor", kind: "photo", media: "harbor", account: "a",
                title: qsTr("Harbor"), x: 0, y: 0, expand: true, collapse: true})
            readonly property var place: ({key: "entity:place", kind: "place", title: qsTr("Quayside"), x: 185, y: 0, expand: true})
            readonly property var edge: ({key: "claim:place", kind: "taken_at", from: harbor.key, to: place.key})

            QtObject {
                id: controller

                property var data: ({
                    root: pane.harbor.key, nodes: [pane.harbor, pane.place], edges: [pane.edge],
                    selected: pane.harbor.key, groups: [{key: "outgoing", rows: [pane.edge], more: false}],
                    relationshipNodes: {"media:harbor": pane.harbor, "entity:place": pane.place},
                    states: {}, presentationEpoch: 1, retainedNodes: 2
                })
                readonly property string view: JSON.stringify(data)
                property string opened: ""
                property string lastRetry: ""
                property string pagedGroup: ""
                property string movedNode: ""
                property int undone: 0
                property int relationshipReads: 0
                readonly property point placePosition: Qt.point(data.nodes[1]?.x ?? 0, data.nodes[1]?.y ?? 0)

                function retry(lane: string): void { lastRetry = lane }
                function loadMore(group: string): void { pagedGroup = group }
                function undo(): void { ++undone }
                function moveNode(node: string, x: real, y: real): void {
                    movedNode = node
                    data = Object.assign({}, data, {
                        nodes: data.nodes.map(item => item.key === node ? Object.assign({}, item, {x, y}) : item)
                    })
                }


                function enter(revision: string): void {}
                function open(id: string, account: string): void {
                    opened = id + "/" + account
                }

                function select(node: string): void {
                    data = Object.assign({}, data, {selected: node, selectedEdge: null})
                }

                function selectRelationship(edge: string): void {
                    ++relationshipReads
                    data = Object.assign({}, data, {selectedEdge: edge})
                }

                function savePresentation(snapshot: string): void {}
            }

            App.GraphWorkspace {
                anchors.fill: parent
                controller: controller
                inspectorWidth: 400
                forceLayout: pane.forceLayout
                filterSettings: pane.filterSettings
                onLayoutRequested: force => pane.forceLayout = force
                onFiltersRequested: value => pane.filterSettings = value
                onBrowseRequested: (media, account) => pane.browseTarget = media + "/" + account
                onGoToImport: pane.guidanceRoute = "import"
                onGoToBrowse: pane.guidanceRoute = "browse"
            }
        }
    }

    StubJobs { id: jobs }

    Component {
        id: mediaSource
        QtObject {
            property string revealed: ""
            property string submitted: ""
            readonly property string rows: "[]"
            readonly property string view: JSON.stringify({
                status: "ready", search: {status: "ready"}, count: 1, account: "invoking",
                current: "video", focus: "", selection: {}, accounts: [],
                removal: {busy: false}, bulk: {}, dateTree: [],
                details: {row: {id: "video", kind: "video", title: qsTr("Harbor video")}}
            })
            function reveal(id: string, account: string): void { revealed = id + "/" + account }
            function submitSearch(query: string): void { submitted = query }
        }
    }

    TestCase {
        name: "Traverse"
        when: windowShown

        SignalSpy {
            id: details
            signalName: "detailsRequested"
        }

        function test_selectRelationshipAndReturnToNode() {
            const pane = createTemporaryObject(fixture, host)
            const row = findChild(pane, "graphRelationship-claim:place")
            verify(row, "Object exists")
            tryCompare(row, "visible", true)
            mouseClick(row)
            tryCompare(findChild(pane, "graphEvidence"), "visible", true)
            const node = findChild(pane, "graphNode-entity:place")
            verify(node, "Object exists")
            details.target = findChild(pane, "graphCanvas")
            verify(details.valid)
            mouseDoubleClickSequence(node)
            tryCompare(details, "count", 1)
            tryCompare(findChild(pane, "graphRelationships"), "visible", true)
            compare(findChild(pane, "graphNode-entity:place"), node)
        }

        function test_restorePresentationWithoutAnEdge() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            const canvas = findChild(pane, "graphCanvas")
            verify(!!canvas, "Object exists")
            tryCompare(canvas, "panX", -92.5)
            pane.controller.data = Object.assign({}, pane.controller.data, {
                presentation: JSON.stringify({zoom: 1.2, x: 0, y: 0, tab: 1}), presentationEpoch: 2
            })
            const relationships = findChild(pane, "graphRelationships")
            verify(!!relationships, "Object exists")
            tryCompare(canvas, "panX", 0)
            tryCompare(canvas, "zoom", 1.2)
            tryCompare(relationships, "visible", true)
        }

        function test_manualTabSwitchPreservesSelectedRelationship() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            const rows = [pane.edge, ...Array.from({length: 30}, (_, index) => Object.assign({}, pane.edge, {key: "claim:" + index}))]
            const citations = Array.from({length: 12}, () => ({media: pane.harbor, quote: qsTr("Harbor"), context: null}))
            pane.controller.data = Object.assign({}, pane.controller.data, {
                groups: [{key: "outgoing", rows, more: false}], evidence: {citations: {rows: citations}}
            })
            const row = findChild(pane, "graphRelationship-claim:place")
            verify(!!row, "Object exists")
            tryCompare(row, "visible", true)
            wait(50)
            mouseClick(row)
            const evidence = findChild(pane, "graphEvidence")
            verify(!!evidence, "Object exists")
            tryCompare(evidence, "visible", true)
            tryVerify(() => evidence.contentHeight > evidence.height + 100)
            evidence.contentY = 100
            const relationshipsTab = findChild(pane, "graphRelationshipTab")
            verify(!!relationshipsTab, "Object exists")
            mouseClick(relationshipsTab)
            const relationships = findChild(pane, "graphRelationships")
            verify(!!relationships, "Object exists")
            tryCompare(relationships, "visible", true)
            tryCompare(row, "highlighted", true)
            tryVerify(() => relationships.contentHeight > relationships.height + 200)
            wait(20)
            relationships.contentY = 200
            const evidenceTab = findChild(pane, "graphEvidenceTab")
            verify(!!evidenceTab, "Object exists")
            mouseClick(evidenceTab)
            tryCompare(evidence, "visible", true)
            tryCompare(evidence, "contentY", 100)
            mouseClick(relationshipsTab)
            tryCompare(relationships, "visible", true)
            tryCompare(relationships, "contentY", 200)
            relationships.contentY = 0
            mouseClick(row)
            tryCompare(evidence, "visible", true)
            compare(evidence.contentY, 100)
            compare(pane.controller.relationshipReads, 1)
        }

        function test_webEvidenceShowsItsSource() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            const source = {service: "wikipedia", title: qsTr("Quayside"), address: "https://en.wikipedia.org/wiki/Quayside",
                quote: qsTr("The Quayside is in Newcastle"), excerpt: qsTr("The Quayside is in Newcastle, England."), date: 0, note: false}
            const edge = Object.assign({}, pane.edge, {kind: "located_in"})
            pane.controller.data = Object.assign({}, pane.controller.data, {
                edges: [edge], groups: [{key: "outgoing", rows: [edge], more: false}], selectedEdge: edge.key,
                evidence: {citations: {rows: [], web: [source],
                    header: {relation: edge, from: pane.harbor, to: pane.place, claim: {id: "place", origin: "ai", provisional: true}, media: []}}}
            })
            const row = findChild(pane, "graphRelationship-claim:place")
            verify(!!row, "Object exists")
            mouseClick(row)
            const evidence = findChild(pane, "graphEvidence")
            verify(!!evidence, "Object exists")
            tryCompare(evidence, "visible", true)
            const quote = findChild(evidence, "webSourceQuote")
            verify(!!quote, "Object exists")
            compare(quote.text, "“The Quayside is in Newcastle”")
            compare(findChild(evidence, "webLicenceLink").visible, true)
            compare(findChild(evidence, "graphNoExcerpt").visible, false)
            findChild(evidence, "webSourceLink").click()
            const dialog = findChild(evidence, "openWebsiteConfirmation")
            verify(!!dialog, "Object exists")
            tryCompare(dialog, "opened", true)
            compare(dialog.destination, source.address)
            mouseClick(findChild(dialog.footer, "cancelOpenWebsite"))
            tryVerify(() => findChild(evidence, "openWebsiteConfirmation") === null)
        }

        function test_filtersOfferPlaceAndMakerLinks() {
            for (const kind of ["located_in", "made_by"])
                verify(GraphLabels.relationKeys().includes(kind))
            compare(GraphLabels.relation("located_in"), "Located in")
            compare(GraphLabels.relation("made_by"), "Made by")
        }

        function test_emptyLoadingFailedAndMissingFocus() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            pane.controller.data = {nodes: [], edges: [], groups: [], total: 0, states: {}}
            const guidance = findChild(pane, "graphGuidance")
            verify(!!guidance, "Object exists")
            tryCompare(guidance, "text", qsTr("No photos or videos yet"))
            const action = findChild(pane, "graphGuidanceAction")
            verify(!!action, "Object exists")
            mouseClick(action)
            tryCompare(pane, "guidanceRoute", "import")
            pane.controller.data = Object.assign({}, pane.controller.data, {total: 1, states: {root: "loading"}})
            tryCompare(guidance, "text", qsTr("Loading graph…"))
            pane.controller.data = Object.assign({}, pane.controller.data, {states: {root: "failed"}})
            tryCompare(guidance, "text", qsTr("The graph could not be loaded."))
            const retry = findChild(pane, "graphRetryRoot")
            verify(!!retry, "Object exists")
            tryCompare(retry, "visible", true)
            tryVerify(() => retry.width > 0 && retry.height > 0)
            wait(50)
            mouseClick(retry)
            tryCompare(pane.controller, "lastRetry", "root")
            pane.controller.data = Object.assign({}, pane.controller.data, {states: {}, missing: true})
            tryCompare(guidance, "text", qsTr("This item is no longer available in the graph."))
            tryCompare(retry, "visible", false)
            wait(50)
            mouseClick(action)
            tryCompare(pane, "guidanceRoute", "browse")
        }

        function test_analysisStatusAndIsolatedMedia() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            const status = findChild(pane, "graphAnalysisStatus")
            verify(!!status, "Object exists")
            const relationships = findChild(pane, "graphRelationshipStatus")
            verify(!!relationships, "Object exists")
            for (const entry of [
                {state: "description", message: qsTr("No description is available for analysis.")},
                {state: "analysis", message: qsTr("This item is waiting for analysis.")},
                {state: "analyzed", message: qsTr("Analysis found no effective claims.")}
            ]) {
                pane.controller.data = Object.assign({}, pane.controller.data, {nodes: [Object.assign({}, pane.harbor, {analysis: entry.state})],
                    edges: [], groups: [], noFindings: true})
                tryCompare(status, "text", entry.message)
                tryCompare(relationships, "text", qsTr("No relationships have been saved for this item."))
            }
        }

        function test_browseAndSearchOpenCanonicalMedia() {
            const graphFixture = createTemporaryObject(fixture, host, {visible: false})
            const browse = createTemporaryObject(mediaSource, host)
            const search = createTemporaryObject(mediaSource, host)
            const component = Qt.createComponent(Qt.resolvedUrl("../qml/MainWindow.qml"))
            verify(component.status === Component.Ready, component.errorString())
            const shell = component.createObject(null, {libraryState: "ready", libraryTarget: "",
                jobController: jobs, openPanel: jobs.panel, graphController: graphFixture.controller,
                browseController: browse, searchController: search})
            verify(shell, "Component exists")
            try {
                shell.requestActivate()
                tryCompare(shell, "mainWindowActive", true)
                const searchField = findChild(shell.contentItem, "searchField")
                verify(!!searchField, "Object exists")
                searchField.text = qsTr("harbor")
                const searchButton = findChild(shell.contentItem, "searchButton")
                verify(!!searchButton, "Object exists")
                mouseClick(searchButton)
                tryCompare(search, "submitted", qsTr("harbor"))
                tryCompare(shell, "searchDraft", qsTr("harbor"))
                const fromSearch = findChild(shell.contentItem, "showInGraph")
                verify(fromSearch, "Object exists")
                tryCompare(fromSearch, "visible", true)
                mouseClick(fromSearch)
                tryCompare(graphFixture.controller, "opened", "video/invoking")
                tryCompare(shell, "graphActive", true)
                const returnToBrowse = findChild(shell.contentItem, "graphShowInBrowse")
                verify(returnToBrowse, "Object exists")
                mouseClick(returnToBrowse)
                tryCompare(browse, "revealed", "harbor/a")
                tryCompare(shell, "browseActive", true)
                const fromBrowse = findChild(shell.contentItem, "showInGraph")
                verify(fromBrowse, "Object exists")
                graphFixture.controller.opened = ""
                mouseClick(fromBrowse)
                tryCompare(graphFixture.controller, "opened", "video/invoking")
                shell.run("open_search", null)
                tryCompare(findChild(shell.contentItem, "searchField"), "text", "harbor")
            } finally {
                shell.close()
                shell.destroy()
                component.destroy()
            }
        }

        function test_listPagingAndIndependentRetriesRemainAvailableAtCapacity() {
            const pane = createTemporaryObject(fixture, host)
            pane.controller.data = Object.assign({}, pane.controller.data, {
                capacity: true, states: {coverage: "failed", citations: "failed"},
                groups: [{key: "outgoing", rows: [pane.edge], more: true}]
            })
            const more = findChild(pane, "graphShowMore-outgoing")
            verify(more, "Object exists")
            tryCompare(more, "visible", true)
            mouseClick(more)
            tryCompare(pane.controller, "pagedGroup", "outgoing")
            const coverage = findChild(pane, "graphRetryCoverage")
            verify(coverage, "Object exists")
            mouseClick(coverage)
            tryCompare(pane.controller, "lastRetry", "coverage")
            const row = findChild(pane, "graphRelationship-claim:place")
            verify(row, "Object exists")
            mouseClick(row)
            const evidence = findChild(pane, "graphRetryEvidence")
            verify(evidence, "Object exists")
            tryCompare(evidence, "visible", true)
            mouseClick(evidence)
            tryCompare(pane.controller, "lastRetry", "citations")
        }

        function test_routeBrowseAndToggleGraphPreferences() {
            const pane = createTemporaryObject(fixture, host)
            const browse = findChild(pane, "graphShowInBrowse")
            verify(browse, "Object exists")
            mouseClick(browse)
            tryCompare(pane, "browseTarget", "harbor/a")
            const force = findChild(pane, "graphForceLayout")
            mouseClick(force)
            tryCompare(pane, "forceLayout", true)
            const filters = findChild(pane, "graphFilters")
            mouseClick(filters)
            const popup = findChild(pane, "graphFiltersPopup")
            verify(popup, "Object exists")
            tryCompare(popup, "opened", true)
            const place = findChild(popup.contentItem, "graphCategory-place")
            verify(place, "Object exists")
            tryCompare(place, "visible", true)
            mouseClick(place)
            tryCompare(pane, "filterSettings", '{"categories":["place"]}')
            mouseClick(filters)
            tryCompare(popup, "opened", false)
        }

        function test_conceptCardsAndLines() {
            const pane = createTemporaryObject(fixture, host)
            const trees = {key: "concept:trees", kind: "concept", title: "Trees", x: 185, y: 0, expand: true}
            const plants = {key: "concept:plants", kind: "concept", title: "Plants", x: 0, y: 185, expand: true}
            const placed = {key: "oak", kind: "concept", from: pane.harbor.key, to: trees.key, label: "oak"}
            const kind = {key: "kind", kind: "concept", from: trees.key, to: plants.key, label: null}
            pane.controller.data = Object.assign({}, pane.controller.data, {
                nodes: [pane.harbor, trees, plants], edges: [placed, kind], selected: trees.key,
                relationshipNodes: {"media:harbor": pane.harbor, "concept:trees": trees, "concept:plants": plants},
                groups: [{key: "narrower", rows: [placed]}, {key: "broader", rows: [kind]}]
            })
            const card = findChild(pane, "graphNode-concept:trees")
            verify(card, "Object exists")
            compare(card.Accessible.name, "Trees, Concept")
            compare(findChild(pane, "graphEdgeLabel-oak").text, "oak")
            compare(findChild(pane, "graphEdgeLabel-kind").text, "Is a kind of")
            compare(findChild(pane, "graphRelationship-oak").text, "← oak · Harbor")
            compare(findChild(pane, "graphRelationship-kind").text, "→ Is a kind of · Plants")
        }

        function test_filterConcepts() {
            const pane = createTemporaryObject(fixture, host)
            const filters = findChild(pane, "graphFilters")
            mouseClick(filters)
            const popup = findChild(pane, "graphFiltersPopup")
            tryCompare(popup, "opened", true)
            const concepts = findChild(popup.contentItem, "graphRelation-concepts")
            verify(concepts, "Object exists")
            compare(concepts.text, "Concepts")
            compare(concepts.checked, true)
            mouseClick(concepts)
            tryCompare(pane, "filterSettings", '{"concepts":true}')
            compare(filters.text, "Filters (1)")
            mouseClick(filters)
            tryCompare(popup, "opened", false)
        }

        function test_undoClosedExpansions_data() {
            return [{tag: "one", closed: 1, text: "Closed 1 earlier expansion to make room."},
                {tag: "two", closed: 2, text: "Closed 2 earlier expansions to make room."}]
        }

        function test_undoClosedExpansions(data) {
            const pane = createTemporaryObject(fixture, host)
            const undo = findChild(pane, "graphUndo")
            verify(undo, "Object exists")
            compare(undo.visible, false)
            pane.controller.data = Object.assign({}, pane.controller.data, {closed: data.closed})
            tryCompare(undo, "visible", true)
            compare(findChild(pane, "graphStatus").text, data.text)
            mouseClick(undo)
            compare(pane.controller.undone, 1)
        }

        function test_dragNodeInForceLayout_data() {
            return [{tag: "normal", zoom: 1}, {tag: "zoomed", zoom: 2}]
        }

        function test_dragNodeInForceLayout(data) {
            const pane = createTemporaryObject(fixture, host, {forceLayout: true})
            verify(!!pane, "Component exists")
            const canvas = findChild(pane, "graphCanvas")
            verify(!!canvas, "Object exists")
            const node = findChild(pane, "graphNode-entity:place")
            verify(!!node, "Object exists")
            tryCompare(canvas, "panX", -92.5)
            canvas.zoomBy(data.zoom)
            const start = node.mapToItem(canvas, node.width / 2, node.height / 2)
            const panX = canvas.panX
            const panY = canvas.panY
            mousePress(canvas, start.x, start.y)
            mouseMove(canvas, start.x + 20, start.y, 10, Qt.LeftButton)
            mouseMove(canvas, start.x + 40, start.y + 20, 10, Qt.LeftButton)
            mouseRelease(canvas, start.x + 40, start.y + 20)
            tryCompare(canvas, "panX", panX)
            tryCompare(canvas, "panY", panY)
            tryCompare(pane.controller, "movedNode", pane.place.key)
            tryCompare(pane.controller, "placePosition", Qt.point(185 + 40 / data.zoom, 20 / data.zoom))
        }

        function test_panWithoutMovingNodes() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            const canvas = findChild(pane, "graphCanvas")
            verify(!!canvas, "Object exists")
            tryCompare(canvas, "panX", -92.5)
            const panX = canvas.panX
            const panY = canvas.panY
            mousePress(canvas, 25, 25)
            mouseMove(canvas, 45, 25, 10, Qt.LeftButton)
            mouseMove(canvas, 65, 45, 10, Qt.LeftButton)
            mouseRelease(canvas, 65, 45)
            tryCompare(canvas, "panX", panX + 40)
            tryCompare(canvas, "panY", panY + 20)
            tryCompare(pane.controller, "movedNode", "")
        }

        function test_radialNodeDragKeepsPositions() {
            const pane = createTemporaryObject(fixture, host)
            verify(!!pane, "Component exists")
            const canvas = findChild(pane, "graphCanvas")
            verify(!!canvas, "Object exists")
            const node = findChild(pane, "graphNode-entity:place")
            verify(!!node, "Object exists")
            tryCompare(canvas, "panX", -92.5)
            const start = node.mapToItem(canvas, node.width / 2, node.height / 2)
            const panX = canvas.panX
            const panY = canvas.panY
            mousePress(canvas, start.x, start.y)
            mouseMove(canvas, start.x + 20, start.y, 10, Qt.LeftButton)
            mouseMove(canvas, start.x + 40, start.y + 20, 10, Qt.LeftButton)
            mouseRelease(canvas, start.x + 40, start.y + 20)
            tryCompare(canvas, "panX", panX)
            tryCompare(canvas, "panY", panY)
            tryCompare(pane.controller, "movedNode", "")
            tryCompare(pane.controller, "placePosition", Qt.point(185, 0))
        }
    }
}
