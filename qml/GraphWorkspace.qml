pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

ColumnLayout {
    id: root

    required property var controller
    required property bool forceLayout
    required property string filterSettings
    required property real inspectorWidth
    readonly property var graphView: controller ? JSON.parse(controller.view) : ({})
    readonly property var filters: JSON.parse(filterSettings)
    signal layoutRequested(bool force)
    signal filtersRequested(string json)
    signal inspectorResized(real width)
    signal browseRequested(string media, string account)
    signal correctRequested(string media, string claim, Item source)
    property bool correctionsAvailable: false
    property bool reviewAvailable: false
    signal changeRequested(string change)
    readonly property bool confirmationOpen: inspector.confirmationOpen
    signal goToBrowse
    signal goToAnalyze
    signal goToIndex
    signal goToImport

    readonly property var selectedNode: (graphView.nodes ?? []).find(node => node.key === graphView.selected)

    function canRun(command: string): bool {
        switch (command) {
        case "show_in_browse": return Boolean(selectedNode?.media)
        case "graph_back": return graphView.back ?? false
        case "graph_refocus": return Boolean(selectedNode) && graphView.selected !== graphView.root
        case "graph_expand": return Boolean(selectedNode?.expand) && !graphView.states?.[graphView.selected]
        case "graph_collapse": return Boolean(selectedNode?.collapse)
        case "graph_rearrange": return forceLayout && Boolean(graphView.root)
        case "graph_undo": return Boolean(graphView.closed)
        case "graph_filters":
        case "graph_layout_radial":
        case "graph_layout_force_directed": return true
        default: return Boolean(graphView.root)
        }
    }

    function run(command: string): void {
        if (!canRun(command))
            return
        switch (command) {
        case "show_in_browse": browseRequested(selectedNode.media, selectedNode.account ?? ""); break
        case "graph_back": savePresentation(); controller.back(); break
        case "graph_refocus": savePresentation(); controller.refocus(); break
        case "graph_expand": controller.expand(selectedNode.key); break
        case "graph_collapse": controller.collapse(selectedNode.key); break
        case "graph_rearrange": controller.rearrange(); break
        case "graph_undo": controller.undo(); break
        case "graph_zoom_in": canvas.zoomBy(1.2); break
        case "graph_zoom_out": canvas.zoomBy(0.83); break
        case "graph_fit": canvas.fit(); break
        case "graph_filters": toolbar.openFilters(); break
        case "graph_layout_radial": layoutRequested(false); break
        case "graph_layout_force_directed": layoutRequested(true); break
        }
    }

    property int lastEpoch: -1
    property string lastNode: ""
    property string lastEdge: ""
    property bool restoring: false

    spacing: 0

    function savePresentation(): void {
        if (!restoring && graphView.root) {
            controller.savePresentation(JSON.stringify({zoom: canvas.zoom, x: canvas.panX, y: canvas.panY,
                tab: inspector.tab, relationships: inspector.relationshipScroll, evidence: inspector.evidenceScroll}))
        }
    }

    function restorePresentation(): void {
        restoring = true
        const saved = graphView.presentation ? JSON.parse(graphView.presentation) : null
        if (saved) {
            canvas.zoom = saved.zoom ?? 1
            canvas.panX = saved.x ?? 0
            canvas.panY = saved.y ?? 0
            inspector.tab = graphView.selectedEdge ? (saved.tab ?? 0) : 0
            restoreScroll.relationships = saved.relationships ?? 0
            restoreScroll.evidence = saved.evidence ?? 0
            restoreScroll.restart()
        } else {
            if (graphView.selectedEdge)
                inspector.showEvidence()
            else
                inspector.showRelationships()
            canvas.fit()
            restoring = false
        }
    }

    function syncPresentation(): void {
        const epoch = graphView.presentationEpoch ?? 0
        const node = graphView.selected ?? ""
        const edge = graphView.selectedEdge ?? ""
        if (lastEpoch !== epoch) {
            lastEpoch = epoch
            restoreScroll.stop()
            restoreView.restart()
        } else if (lastEdge !== edge && edge) {
            inspector.showEvidence()
        } else if (lastNode !== node || (lastEdge && !edge)) {
            inspector.showRelationships()
        }
        lastNode = node
        lastEdge = edge
    }

    function toggle(group: string, key: string): void {
        const value = JSON.parse(filterSettings)
        if (GraphLabels.flagKeys().includes(key)) {
            value[key] = !value[key]
        } else {
            const keys = new Set(value[group] ?? [])
            if (keys.has(key))
                keys.delete(key)
            else
                keys.add(key)
            value[group] = Array.from(keys).sort()
        }
        filtersRequested(JSON.stringify(value))
    }

    function activateRelationship(key: string): void {
        if (graphView.selectedEdge === key) {
            inspector.tab = 1
            return
        }
        controller.selectRelationship(key)
    }

    Component.onCompleted: syncPresentation()
    onGraphViewChanged: syncPresentation()

    Timer {
        id: restoreView
        interval: 0
        onTriggered: root.restorePresentation()
    }

    Timer {
        id: restoreScroll
        interval: 0
        property real relationships: 0
        property real evidence: 0
        onTriggered: {
            inspector.relationshipScroll = relationships
            inspector.evidenceScroll = evidence
            root.restoring = false
        }
    }

    GraphToolbar {
        id: toolbar
        Layout.fillWidth: true
        Layout.margins: 9
        Layout.bottomMargin: 6
        view: root.graphView
        forceLayout: root.forceLayout
        filters: root.filters
        onBackRequested: root.run("graph_back")
        onLayoutRequested: force => root.layoutRequested(force)
        onRearrangeRequested: root.controller.rearrange()
        onFilterToggled: (group, key) => root.toggle(group, key)
        onFiltersCleared: root.filtersRequested("{}")
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 9
        Layout.rightMargin: 9
        Layout.bottomMargin: visible ? 6 : 0
        visible: (root.graphView.waiting ?? 0) > 0 || Boolean(root.graphView.closed) || Boolean(root.graphView.capacity) || root.graphView.states?.coverage === "failed"

        Label {
            Layout.fillWidth: true
            objectName: "graphStatus"
            elide: Text.ElideRight
            text: [root.graphView.closed === 1 ? qsTr("Closed 1 earlier expansion to make room.")
                    : root.graphView.closed ? qsTr("Closed %L1 earlier expansions to make room.").arg(root.graphView.closed) : "",
                root.graphView.capacity ? qsTr("Graph capacity reached. Collapse a branch to continue expanding.") : "",
                root.graphView.states?.coverage === "failed" ? qsTr("Analysis coverage is unavailable.")
                    : root.graphView.waiting === 1 ? qsTr("1 item waiting for analysis")
                    : root.graphView.waiting > 0 ? qsTr("%L1 items waiting for analysis").arg(root.graphView.waiting) : ""].filter(Boolean).join(" · ")
        }
        ShellButton {
            objectName: "graphUndo"
            visible: Boolean(root.graphView.closed)
            compact: true
            text: qsTr("Undo")
            Accessible.description: qsTr("Reopen the closed expansions")
            onClicked: root.run("graph_undo")
        }
        ShellButton {
            objectName: "graphRetryCoverage"
            visible: root.graphView.states?.coverage === "failed"
            compact: true
            text: qsTr("Retry coverage")
            onClicked: root.controller.retry("coverage")
        }
        ShellButton {
            visible: (root.graphView.waiting ?? 0) > 0
            compact: true
            text: qsTr("Go to Analyze")
            onClicked: root.goToAnalyze()
        }
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 0

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            GraphCanvas {
                id: canvas
                anchors.fill: parent
                objectName: "graphCanvas"
                controller: root.controller
                view: root.graphView
                forceLayout: root.forceLayout
                onRelationshipRequested: key => root.activateRelationship(key)
                onPresentationChanged: root.savePresentation()
                onDetailsRequested: node => {
                    root.controller.select(node)
                    inspector.focusDetails()
                }
            }

            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(360, parent.width - 34)
                visible: !root.graphView.root || Boolean(root.graphView.states?.root) || Boolean(root.graphView.missing)

                Label {
                    objectName: "graphGuidance"
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: root.graphView.states?.root === "failed" ? qsTr("The graph could not be loaded.")
                        : root.graphView.states?.root === "loading" ? qsTr("Loading graph…")
                        : root.graphView.missing ? qsTr("This item is no longer available in the graph.")
                        : root.graphView.total === 0 ? qsTr("No photos or videos yet")
                        : root.graphView.states?.coverage === "loading" ? qsTr("Checking the library…")
                        : qsTr("Select a photo or video in Browse, then choose Show in Graph.")
                    background: Rectangle { color: palette.base; radius: 5 }
                }
                ShellButton {
                    objectName: "graphRetryRoot"
                    Layout.alignment: Qt.AlignHCenter
                    visible: root.graphView.states?.root === "failed"
                    compact: true
                    text: qsTr("Retry graph")
                    onClicked: root.controller.retry("root")
                }
                ShellButton {
                    objectName: "graphGuidanceAction"
                    Layout.alignment: Qt.AlignHCenter
                    visible: (!root.graphView.root || Boolean(root.graphView.missing)) && root.graphView.states?.root !== "loading"
                    compact: true
                    text: root.graphView.total === 0 ? qsTr("Go to Import") : qsTr("Go to Browse")
                    onClicked: root.graphView.total === 0 ? root.goToImport() : root.goToBrowse()
                }
            }
        }

        ResizeDivider {
            Layout.fillHeight: true
            Layout.preferredWidth: 8
            verticalResize: false
            from: -480
            to: -340
            value: -root.inspectorWidth
            Accessible.name: qsTr("Graph details width")
            onResized: size => root.inspectorResized(Math.max(340, Math.min(480, -size)))
        }

        GraphInspector {
            id: inspector
            Layout.preferredWidth: Math.min(root.inspectorWidth, root.width * 0.55)
            Layout.fillHeight: true
            controller: root.controller
            view: root.graphView
            onFiltersCleared: root.filtersRequested("{}")
            onGoToIndex: root.goToIndex()
            onBrowseRequested: (media, account) => root.browseRequested(media, account)
            correctionsAvailable: root.correctionsAvailable
            reviewAvailable: root.reviewAvailable
            onChangeRequested: change => root.changeRequested(change)
            onCorrectRequested: (media, claim, source) => root.correctRequested(media, claim, source)
            onRefocusRequested: root.run("graph_refocus")
            onRelationshipRequested: key => root.activateRelationship(key)
            onPresentationChanged: root.savePresentation()
        }
    }
}
