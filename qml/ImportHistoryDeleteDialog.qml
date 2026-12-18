pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import "google-accounts.js" as GoogleAccounts

Dialog {
    id: root

    property var target: null
    signal deleteConfirmed(string id)

    objectName: "deleteImportHistoryDialog"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 440
    padding: 20
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: qsTr("Delete import history entry?")

    onEnabledChanged: {
        if (!enabled && visible)
            close()
    }
    onOpened: keepEntry.forceActiveFocus()
    onAccepted: {
        if (enabled && target)
            deleteConfirmed(target.id)
    }

    JobText { id: words }

    contentItem: Label {
        text: (root.target?.actions?.cancel
            ? qsTr("Delete the history entry for %1 (%2). Imported photos and videos stay in the library. You can still find this import in Jobs.")
            : qsTr("Delete the history entry for %1 (%2). Imported photos and videos stay in the library."))
            .arg(GoogleAccounts.display(root.target?.account))
            .arg(words.when(root.target?.started ?? root.target?.created))
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    footer: DialogButtonBox {
        padding: 12

        ShellButton {
            id: keepEntry
            objectName: "keepImportHistoryEntry"
            text: qsTr("Cancel")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        ShellButton {
            objectName: "confirmDeleteImportHistory"
            text: qsTr("Delete")
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
