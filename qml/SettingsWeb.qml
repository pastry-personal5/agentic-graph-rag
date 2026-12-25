pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var controller
    required property var view
    required property color mutedText
    required property color separatorColor
    property var services: null
    readonly property bool hasKey: services?.key ?? false
    readonly property string blocked: view.webSearchBlocked ?? ""
    readonly property bool testing: services?.tavily === "testing" || services?.wikipedia === "testing"

    spacing: 12

    function refresh(): void {
        services = JSON.parse(controller?.webSearchServices?.() ?? "null")
    }

    function tavilyText(code: string): string {
        switch (code) {
        case "testing": return qsTr("Testing…")
        case "ok": return qsTr("Working")
        case "refused": return qsTr("Tavily refused the key. Searches use Wikipedia.")
        case "exhausted": return qsTr("The Tavily plan has no searches left. Searches use Wikipedia.")
        case "busy": return qsTr("Tavily is busy. Try again in a minute.")
        case "unavailable": return qsTr("Tavily didn't answer. Try again later.")
        case "unsent": return qsTr("The app couldn't connect to Tavily. Check the internet connection.")
        }
        return hasKey ? qsTr("Key found")
            : qsTr("No key, so searches use Wikipedia. To use Tavily, add a key as config.backend.tavily.api_key in the private configuration file.")
    }

    function wikipediaText(code: string): string {
        switch (code) {
        case "testing": return qsTr("Testing…")
        case "ok": return qsTr("Working")
        case "refused": return qsTr("Wikipedia refused the request.")
        case "busy": return qsTr("Wikipedia is busy. Try again in a minute.")
        case "unavailable": return qsTr("Wikipedia didn't answer. Try again later.")
        case "unsent": return qsTr("The app couldn't connect to Wikipedia. Check the internet connection.")
        }
        return hasKey ? qsTr("Used when Tavily isn't available") : qsTr("Used for every search")
    }

    onVisibleChanged: if (visible) refresh()
    Component.onCompleted: if (visible) refresh()

    Timer {
        interval: 1000
        running: root.visible
        repeat: true
        onTriggered: root.refresh()
    }

    ShellSwitch {
        objectName: "webSearchSwitch"
        text: qsTr("Search the web during Analyze")
        enabled: root.controller !== null && root.blocked === "" && root.view.file !== "busy" && root.view.file !== "newer"
        checked: (root.view.webSearch ?? false) && root.blocked === ""
        onToggled: {
            root.controller.setWebSearch(checked)
            checked = Qt.binding(() => (root.view.webSearch ?? false) && root.blocked === "")
            root.refresh()
        }
    }

    Label {
        objectName: "webSearchBlocked"
        Layout.fillWidth: true
        visible: root.blocked !== ""
        text: qsTr("Web search is off because the Analyze backend, %1, may read files or run commands. Text from the web could misuse that. Turn both permissions off in AI backends to search the web.").arg(root.blocked)
        textFormat: Text.PlainText
        color: "#ffb86b"
        wrapMode: Text.WordWrap
    }

    Label {
        objectName: "webSearchPrivacy"
        Layout.fillWidth: true
        text: qsTr("Sends short search text taken from your photos' saved descriptions, which can include people's names. Tavily may use it to improve its services.")
        color: root.mutedText
        wrapMode: Text.WordWrap
    }

    Label {
        Layout.topMargin: 12
        text: qsTr("Search services")
        font.bold: true
        Accessible.role: Accessible.Heading
    }

    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: 18
        rowSpacing: 8

        Label {
            Layout.alignment: Qt.AlignTop
            text: qsTr("Tavily")
        }
        Label {
            objectName: "tavilyState"
            Layout.fillWidth: true
            text: root.tavilyText(root.services?.tavily ?? "")
            wrapMode: Text.WordWrap
        }
        Label {
            Layout.alignment: Qt.AlignTop
            text: qsTr("Wikipedia")
        }
        Label {
            objectName: "wikipediaState"
            Layout.fillWidth: true
            text: root.wikipediaText(root.services?.wikipedia ?? "")
            wrapMode: Text.WordWrap
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 12

        ShellButton {
            objectName: "testWebSearch"
            text: qsTr("Test")
            enabled: root.services !== null && !root.testing
            Accessible.name: qsTr("Test the search services")
            onClicked: {
                root.controller.testWebSearch()
                root.refresh()
            }
        }
        Label {
            objectName: "webSearchTestNote"
            Layout.fillWidth: true
            text: root.hasKey ? qsTr("Sends one fixed public search to each service. This uses one Tavily search.")
                : qsTr("Sends one fixed public search to Wikipedia.")
            color: root.mutedText
            wrapMode: Text.WordWrap
        }
    }

    SettingsWebCache {
        Layout.topMargin: 12
        controller: root.controller
        mutedText: root.mutedText
        separatorColor: root.separatorColor
    }
}
