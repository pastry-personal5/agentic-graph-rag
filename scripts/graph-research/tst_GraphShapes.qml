pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes
import QtTest

Item {
    id: root
    width: 1100
    height: 760

    property int selectedNode: -1

    Rectangle {
        anchors.fill: parent
        color: "#1d2025"
    }

    Item {
        id: graph
        anchors.centerIn: parent
        width: 1000
        height: 660

        Repeater {
            id: edges
            model: 120
            delegate: Shape {
                id: edge
                required property int index
                readonly property int fromNode: index % 60
                readonly property int toNode: (fromNode + (index < 60 ? 1 : 11)) % 60
                readonly property real fromX: 50 + (fromNode % 10) * 100
                readonly property real fromY: 50 + Math.floor(fromNode / 10) * 110
                readonly property real toX: 50 + (toNode % 10) * 100
                readonly property real toY: 50 + Math.floor(toNode / 10) * 110

                ShapePath {
                    strokeColor: edge.index < 60 ? "#7395b3" : "#8f879e"
                    strokeWidth: 2
                    strokeStyle: edge.index < 60 ? ShapePath.SolidLine : ShapePath.DashLine
                    fillColor: "transparent"
                    startX: edge.fromX
                    startY: edge.fromY
                    PathQuad {
                        x: edge.toX
                        y: edge.toY
                        controlX: (edge.fromX + edge.toX) / 2 + 18
                        controlY: (edge.fromY + edge.toY) / 2 + 18
                    }
                }
            }
        }

        Repeater {
            id: nodes
            model: 60
            delegate: Rectangle {
                id: node
                required property int index
                objectName: "node" + index
                width: 78
                height: 44
                x: 50 + (index % 10) * 100 - width / 2
                y: 50 + Math.floor(index / 10) * 110 - height / 2
                radius: 8
                clip: true
                color: index === root.selectedNode ? "#225a86" : "#323c48"

                Image {
                    id: thumbnail
                    objectName: "thumbnail" + node.index
                    anchors.fill: parent
                    anchors.margins: 3
                    visible: node.index % 2 === 0
                    source: visible ? Qt.resolvedUrl("../../qml/preview/harbor.jpg") : ""
                    sourceSize: Qt.size(96, 64)
                    asynchronous: true
                    fillMode: Image.PreserveAspectCrop
                }

                Text {
                    anchors.centerIn: parent
                    visible: !thumbnail.visible
                    text: "Entity " + node.index
                    color: "white"
                }

                TapHandler {
                    onTapped: root.selectedNode = node.index
                }
            }
        }
    }

    TestCase {
        name: "GraphShapesProbe"
        when: windowShown

        function test_boundedGraph() {
            compare(nodes.count, 60)
            compare(edges.count, 120)
            tryCompare(findChild(nodes.itemAt(42), "thumbnail42"), "status", Image.Ready)
            mouseClick(nodes.itemAt(42))
            compare(root.selectedNode, 42)
            graph.scale = 0.75
            mouseClick(nodes.itemAt(19))
            compare(root.selectedNode, 19)
        }
    }
}
