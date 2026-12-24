import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

// A credit or source with a button that opens its website.
RowLayout {
    id: root

    required property string label
    required property string url
    property string buttonName: ""
    property string labelName: ""
    signal openRequested(string url, Item button)

    spacing: 4

    Label {
        objectName: root.labelName
        Layout.fillWidth: true
        Layout.maximumWidth: Math.ceil(implicitWidth)
        text: root.label
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: palette.placeholderText
        font.pixelSize: 11
    }

    BitmapButton {
        id: button

        objectName: root.buttonName
        implicitWidth: 24
        implicitHeight: 24
        text: qsTr("Open website for %1").arg(root.label)
        icon.source: "icons/external_link.png"
        icon.width: 14
        icon.height: 14
        onClicked: root.openRequested(root.url, button)
    }
}
