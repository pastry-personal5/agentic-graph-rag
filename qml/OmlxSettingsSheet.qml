pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Edits where one oMLX Chat Completions - Local backend connects and whether it may think.
Dialog {
    id: root

    required property var controller
    required property color mutedText
    /// The type entry for oMLX Chat Completions - Local, with its default host and port.
    required property var defaults

    property string backendId: ""
    property string error: ""

    function show(backend: var): void {
        backendId = backend.id
        title = qsTr("Settings for %1").arg(backend.savedAlias || backend.alias || qsTr("oMLX Chat Completions - Local"))
        hostField.text = backend.host ?? ""
        portField.text = backend.port ?? ""
        thinkBox.checked = backend.think === true
        error = ""
        open()
    }

    function save(): void {
        error = controller?.setOmlx(backendId, hostField.text, portField.text, thinkBox.checked) ?? ""
        if (error === "")
            close()
        else if (error === "port_invalid")
            portField.forceActiveFocus()
        else
            hostField.forceActiveFocus()
    }

    function errorText(code: string): string {
        switch (code) {
        case "host_empty": return qsTr("Enter a host.")
        case "host_not_local": return qsTr("Use an IP address on this Mac, such as 127.0.0.1.")
        case "host_not_ip": return qsTr("Enter an IP address such as 127.0.0.1, not a name such as localhost.")
        case "port_invalid": return qsTr("Enter a port from 1 to 65535.")
        default: return ""
        }
    }

    objectName: "omlxSettingsSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 460
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    onOpened: hostField.forceActiveFocus()

    padding: 20
    background: Rectangle {
        radius: 14
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }

    header: Label {
        objectName: "omlxSheetTitle"
        text: root.title
        padding: 20
        font.pixelSize: 17
        font.bold: true
        elide: Text.ElideRight
        Accessible.role: Accessible.Heading

        background: Rectangle {
            anchors.bottom: parent.bottom
            height: 1
            color: root.palette.mid
        }
    }

    contentItem: GridLayout {
        columns: 2
        columnSpacing: 12
        rowSpacing: 8

        Label { text: qsTr("Host:"); Layout.alignment: Qt.AlignRight }
        ShellField {
            id: hostField
            objectName: "omlxHostField"
            Layout.fillWidth: true
            placeholderText: root.defaults.defaultHost ?? ""
            Accessible.name: qsTr("Host")
            onAccepted: root.save()
        }

        Item { visible: hostError.visible }
        Label {
            id: hostError
            objectName: "omlxHostError"
            Layout.fillWidth: true
            visible: text !== ""
            text: root.error === "port_invalid" ? "" : root.errorText(root.error)
            color: "#ff8a8a"
            wrapMode: Text.WordWrap
        }

        Label { text: qsTr("Port:"); Layout.alignment: Qt.AlignRight }
        ShellField {
            id: portField
            objectName: "omlxPortField"
            Layout.preferredWidth: 110
            placeholderText: root.defaults.defaultPort ?? ""
            inputMethodHints: Qt.ImhDigitsOnly
            Accessible.name: qsTr("Port")
            onAccepted: root.save()
        }

        Item { visible: portError.visible }
        Label {
            id: portError
            objectName: "omlxPortError"
            Layout.fillWidth: true
            visible: text !== ""
            text: root.error === "port_invalid" ? root.errorText(root.error) : ""
            color: "#ff8a8a"
            wrapMode: Text.WordWrap
        }

        Item {}
        ShellCheckBox {
            id: thinkBox
            objectName: "omlxThinkBox"
            text: qsTr("Allow thinking")
        }

        Item {}
        Label {
            Layout.fillWidth: true
            text: qsTr("Only IP addresses on this Mac are allowed, because the connection is not encrypted. Thinking can give better answers but takes longer.")
            color: root.mutedText
            wrapMode: Text.WordWrap
        }
    }

    footer: RowLayout {
        spacing: 8

        ShellButton {
            objectName: "restoreOmlxDefaults"
            Layout.leftMargin: 20
            Layout.bottomMargin: 20
            text: qsTr("Restore Defaults")
            onClicked: {
                hostField.text = root.defaults.defaultHost ?? ""
                portField.text = root.defaults.defaultPort ?? ""
                thinkBox.checked = false
                root.error = ""
            }
        }
        Item { Layout.fillWidth: true }
        ShellButton {
            objectName: "cancelOmlxSettings"
            Layout.bottomMargin: 20
            text: qsTr("Cancel")
            onClicked: root.close()
        }
        ShellButton {
            objectName: "saveOmlxSettings"
            Layout.rightMargin: 20
            Layout.bottomMargin: 20
            text: qsTr("Save")
            highlighted: true
            onClicked: root.save()
        }
    }
}
