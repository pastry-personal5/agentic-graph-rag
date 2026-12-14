pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Dialog {
    id: root

    required property var target
    objectName: "removeItemSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 480
    padding: 20
    modal: true
    popupType: Popup.Item
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: qsTr("Remove from library?")

    onOpened: cancelButton.forceActiveFocus()

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Image {
                visible: status === Image.Ready
                Layout.preferredWidth: 56
                Layout.preferredHeight: 56
                source: root.target?.image ?? ""
                sourceSize: Qt.size(112, 112)
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                cache: false
                Accessible.ignored: true
            }

            Label {
                Layout.fillWidth: true
                text: root.target?.description ?? ""
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                font.weight: Font.DemiBold
            }
        }

        Label {
            Layout.fillWidth: true
            text: root.target?.accounts?.join(", ") ?? ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: palette.placeholderText
        }

        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Remove the item and its local information for all listed accounts. The item stays in Google Photos. Older backups can still contain it.")
        }
    }

    footer: DialogButtonBox {
        padding: 12

        ShellButton {
            id: cancelButton
            objectName: "keepLibraryItem"
            text: qsTr("Cancel")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }

        ShellButton {
            objectName: "confirmRemoveLibraryItem"
            text: qsTr("Remove")
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
