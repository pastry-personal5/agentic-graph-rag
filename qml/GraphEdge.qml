pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
import "graph-labels.js" as GraphLabels

Item {
    id: root

    required property var route
    required property real zoom
    required property bool selected
    required property bool labelVisible
    signal chosen

    readonly property var line: route.edge
    readonly property bool similar: line.kind === "similarity"
    readonly property color edgeColor: selected ? "#d6baff" : line.kind === "next" ? "#7ac4d7" : similar ? "#bca8dc" : "#858799"
    readonly property real arrowAngle: Math.atan2(route.by - route.cy, route.bx - route.cx)
    readonly property real arrowSize: 9 / zoom

    Shape {
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: root.edgeColor
            strokeWidth: (root.selected ? 2.2 : 1.3) / root.zoom
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            strokeStyle: root.similar ? ShapePath.DashLine : ShapePath.SolidLine
            startX: root.route.ax
            startY: root.route.ay
            PathQuad {
                controlX: root.route.cx
                controlY: root.route.cy
                x: root.route.bx
                y: root.route.by
            }
        }
        ShapePath {
            strokeWidth: -1
            fillColor: root.similar ? "transparent" : root.edgeColor
            startX: root.route.bx
            startY: root.route.by
            PathLine {
                x: root.route.bx - root.arrowSize * Math.cos(root.arrowAngle - 0.48)
                y: root.route.by - root.arrowSize * Math.sin(root.arrowAngle - 0.48)
            }
            PathLine {
                x: root.route.bx - root.arrowSize * Math.cos(root.arrowAngle + 0.48)
                y: root.route.by - root.arrowSize * Math.sin(root.arrowAngle + 0.48)
            }
            PathLine { x: root.route.bx; y: root.route.by }
        }
    }

    MouseArea {
        id: strokeHit
        x: Math.min(root.route.ax, root.route.bx, root.route.cx) - 9 / root.zoom
        y: Math.min(root.route.ay, root.route.by, root.route.cy) - 9 / root.zoom
        width: Math.max(root.route.ax, root.route.bx, root.route.cx) - x + 9 / root.zoom
        height: Math.max(root.route.ay, root.route.by, root.route.cy) - y + 9 / root.zoom
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.chosen()

        containmentMask: QtObject {
            function contains(point: point): bool {
                const route = root.route
                const px = point.x + strokeHit.x
                const py = point.y + strokeHit.y
                let ax = route.ax
                let ay = route.ay
                const tolerance = 7 / root.zoom
                for (let segment = 1; segment <= 10; ++segment) {
                    const t = segment / 10
                    const inverse = 1 - t
                    const bx = inverse * inverse * route.ax + 2 * inverse * t * route.cx + t * t * route.bx
                    const by = inverse * inverse * route.ay + 2 * inverse * t * route.cy + t * t * route.by
                    const dx = bx - ax
                    const dy = by - ay
                    const projection = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / Math.max(0.1, dx * dx + dy * dy)))
                    if (Math.hypot(px - ax - projection * dx, py - ay - projection * dy) <= tolerance)
                        return true
                    ax = bx
                    ay = by
                }
                return false
            }
        }
    }

    ShellButton {
        objectName: "graphEdgeLabel-" + root.line.key
        readonly property string caption: root.line.kind === "next" ? qsTr("Next") : GraphLabels.line(root.line)
        x: root.route.mx - width / 2
        y: root.route.my - height / 2
        scale: 1 / root.zoom
        visible: root.selected || root.labelVisible || strokeHit.containsMouse || hovered
        z: root.selected ? 1 : 0
        compact: true
        highlighted: root.selected
        text: caption.length > 24 ? caption.slice(0, 23) + "…" : caption
        Accessible.name: caption
        onClicked: root.chosen()
    }
}
