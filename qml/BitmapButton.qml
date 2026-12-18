pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

ToolButton {
    id: root

    implicitWidth: 30
    implicitHeight: 30
    padding: 5
    display: AbstractButton.IconOnly
    icon.width: 18
    icon.height: 18
    icon.color: "transparent"
    Accessible.name: text
    ToolTip {
        visible: root.hovered && !root.down
        delay: 600
        text: root.text
    }

    background: Rectangle {
        radius: 6
        color: root.down ? root.palette.highlight : root.hovered ? root.palette.dark : "transparent"
        border.width: root.activeFocus ? 2 : 0
        border.color: root.palette.accent
    }
}
