pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    default property alias contents: body.data
    required property string title
    property string helpText: ""
    property string helpName: ""
    property int headingSize: 18
    signal infoOpening()

    function closeInfo(): void {
        help.popup.close()
    }

    padding: 16
    background: Rectangle {
        radius: 10
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }

    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Label {
                Layout.fillWidth: true
                text: root.title
                wrapMode: Text.WordWrap
                font.pointSize: root.headingSize
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            InfoHelpButton {
                id: help
                objectName: root.helpName
                visible: root.helpText !== ""
                text: qsTr("About %1").arg(root.title)
                helpText: root.helpText
                onOpening: root.infoOpening()
            }
        }
        ColumnLayout {
            id: body
            Layout.fillWidth: true
            spacing: 8
        }
    }
}
