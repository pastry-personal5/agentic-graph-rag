pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

BitmapButton {
    id: root

    required property string helpText
    readonly property alias popup: help
    signal opening()

    implicitWidth: 26
    implicitHeight: 26
    icon.source: "icons/info.png"
    icon.width: 15
    icon.height: 15
    onClicked: {
        if (help.visible) {
            help.close()
        } else {
            root.opening()
            help.open()
        }
    }

    Popup {
        id: help
        objectName: root.objectName + "Popup"
        x: -12
        y: root.height + 6
        width: 320
        padding: 16
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent

        background: Rectangle {
            radius: 10
            color: help.palette.alternateBase
            border.color: help.palette.mid
        }

        contentItem: Label {
            text: root.helpText
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
        }
    }
}
