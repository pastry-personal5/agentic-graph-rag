pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScrollView {
    id: root
    objectName: "reviewProgress"

    required property var job
    required property var changes
    required property var issues
    required property int defaultLimit
    required property bool available
    readonly property var progress: job?.analysisProgress ?? null
    readonly property bool finished: ["done", "failed", "canceled"].includes(job?.state)
    readonly property bool settled: finished || job?.state === "stopped"
    readonly property var counts: (changes.job === job?.id ? changes.counts ?? [] : [])
        .reduce((counts, entry) => Object.assign(counts, {[entry[0]]: entry[1]}), {})
    readonly property var undo: changes.undo?.job === job?.id ? changes.undo : null
    readonly property bool undoing: changes.undo?.state === "running"
    /// Where the pace is measured from: this run, while the view shows it.
    property var pace: null

    signal commandRequested(string command, var job)
    signal moreIssuesRequested()
    signal focusLeft()
    signal undoAllRequested()
    signal undoRequested(string change)
    signal kindRequested(string kind)
    signal moreChangesRequested()
    signal changeDismissed()
    signal browseRequested(string media)

    contentWidth: availableWidth
    contentHeight: content.implicitHeight + 52
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
    JobText { id: words }

    onJobChanged: {
        if (job?.state !== "running" || !progress)
            pace = null
        else if (pace?.id !== job.id || pace?.generation !== job.generation)
            pace = {id: job.id, generation: job.generation, at: Date.now(), settled: progress.settled, now: Date.now()}
        else
            pace = Object.assign({}, pace, {now: Date.now()})
    }

    /// Minutes left at this run's pace, or 0 before five items have finished.
    function minutesLeft(): int {
        const done = (progress?.settled ?? 0) - (pace?.settled ?? 0)
        return done < 5 || progress.total <= progress.settled ? 0
            : Math.max(1, Math.ceil((pace.now - pace.at) / done * (progress.total - progress.settled) / 60000))
    }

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
            contentItem: ColumnLayout {
                Label { text: qsTr("Overview"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Label {
                    Layout.fillWidth: true
                    text: words.status(root.job)
                    wrapMode: Text.Wrap
                }
                Label {
                    objectName: "reviewScope"
                    Layout.fillWidth: true
                    // The items are the results of the run that added this job.
                    visible: !root.job?.origin
                    text: words.reviewScope(root.job?.reviewScope)
                    wrapMode: Text.Wrap
                }
                Label {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: words.outcome(root.job)
                    wrapMode: Text.WordWrap
                }
                JobControls {
                    job: root.job
                    // Resuming would add changes while they are being undone.
                    available: root.available && !root.undoing
                    room: width
                    Layout.fillWidth: true
                    onFocusLeft: root.focusLeft()
                    onCommandRequested: (command, job) => root.commandRequested(command, job)
                }
            }
        }

        GridLayout {
            Layout.fillWidth: true
            columns: width >= 900 ? 2 : 1
            columnSpacing: 14
            rowSpacing: 14

            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                contentItem: ColumnLayout {
                    Label {
                        text: root.finished ? qsTr("Results") : qsTr("Progress")
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }
                    Label {
                        objectName: "reviewedItems"
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: root.progress ? qsTr("%L1 of %L2 items reviewed").arg(root.progress.succeeded).arg(root.progress.total)
                            : root.finished ? qsTr("Review did not start.")
                            : qsTr("Estimated items: %L1").arg(root.job?.analysisEstimate ?? 0)
                    }
                    ProgressBar {
                        Layout.fillWidth: true
                        visible: Boolean(root.progress) && root.progress.total > 0 && !root.finished
                        to: Math.max(root.progress?.total ?? 0, 1)
                        value: root.progress?.settled ?? 0
                        Accessible.name: qsTr("Review progress")
                    }
                    Label {
                        objectName: "reviewTimeLeft"
                        readonly property int minutes: root.minutesLeft()
                        visible: minutes > 0
                        text: minutes === 1 ? qsTr("Estimate: about 1 minute left")
                            : qsTr("Estimate: about %L1 minutes left").arg(minutes)
                    }
                    Label {
                        objectName: "reviewCurrentItem"
                        Layout.fillWidth: true
                        visible: root.job?.state === "running" && Boolean(root.changes.current)
                        text: qsTr("Checking: %1").arg(root.changes.current ?? "")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                    }
                    Label {
                        objectName: "reviewCheckedTriples"
                        visible: Boolean(root.progress)
                        text: qsTr("%L1 triples checked").arg(root.progress?.checked ?? 0)
                    }
                    Label {
                        objectName: "reviewCounts"
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: words.reviewKinds.filter(kind => root.counts[kind] > 0)
                            .map(kind => qsTr("%1: %L2").arg(words.reviewKind(kind)).arg(root.counts[kind])).join(" · ")
                        wrapMode: Text.WordWrap
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: (root.progress?.kept ?? 0) > 0
                        text: qsTr("%L1 owner corrections kept").arg(root.progress?.kept ?? 0)
                        wrapMode: Text.WordWrap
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
                contentItem: ColumnLayout {
                    Label { text: qsTr("AI calls"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                    JobCalls {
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

        ReviewChanges {
            job: root.job
            changes: root.changes
            canUndoAll: root.available && root.settled && !root.undoing && (root.progress?.triples ?? 0) > 0
            showUndoAll: root.settled && (root.progress?.triples ?? 0) > 0
            available: root.available
            onUndoAllRequested: root.undoAllRequested()
            onUndoRequested: change => root.undoRequested(change)
            onKindRequested: kind => root.kindRequested(kind)
            onMoreRequested: root.moreChangesRequested()
            onDismissed: root.changeDismissed()
            onBrowseRequested: media => root.browseRequested(media)
        }

        AnalyzeProblems {
            id: problems
            review: true
            visible: problems.hasProblems
            jobId: root.job?.id ?? ""
            page: root.issues
            count: root.progress?.failed ?? root.job?.calls?.failed ?? 0
            onMoreRequested: root.moreIssuesRequested()
        }
    }
}
