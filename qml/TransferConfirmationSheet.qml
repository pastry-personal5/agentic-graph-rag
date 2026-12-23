pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Records a batch of clear matches as moves or copies, or undoes decisions.
Dialog {
    id: root

    /// The frozen batch: undo, count and corrected.
    required property var batch
    required property string from
    required property string to
    property var choice: null
    signal decided(string decision)
    signal canceled()

    objectName: "transferConfirmationSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: Math.min(520, parent.width - 32)
    padding: 20
    modal: true
    popupType: Popup.Item
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: batch.undo ? (batch.count === 1 ? qsTr("Undo 1 decision?") : qsTr("Undo %L1 decisions?").arg(batch.count))
        : batch.count === 1 ? qsTr("Confirm 1 clear match?") : qsTr("Confirm %L1 clear matches?").arg(batch.count)

    onOpened: cancelButton.forceActiveFocus()
    onClosed: {
        if (choice === null)
            canceled()
        else
            decided(choice)
    }

    component Choice: ShellButton {
        property string decision

        DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
    }

    component Note: Label {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    contentItem: ColumnLayout {
        spacing: 12

        Note {
            objectName: "transferAccounts"
            text: qsTr("From: %1").arg(root.from) + "\n" + qsTr("To: %1").arg(root.to)
            font.weight: Font.DemiBold
        }
        Note {
            visible: root.batch.undo
            text: qsTr("Items that these decisions hid become current again. The decisions stay in the movement history, and the matches return to the list.")
        }
        Note {
            visible: !root.batch.undo
            text: qsTr("Move: the items left the first account. Their records there become historical, and every view hides them by default.")
        }
        Note {
            visible: !root.batch.undo
            text: qsTr("Copy: both accounts keep the items.")
        }
        Note {
            objectName: "transferCorrections"
            visible: root.batch.corrected > 0
            text: root.batch.corrected === 1
                ? qsTr("1 source has your corrections. They stay on that record.")
                : qsTr("%L1 sources have your corrections. They stay on those records.").arg(root.batch.corrected)
        }
        Note {
            visible: !root.batch.undo
            text: qsTr("Nothing changes in Google Photos. You can undo these decisions later.")
            color: palette.placeholderText
        }
    }

    footer: DialogButtonBox {
        padding: 12
        // The box reports the click before it closes the sheet.
        onClicked: button => root.choice = (button as Choice)?.decision ?? null
        // Return chooses the default button, Cancel, as in a macOS sheet.
        Keys.onReturnPressed: root.reject()
        Keys.onEnterPressed: root.reject()

        ShellButton {
            id: cancelButton
            objectName: "cancelTransfers"
            text: qsTr("Cancel")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        Repeater {
            model: root.batch.undo ? ["undo"] : ["copy", "move"]

            delegate: Choice {
                required property string modelData

                objectName: modelData + "Transfers"
                decision: modelData
                text: modelData === "undo" ? qsTr("Undo") : modelData === "copy" ? qsTr("Copy") : qsTr("Move")
            }
        }
    }
}
