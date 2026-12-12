import QtQuick
import QtQuick.Controls.Fusion

Dialog {
    id: root

    required property bool initialize
    required property string target

    objectName: "libraryConfirmation"
    anchors.centerIn: parent
    width: 440
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: root.initialize ? qsTr("Initialize this library?") : qsTr("Open this library?")
    onOpened: cancelButton.forceActiveFocus()

    padding: 20
    background: Rectangle {
        radius: 14
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }

    header: Label {
        text: root.title
        padding: 20
        font.pixelSize: 17
        font.bold: true
        Accessible.role: Accessible.Heading

        background: Rectangle {
            anchors.bottom: parent.bottom
            height: 1
            color: root.palette.mid
        }
    }

    contentItem: Label {
        text: root.initialize
            ? qsTr("Create the initial library schema in %1.").arg(root.target)
            : qsTr("Use the library in %1 for future launches.").arg(root.target)
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
    }

    footer: DialogButtonBox {
        ShellButton {
            id: cancelButton

            objectName: "cancelLibrarySetup"
            text: qsTr("Cancel")
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }

        ShellButton {
            objectName: "confirmLibrarySetup"
            text: root.initialize ? qsTr("Initialize Library") : qsTr("Open Library")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
