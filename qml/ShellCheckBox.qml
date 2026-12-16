pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

CheckBox {
    id: root

    indicator: Rectangle {
        x: root.leftPadding
        y: (root.height - height) / 2
        implicitWidth: 18
        implicitHeight: 18
        radius: 4
        color: root.checked ? root.palette.accent : root.palette.button
        border.width: root.visualFocus ? 2 : 1
        border.color: root.checked || root.visualFocus ? root.palette.accent : root.palette.placeholderText

        Text {
            anchors.centerIn: parent
            visible: root.checked
            text: "✓"
            color: "#201638"
            font.pixelSize: 13
            font.bold: true
            Accessible.ignored: true
        }
    }
}
