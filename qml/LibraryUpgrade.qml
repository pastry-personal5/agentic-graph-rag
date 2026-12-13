pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Explains the offline backup that a schema upgrade needs, then runs it.
ScrollView {
    id: root

    required property string queueState
    required property string upgradeError
    /// Shown as "endpoint · database".
    required property string target
    property string backup: "[]"
    readonly property string backupName: (JSON.parse(backup)[0] ?? "").split("/").pop()
    readonly property bool upgrading: queueState === "upgrading"
    readonly property string database: target.split(" · ")[1] ?? "neo4j"
    readonly property string commands: "neo4j stop\n"
        + "mkdir -p -m 700 \"$HOME/neo4j-backup\"\n"
        + "neo4j-admin database dump " + database + " --to-path=\"$HOME/neo4j-backup\"\n"
        + "chmod 600 \"$HOME/neo4j-backup/" + database + ".dump\"\n"
        + "neo4j start"
    /// The last problem was about a backup that is no longer chosen.
    property bool replaced: false
    signal backupRequested()
    signal upgradeRequested(string backup)

    function focusFirst(): void {
        chooseButton.forceActiveFocus()
    }

    function problem(code: string): string {
        switch (code) {
        case "":
            return ""
        case "backup_required":
            return qsTr("This file cannot be used. Choose a dump made by neo4j-admin that only you can read.")
        case "in_use":
            return qsTr("Another copy of the app is using this library. Quit it, then try again.")
        case "occupied":
            return qsTr("The database contains data or schema that the app did not create, so it was left unchanged.")
        case "storage":
            return qsTr("The app could not save its upgrade record. Check disk space and folder access, then try again.")
        default:
            return qsTr("The upgrade did not finish. Check that Neo4j is running, then try again. It continues where it stopped.")
        }
    }

    onBackupChanged: {
        owned.checked = false
        replaced = true
    }

    objectName: "libraryUpgrade"
    contentWidth: availableWidth

    Item {
        width: parent.width
        implicitHeight: content.implicitHeight + 54

        ColumnLayout {
            id: content
            x: 45
            y: 27
            width: Math.min(760, parent.width - 90)
            spacing: 20

            Label {
                text: qsTr("Upgrade library")
                font.pixelSize: 30
                font.bold: true
                Accessible.role: Accessible.Heading
            }
            Label {
                Layout.fillWidth: true
                text: qsTr("This upgrade keeps one item for each identical photo or video and lists every account that holds it. Dates and captions from each account are kept. To undo it, restore the backup. Nothing changes in Google Photos. Browse and imports need the upgrade.")
                wrapMode: Text.WordWrap
            }

            Pane {
                id: card
                Layout.fillWidth: true
                padding: 24
                background: Rectangle {
                    radius: 10
                    color: card.palette.alternateBase
                    border.color: card.palette.mid
                }

                ColumnLayout {
                    width: card.availableWidth
                    spacing: 12

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("1. Back up the library")
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Run these commands in Terminal. They stop Neo4j, save a dump that only you can read, and start Neo4j again. The app loses its connection while Neo4j is stopped. Select Retry once it is running.")
                        wrapMode: Text.WordWrap
                    }
                    TextEdit {
                        objectName: "backupCommands"
                        Layout.fillWidth: true
                        text: root.commands
                        textFormat: TextEdit.PlainText
                        readOnly: true
                        selectByMouse: true
                        activeFocusOnTab: true
                        wrapMode: TextEdit.WrapAnywhere
                        color: card.palette.text
                        selectionColor: card.palette.highlight
                        font.family: "Menlo"
                        font.pixelSize: 12
                        Accessible.name: qsTr("Backup commands")
                        KeyNavigation.priority: KeyNavigation.BeforeItem
                        KeyNavigation.tab: chooseButton
                    }

                    Label {
                        Layout.topMargin: 10
                        Layout.fillWidth: true
                        text: qsTr("2. Choose the backup")
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }
                    RowLayout {
                        spacing: 12
                        ShellButton {
                            id: chooseButton
                            objectName: "chooseBackupButton"
                            text: qsTr("Choose Backup…")
                            enabled: !root.upgrading
                            onClicked: root.backupRequested()
                        }
                        Label {
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.backupName
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                        }
                    }
                    CheckBox {
                        id: owned
                        objectName: "confirmBackup"
                        enabled: root.backupName !== "" && !root.upgrading
                        text: qsTr("This backup came from this library")
                        indicator: Rectangle {
                            x: owned.leftPadding
                            anchors.verticalCenter: parent.verticalCenter
                            implicitWidth: 18
                            implicitHeight: 18
                            radius: 4
                            color: owned.checked ? card.palette.accent : card.palette.base
                            opacity: owned.enabled ? 1 : 0.5
                            border.width: owned.activeFocus ? 2 : 1
                            border.color: owned.activeFocus ? card.palette.text : card.palette.placeholderText

                            Label {
                                anchors.centerIn: parent
                                visible: owned.checked
                                text: "✓"
                                color: "#201638"
                                font.bold: true
                                Accessible.ignored: true
                            }
                        }
                    }

                    Label {
                        objectName: "upgradeProblem"
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: root.replaced ? "" : root.problem(root.upgradeError)
                        color: "#f0cb93"
                        wrapMode: Text.WordWrap
                    }
                    RowLayout {
                        spacing: 12
                        ShellButton {
                            objectName: "upgradeLibraryButton"
                            text: qsTr("Upgrade Library")
                            highlighted: true
                            enabled: owned.checked && !root.upgrading
                            onClicked: {
                                root.replaced = false
                                root.upgradeRequested(root.backup)
                            }
                        }
                        Label {
                            visible: root.upgrading
                            text: qsTr("Upgrading the library…")
                            color: card.palette.placeholderText
                        }
                    }
                }
            }
        }
    }
}
