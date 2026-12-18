pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScrollView {
    id: root

    property var geoapify: null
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

        Label { text: root.job ? words.status(root.job) : "" }

        JobCalls {
            job: root.job
            defaultLimit: root.defaultLimit
            available: root.available
            Layout.fillWidth: true
            onAnalyzeRequested: root.commandRequested("new_analysis", null)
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
            visible: root.job?.state === "running"
            indeterminate: true
            Accessible.name: qsTr("Update progress")
        }

        ShellButton {
            objectName: "openUpdateItemButton"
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

        Label { text: qsTr("%L1 visited").arg(root.progress.processed ?? 0) }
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

        ImportDuplicates {
            Layout.fillWidth: true
            visible: root.confirmed.ready ?? false
            mode: "confirmed"
            page: root.confirmed
            onMoreRequested: root.moreCopiesRequested(false)
        }

        ViewerIssues {
            Layout.fillWidth: true
            page: root.failed
            failed: true
            onMoreRequested: root.moreIssuesRequested(true)
        }

        ViewerIssues {
            Layout.fillWidth: true
            page: root.notices
            failed: false
            onMoreRequested: root.moreIssuesRequested(false)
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
