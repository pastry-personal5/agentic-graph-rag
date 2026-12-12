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
    readonly property var categories: [
        {id: "generalSettings", label: qsTr("General"), icon: "general"},
        {id: "backendSettings", label: qsTr("AI backends"), icon: "backends"},
        {id: "webSettings", label: qsTr("Web search"), icon: "web"},
        {id: "shortcutSettings", label: qsTr("Keyboard Shortcuts"), icon: "keyboard"}
    ]

    function open(): void {
        if (!visible) {
            show()
            sidebar.focusSelection()
        }
        raise()
        requestActivate()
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
                    Layout.leftMargin: 26
                    Layout.rightMargin: 26
                    Layout.fillWidth: true
                    text: qsTr("Controls for this category will be available in a later milestone.")
                    color: root.mutedText
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
