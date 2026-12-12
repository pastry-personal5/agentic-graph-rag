pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ItemDelegate {
    id: root

    required property int index
    required property string modelData
    property string thumbnail
    property bool keyboardSelection: false

    text: root.modelData
    focusPolicy: Qt.NoFocus
    implicitHeight: root.thumbnail ? 65 : 36
    padding: 7
    Accessible.name: root.text
    Accessible.role: Accessible.Button
    Accessible.description: root.highlighted ? qsTr("Selected") : ""
    Accessible.selectable: true
    Accessible.selected: root.highlighted

    contentItem: RowLayout {
        spacing: 11

        Image {
            visible: root.thumbnail !== ""
            Layout.preferredWidth: 62
            Layout.preferredHeight: 46
            source: root.thumbnail
            sourceSize: Qt.size(124, 92)
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            Accessible.ignored: true
        }

        Label {
            Layout.fillWidth: true
            text: root.text
            textFormat: Text.PlainText
            font.weight: Font.DemiBold
            elide: Text.ElideRight
            Accessible.ignored: true
        }
    }

    background: Rectangle {
        radius: 8
        color: root.highlighted ? root.palette.highlight : root.hovered ? root.palette.dark : "transparent"
        border.width: root.keyboardSelection ? 2 : root.highlighted ? 1 : 0
        border.color: root.keyboardSelection ? root.palette.accent : root.palette.midlight
    }
}
