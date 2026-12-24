pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

// Asks before the browser opens an address that came from outside the app.
Loader {
    id: root

    required property Item host
    property var target: null

    function ask(url: string, button: Item): void {
        target = {url, button}
    }

    active: target !== null
    onLoaded: (item as Dialog).open()

    sourceComponent: Dialog {
        id: dialog

        readonly property string destination: root.target?.url ?? ""

        objectName: "openWebsiteConfirmation"
        parent: root.host
        anchors.centerIn: parent
        width: Math.max(240, Math.min(390, root.host.width - 24))
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape
        title: qsTr("Open external website?")
        onOpened: cancel.forceActiveFocus()
        onClosed: {
            const button = root.target?.button
            root.target = null
            if (button?.visible)
                button.forceActiveFocus()
        }
        onAccepted: Qt.openUrlExternally(destination)

        contentItem: Label {
            width: dialog.availableWidth
            text: qsTr("Open %1 in your browser?").arg(dialog.destination)
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }

        footer: DialogButtonBox {
            ShellButton {
                id: cancel
                objectName: "cancelOpenWebsite"
                text: qsTr("Cancel")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }

            ShellButton {
                text: qsTr("Open Website")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
    }
}
