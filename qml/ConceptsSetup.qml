pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Starts the job that places labels in concepts, and shows its runs.
ScrollView {
    id: root
    objectName: "conceptsSetup"

    required property var setup
    required property var history
    /// The run to show, or null for a new one.
    required property var job
    required property var issues
    /// The assigned task, as Settings describes it.
    required property var task
    required property int defaultLimit
    required property bool available
    readonly property var pending: setup.pending ?? null
    readonly property bool all: pending?.all ?? allLabels.checked
    readonly property var estimate: (all ? setup.estimate?.all : setup.estimate?.waiting) ?? null
    readonly property bool needsModel: (estimate?.calls ?? 0) > 0 && typeof setup.estimate.metered !== "boolean"
    readonly property var progress: job?.analysisProgress ?? null
    signal closeRequested()
    signal estimateRequested()
    signal startRequested(bool all, string limit)
    signal jobRequested(string id)
    signal commandRequested(string command, var job)
    signal moreHistoryRequested()

    contentWidth: availableWidth
    contentHeight: content.implicitHeight + 52
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    function focusFirst(): void {
        (job ? newRun : pending ? start : waitingLabels).forceActiveFocus()
    }

    Component.onCompleted: if (pending?.all === true) allLabels.checked = true

    JobText { id: words }

    ColumnLayout {
        id: content

        x: (root.availableWidth - width) / 2
        y: 26
        width: Math.max(0, Math.min(root.availableWidth - 52, 740))
        spacing: 14

        RowLayout {
            Layout.fillWidth: true

            Label {
                Layout.fillWidth: true
                text: root.job ? words.title(root.job) : qsTr("Organize labels")
                font.pixelSize: 27
                font.weight: Font.DemiBold
                elide: Text.ElideRight
                Accessible.role: Accessible.Heading
            }
            ShellButton {
                id: newRun
                objectName: "newConceptsRun"
                visible: root.job !== null
                text: qsTr("New run")
                onClicked: root.jobRequested("")
            }
            ShellButton {
                objectName: "closeConceptsSetup"
                text: qsTr("Back to themes")
                onClicked: root.closeRequested()
            }
        }

        Label {
            Layout.fillWidth: true
            visible: root.job === null
            text: qsTr("AI places each theme, activity and thing in a fixed list of concepts, such as “oak” in Trees. It gets the label and a short excerpt of a saved text. Concepts that you chose are kept.")
            wrapMode: Text.WordWrap
            color: palette.placeholderText
        }

        DetailCard {
            visible: root.job === null
            contentItem: ColumnLayout {
                Label { text: qsTr("Scope"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }

                ButtonGroup { id: scope }

                RadioButton {
                    id: waitingLabels
                    objectName: "waitingLabels"
                    text: qsTr("Waiting labels")
                    checked: true
                    enabled: !root.pending
                    ButtonGroup.group: scope
                }
                RadioButton {
                    id: allLabels
                    objectName: "allLabels"
                    text: qsTr("All labels")
                    enabled: !root.pending
                    ButtonGroup.group: scope
                }
                Label {
                    Layout.fillWidth: true
                    text: qsTr("All labels places earlier AI choices again, for example after you choose a better model.")
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                }
            }
        }

        DetailCard {
            visible: root.job === null
            contentItem: ColumnLayout {
                Label { text: qsTr("AI calls"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Label {
                    objectName: "conceptsModel"
                    Layout.fillWidth: true
                    text: root.needsModel || !root.task?.model
                        ? qsTr("Choose a backend and model for Organize labels in Settings.")
                        : qsTr("Model: %1").arg(root.task.model)
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                }
                CallLimitField {
                    id: limit
                    Layout.fillWidth: true
                    adaptive: true
                    defaultLimit: root.pending?.limit ?? root.defaultLimit
                    locked: Boolean(root.pending)
                    showEstimate: root.estimate !== null && !root.needsModel
                    estimate: root.setup.estimate?.metered === true ? root.estimate?.calls ?? -1 : 0
                    onAccepted: start.clicked()
                }
            }
        }

        DetailCard {
            visible: root.job === null
            contentItem: ColumnLayout {
                Label { text: qsTr("Ready to start"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Label {
                    objectName: "conceptsEstimate"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: {
                        if (root.setup.estimateFailed)
                            return qsTr("The labels could not be counted.")
                        if (!root.estimate)
                            return qsTr("Counting labels…")
                        if (root.estimate.labels === 0)
                            return root.all ? qsTr("There are no labels to place.") : qsTr("No labels are waiting.")
                        const labels = root.estimate.labels === 1 ? qsTr("1 label")
                            : qsTr("%L1 labels").arg(root.estimate.labels)
                        return root.estimate.calls === 0 ? qsTr("%1, all with a known concept").arg(labels)
                            : root.estimate.calls === 1 ? qsTr("%1 in 1 batch").arg(labels)
                            : qsTr("%1 in %L2 batches").arg(labels).arg(root.estimate.calls)
                    }
                }
                RowLayout {
                    ShellButton {
                        id: start
                        objectName: "startConcepts"
                        actionId: "start_concepts"
                        text: root.pending ? qsTr("Retry start") : qsTr("Start")
                        highlighted: true
                        enabled: root.available && (Boolean(root.pending)
                            || (root.estimate?.labels ?? 0) > 0 && !root.needsModel && limit.valid)
                        onClicked: if (enabled) root.startRequested(root.all, limit.text)
                    }
                    ShellButton {
                        objectName: "retryConceptsEstimate"
                        visible: root.setup.estimateFailed === true || root.needsModel
                        text: root.needsModel ? qsTr("Check again") : qsTr("Retry count")
                        onClicked: root.estimateRequested()
                    }
                }
            }
        }

        DetailCard {
            visible: root.job !== null
            contentItem: ColumnLayout {
                Label {
                    objectName: "conceptsStatus"
                    Layout.fillWidth: true
                    text: root.job ? words.status(root.job) : ""
                    wrapMode: Text.WordWrap
                }
                Label {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: root.job ? words.reason(root.job) : ""
                    wrapMode: Text.WordWrap
                }
                Label {
                    objectName: "conceptsProgress"
                    Layout.fillWidth: true
                    text: root.progress ? qsTr("%L1 of %L2 labels placed").arg(root.progress.succeeded).arg(root.progress.total)
                        : qsTr("Estimated labels: %L1").arg(root.job?.analysisEstimate ?? 0)
                    wrapMode: Text.WordWrap
                }
                ProgressBar {
                    Layout.fillWidth: true
                    visible: (root.progress?.total ?? 0) > 0 && !["done", "failed", "canceled"].includes(root.job?.state)
                    to: Math.max(root.progress?.total ?? 0, 1)
                    value: root.progress?.settled ?? 0
                    Accessible.name: qsTr("Organizing progress")
                }
                Label {
                    Layout.fillWidth: true
                    visible: (root.progress?.skipped ?? 0) > 0
                    text: qsTr("%L1 no longer needed a concept").arg(root.progress?.skipped ?? 0)
                    wrapMode: Text.WordWrap
                }
                Label {
                    objectName: "conceptsFailures"
                    Layout.fillWidth: true
                    visible: (root.progress?.failed ?? 0) > 0
                    text: [words.problem({kind: "entries", job: root.job ?? {}})].concat(
                        [...new Set((root.issues?.rows ?? []).map(row => words.conceptsFailure(row.cause)))]).join("\n")
                    wrapMode: Text.WordWrap
                }
                JobControls {
                    Layout.fillWidth: true
                    job: root.job
                    available: root.available
                    room: width
                    onFocusLeft: newRun.forceActiveFocus()
                    onCommandRequested: (command, job) => root.commandRequested(command, job)
                }
            }
        }

        DetailCard {
            visible: root.job !== null
            contentItem: ColumnLayout {
                Label { text: qsTr("AI calls"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                JobCalls {
                    Layout.fillWidth: true
                    job: root.job
                    defaultLimit: root.defaultLimit
                    available: root.available
                    onLimitRequested: limit => root.commandRequested("set_limit", Object.assign({}, root.job, {limit: limit}))
                }
            }
        }

        DetailCard {
            visible: runs.count > 0
            contentItem: ColumnLayout {
                Label { text: qsTr("History"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Repeater {
                    id: runs
                    model: root.history.rows ?? []
                    delegate: RowLayout {
                        id: run
                        required property var modelData
                        Layout.fillWidth: true

                        Label {
                            Layout.fillWidth: true
                            text: [words.when(run.modelData.created), words.scope(run.modelData), words.state(run.modelData)].join(" · ")
                            elide: Text.ElideRight
                        }
                        ShellButton {
                            objectName: "conceptsRun-" + run.modelData.id
                            compact: true
                            text: qsTr("View")
                            enabled: root.job?.id !== run.modelData.id
                            Accessible.name: qsTr("View run from %1").arg(words.when(run.modelData.created))
                            onClicked: root.jobRequested(run.modelData.id)
                        }
                    }
                }
                ShellButton {
                    objectName: "moreConceptsHistory"
                    visible: root.history.more === true
                    compact: true
                    text: qsTr("Show more")
                    onClicked: root.moreHistoryRequested()
                }
            }
        }
    }
}
