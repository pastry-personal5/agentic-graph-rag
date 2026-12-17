pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property var history
    /// Rows for unfinished jobs carry a queue position and phase.
    required property var jobs
    required property string openId
    property bool update: false
    property bool analysis: false
    readonly property string historyTitle: analysis ? qsTr("Analysis history") : update ? qsTr("Update history") : qsTr("Import history")
    signal commandRequested(string command, var job)
    signal moreRequested()

    readonly property var shown: history.rows.map(row => jobs.find(job => job.id === row.id) ?? row)

    function focusSelection(): void {
        list.currentIndex = shown.findIndex(row => row.id === openId)
        if (list.currentIndex >= 0)
            list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        list.forceActiveFocus()
    }

    onShownChanged: rows.sync(shown)
    Component.onCompleted: rows.sync(shown)

    objectName: analysis ? "analysisHistory" : update ? "updateHistory" : "importHistory"
    padding: 12
    background: Rectangle { color: root.palette.base }

    JobText { id: words }

    ColumnLayout {
        anchors.fill: parent
        spacing: 10

        RowLayout {
            Layout.fillWidth: true

            Label {
                Layout.fillWidth: true
                text: root.historyTitle
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            ShellButton {
                objectName: root.analysis ? "newAnalysisButton" : root.update ? "newUpdateButton" : "newImportButton"
                text: root.analysis ? qsTr("New analysis") : root.update ? qsTr("New update") : qsTr("New import")
                highlighted: root.openId !== ""
                onClicked: root.commandRequested(root.analysis ? "new_analysis" : root.update ? "new_update" : "new_import", null)
            }
        }

        ListView {
            id: list

            objectName: root.analysis ? "analysisHistoryList" : root.update ? "updateHistoryList" : "importHistoryList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 4
            boundsBehavior: Flickable.StopAtBounds
            activeFocusOnTab: count > 0
            keyNavigationEnabled: true
            currentIndex: -1
            Accessible.role: Accessible.List
            Accessible.name: root.historyTitle
            model: JobRows { id: rows }
            ScrollBar.vertical: ScrollBar {}
            Keys.onReturnPressed: (currentItem as ItemDelegate)?.click()
            Keys.onSpacePressed: (currentItem as ItemDelegate)?.click()

            delegate: ItemDelegate {
                id: row

                required property int index
                required property string rowId
                required property string json
                readonly property var job: JSON.parse(json)

                objectName: "history-" + rowId
                width: ListView.view.width
                focusPolicy: Qt.NoFocus
                highlighted: rowId === root.openId
                padding: 10
                text: job.account || qsTr("All accounts")
                Accessible.name: [text, words.status(job), words.when(job.started ?? job.created)].join(", ")
                onClicked: {
                    list.currentIndex = index
                    list.forceActiveFocus()
                    root.commandRequested("view_progress", job)
                }

                contentItem: ColumnLayout {
                    spacing: 2

                    Label {
                        Layout.fillWidth: true
                        text: row.text
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                        font.weight: row.highlighted ? Font.DemiBold : Font.Normal
                    }
                    Label {
                        Layout.fillWidth: true
                        text: words.status(row.job)
                        elide: Text.ElideRight
                        color: row.palette.placeholderText
                        font.pixelSize: 12
                    }
                    Label {
                        Layout.fillWidth: true
                        text: row.job.started ? qsTr("Started %1").arg(words.when(row.job.started))
                            : qsTr("Added %1").arg(words.when(row.job.created))
                        elide: Text.ElideRight
                        color: row.palette.placeholderText
                        font.pixelSize: 12
                    }
                }

                background: Rectangle {
                    radius: 8
                    color: row.highlighted ? row.palette.highlight : row.hovered ? row.palette.dark : "transparent"
                    border.width: list.activeFocus && row.ListView.isCurrentItem ? 2 : 0
                    border.color: row.palette.accent
                }
            }

            footer: ShellButton {
                objectName: "moreHistoryButton"
                visible: root.history.more
                height: visible ? implicitHeight : 0
                text: qsTr("Show more")
                onClicked: root.moreRequested()
            }

            Label {
                anchors.fill: parent
                visible: list.count === 0
                text: root.analysis ? qsTr("No analyses yet.") : root.update ? qsTr("No updates yet.") : qsTr("No imports yet.")
                color: root.palette.placeholderText
            }
        }
    }
}
