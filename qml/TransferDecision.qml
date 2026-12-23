pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// A recorded decision, with **Undo**.
ColumnLayout {
    id: root

    required property var decision
    required property bool selected
    required property bool available
    signal selectionRequested(bool chosen)
    signal undoRequested()

    readonly property string title: decision.decision === "move" ? qsTr("Move")
        : decision.decision === "copy" ? qsTr("Copy") : qsTr("Not a match")

    spacing: 8

    JobText { id: words }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        ShellCheckBox {
            objectName: "selectDecision"
            Layout.fillWidth: true
            enabled: root.available
            text: qsTr("%1 · %2").arg(root.title).arg(words.when(root.decision.time))
            checked: root.selected
            Accessible.name: qsTr("Select decision, %1").arg(text)
            onToggled: root.selectionRequested(checked)
        }
        ShellButton {
            objectName: "undoDecision"
            enabled: root.available
            text: qsTr("Undo")
            Accessible.name: qsTr("Undo %1").arg(root.title)
            onClicked: root.undoRequested()
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: root.width >= 520 ? 2 : 1
        columnSpacing: 16
        rowSpacing: 8

        TransferSide {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            Layout.alignment: Qt.AlignTop
            photo: root.decision.source
            role: qsTr("From")
        }
        TransferSide {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            Layout.alignment: Qt.AlignTop
            photo: root.decision.destination
            role: qsTr("To")
        }
    }

    Label {
        objectName: "decisionSeenAgain"
        Layout.fillWidth: true
        visible: root.decision.seenAgain && root.decision.decision === "move"
        text: qsTr("Seen again in %1").arg(GoogleAccounts.display(root.decision.source.account))
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: "#f0cb93"
    }
}
