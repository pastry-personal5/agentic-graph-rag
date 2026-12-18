pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var view
    required property var controller
    required property color mutedText

    spacing: 6

    property var geoapify: null

    function refreshGeoapify(): void {
        geoapify = JSON.parse(controller?.geoapifyUsage?.() ?? "null")
    }

    onVisibleChanged: if (visible) refreshGeoapify()
    Component.onCompleted: refreshGeoapify()

    Timer {
        interval: 1000
        running: root.visible
        repeat: true
        onTriggered: root.refreshGeoapify()
    }

    Label {
        text: qsTr("Call limit")
        font.bold: true
    }

    ShellField {
        id: field
        objectName: "callLimitField"
        Layout.preferredWidth: 160
        text: root.view.callLimit
        inputMethodHints: Qt.ImhDigitsOnly
        Accessible.name: qsTr("Call limit")
        onTextEdited: root.controller?.setCallLimit(text)
    }

    Label {
        objectName: "callLimitError"
        Layout.fillWidth: true
        visible: text !== ""
        color: "#ff8a8a"
        wrapMode: Text.WordWrap
        text: root.view.callLimitError === "call_limit"
            ? qsTr("Enter a whole number from 1 to 10,000,000.")
            : root.view.callLimitError === "save" ? qsTr("The call limit could not be saved.") : ""
    }

    Label {
        Layout.fillWidth: true
        text: qsTr("The default number of AI calls a new job may make. Each job's setup can change it.")
        color: root.mutedText
        wrapMode: Text.WordWrap
    }

    Label {
        Layout.topMargin: 16
        text: qsTr("Geoapify usage")
        font.bold: true
        Accessible.role: Accessible.Heading
    }

    Label {
        objectName: "geoapifyCredits"
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        text: (root.geoapify?.available ?? -1) >= 0
            ? qsTr("%L1 of 3,000 credits available in this app · Rolling 24-hour estimate").arg(root.geoapify.available)
            : qsTr("Geoapify usage is unavailable.")
    }

    Label {
        objectName: "geoapifyRetry"
        Layout.fillWidth: true
        visible: text !== ""
        wrapMode: Text.WordWrap
        text: [root.geoapify?.next
            ? qsTr("Next lookup at %1").arg(new Date(root.geoapify.next).toLocaleString(Qt.locale(), Locale.ShortFormat)) : "",
            root.geoapify?.providerRetryUnknown ? qsTr("Geoapify retry time unavailable.") : ""].filter(part => part !== "").join("\n")
    }

    ShellButton {
        text: qsTr("View usage in Geoapify")
        onClicked: Qt.openUrlExternally("https://myprojects.geoapify.com/")
    }
}
