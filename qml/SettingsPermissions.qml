pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property var view
    required property var controller
    required property color mutedText
    required property color separatorColor
    required property var typeLabel

    function grants(type: string): string {
        return view.types.find(entry => entry.value === type)?.grants ?? "none"
    }

    readonly property var rows: view.backends.filter(backend => backend.saved && grants(backend.type) !== "none")
    /// Types whose own tools the app can't limit.
    readonly property var unlimited: rows.filter(backend => grants(backend.type) === "required")
        .map(backend => typeLabel(backend.type))
        .filter((label, index, labels) => labels.indexOf(label) === index)

    Layout.fillWidth: true
    padding: 16
    background: Rectangle {
        radius: 10
        color: root.palette.base
        border.width: 1
        border.color: root.separatorColor
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 10

        Label {
            text: qsTr("Backend permissions")
            font.bold: true
            font.pixelSize: 15
            Accessible.role: Accessible.Heading
        }

        Label {
            Layout.fillWidth: true
            text: qsTr("Read files lets the backend read any file your macOS account can open, including files outside the library. Run commands lets it run programs as your account, which can change or delete files and use the network.")
            color: root.mutedText
            wrapMode: Text.WordWrap
        }

        Label {
            objectName: "unlimitedToolsWarning"
            Layout.fillWidth: true
            visible: root.unlimited.length > 0
            text: qsTr("%1 decides on its own whether to read files, run commands, or use the network, and the app can't limit it. Its tasks run only after you turn on both permissions for it.").arg(root.unlimited.join(", "))
            color: "#ffb86b"
            wrapMode: Text.WordWrap
        }

        Label {
            visible: root.rows.length === 0
            text: qsTr("Add a backend that can read files or run commands to set its permissions.")
            color: root.mutedText
        }

        RowLayout {
            visible: root.rows.length > 0
            Layout.fillWidth: true
            spacing: 10

            Label { text: qsTr("Backend"); color: root.mutedText; Layout.fillWidth: true }
            Label { text: qsTr("Read files"); color: root.mutedText; Layout.preferredWidth: 130 }
            Label { text: qsTr("Run commands"); color: root.mutedText; Layout.preferredWidth: 130 }
        }

        Repeater {
            model: root.rows.length

            delegate: RowLayout {
                id: row

                required property int index
                readonly property var backend: root.rows[index]

                Layout.fillWidth: true
                spacing: 10

                Label {
                    Layout.fillWidth: true
                    text: qsTr("%1 (%2)").arg(row.backend.savedAlias).arg(root.typeLabel(row.backend.type))
                }

                ShellCheckBox {
                    objectName: "readFilesBox"
                    Layout.preferredWidth: 130
                    checked: row.backend.readFiles
                    Accessible.name: qsTr("Read files for %1").arg(row.backend.savedAlias)
                    onToggled: root.controller?.setReadFiles(row.backend.id, checked)
                }

                ShellCheckBox {
                    objectName: "runCommandsBox"
                    Layout.preferredWidth: 130
                    checked: row.backend.runCommands
                    Accessible.name: qsTr("Run commands for %1").arg(row.backend.savedAlias)
                    onToggled: root.controller?.setRunCommands(row.backend.id, checked)
                }
            }
        }
    }
}
