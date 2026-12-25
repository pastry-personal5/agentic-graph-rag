pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// The running job, queued jobs in order and stopped jobs.
ListView {
    id: root

    property var geoapify: null

    required property var jobs
    property bool available: true
    property string undoingReview: ""
    signal commandRequested(string command, var job)

    function openCurrent(): void {
        if (currentIndex >= 0)
            commandRequested("view_progress", JSON.parse(rows.get(currentIndex).json))
    }

    // macOS skips buttons in the Tab order unless the owner turns on keyboard
    // navigation, so the row itself needs an action.
    Keys.onReturnPressed: openCurrent()
    Keys.onEnterPressed: openCurrent()
    Keys.onSpacePressed: openCurrent()

    onJobsChanged: rows.sync(jobs)
    Component.onCompleted: rows.sync(jobs)

    objectName: "jobList"
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    activeFocusOnTab: count > 0 || activeFocus
    keyNavigationEnabled: true
    Accessible.role: Accessible.List
    Accessible.name: qsTr("Jobs")
    model: JobRows { id: rows }
    ScrollBar.vertical: ScrollBar {}

    JobText { id: words }

    delegate: Control {
        id: row

        required property string rowId
        required property string json
        readonly property var job: JSON.parse(json)

        objectName: "job-" + rowId
        width: root.width
        padding: 8
        leftPadding: 10
        Accessible.role: Accessible.ListItem
        Accessible.name: [words.title(job), words.status(job), words.reason(job)].filter(part => part !== "").join(", ")

        contentItem: RowLayout {
            spacing: 12

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                Label {
                    Layout.fillWidth: true
                    text: words.title(row.job)
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    text: [words.status(row.job), words.reason(row.job), words.placeRetry(row.job, root.geoapify)].filter(part => part !== "").join("\n")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: row.palette.placeholderText
                    font.pixelSize: 12
                }
            }

            JobControls {
                job: row.job
                actionRow: row
                actionCurrent: root.activeFocus && row.ListView.isCurrentItem
                available: root.available && row.job.id !== root.undoingReview
                onCommandRequested: (command, job) => root.commandRequested(command, job)
                onFocusLeft: root.forceActiveFocus()
            }

            ShellButton {
                objectName: "viewProgressButton"
                actionId: "view_progress"
                actionRow: row
                actionCurrent: root.activeFocus && row.ListView.isCurrentItem
                text: qsTr("View progress")
                Accessible.name: qsTr("%1, import for %2").arg(text).arg(GoogleAccounts.display(row.job.account))
                onClicked: root.commandRequested("view_progress", row.job)
            }
        }

        background: Rectangle {
            color: "transparent"
            border.width: root.activeFocus && row.ListView.isCurrentItem ? 2 : 0
            border.color: row.palette.accent

            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: row.palette.mid
            }
        }
    }

    Label {
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.topMargin: 16
        visible: root.count === 0
        text: qsTr("No jobs.")
        color: root.palette.placeholderText
    }
}
