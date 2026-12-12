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

    contentItem: Label {
        text: root.initialize
            ? qsTr("Create the initial library schema in %1.").arg(root.target)
            : qsTr("Use the library in %1 for future launches.").arg(root.target)
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
    }

    footer: DialogButtonBox {
        Button {
            id: cancelButton

            objectName: "cancelLibrarySetup"
            text: qsTr("Cancel")
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }

        Button {
            objectName: "confirmLibrarySetup"
            text: root.initialize ? qsTr("Initialize Library") : qsTr("Open Library")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
