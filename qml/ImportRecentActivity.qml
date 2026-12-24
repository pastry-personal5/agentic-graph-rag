pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ProgressCard {
    id: root

    required property string jobId
    required property var recent
    /// The photo and text on screen. They change together.
    property var shown: null
    readonly property var photo: shown?.photo ?? null
    readonly property var saved: shown?.text ?? null
    readonly property bool waiting: itemOf(recent) !== itemOf(shown)
    /// The card shows the newest item, so its preview must stay available.
    signal latestShown()

    function itemOf(pair: var): string {
        return pair?.text?.id ?? pair?.photo?.id ?? ""
    }

    function showLatest(): void {
        if (reading && itemOf(recent) !== itemOf(shown))
            reading.contentY = 0
        shown = recent
        latestShown()
    }

    onJobIdChanged: showLatest()
    onRecentChanged: {
        // Compare here, because "waiting" can still hold the previous result.
        const same = itemOf(recent) === itemOf(shown)
        const held = shown?.text && (description.activeFocus || reading.contentY > 0)
        if (same || !recent?.photo || !held)
            showLatest()
    }
    Component.onCompleted: showLatest()

    title: qsTr("Recent Activity")
    helpName: "importRecentHelp"
    helpText: qsTr("Shows the item whose title and description were saved last. Before any text is saved, it shows the latest imported photo.")

    BrowseCapture { id: captured; photo: root.photo }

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
                    Accessible.name: root.photo?.kind === "video" ? qsTr("Video poster image") : qsTr("Photo")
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
                    objectName: "importRecentTitle"
                    Layout.fillWidth: true
                    text: root.saved?.title ?? qsTr("No title or description yet")
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    font.pointSize: root.saved ? 14 : 12
                }
                ShellButton {
                    objectName: "importShowLatest"
                    visible: root.waiting
                    text: qsTr("Show latest")
                    onClicked: root.showLatest()
                }
            }
            ScrollView {
                objectName: "importDescriptionScroll"
                Layout.fillWidth: true
                Layout.preferredHeight: 140
                visible: Boolean(root.saved)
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
                        text: root.saved?.description ?? ""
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
