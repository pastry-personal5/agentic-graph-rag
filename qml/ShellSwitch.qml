pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

Switch {
    id: root

    // Fusion draws a disabled switch like an enabled one.
    opacity: enabled ? 1 : 0.5

    indicator: Rectangle {
        x: root.leftPadding
        y: (root.height - height) / 2
        implicitWidth: 34
        implicitHeight: 20
        radius: 10
        color: root.checked ? root.palette.accent : root.palette.button
        border.width: root.visualFocus ? 2 : 1
        border.color: root.checked || root.visualFocus ? root.palette.accent : root.palette.placeholderText

        Rectangle {
            x: root.visualPosition * (parent.width - width - 6) + 3
            anchors.verticalCenter: parent.verticalCenter
            width: 14
            height: 14
            radius: 7
            color: root.checked ? "#201638" : root.palette.placeholderText
        }
    }
}
