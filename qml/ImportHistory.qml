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
    property bool indexing: false
    property bool review: false
    property bool deletionAvailable: false
    readonly property bool confirmationOpen: deleteDialog.visible
    readonly property string historyTitle: review ? qsTr("Review history") : indexing ? qsTr("Index history") : analysis ? qsTr("Analysis history") : update ? qsTr("Update history") : qsTr("Import History")
    signal commandRequested(string command, var job)
    signal moreRequested()
    signal deleteRequested(string id)

    readonly property var shown: history.rows.map(row => jobs.find(job => job.id === row.id) ?? row)

    function focusSelection(): void {
        list.currentIndex = shown.findIndex(row => row.id === openId)
        if (list.currentIndex >= 0)
            list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        list.forceActiveFocus()
    }

    onShownChanged: rows.sync(shown)
    Component.onCompleted: rows.sync(shown)

    objectName: review ? "reviewHistory" : indexing ? "indexHistory" : analysis ? "analysisHistory" : update ? "updateHistory" : "importHistory"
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
                visible: !root.analysis && !root.update && !root.review
                objectName: root.indexing ? "newIndexButton" : "newImportButton"
                actionId: root.indexing ? "new_index" : ""
                text: root.indexing ? qsTr("New index") : qsTr("New import")
                highlighted: root.openId !== ""
                onClicked: root.commandRequested(root.indexing ? "new_index" : "new_import", null)
            }
        }

        ListView {
            id: list

            objectName: root.review ? "reviewHistoryList" : root.indexing ? "indexHistoryList" : root.analysis ? "analysisHistoryList" : root.update ? "updateHistoryList" : "importHistoryList"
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
                text: words.subject(job)
                Accessible.name: [text, words.status(job), words.when(job.started ?? job.created)].join(", ")
                Accessible.onPressAction: click()
                onClicked: {
                    list.currentIndex = index
                    list.forceActiveFocus()
                    root.commandRequested("view_progress", job)
                }

                contentItem: RowLayout {
                    ColumnLayout {
                        Layout.fillWidth: true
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
                            text: root.review && row.job.analysisProgress
                                ? qsTr("%1 · Changes: %L2").arg(words.status(row.job)).arg(row.job.analysisProgress.triples)
                                : words.status(row.job)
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

                    ShellButton {
                        id: trashButton
                        objectName: "deleteImportHistoryButton"
                        visible: !root.analysis && !root.update && !root.indexing && !root.review
                        enabled: root.deletionAvailable
                        quiet: true
                        leftPadding: 8
                        rightPadding: 8
                        Layout.preferredWidth: 36
                        Accessible.name: qsTr("Delete import history entry for %1").arg(row.text)
                        ToolTip.visible: hovered
                        ToolTip.delay: 500
                        ToolTip.text: qsTr("Delete history entry…")

                        contentItem: Image {
                            source: "icons/trash.png"
                            sourceSize: Qt.size(48, 48)
                            fillMode: Image.PreserveAspectFit
                            Accessible.ignored: true
                        }

                        onClicked: {
                            deleteDialog.target = row.job
                            deleteDialog.invoker = trashButton
                            deleteDialog.open()
                        }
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
                text: root.review ? qsTr("No reviews yet.") : root.indexing ? qsTr("No indexing jobs yet.") : root.analysis ? qsTr("No analyses yet.") : root.update ? qsTr("No updates yet.") : qsTr("No imports yet.")
                color: root.palette.placeholderText
            }
        }
    }

    ImportHistoryDeleteDialog {
        id: deleteDialog

        property Item invoker

        enabled: root.deletionAvailable
        onRejected: Qt.callLater(() => invoker?.forceActiveFocus())
        onDeleteConfirmed: id => {
            root.deleteRequested(id)
            Qt.callLater(() => list.forceActiveFocus())
        }
    }
}
