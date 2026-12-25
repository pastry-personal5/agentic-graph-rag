pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScrollView {
    id: root

    property var geoapify: null
    property string playback: ""
    required property var job
    required property var confirmed
    required property var likely
    required property var failed
    required property var notices
    property int defaultLimit: 10000
    property bool available: true
    signal commandRequested(string command, var job)
    signal moreCopiesRequested(bool likely)
    signal moreIssuesRequested(bool failed)
    readonly property var progress: job?.updateProgress ?? ({})
    readonly property bool reportColumns: availableWidth >= 680
    contentWidth: availableWidth
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    JobText { id: words }

    ColumnLayout {
        width: Math.min(root.availableWidth - 52, 980)
        x: (root.availableWidth - width) / 2
        y: 26
        spacing: 14

        Label {
            Layout.fillWidth: true
            text: root.job ? words.title(root.job) : ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: 27
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        Label {
            objectName: "updateStatus"
            text: root.job ? [words.status(root.job), words.playbackPhase(root.playback)].filter(Boolean).join(" · ") : ""
        }

        JobCalls {
            job: root.job
            defaultLimit: root.defaultLimit
            available: root.available
            Layout.fillWidth: true
            onAnalyzeRequested: root.commandRequested("new_analysis", null)
            onProgressRequested: job => root.commandRequested("view_progress", job)
            onLimitRequested: limit => root.commandRequested("set_limit", Object.assign({}, root.job, {limit: limit}))
        }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: root.job ? words.outcome(root.job) : ""
            wrapMode: Text.WordWrap
        }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: words.placeRetry(root.job, root.geoapify)
            wrapMode: Text.WordWrap
        }

        ProgressBar {
            Layout.fillWidth: true
            visible: root.job?.state === "running" && root.playback !== "paused"
            indeterminate: true
            Accessible.name: qsTr("Update progress")
        }

        ShellButton {
            objectName: "openUpdateItemButton"
            actionId: "open_update_item"
            visible: root.job?.state === "stopped" && Boolean(root.job?.updateTarget)
            text: qsTr("Open Item")
            onClicked: root.commandRequested("open_update_item", root.job)
        }

        ShellButton {
            objectName: "cancelUpdateButton"
            visible: root.job?.state === "stopped"
            enabled: root.available
            text: qsTr("Cancel job…")
            onClicked: root.commandRequested("cancel_job", root.job)
        }

        ShellButton {
            objectName: "confirmMovesAndCopiesButton"
            actionId: "confirm_moves_and_copies"
            visible: root.job?.state === "done"
            enabled: root.available
            text: qsTr("Confirm moves and copies…")
            onClicked: root.commandRequested("confirm_moves_and_copies", root.job)
        }

        Label {
            objectName: "updateVisited"
            text: qsTr("%L1 visited").arg(root.progress.processed ?? 0)
        }
        Label { text: qsTr("%L1 added").arg(root.progress.added ?? 0) }
        Label { text: qsTr("%L1 matched").arg(root.progress.matched ?? 0) }
        Label {
            visible: (root.progress.failed ?? 0) > 0
            text: qsTr("%L1 could not be read completely").arg(root.progress.failed ?? 0)
        }
        Label {
            visible: (root.progress.suppressed ?? 0) > 0
            text: qsTr("%L1 previously removed").arg(root.progress.suppressed ?? 0)
        }

        GridLayout {
            Layout.fillWidth: true
            columns: root.reportColumns ? 2 : 1
            rowSpacing: 16
            columnSpacing: 16

            ProgressReportCard {
                objectName: "updateProblemsCard"
                title: (root.progress.failed ?? 0) > 0 ? qsTr("Problems (%L1)").arg(root.progress.failed) : qsTr("Problems")
                reportKey: root.job?.id ?? ""
                visible: (root.failed.rows?.length ?? 0) > 0 || (root.notices.rows?.length ?? 0) > 0
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 390

                ViewerIssues {
                    Layout.fillWidth: true
                    compact: true
                    page: root.failed
                    failed: true
                    onMoreRequested: root.moreIssuesRequested(true)
                }
                ViewerIssues {
                    Layout.fillWidth: true
                    compact: true
                    page: root.notices
                    failed: false
                    onMoreRequested: root.moreIssuesRequested(false)
                }
            }

            ProgressReportCard {
                objectName: "updateDuplicatesCard"
                title: qsTr("Duplicates")
                reportKey: root.job?.id ?? ""
                visible: Boolean(root.confirmed.ready || root.likely.ready)
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 390

                ImportDuplicates {
                    Layout.fillWidth: true
                    visible: root.confirmed.ready ?? false
                    mode: "confirmed"
                    page: root.confirmed
                    onMoreRequested: root.moreCopiesRequested(false)
                }
                ImportDuplicates {
                    Layout.fillWidth: true
                    visible: root.likely.ready ?? false
                    mode: "likely"
                    page: root.likely
                    onMoreRequested: root.moreCopiesRequested(true)
                }
            }
        }
    }
}
