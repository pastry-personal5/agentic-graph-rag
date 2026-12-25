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

    readonly property bool finished: ["done", "failed", "canceled"].includes(job?.state)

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
        DetailCard {
            framed: !root.indexing
            contentItem: ColumnLayout {
                Label { visible: !root.indexing; text: qsTr("Overview"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Label {
                    Layout.fillWidth: true
                    text: words.status(root.job)
                    wrapMode: Text.Wrap
                }
                Label { visible: !root.indexing; text: root.job.analysisAll ? qsTr("All items") : qsTr("Waiting items") }

                Label {
                    objectName: "analysisOutcome"
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: words.outcome(root.job)
                    wrapMode: Text.WordWrap
                }
                JobControls {
                    job: root.job
                    available: root.available
                    room: width
                    Layout.fillWidth: true
                    onFocusLeft: root.focusLeft()
                    onCommandRequested: (command, job) => root.commandRequested(command, job)
                }
            }
        }
        GridLayout {
            Layout.fillWidth: true
            columns: !root.indexing && width >= 900 ? 2 : 1
            columnSpacing: 14
            rowSpacing: 14
            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                framed: !root.indexing
                contentItem: ColumnLayout {
                    Label { visible: !root.indexing; text: root.finished ? qsTr("Results") : qsTr("Progress"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: root.progress
                            ? (root.indexing ? qsTr("%L1 of %L2 photos indexed") : qsTr("%L1 of %L2 items analyzed"))
                                .arg(root.progress.succeeded).arg(root.progress.total)
                            : !root.indexing && root.finished ? qsTr("Analysis did not start.")
                            : root.indexing ? qsTr("Waiting to start…")
                            : qsTr("Estimated items: %L1").arg(root.job.analysisEstimate ?? 0)
                    }
                    ProgressBar {
                        Layout.fillWidth: true
                        visible: Boolean(root.progress) && root.progress.total > 0 && !root.finished
                        to: Math.max(root.progress?.total ?? 0, 1)
                        value: root.progress?.settled ?? 0
                        Accessible.name: root.indexing ? qsTr("Index progress") : qsTr("Analysis progress")
                    }
                    Label {
                        objectName: "analysisWebReason"
                        Layout.fillWidth: true
                        visible: !root.finished && text !== ""
                        text: words.webReason(root.job?.analysisWebReason ?? "")
                        wrapMode: Text.WordWrap
                    }
                    Label {
                        visible: !root.indexing && Boolean(root.progress)
                        text: qsTr("%L1 triples published").arg(root.progress?.triples ?? 0)
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: (root.progress?.skipped ?? 0) > 0 || (root.progress?.failed ?? 0) > 0
                        text: qsTr("%L1 skipped · %L2 failed").arg(root.progress?.skipped ?? 0).arg(root.progress?.failed ?? 0)
                        wrapMode: Text.Wrap
                    }
                }
            }
            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                visible: !root.indexing
                contentItem: ColumnLayout {
                    Label { visible: !root.indexing; text: qsTr("AI calls"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                    JobCalls {
                        visible: !root.indexing
                        Layout.fillWidth: true
                        job: root.job
                        defaultLimit: root.defaultLimit
                        available: root.available
                        onProgressRequested: job => root.commandRequested("view_progress", job)
                        onLimitRequested: limit => root.commandRequested("set_limit", Object.assign({}, root.job, {limit: limit}))
                    }
                }
            }
        }

        AnalyzeProblems {
            id: problems
            visible: !root.indexing && problems.hasProblems
            jobId: root.job?.id ?? ""
            page: root.issues
            count: root.progress?.failed ?? root.job?.calls?.failed ?? 0
            onMoreRequested: root.moreIssuesRequested()
        }
    }
}
