pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var page
    required property bool failed
    property bool analysis: false
    property bool compact: false
    signal moreRequested()

    visible: (page.rows?.length ?? 0) > 0
    spacing: 8

    Label { id: defaultLabel; visible: false }

    JobText { id: words }

    Label {
        text: root.analysis ? qsTr("Problems") : root.failed ? qsTr("Items that could not be read") : qsTr("Notices")
        font.weight: Font.DemiBold
        font.pointSize: root.compact ? 11 : defaultLabel.font.pointSize
        Accessible.role: Accessible.Heading
    }

    Repeater {
        model: root.page.rows ?? []

        delegate: RowLayout {
            id: row
            required property var modelData
            Layout.fillWidth: true
            spacing: 10

            BrowseCapture {
                id: capture
                photo: root.analysis ? ({title: row.modelData.path, instant: null}) : row.modelData
            }

            Image {
                visible: status === Image.Ready
                Layout.preferredWidth: 44
                Layout.preferredHeight: 44
                source: row.modelData.image ?? ""
                sourceSize: Qt.size(88, 88)
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                cache: false
                Accessible.ignored: true
            }

            ColumnLayout {
                Layout.fillWidth: true

                Label {
                    text: capture.title
                    textFormat: Text.PlainText
                    elide: root.compact ? Text.ElideNone : Text.ElideRight
                    wrapMode: root.compact ? Text.Wrap : Text.NoWrap
                    font.pointSize: root.compact ? 11 : defaultLabel.font.pointSize
                    Layout.fillWidth: true
                }

                Label {
                    Layout.fillWidth: true
                    text: words.issue(row.modelData.code)
                    font.pointSize: root.compact ? 11 : defaultLabel.font.pointSize
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                }
            }
        }
    }

    ShellButton {
        visible: root.page.more ?? false
        text: qsTr("Show more")
        font.pointSize: root.compact ? 11 : defaultLabel.font.pointSize
        onClicked: root.moreRequested()
    }
}
