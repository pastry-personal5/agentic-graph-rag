import QtQuick
import QtQuick.Controls.Fusion

ItemDelegate {
    id: root

    required property int index
    required property string modelData

    text: root.modelData
    focusPolicy: Qt.NoFocus
    Accessible.name: root.text
    Accessible.role: Accessible.Button
    Accessible.description: root.highlighted ? qsTr("Selected") : ""
    Accessible.selectable: true
    Accessible.selected: root.highlighted

    contentItem: Text {
        text: root.text
        textFormat: Text.PlainText
        font {
            family: root.font.family
            pointSize: root.font.pointSize
            bold: root.highlighted
        }
        color: root.highlighted ? root.palette.highlightedText : root.palette.text
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
        Accessible.ignored: true
    }
}
