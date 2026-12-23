pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root
    required property var citation
    signal backRequested()
    spacing: 12
    onVisibleChanged: if (visible) back.forceActiveFocus()

    ShellButton {
        id: back
        objectName: "askBackToChat"
        Layout.topMargin: 20
        Layout.leftMargin: 24
        text: qsTr("Back to Chat")
        onClicked: root.backRequested()
    }
    Shortcut {
        sequence: "Esc"
        enabled: root.visible
        onActivated: root.backRequested()
    }

    ScrollView {
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth

        ColumnLayout {
            width: parent.width
            spacing: 12
            Image {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Math.min(480, parent.width - 48)
                Layout.preferredHeight: 290
                source: root.citation.media?.image ?? ""
                sourceSize: Qt.size(640, 480)
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                cache: false
            }
            Label {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                text: root.citation.media?.title || root.citation.media?.date || qsTr("Library item")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.bold: true
            }
            HistoricalBadge {
                Layout.leftMargin: 24
                photo: root.citation.media
            }
            Label {
                objectName: "askCitationFrameTime"
                Layout.leftMargin: 24
                visible: root.citation.frame_ms !== null && root.citation.frame_ms !== undefined
                text: qsTr("Supporting video frame · %1 s").arg(Number(root.citation.frame_ms) / 1000)
            }
            TextEdit {
                Layout.fillWidth: true
                Layout.leftMargin: 24
                Layout.rightMargin: 24
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                text: root.citation.quote ?? ""
                color: root.palette.text
                font.pixelSize: 14
            }
        }
    }
}
