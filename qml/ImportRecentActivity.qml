pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ProgressCard {
    id: root

    required property string jobId
    required property var recent
    readonly property var photo: recent?.photo ?? null
    readonly property var latest: recent?.text ?? null
    property var shown: null
    readonly property bool waiting: Boolean(latest) && latest.id !== shown?.id

    function showLatest(): void {
        shown = latest
        if (reading)
            reading.contentY = 0
    }

    onJobIdChanged: showLatest()
    onLatestChanged: {
        if (!latest || !shown || recent === null || latest.id === shown.id
                || (!description.activeFocus && reading.contentY <= 0))
            showLatest()
    }
    Component.onCompleted: showLatest()

    title: qsTr("Recent Activity")
    helpName: "importRecentHelp"
    helpText: qsTr("The photo follows the import order. The title and description update when a result is saved, so they may come from a different item.")

    BrowseCapture { id: captured; photo: root.photo }
    BrowseCapture { id: generated; photo: root.shown }

    GridLayout {
        Layout.fillWidth: true
        columns: width >= 410 ? 2 : 1
        rowSpacing: 12
        columnSpacing: 16

        ColumnLayout {
            Layout.alignment: Qt.AlignTop
            Layout.fillWidth: true
            Layout.preferredWidth: 160
            spacing: 6
            Label {
                Layout.fillWidth: true
                text: qsTr("Latest Photo")
                wrapMode: Text.WordWrap
                font.weight: Font.DemiBold
            }
            Rectangle {
                id: preview
                Layout.fillWidth: true
                Layout.preferredHeight: 140
                radius: 6
                color: root.palette.dark

                Image {
                    id: photoImage
                    objectName: "importRecentPhoto"
                    anchors.fill: parent
                    anchors.margins: 3
                    source: root.photo?.image ?? ""
                    sourceSize: Qt.size(380, 280)
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    cache: false
                    Accessible.name: qsTr("Latest photo")
                    Accessible.role: Accessible.Graphic
                }
                Label {
                    anchors.fill: parent
                    anchors.margins: 10
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    wrapMode: Text.WordWrap
                    visible: photoImage.status !== Image.Ready
                    text: !root.photo ? qsTr("No photo processed yet")
                        : photoImage.status === Image.Loading ? qsTr("Loading preview…")
                        : qsTr("Preview unavailable")
                    font.pointSize: 11
                }
            }
            Label {
                Layout.fillWidth: true
                visible: Boolean(captured.instantText || captured.localText)
                text: captured.detailText
                wrapMode: Text.Wrap
                font.pointSize: 11
            }
        }

        ColumnLayout {
            Layout.alignment: Qt.AlignTop
            Layout.fillWidth: true
            Layout.preferredWidth: 260
            spacing: 6
            RowLayout {
                Layout.fillWidth: true
                Label {
                    Layout.fillWidth: true
                    text: qsTr("Latest Generated Text")
                    wrapMode: Text.WordWrap
                    font.weight: Font.DemiBold
                }
                ShellButton {
                    objectName: "importShowLatest"
                    visible: root.waiting
                    text: qsTr("Show latest")
                    onClicked: root.showLatest()
                }
            }
            Label {
                objectName: "importRecentTitle"
                Layout.fillWidth: true
                text: root.shown?.title ?? qsTr("No title or description generated yet")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.pointSize: root.shown ? 14 : 12
            }
            Label {
                objectName: "importRecentTextSource"
                Layout.fillWidth: true
                visible: Boolean(root.shown) && root.shown.media !== root.photo?.id
                text: [root.shown?.kind === "video" ? qsTr("From a video") : qsTr("From another photo"),
                    generated.instantText || generated.localText].filter(Boolean).join(" · ")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.pointSize: 11
            }
            ScrollView {
                objectName: "importDescriptionScroll"
                Layout.fillWidth: true
                Layout.preferredHeight: 140
                visible: Boolean(root.shown)
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                Flickable {
                    id: reading
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    contentWidth: width
                    contentHeight: description.implicitHeight

                    TextArea {
                        id: description
                        objectName: "importRecentDescription"
                        width: Math.max(0, reading.width - 12)
                        text: root.shown?.description ?? ""
                        textFormat: TextEdit.PlainText
                        font.pointSize: 12
                        wrapMode: TextEdit.Wrap
                        readOnly: true
                        selectByMouse: true
                        Accessible.name: qsTr("Generated description")
                    }
                }
            }
        }
    }
}
