pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

Dialog {
    id: root

    required property var target
    readonly property bool bulk: target?.bulk === true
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
    title: bulk ? (target.count === 1 ? qsTr("Remove 1 item from library?")
        : qsTr("Remove %L1 items from library?").arg(target.count)) : qsTr("Remove from library?")

    onOpened: cancelButton.forceActiveFocus()

    contentItem: ColumnLayout {
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            visible: (root.target?.description ?? "") !== ""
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
            visible: !root.bulk
            text: (root.target?.accounts ?? []).map(GoogleAccounts.display).join(", ")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: palette.placeholderText
        }

        Label {
            objectName: "removeElsewhere"
            Layout.fillWidth: true
            visible: root.bulk && root.target.elsewhere > 0
            wrapMode: Text.WordWrap
            text: root.target?.elsewhere === 1
                ? qsTr("1 of these items is also in other accounts and will be removed from them too.")
                : qsTr("%L1 of these items are also in other accounts and will be removed from them too.").arg(root.target?.elsewhere ?? 0)
        }

        Label {
            objectName: "removeReturns"
            Layout.fillWidth: true
            visible: (root.target?.returns ?? 0) > 0
            wrapMode: Text.WordWrap
            text: root.target?.returns === 1
                ? qsTr("This deletes the movement history too. 1 historical record becomes current again in its old account.")
                : qsTr("This deletes the movement history too. %L1 historical records become current again in their old accounts.").arg(root.target?.returns ?? 0)
        }

        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: root.bulk
                ? qsTr("Remove these items and their local information, including analysis and corrections, for every account. They stay in Google Photos. Older backups can still contain them. Removal runs as a job in Jobs, where you can stop it.")
                : qsTr("Remove the item and its local information for all listed accounts. The item stays in Google Photos. Older backups can still contain it.")
        }
    }

    footer: DialogButtonBox {
        padding: 12
        // Return chooses the default button, Cancel, as in a macOS sheet.
        Keys.onReturnPressed: root.reject()
        Keys.onEnterPressed: root.reject()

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
