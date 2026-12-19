pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

Control {
    id: root

    required property var node
    required property bool selected
    required property bool focusedRoot
    required property bool forceLayout
    required property real zoom
    required property string branchState
    signal chosen
    signal detailsRequested
    signal moved(real horizontal, real vertical)
    signal expandRequested
    signal collapseRequested
    signal retryRequested
    readonly property bool media: Boolean(node.media)
    readonly property bool active: selected || mouse.hovered || activeFocus

    width: media ? 144 : 128
    height: media ? 104 : 62
    focusPolicy: Qt.TabFocus
    Accessible.role: Accessible.Button
    Accessible.name: qsTr("%1, %2").arg(GraphLabels.title(node)).arg(GraphLabels.category(node.kind))
    Accessible.onPressAction: chosen()
    Keys.onReturnPressed: detailsRequested()
    Keys.onSpacePressed: chosen()
    padding: 6

    background: Rectangle {
        radius: 8
        color: root.palette.button
        border.width: root.activeFocus || root.selected || root.focusedRoot ? 2 : 1
        border.color: root.activeFocus || root.selected ? root.palette.accent
            : root.focusedRoot ? root.palette.text : root.palette.mid
    }

    contentItem: ColumnLayout {
        spacing: 4

        Rectangle {
            visible: root.media
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: root.palette.base
            radius: 4
            clip: true

            Image {
                id: thumbnail
                anchors.fill: parent
                source: root.node.image ?? ""
                sourceSize: Qt.size(160, 160)
                asynchronous: true
                cache: false
                fillMode: Image.PreserveAspectCrop
            }

            Image {
                anchors.centerIn: parent
                visible: thumbnail.status !== Image.Ready
                width: 18
                height: 18
                source: "icons/photos.png"
                sourceSize: Qt.size(36, 36)
                Accessible.ignored: true
            }

            Label {
                anchors.left: parent.left
                anchors.bottom: parent.bottom
                anchors.margins: 4
                visible: root.node.kind === "video"
                text: "▶"
                color: "#ffffff"
                font.pixelSize: 11
                background: Rectangle { color: "#b0252330"; radius: 3 }
            }
        }

        RowLayout {
            visible: !root.media
            Layout.fillWidth: true
            spacing: 6

            Label {
                text: GraphLabels.icon(root.node.kind)
                color: GraphLabels.tint(root.node.kind)
                font.pixelSize: 15
            }
            Label {
                Layout.fillWidth: true
                text: GraphLabels.category(root.node.kind)
                color: root.palette.placeholderText
                font.pixelSize: 11
                elide: Text.ElideRight
            }
        }

        Label {
            Layout.fillWidth: true
            text: GraphLabels.title(root.node)
            textFormat: Text.PlainText
            elide: Text.ElideRight
            horizontalAlignment: root.media ? Text.AlignHCenter : Text.AlignLeft
            font.pixelSize: 12
            maximumLineCount: root.media ? 1 : 2
            wrapMode: root.media ? Text.NoWrap : Text.Wrap
        }
    }

    HoverHandler { id: mouse }

    MouseArea {
        anchors.fill: parent
        onClicked: root.chosen()
        onDoubleClicked: root.detailsRequested()
    }

    DragHandler {
        id: drag
        target: null
        enabled: root.forceLayout
        property point offset: Qt.point(0, 0)
        onActiveTranslationChanged: if (active) offset = Qt.point(activeTranslation.x / root.zoom, activeTranslation.y / root.zoom)
        onActiveChanged: {
            if (active) {
                offset = Qt.point(0, 0)
            } else if (offset.x !== 0 || offset.y !== 0) {
                root.moved(offset.x, offset.y)
            }
        }
    }

    transform: Translate {
        x: drag.active ? drag.offset.x : 0
        y: drag.active ? drag.offset.y : 0
    }

    Label {
        visible: root.focusedRoot
        anchors.bottom: parent.top
        anchors.left: parent.left
        anchors.leftMargin: 5
        text: qsTr("Root")
        font.pixelSize: 11
        color: root.palette.placeholderText
    }

    Row {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.topMargin: -14 / root.zoom
        transformOrigin: Item.TopRight
        scale: 1 / root.zoom
        visible: root.active && (root.node.expand || root.node.collapse || root.branchState === "failed")
        spacing: 3
        ShellButton {
            compact: true
            width: 30
            height: 30
            visible: root.node.expand || root.branchState === "failed"
            enabled: root.branchState !== "loading"
            text: root.branchState === "failed" ? "↻" : "+"
            Accessible.name: root.branchState === "failed" ? qsTr("Retry expansion of %1").arg(GraphLabels.title(root.node)) : qsTr("Expand %1").arg(GraphLabels.title(root.node))
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            onClicked: root.branchState === "failed" ? root.retryRequested() : root.expandRequested()
        }
        ShellButton {
            compact: true
            width: 30
            height: 30
            visible: Boolean(root.node.collapse)
            text: "−"
            Accessible.name: qsTr("Collapse %1").arg(GraphLabels.title(root.node))
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            onClicked: root.collapseRequested()
        }
    }
}
