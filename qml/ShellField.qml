pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

TextField {
    id: root

    implicitHeight: 41
    leftPadding: 10
    rightPadding: 10

    background: Rectangle {
        radius: 8
        color: root.palette.button
        border.width: root.activeFocus ? 2 : 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
    }
}
