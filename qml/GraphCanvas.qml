pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

Rectangle {
    id: root

    required property var view
    required property var controller
    required property bool forceLayout
    signal detailsRequested(string node)
    signal relationshipRequested(string key)
    signal presentationChanged
    property real zoom: 1
    property real panX: 0
    property real panY: 0
    readonly property var nodes: view.nodes ?? []
    readonly property var routes: edgeRoutes(nodes, view.edges ?? [])
    // Keep the Repeater models stable across selection and read-state updates.
    readonly property string nodeKeys: JSON.stringify(nodes.map(node => node.key))
    readonly property string routeKeys: JSON.stringify(routes.map(route => route.edge.key))
    readonly property var nodesByKey: new Map(nodes.map(node => [node.key, node]))
    readonly property var routesByKey: new Map(routes.map(route => [route.edge.key, route]))
    readonly property var emptyRoute: ({edge: {}, ax: 0, ay: 0, bx: 0, by: 0, cx: 0, cy: 0, mx: 0, my: 0})
    readonly property var labels: visibleLabels(routes, zoom, view.selectedEdge, view.selected)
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
                    const top = a.y - (a.media ? 54 : 33)
                    const control = top - 110 - index * 38
                    routes.push({edge, ax: a.x + 20, ay: top, bx: a.x - 20, by: top,
                        cx: a.x, cy: control, mx: a.x, my: (top + control) / 2})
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

    function visibleLabels(routes: var, zoom: real, selected: var, node: var): var {
        const labels = {}
        const boxes = []
        const priority = edge => edge.key === selected ? 2 : edge.from === node || edge.to === node ? 1 : 0
        const ordered = routes.slice().sort((a, b) => priority(b.edge) - priority(a.edge))
        for (const route of ordered) {
            const id = route.edge.key
            if (priority(route.edge) === 0 && zoom < 0.60)
                continue
            const box = {x: route.mx * zoom, y: route.my * zoom}
            if (id !== selected && boxes.some(other => Math.abs(other.x - box.x) < 108 && Math.abs(other.y - box.y) < 24))
                continue
            labels[id] = true
            boxes.push(box)
        }
        return labels
    }

    function curveExtreme(start: real, control: real, end: real): real {
        const t = (start - control) / (start - 2 * control + end)
        if (!(t > 0 && t < 1))
            return start
        const inverse = 1 - t
        return inverse * inverse * start + 2 * inverse * t * control + t * t * end
    }

    function fit(): void {
        const availableHeight = height - 42
        if (nodes.length === 0 || width <= 0 || availableHeight <= 0)
            return
        let left = Math.min(...nodes.map(node => node.x)) - 94
        let right = Math.max(...nodes.map(node => node.x)) + 94
        let top = Math.min(...nodes.map(node => node.y)) - 74
        let bottom = Math.max(...nodes.map(node => node.y)) + 74
        for (const route of routes) {
            const x = curveExtreme(route.ax, route.cx, route.bx)
            const y = curveExtreme(route.ay, route.cy, route.by)
            left = Math.min(left, x - 18)
            right = Math.max(right, x + 18)
            top = Math.min(top, y - 18)
            bottom = Math.max(bottom, y + 18)
        }
        zoom = Math.min(1, width / (right - left), availableHeight / (bottom - top))
        panX = -(left + right) * zoom / 2
        panY = -(top + bottom) * zoom / 2 - 21
        presentationChanged()
    }

    function zoomBy(factor: real): void {
        magnify(factor, width / 2, height / 2)
    }

    function magnify(factor: real, x: real, y: real): void {
        const next = Math.max(Math.min(zoom, 0.18), Math.min(2.5, zoom * factor))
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
            model: JSON.parse(root.routeKeys)
            delegate: GraphEdge {
                required property string modelData
                readonly property var currentRoute: root.routesByKey.get(modelData)
                route: currentRoute ?? root.emptyRoute
                visible: Boolean(currentRoute)
                labelVisible: root.labels[modelData] ?? false
                selected: root.view.selectedEdge === modelData
                zoom: root.zoom
                onChosen: root.relationshipRequested(modelData)
            }
        }

        Repeater {
            model: JSON.parse(root.nodeKeys)
            delegate: GraphCard {
                required property string modelData
                readonly property var currentNode: root.nodesByKey.get(modelData)
                node: currentNode ?? ({})
                visible: Boolean(currentNode)
                objectName: "graphNode-" + modelData
                x: (node.x ?? 0) - width / 2
                y: (node.y ?? 0) - height / 2
                selected: root.view.selected === modelData
                focusedRoot: root.view.root === modelData
                forceLayout: root.forceLayout
                zoom: root.zoom
                branchState: root.view.states?.[modelData] ?? ""
                onChosen: root.controller.select(modelData)
                onDetailsRequested: root.detailsRequested(modelData)
                onExpandRequested: root.controller.expand(modelData)
                onCollapseRequested: root.controller.collapse(modelData)
                onRetryRequested: root.controller.retry(modelData)
                onMoved: (horizontal, vertical) => root.controller.moveNode(modelData, node.x + horizontal, node.y + vertical)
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
