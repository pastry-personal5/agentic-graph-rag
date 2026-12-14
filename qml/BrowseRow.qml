pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Column {
    id: root

    required property var photo
    required property bool unknownHeading
    property string groupHeading: ""
    required property bool selected
    required property bool focused
    readonly property string accounts: photo.accounts.join(", ")
    signal invoked(string id, bool toggle, bool range)

    BrowseCapture {
        id: capture
        photo: root.photo
    }

    Label {
        visible: root.unknownHeading || root.groupHeading !== ""
        width: root.width
        height: visible ? 30 : 0
        leftPadding: 14
        verticalAlignment: Text.AlignVCenter
        text: root.unknownHeading ? qsTr("Unknown capture time") : root.groupHeading
        font.weight: Font.DemiBold
        Accessible.role: Accessible.Heading
    }

    Item {
        id: row
        width: root.width
        height: 62
        Accessible.role: Accessible.ListItem
        Accessible.name: [capture.kindText, capture.instantText || capture.localText, root.accounts].filter(Boolean).join(", ")
        Accessible.selectable: true
        Accessible.selected: root.selected
        Accessible.onPressAction: root.invoked(root.photo.id, false, false)

        Rectangle {
            anchors.fill: parent
            visible: root.selected || root.focused || hover.hovered
            color: root.selected ? (root.focused ? palette.highlight : palette.dark) : palette.alternateBase
            border.width: root.focused ? 2 : 0
            border.color: palette.accent
        }

        HoverHandler {
            id: hover
        }

        TapHandler {
            id: tap
            onTapped: root.invoked(root.photo.id,
                Boolean(tap.point.modifiers & Qt.ControlModifier),
                Boolean(tap.point.modifiers & Qt.ShiftModifier))
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 13
            spacing: 10

            Rectangle {
                Layout.preferredWidth: 44
                Layout.preferredHeight: 44
                radius: 4
                color: palette.dark
                Accessible.ignored: true

                Image {
                    id: thumbnail
                    anchors.fill: parent
                    source: root.photo.image
                    asynchronous: true
                    cache: false
                    sourceSize: Qt.size(88, 88)
                    fillMode: Image.PreserveAspectFit
                    Accessible.ignored: true
                }

                Label {
                    anchors.centerIn: parent
                    visible: thumbnail.status !== Image.Ready
                    text: capture.kindText
                    font.pixelSize: 10
                    color: palette.placeholderText
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                Label {
                    objectName: "browseRowTitle"
                    Layout.fillWidth: true
                    text: capture.instantText || capture.localText || capture.kindText
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font.weight: root.selected ? Font.DemiBold : Font.Normal
                }

                Label {
                    objectName: "browseRowAccounts"
                    Layout.fillWidth: true
                    text: root.accounts
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: palette.placeholderText
                    font.pixelSize: 11
                }
            }
        }
    }
}
