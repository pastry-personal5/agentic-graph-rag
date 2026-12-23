pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// A possible move or copy: both sides, why they match, and the owner's choice.
ColumnLayout {
    id: root

    required property var match
    required property var source
    required property var destination
    required property string reason
    required property bool several
    required property bool selected
    required property bool available
    signal selectionRequested(bool chosen)
    signal decided(string decision)

    readonly property string pairName: qsTr("%1 to %2").arg(source.account).arg(destination.account)

    spacing: 8

    GridLayout {
        Layout.fillWidth: true
        columns: root.width >= 520 ? 2 : 1
        columnSpacing: 16
        rowSpacing: 8

        TransferSide {
            objectName: "transferSource"
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            Layout.alignment: Qt.AlignTop
            photo: root.source
            role: qsTr("From")
        }
        TransferSide {
            objectName: "transferDestination"
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            Layout.alignment: Qt.AlignTop
            photo: root.destination
            role: qsTr("To")
        }
    }

    Label {
        objectName: "transferEvidence"
        Layout.fillWidth: true
        text: {
            const parts = [root.reason]
            if (root.match.evidence !== "identical" && root.source.kind === "photo")
                parts.push(typeof root.match.similarity === "number"
                    ? qsTr("Visual similarity: %1").arg(root.match.similarity.toFixed(3)) : qsTr("Not indexed"))
            if (!root.match.clear)
                parts.push(root.several ? qsTr("Several items could match. Check each one.") : qsTr("Check this match."))
            return parts.join(" · ")
        }
        wrapMode: Text.WordWrap
        color: palette.placeholderText
    }

    Flow {
        Layout.fillWidth: true
        spacing: 8

        ShellCheckBox {
            objectName: "selectTransfer"
            visible: root.match.clear
            enabled: root.available
            text: qsTr("Clear match")
            checked: root.selected
            Accessible.name: qsTr("Select clear match, %1").arg(root.pairName)
            onToggled: root.selectionRequested(checked)
        }
        ShellButton {
            objectName: "moveTransfer"
            enabled: root.available
            text: qsTr("Move")
            Accessible.name: qsTr("Move, %1").arg(root.pairName)
            onClicked: root.decided("move")
        }
        ShellButton {
            objectName: "copyTransfer"
            enabled: root.available
            text: qsTr("Copy")
            Accessible.name: qsTr("Copy, %1").arg(root.pairName)
            onClicked: root.decided("copy")
        }
        ShellButton {
            objectName: "distinctTransfer"
            enabled: root.available
            text: qsTr("Not a match")
            Accessible.name: qsTr("Not a match, %1").arg(root.pairName)
            onClicked: root.decided("distinct")
        }
    }
}
