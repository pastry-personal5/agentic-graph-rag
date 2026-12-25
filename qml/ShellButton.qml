pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Button {
    id: root

    /// The app action this button runs, so that its shortcut clicks the button.
    property string actionId: ""
    /// Set on a button that repeats in every row. Its shortcut then works only
    /// while this row has the focus or is current.
    property Item actionRow: null
    property bool actionCurrent: false
    property bool quiet: false
    property bool compact: false
    property bool wrapCaption: false
    property int captionAlignment: quiet ? Text.AlignLeft : Text.AlignHCenter
    implicitHeight: compact ? Math.max(24, implicitContentHeight + topPadding + bottomPadding) : 36
    leftPadding: compact ? 8 : quiet ? 11 : 12
    rightPadding: leftPadding
    topPadding: compact ? 3 : 6
    bottomPadding: topPadding

    contentItem: RowLayout {
        spacing: 10

        Image {
            visible: root.icon.source.toString() !== ""
            source: root.icon.source
            sourceSize.width: 48
            sourceSize.height: 48
            Layout.preferredWidth: 17
            Layout.preferredHeight: 17
            Layout.fillWidth: root.display === AbstractButton.IconOnly
            fillMode: Image.PreserveAspectFit
            Accessible.ignored: true
        }

        Label {
            id: caption
            Layout.fillWidth: true
            text: root.text
            textFormat: Text.PlainText
            wrapMode: root.wrapCaption ? Text.Wrap : Text.NoWrap
            visible: root.display !== AbstractButton.IconOnly
            font.weight: root.highlighted ? Font.DemiBold : Font.Normal
            color: !root.enabled || root.quiet ? root.palette.placeholderText
                : root.highlighted ? "#201638" : root.palette.buttonText
            horizontalAlignment: root.captionAlignment
            Accessible.ignored: true

            Binding {
                target: caption
                property: "font.pixelSize"
                when: root.compact
                value: 12
            }
        }
    }

    background: Rectangle {
        radius: root.compact ? 5 : 8
        color: {
            if (root.highlighted && root.enabled)
                return root.hovered ? Qt.lighter(root.palette.accent, 1.1) : root.palette.accent
            if (root.down)
                return root.palette.highlight
            if (root.hovered && root.enabled)
                return root.palette.dark
            return root.quiet ? "transparent" : root.palette.button
        }
        border.width: root.activeFocus ? 2 : root.quiet ? 0 : 1
        border.color: root.activeFocus || (root.highlighted && root.enabled) ? root.palette.accent : root.palette.mid
    }
}
