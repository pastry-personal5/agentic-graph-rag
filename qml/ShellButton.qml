pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Button {
    id: root

    property bool quiet: false
    implicitHeight: 36
    leftPadding: quiet ? 11 : 12
    rightPadding: leftPadding
    topPadding: 6
    bottomPadding: 6

    contentItem: RowLayout {
        spacing: 10

        Image {
            visible: root.icon.source.toString() !== ""
            source: root.icon.source
            sourceSize.width: 48
            sourceSize.height: 48
            Layout.preferredWidth: 17
            Layout.preferredHeight: 17
            Accessible.ignored: true
        }

        Label {
            Layout.fillWidth: true
            text: root.text
            font.weight: root.highlighted ? Font.DemiBold : Font.Normal
            color: !root.enabled || root.quiet ? root.palette.placeholderText
                : root.highlighted ? "#201638" : root.palette.buttonText
            horizontalAlignment: root.quiet ? Text.AlignLeft : Text.AlignHCenter
            Accessible.ignored: true
        }
    }

    background: Rectangle {
        radius: 8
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
