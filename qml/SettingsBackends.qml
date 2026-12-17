pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var view
    required property var controller
    required property color mutedText
    required property color separatorColor
    /// Opens the folder picker and returns a JSON list of paths.
    required property var chooseFolder

    /// The row whose Type selector takes focus, set after Add Backend.
    property string focusId: ""

    /// Backend types and their behavior, from the controller.
    readonly property var types: view.types ?? []

    function typeInfo(type: string): var {
        return types.find(entry => entry.value === type) ?? ({})
    }

    function typeLabel(type: string): string {
        return typeInfo(type).label ?? ""
    }

    function errorText(code: string): string {
        switch (code) {
        case "alias_empty": return qsTr("Enter an alias.")
        case "alias_too_long": return qsTr("Use at most 32 characters.")
        case "alias_characters": return qsTr("Use only letters, digits, underscores, and hyphens.")
        case "alias_duplicate": return qsTr("Another backend uses this alias.")
        case "home_empty": return qsTr("Enter the profile folder.")
        case "home_relative": return qsTr("Enter a full path that starts with / or ~/.")
        case "home_missing": return qsTr("This folder does not exist.")
        case "home_not_folder": return qsTr("This path is not a folder.")
        case "listing": return qsTr("Listing models…")
        case "list_unavailable": return qsTr("The backend did not list its models. Check that it is installed, running, and signed in.")
        case "list_invalid_profile": return qsTr("The backend could not start with this profile. Check that its command is installed and the profile folder is readable.")
        default: return ""
        }
    }

    function testText(code: string): string {
        switch (code) {
        case "": return ""
        case "testing": return qsTr("Testing…")
        case "ok": return qsTr("The backend answered.")
        case "choose_model": return qsTr("Choose a model for a task, or wait for the model list.")
        case "timeout": return qsTr("The backend did not answer in time.")
        case "authentication": return qsTr("The backend is not signed in.")
        case "model": return qsTr("The model is unavailable.")
        case "connection": return qsTr("The backend could not be reached.")
        case "rate_limited": return qsTr("The backend is rate limited.")
        case "invalid_profile": return qsTr("The backend's command or profile is unavailable.")
        default: return qsTr("The test failed.")
        }
    }

    spacing: 8

    ShellButton {
        objectName: "addBackendButton"
        text: qsTr("Add Backend")
        icon.source: "qrc:/qt/qml/AgenticGraphRag/qml/icons/add.png"
        onClicked: {
            root.focusId = ""
            root.focusId = root.controller?.addBackend() ?? ""
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: rows.count > 0
        spacing: 10

        Label { objectName: "typeHeader"; text: qsTr("Type"); color: root.mutedText; Layout.preferredWidth: 300 }
        Label { text: qsTr("Alias"); color: root.mutedText; Layout.preferredWidth: 180 }
        Label { text: qsTr("Profile Home"); color: root.mutedText; Layout.fillWidth: true }
        Item { Layout.preferredWidth: 36 + 10 + 36 }
    }

    OllamaSettingsSheet {
        id: ollamaSheet
        controller: root.controller
        mutedText: root.mutedText
        defaults: root.typeInfo("ollama")
    }

    OmlxSettingsSheet {
        id: omlxSheet
        controller: root.controller
        mutedText: root.mutedText
        defaults: root.typeInfo("omlx")
    }

    Repeater {
        id: rows
        // A count keeps the rows, and their focus, across view updates.
        model: root.view.backends.length

        delegate: ColumnLayout {
            id: row

            required property int index
            readonly property var backend: root.view.backends[index] ?? ({})
            readonly property string name: backend.savedAlias ?? backend.alias ?? ""
            readonly property string homeHint: root.typeInfo(backend.type).homeHint ?? ""
            readonly property bool hasHome: homeHint !== ""

            Layout.fillWidth: true
            spacing: 4

            readonly property bool focusRequested: backend.id === root.focusId
            onFocusRequestedChanged: {
                if (focusRequested)
                    typeBox.forceActiveFocus()
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                ComboBox {
                    id: typeBox
                    objectName: "typeBox"
                    Layout.preferredWidth: 300
                    model: root.types
                    textRole: "label"
                    valueRole: "value"
                    currentIndex: root.types.findIndex(entry => entry.value === row.backend.type)
                    Accessible.name: qsTr("Type of backend %1").arg(row.name)
                    onActivated: root.controller?.setType(row.backend.id, currentValue)
                }

                ShellField {
                    objectName: "aliasField"
                    Layout.preferredWidth: 180
                    text: row.backend.alias ?? ""
                    placeholderText: qsTr("Alias")
                    Accessible.name: qsTr("Alias")
                    onTextEdited: root.controller?.setAlias(row.backend.id, text)
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    ShellField {
                        objectName: "profileHomeField"
                        Layout.fillWidth: true
                        visible: row.hasHome
                        text: row.backend.profileHome ?? ""
                        placeholderText: row.homeHint
                        Accessible.name: qsTr("Profile home of backend %1").arg(row.name)
                        Accessible.description: text
                        onEditingFinished: {
                            if (text !== row.backend.profileHome)
                                root.controller?.setProfileHome(row.backend.id, text)
                        }
                    }

                    ShellButton {
                        id: folderButton
                        objectName: "chooseFolderButton"
                        visible: row.hasHome
                        implicitWidth: 36
                        icon.source: "qrc:/qt/qml/AgenticGraphRag/qml/icons/folder.png"
                        Accessible.name: qsTr("Choose Folder…")
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("Choose Folder…")
                        onClicked: {
                            const chosen = JSON.parse(root.chooseFolder())
                            if (chosen.length === 1)
                                root.controller?.setProfileHome(row.backend.id, chosen[0])
                            forceActiveFocus()
                        }
                    }

                    Item {
                        Layout.fillWidth: true
                        visible: !row.hasHome
                    }
                }

                ShellButton {
                    objectName: "testBackendButton"
                    text: qsTr("Test Backend")
                    enabled: row.backend.saved === true && row.backend.test !== "testing"
                    Accessible.name: qsTr("Test backend %1").arg(row.name)
                    onClicked: root.controller?.testBackend(row.backend.id)
                }

                ShellButton {
                    objectName: "removeBackendButton"
                    implicitWidth: 36
                    icon.source: "qrc:/qt/qml/AgenticGraphRag/qml/icons/remove.png"
                    Accessible.name: row.name !== "" ? qsTr("Remove backend %1").arg(row.name) : qsTr("Remove Backend")
                    ToolTip.visible: hovered
                    ToolTip.text: qsTr("Remove Backend")
                    onClicked: root.controller?.removeBackend(row.backend.id)
                }

                ShellButton {
                    id: moreButton
                    objectName: "moreButton"
                    visible: row.backend.type === "ollama" || row.backend.type === "omlx"
                    implicitWidth: 36
                    text: "⋯"
                    enabled: row.backend.saved === true
                    Accessible.name: qsTr("More actions for backend %1").arg(row.name)
                    ToolTip.visible: hovered
                    ToolTip.text: qsTr("More")
                    // Right-aligned, because the button sits at the window's right edge.
                    onClicked: moreMenu.popup(moreButton, moreButton.width - moreMenu.width, moreButton.height)

                    Menu {
                        id: moreMenu
                        objectName: "moreMenu"

                        MenuItem {
                            objectName: "backendSettingsItem"
                            text: qsTr("Settings…")
                            onTriggered: {
                                if (row.backend.type === "omlx")
                                    omlxSheet.show(row.backend)
                                else
                                    ollamaSheet.show(row.backend)
                            }
                        }
                    }
                }

                Item {
                    Layout.preferredWidth: 36
                    visible: !moreButton.visible
                }
            }

            Repeater {
                model: [row.backend.aliasError, row.backend.homeError, row.backend.listing]
                    .filter(code => (code ?? "") !== "")

                delegate: Label {
                    required property string modelData
                    objectName: "backendError"
                    Layout.fillWidth: true
                    text: root.errorText(modelData)
                    color: modelData === "listing" ? root.mutedText : "#ff8a8a"
                    wrapMode: Text.WordWrap
                }
            }

            Label {
                objectName: "testResult"
                Layout.fillWidth: true
                visible: text !== ""
                text: root.testText(row.backend.test ?? "")
                color: row.backend.test === "ok" || row.backend.test === "testing" ? root.mutedText : "#ff8a8a"
                wrapMode: Text.WordWrap
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: 4
                implicitHeight: 1
                color: root.separatorColor
            }
        }
    }
}
