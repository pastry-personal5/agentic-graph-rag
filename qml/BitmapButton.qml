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
    property alias tip: tip

    ToolTip {
        id: tip

        visible: root.hovered && !root.down
        delay: 600
        text: root.text
        // The text can hold a web page's title, so never read it as markup.
        contentItem: Text {
            text: tip.text
            textFormat: Text.PlainText
            font: tip.font
            wrapMode: Text.Wrap
            color: tip.palette.toolTipText
        }
    }

    background: Rectangle {
        radius: 6
        color: root.down ? root.palette.highlight : root.hovered ? root.palette.dark : "transparent"
        border.width: root.activeFocus ? 2 : 0
        border.color: root.palette.accent
    }
}
