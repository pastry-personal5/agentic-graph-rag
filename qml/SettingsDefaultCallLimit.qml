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

    Label {
        text: qsTr("Default call limit")
        font.bold: true
    }

    ShellField {
        id: field
        objectName: "callLimitField"
        Layout.preferredWidth: 160
        text: root.view.callLimit
        inputMethodHints: Qt.ImhDigitsOnly
        Accessible.name: qsTr("Default call limit")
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
}
