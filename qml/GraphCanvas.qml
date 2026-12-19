pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

Rectangle {
    id: root

    required property var view
    required property var controller
    required property bool forceLayout
    signal detailsRequested(string node)
    signal presentationChanged
    property real zoom: 1
    property real panX: 0
    property real panY: 0
    readonly property var routes: edgeRoutes(view.nodes ?? [], view.edges ?? [])
    readonly property var labels: visibleLabels(routes, zoom, view.selectedEdge)
    color: palette.window
    clip: true

    function edgeRoutes(nodes: var, edges: var): var {
        const points = new Map(nodes.map(node => [node.key, node]))
        const parallel = new Map()
        for (const edge of edges) {
            const pair = JSON.stringify([edge.from, edge.to].sort())
            if (!parallel.has(pair))
                parallel.set(pair, [])
            parallel.get(pair).push(edge)
        }
        const routes = []
        for (const group of parallel.values()) {
            for (let index = 0; index < group.length; ++index) {
                const edge = group[index]
                const a = points.get(edge.from)
                const b = points.get(edge.to)
                if (!a || !b)
                    continue
                if (edge.from === edge.to) {
                    routes.push({edge, ax: a.x + 20, ay: a.y - 32, bx: a.x - 20, by: a.y - 32,
                        cx: a.x, cy: a.y - 142 - index * 38, mx: a.x, my: a.y - 87 - index * 19})
                    continue
                }
                const dx = b.x - a.x
                const dy = b.y - a.y
                const length = Math.max(1, Math.hypot(dx, dy))
                const orientation = edge.from < edge.to ? 1 : -1
                const bend = (index - (group.length - 1) / 2) * 54 * orientation
                const aPad = Math.min(0.47, cardBoundary(a, dx, dy))
                const bPad = Math.min(0.47, cardBoundary(b, dx, dy))
                const ax = a.x + dx * aPad
                const ay = a.y + dy * aPad
                const bx = b.x - dx * bPad
                const by = b.y - dy * bPad
                const cx = (ax + bx) / 2 - dy * bend / length
                const cy = (ay + by) / 2 + dx * bend / length
                routes.push({edge, ax, ay, bx, by, cx, cy,
                    mx: (ax + bx + 2 * cx) / 4, my: (ay + by + 2 * cy) / 4})
            }
        }
        return routes
    }

    function cardBoundary(node: var, dx: real, dy: real): real {
        return Math.min((node.media ? 74 : 66) / Math.abs(dx), (node.media ? 54 : 33) / Math.abs(dy))
    }

    function visibleLabels(routes: var, zoom: real, selected: var): var {
        const labels = {}
        const boxes = []
        const ordered = routes.slice().sort((a, b) => Number(b.edge.key === selected) - Number(a.edge.key === selected))
        for (const route of ordered) {
            const id = route.edge.key
            if (id !== selected && zoom < 0.60)
                continue
            const box = {x: route.mx * zoom, y: route.my * zoom}
            if (id !== selected && boxes.some(other => Math.abs(other.x - box.x) < 108 && Math.abs(other.y - box.y) < 24))
                continue
            labels[id] = true
            boxes.push(box)
        }
        return labels
    }

    function fit(): void {
        const nodes = view.nodes ?? []
        if (nodes.length === 0)
            return
        const left = Math.min(...nodes.map(node => node.x)) - 94
        const right = Math.max(...nodes.map(node => node.x)) + 94
        const top = Math.min(...nodes.map(node => node.y)) - 74
        const bottom = Math.max(...nodes.map(node => node.y)) + 74
        zoom = Math.max(0.18, Math.min(1, width / (right - left), height / (bottom - top)))
        panX = -(left + right) * zoom / 2
        panY = -(top + bottom) * zoom / 2
        presentationChanged()
    }

    function zoomBy(factor: real): void {
        magnify(factor, width / 2, height / 2)
    }

    function magnify(factor: real, x: real, y: real): void {
        const next = Math.max(0.18, Math.min(2.5, zoom * factor))
        const ratio = next / zoom
        const cx = x - width / 2
        const cy = y - height / 2
        panX = cx - (cx - panX) * ratio
        panY = cy - (cy - panY) * ratio
        zoom = next
        presentationChanged()
    }

    WheelHandler {
        target: null
        onWheel: event => {
            if ((event.modifiers & Qt.AltModifier) !== 0 || event.pixelDelta.y === 0 && event.pixelDelta.x === 0)
                root.magnify(Math.pow(1.0018, event.angleDelta.y), event.x, event.y)
            else {
                root.panX += event.pixelDelta.x
                root.panY += event.pixelDelta.y
                root.presentationChanged()
            }
        }
    }

    PinchHandler {
        target: null
        onScaleChanged: delta => root.magnify(delta, centroid.position.x, centroid.position.y)
    }

    MouseArea {
        id: pan
        anchors.fill: parent
        property point start: Qt.point(0, 0)
        property point offset: Qt.point(0, 0)
        onPressed: mouse => {
            start = Qt.point(mouse.x, mouse.y)
            offset = Qt.point(0, 0)
        }
        onPositionChanged: mouse => {
            if (pressed)
                offset = Qt.point(mouse.x - start.x, mouse.y - start.y)
        }
        onReleased: {
            root.panX += offset.x
            root.panY += offset.y
            offset = Qt.point(0, 0)
            root.presentationChanged()
        }
        onCanceled: offset = Qt.point(0, 0)
    }

    Item {
        x: root.width / 2 + root.panX + pan.offset.x
        y: root.height / 2 + root.panY + pan.offset.y
        scale: root.zoom
        transformOrigin: Item.TopLeft

        Repeater {
            model: root.routes
            delegate: GraphEdge {
                required property var modelData
                route: modelData
                labelVisible: root.labels[route.edge.key] ?? false
                selected: root.view.selectedEdge === route.edge.key
                zoom: root.zoom
                onChosen: root.controller.selectRelationship(route.edge.key)
            }
        }

        Repeater {
            model: root.view.nodes ?? []
            delegate: GraphCard {
                required property var modelData
                node: modelData
                objectName: "graphNode-" + node.key
                x: node.x - width / 2
                y: node.y - height / 2
                selected: root.view.selected === node.key
                focusedRoot: root.view.root === node.key
                forceLayout: root.forceLayout
                zoom: root.zoom
                branchState: root.view.states?.[node.key] ?? ""
                onChosen: root.controller.select(node.key)
                onDetailsRequested: root.detailsRequested(node.key)
                onExpandRequested: root.controller.expand(node.key)
                onCollapseRequested: root.controller.collapse(node.key)
                onRetryRequested: root.controller.retry(node.key)
                onMoved: (horizontal, vertical) => root.controller.moveNode(node.key, node.x + horizontal, node.y + vertical)
            }
        }
    }

    Label {
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.margins: 12
        visible: Boolean(root.view.root)
        text: root.view.retainedNodes > root.view.nodes?.length
            ? qsTr("%L1 of %L2 nodes · %L3 relationships").arg(root.view.nodes.length).arg(root.view.retainedNodes).arg(root.view.edges.length)
            : qsTr("%L1 nodes · %L2 relationships").arg(root.view.nodes?.length ?? 0).arg(root.view.edges?.length ?? 0)
        color: root.palette.placeholderText
        font.pixelSize: 11
    }

    Row {
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 12
        spacing: 5
        visible: Boolean(root.view.root)
        ShellButton {
            compact: true
            height: 30
            width: 30
            text: "−"
            Accessible.name: qsTr("Zoom out")
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            onClicked: root.zoomBy(0.83)
        }
        Label {
            anchors.verticalCenter: parent.verticalCenter
            text: qsTr("%L1%").arg(Math.round(root.zoom * 100))
        }
        ShellButton {
            compact: true
            height: 30
            width: 30
            text: "+"
            Accessible.name: qsTr("Zoom in")
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            onClicked: root.zoomBy(1.2)
        }
        ShellButton {
            objectName: "fitGraph"
            compact: true
            height: 30
            text: qsTr("Fit graph")
            onClicked: root.fit()
        }
    }
}
