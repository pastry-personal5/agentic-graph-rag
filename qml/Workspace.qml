pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

Item {
    id: root

    required property string destination
    property Component listContent
    property Component destinationContent
    readonly property bool hasList: listContent !== null
    readonly property real listMinimum: 220
    readonly property real listMaximum: Math.max(listMinimum, width - 520 - divider.implicitWidth)
    readonly property real listWidth: Math.min(listMaximum, requestedWidths[destination] ?? 340)
    // JSON, so the saved layout can store it as a plain string.
    property string widths: "{}"
    readonly property var requestedWidths: JSON.parse(widths)
    readonly property alias listItem: listLoader.item
    readonly property alias contentItem: contentLoader.item

    function resizeList(requestedWidth: real): void {
        const width = Math.max(listMinimum, Math.min(listMaximum, requestedWidth))
        widths = JSON.stringify(Object.assign({}, requestedWidths, {[destination]: width}))
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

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
