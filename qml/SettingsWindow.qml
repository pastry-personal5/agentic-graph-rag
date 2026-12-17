pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScaffoldWindow {
    id: root

    objectName: "settingsWindow"
    title: qsTr("Settings")
    visible: false
    property int selectedCategory: 0
    /// Saves Settings and publishes its view as JSON. Absent in previews.
    property var controller: null
    /// Opens the folder picker and returns a JSON list of paths.
    property var chooseFolder: () => "[]"
    readonly property var view: controller ? JSON.parse(controller.view)
        : ({file: "unavailable", callLimit: "10000", callLimitError: "", throttle: "0", throttleError: "", types: [], backends: [], tasks: []})
    readonly property var categories: [
        {id: "generalSettings", label: qsTr("General"), icon: "general"},
        {id: "backendSettings", label: qsTr("AI backends"), icon: "backends"},
        {id: "webSettings", label: qsTr("Web search"), icon: "web"},
        {id: "shortcutSettings", label: qsTr("Keyboard Shortcuts"), icon: "keyboard"}
    ]

    function open(): void {
        if (!visible) {
            controller?.open()
            show()
            sidebar.focusSelection()
        }
        raise()
        requestActivate()
    }

    onClosing: controller?.close()

    function fileText(code: string): string {
        switch (code) {
        case "unreadable": return qsTr("The saved settings could not be read, so defaults are shown. Your next valid change replaces them.")
        case "newer": return qsTr("These settings were saved by a newer version of the app. They are shown as defaults and changes are not saved.")
        case "busy": return qsTr("The saved settings cannot be opened right now. They may be in use by another copy of the app. Defaults are shown and changes are not saved. Close Settings and open it again to retry.")
        case "save_failed": return qsTr("The last change could not be saved. The previous settings are kept.")
        case "unavailable": return qsTr("Settings are unavailable in this window.")
        default: return ""
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Layout.preferredWidth: 240
            Layout.fillHeight: true
            color: root.sidebarSurface

            Rectangle {
                anchors.right: parent.right
                width: 1
                height: parent.height
                color: root.separatorColor
            }

            Sidebar {
                id: sidebar
                anchors.fill: parent
                anchors.margins: 12
                entries: root.categories
                selectedIndex: root.selectedCategory
                accessibleLabel: qsTr("Settings categories")
                onChosen: index => root.selectedCategory = index
            }
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth

            ColumnLayout {
                width: parent.width
                spacing: 10

                Label {
                    Layout.topMargin: 26
                    Layout.leftMargin: 26
                    text: root.categories[root.selectedCategory].label
                    font.pixelSize: 21
                    font.bold: true
                    Accessible.role: Accessible.Heading
                }

                Label {
                    objectName: "settingsFileMessage"
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: root.fileText(root.view.file)
                    color: "#ffb86b"
                    wrapMode: Text.WordWrap
                }

                SettingsGeneral {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory === 0
                    view: root.view
                    controller: root.controller
                    mutedText: root.mutedText
                }

                ColumnLayout {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.bottomMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory === 1
                    spacing: 18

                    SettingsBackends {
                        id: backends
                        Layout.fillWidth: true
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                        chooseFolder: root.chooseFolder
                    }

                    SettingsTasks {
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                        typeLabel: backends.typeLabel
                    }

                    SettingsPermissions {
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                        typeLabel: backends.typeLabel
                    }

                    SettingsThrottling {
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                    }
                }

                Label {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory > 1
                    text: qsTr("Controls for this category will be available in a later milestone.")
                    color: root.mutedText
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
