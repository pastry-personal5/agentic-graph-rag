pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScaffoldWindow {
    id: root

    objectName: "settingsWindow"
    title: qsTr("Settings")
    visible: false
    property string selectedCategory: "importSettings"
    /// Saves Settings and publishes its view as JSON. Absent in previews.
    property var controller: null
    /// Opens the folder picker and returns a JSON list of paths.
    property var chooseFolder: () => "[]"
    readonly property var view: controller ? JSON.parse(controller.view)
        : ({file: "unavailable", callLimit: "10000", callLimitError: "", throttle: "0", throttleError: "", types: [], backends: [], catalog: [], tasks: []})
    readonly property var categories: [
        {id: "importSettings", label: qsTr("Import"), icon: "import"},
        {id: "taskSettings", label: qsTr("AI Task"), icon: "analyze"},
        {id: "backendSettings", label: qsTr("AI backends"), icon: "backends"},
        {id: "webSettings", label: qsTr("Web search"), icon: "web"},
        {id: "shortcutSettings", label: qsTr("Keyboard Shortcuts"), icon: "keyboard"}
    ]
    /// Keys belong to the shortcut editor while it records.
    readonly property bool recordingShortcut: visible && shortcutTable.recording
    readonly property int categoryIndex: categories.findIndex(entry => entry.id === selectedCategory)

    function typeLabel(type: string): string {
        return view.types.find(entry => entry.value === type)?.label ?? ""
    }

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
                selectedIndex: root.categoryIndex
                accessibleLabel: qsTr("Settings categories")
                onChosen: index => root.selectedCategory = root.categories[index].id
            }
        }

        SettingsShortcuts {
            id: shortcutTable
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            visible: root.selectedCategory === "shortcutSettings"
            controller: root.controller
            title: root.categories[root.categoryIndex]?.label ?? ""
            fileMessage: root.fileText(root.view.file)
            mutedText: root.mutedText
            separatorColor: root.separatorColor
        }

        ScrollView {
            objectName: "settingsScroll"
            visible: !shortcutTable.visible
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth

            ColumnLayout {
                width: parent.width
                spacing: 10

                Label {
                    Layout.topMargin: 26
                    Layout.leftMargin: 26
                    text: root.categories[root.categoryIndex]?.label ?? ""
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

                SettingsImport {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory === "importSettings"
                    controller: root.controller
                    view: root.view
                }

                ColumnLayout {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.bottomMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory === "taskSettings"
                    spacing: 18

                    SettingsDefaultCallLimit {
                        Layout.fillWidth: true
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                    }

                    SettingsTasks {
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                        typeLabel: root.typeLabel
                    }
                }

                ColumnLayout {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.bottomMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory === "backendSettings"
                    spacing: 18

                    SettingsBackends {
                        Layout.fillWidth: true
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                        chooseFolder: root.chooseFolder
                    }

                    SettingsPermissions {
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                        typeLabel: root.typeLabel
                    }

                    SettingsThrottling {
                        view: root.view
                        controller: root.controller
                        mutedText: root.mutedText
                        separatorColor: root.separatorColor
                    }
                }

                SettingsWeb {
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.bottomMargin: 26
                    Layout.fillWidth: true
                    visible: root.selectedCategory === "webSettings"
                    controller: root.controller
                    view: root.view
                    mutedText: root.mutedText
                    separatorColor: root.separatorColor
                }
            }
        }
    }
}
