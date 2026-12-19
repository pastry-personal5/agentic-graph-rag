pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScrollView {
    id: root
    objectName: indexing ? "indexProgress" : "analyzeProgress"
    property bool indexing: false

    required property var job
    required property var issues
    required property int defaultLimit
    required property bool available
    readonly property var progress: job?.analysisProgress ?? null

    signal commandRequested(string command, var job)
    signal moreIssuesRequested()
    signal focusLeft()

    contentWidth: availableWidth
    contentHeight: content.implicitHeight + 52
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
    JobText { id: words }

    ColumnLayout {
        id: content

        width: Math.max(0, Math.min(root.availableWidth - 52, 980))
        x: (root.availableWidth - width) / 2
        y: 26
        spacing: 14

        Label {
            text: words.title(root.job)
            Layout.fillWidth: true
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: 27
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }
        Label { text: words.status(root.job) }
        Label { visible: !root.indexing; text: root.job.analysisAll ? qsTr("All items") : qsTr("Waiting items") }

        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: root.progress
                ? (root.indexing ? qsTr("%L1 of %L2 photos indexed") : qsTr("%L1 of %L2 items analyzed"))
                    .arg(root.progress.succeeded).arg(root.progress.total)
                : root.indexing ? qsTr("Waiting to start…") : qsTr("Estimated items: %L1").arg(root.job.analysisEstimate ?? 0)
        }
        ProgressBar {
            Layout.fillWidth: true
            visible: Boolean(root.progress) && root.progress.total > 0 && root.job.state !== "done"
            to: Math.max(root.progress?.total ?? 0, 1)
            value: root.progress?.settled ?? 0
            Accessible.name: root.indexing ? qsTr("Index progress") : qsTr("Analysis progress")
        }
        Label {
            visible: !root.indexing && Boolean(root.progress)
            text: qsTr("%L1 triples published").arg(root.progress?.triples ?? 0)
        }
        Label {
            visible: (root.progress?.skipped ?? 0) > 0 || (root.progress?.failed ?? 0) > 0
            text: qsTr("%L1 skipped · %L2 failed").arg(root.progress?.skipped ?? 0).arg(root.progress?.failed ?? 0)
        }
        JobCalls {
            visible: !root.indexing
            Layout.fillWidth: true
            job: root.job
            defaultLimit: root.defaultLimit
            available: root.available
            onLimitRequested: limit => root.commandRequested("set_limit", Object.assign({}, root.job, {limit: limit}))
        }
        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: words.outcome(root.job)
            wrapMode: Text.WordWrap
        }
        JobControls {
            job: root.job
            available: root.available
            room: root.availableWidth - 52
            onFocusLeft: root.focusLeft()
            onCommandRequested: (command, job) => root.commandRequested(command, job)
        }
        ViewerIssues {
            visible: !root.indexing
            Layout.fillWidth: true
            failed: true
            analysis: true
            page: root.issues
            onMoreRequested: root.moreIssuesRequested()
        }
    }
}
