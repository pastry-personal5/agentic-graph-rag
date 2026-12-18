pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

Item {
    id: root

    required property string destination
    /// Fixed-width strip at the leading edge, such as the Browse view bar.
    property Component sideBar
    /// Resizable pane after the side bar, such as the capture date tree.
    property Component sidePanel
    property Component listContent
    property Component destinationContent
    readonly property bool hasList: listContent !== null
    readonly property bool hasSidePanel: sidePanel !== null
    readonly property real contentMinimum: 520
    readonly property real sideBarWidth: (sideBarLoader.item as Item)?.implicitWidth ?? 0
    readonly property real sideMinimum: 160
    readonly property real sideMaximum: Math.max(sideMinimum, Math.min(320,
        width - contentMinimum - sideBarWidth - sideDivider.implicitWidth
        - (hasList ? listWidth + divider.implicitWidth : 0)))
    readonly property real sideWidth: Math.min(sideMaximum, requestedWidths[destination + ".side"] ?? 200)
    readonly property real listMinimum: 220
    readonly property real listMaximum: Math.max(listMinimum, width - contentMinimum - divider.implicitWidth
        - sideBarWidth - (hasSidePanel ? sideMinimum + sideDivider.implicitWidth : 0))
    readonly property real listWidth: Math.min(listMaximum, requestedWidths[destination] ?? 340)
    // JSON, so the saved layout can store it as a plain string.
    property string widths: "{}"
    readonly property var requestedWidths: JSON.parse(widths)
    readonly property alias listItem: listLoader.item
    readonly property alias contentItem: contentLoader.item
    readonly property alias sideBarItem: sideBarLoader.item
    readonly property alias sidePanelItem: sidePanelLoader.item

    function saveWidth(key: string, width: real): void {
        widths = JSON.stringify(Object.assign({}, requestedWidths, {[key]: width}))
    }

    function resizeList(requestedWidth: real): void {
        saveWidth(destination, Math.max(listMinimum, Math.min(listMaximum, requestedWidth)))
    }

    function resizeSide(requestedWidth: real): void {
        saveWidth(destination + ".side", Math.max(sideMinimum, Math.min(sideMaximum, requestedWidth)))
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Loader {
            id: sideBarLoader
            objectName: "sideBar"
            visible: active
            active: root.sideBar !== null
            Layout.preferredWidth: root.sideBarWidth
            Layout.fillHeight: true
            sourceComponent: root.sideBar
        }

        Rectangle {
            visible: root.hasSidePanel
            Layout.preferredWidth: root.sideWidth
            Layout.fillHeight: true
            color: palette.base

            Loader {
                id: sidePanelLoader
                objectName: "sidePanel"
                anchors.fill: parent
                active: root.hasSidePanel
                sourceComponent: root.sidePanel
            }
        }

        ResizeDivider {
            id: sideDivider
            objectName: "sideDivider"
            visible: root.hasSidePanel
            enabled: visible
            implicitWidth: 10
            Layout.fillHeight: true
            verticalResize: false
            from: root.sideMinimum
            to: root.sideMaximum
            value: root.sideWidth
            Accessible.name: qsTr("Resize side pane")
            onResized: requestedSize => root.resizeSide(requestedSize)
        }

        Rectangle {
            visible: root.hasList
            Layout.preferredWidth: root.listWidth
            Layout.fillHeight: true
            color: palette.base

            Loader {
                id: listLoader
                objectName: "listPane"
                anchors.fill: parent
                active: root.hasList
                sourceComponent: root.listContent
            }
        }

        ResizeDivider {
            id: divider
            objectName: "listDivider"
            visible: root.hasList
            enabled: visible
            implicitWidth: 10
            Layout.fillHeight: true
            verticalResize: false
            from: root.listMinimum
            to: root.listMaximum
            value: root.listWidth
            Accessible.name: qsTr("Resize list pane")
            onResized: requestedSize => root.resizeList(requestedSize)
        }

        Loader {
            id: contentLoader
            objectName: "contentPane"
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: root.destinationContent
        }
    }
}
