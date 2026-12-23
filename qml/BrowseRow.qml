pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import "google-accounts.js" as GoogleAccounts

/// One item in the thumbnail list: a full-width thumbnail and one caption line.
Column {
    id: root

    required property var photo
    required property bool unknownHeading
    property string groupHeading: ""
    required property bool selected
    required property bool focused
    /// Historical records that are hidden in this place of the order.
    readonly property int hiddenCount: photo.hiddenCount ?? 0
    readonly property string accounts: photo.accounts.map(GoogleAccounts.display).join(", ")
    readonly property string caption: [capture.localText || capture.instantText, photo.title]
        .filter(Boolean).join(" · ") || capture.kindText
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

    Label {
        objectName: "browseHiddenRecords"
        visible: root.hiddenCount > 0
        width: root.width
        height: 44
        leftPadding: 14
        rightPadding: 14
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        color: palette.placeholderText
        text: root.hiddenCount === 1 ? qsTr("1 historical record hidden")
            : qsTr("%L1 historical records hidden").arg(root.hiddenCount)
    }

    Item {
        id: row
        width: root.width
        height: 190
        visible: root.hiddenCount === 0
        Accessible.role: Accessible.ListItem
        Accessible.name: [root.caption, root.accounts, badge.text].filter(Boolean).join(", ")
        Accessible.selectable: true
        Accessible.selected: root.selected
        Accessible.onPressAction: root.invoked(root.photo.id, false, false)

        HoverHandler {
            id: hover
        }

        TapHandler {
            id: tap
            onTapped: root.invoked(root.photo.id,
                Boolean(tap.point.modifiers & Qt.ControlModifier),
                Boolean(tap.point.modifiers & Qt.ShiftModifier))
        }

        Rectangle {
            anchors.fill: parent
            anchors.topMargin: 2
            anchors.bottomMargin: 2
            anchors.leftMargin: 4
            anchors.rightMargin: 4
            radius: 8
            visible: root.selected
            color: palette.highlight
            Accessible.ignored: true
        }

        Rectangle {
            id: frame
            x: 10
            y: 6
            width: parent.width - 20
            height: 150
            radius: 6
            color: palette.dark
            Accessible.ignored: true

            Image {
                id: thumbnail
                anchors.fill: parent
                anchors.margins: 2
                source: root.photo.image
                asynchronous: true
                cache: false
                sourceSize: Qt.size(512, 512)
                fillMode: Image.PreserveAspectFit
                Accessible.ignored: true
            }

            Label {
                anchors.centerIn: parent
                visible: thumbnail.status !== Image.Ready
                text: capture.kindText
                color: palette.placeholderText
            }

            HistoricalBadge {
                id: badge
                x: 8
                y: 8
                width: Math.min(implicitWidth, frame.width - 48)
                photo: root.photo
                Accessible.ignored: true
            }

            Rectangle {
                objectName: "browseSelectionMark"
                anchors.top: parent.top
                anchors.right: parent.right
                anchors.margins: 8
                width: 22
                height: 22
                radius: 11
                visible: root.selected
                color: palette.accent
                Accessible.ignored: true

                Label {
                    anchors.centerIn: parent
                    text: "✓"
                    color: palette.base
                    font.weight: Font.Bold
                    Accessible.ignored: true
                }
            }

            // Keyboard focus has its own ring, independent of selection.
            Rectangle {
                anchors.fill: parent
                anchors.margins: root.focused ? -4 : -2
                radius: frame.radius + (root.focused ? 4 : 2)
                color: "transparent"
                visible: root.focused || hover.hovered
                border.width: root.focused ? 3 : 2
                border.color: root.focused ? palette.accent : palette.mid
            }
        }

        Label {
            objectName: "browseRowTitle"
            x: 12
            y: frame.y + frame.height + 6
            width: parent.width - 24
            text: root.caption
            textFormat: Text.PlainText
            elide: Text.ElideRight
            font.weight: root.selected ? Font.DemiBold : Font.Normal
            color: root.selected ? palette.highlightedText : palette.text
        }
    }
}
