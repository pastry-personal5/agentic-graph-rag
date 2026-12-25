pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// A job's call usage and, while it is queued or stopped, its call limit.
ColumnLayout {
    id: root

    required property var job
    required property int defaultLimit
    property bool available: true
    readonly property var calls: job?.calls ?? ({})
    readonly property string jobId: job?.id ?? ""
    readonly property string savedLimit: String(calls.limit ?? defaultLimit)
    readonly property bool analysis: ["analyze", "review", "concepts"].includes(job?.kind)
    readonly property bool editable: job?.state === "stopped"
        || (analysis || job?.kind === "import") && job?.state === "queued"
    property var limitDraft: null
    signal limitRequested(string limit)
    signal analyzeRequested()
    signal progressRequested(var job)

    spacing: 8
    onJobIdChanged: limitDraft = null
    onSavedLimitChanged: limitDraft = null

    JobText { id: words }

    Label {
        objectName: "callUsage"
        Layout.fillWidth: true
        text: words.calls(root.job)
        wrapMode: Text.WordWrap
    }

    Label {
        objectName: "descriptionsWritten"
        visible: !root.analysis
        text: root.calls.described === 1 ? qsTr("1 description written")
            : qsTr("%L1 descriptions written").arg(root.calls.described ?? 0)
        wrapMode: Text.WordWrap
        Layout.fillWidth: true
    }

    Label {
        objectName: "descriptionFailures"
        visible: !root.analysis && (root.calls.failed ?? 0) > 0
        text: root.calls.failed === 1 ? qsTr("1 item could not be described")
            : qsTr("%L1 items could not be described").arg(root.calls.failed ?? 0)
        wrapMode: Text.WordWrap
        Layout.fillWidth: true
    }

    Label {
        objectName: "waitingForAnalysis"
        visible: !root.analysis && root.job?.state === "done"
        text: qsTr("%L1 waiting for analysis").arg(root.calls.waitingAnalysis ?? 0)
        wrapMode: Text.WordWrap
        Layout.fillWidth: true
    }

    ShellButton {
        objectName: "goToAnalyzeButton"
        visible: !root.analysis && root.job?.state === "done" && (root.calls.waitingAnalysis ?? 0) > 0
            && !root.job.followUp?.id
        enabled: root.available
        text: qsTr("Go to Analyze")
        onClicked: root.analyzeRequested()
    }

    Label {
        objectName: "followUpStatus"
        Layout.fillWidth: true
        visible: text !== ""
        text: words.followUp(root.job)
        wrapMode: Text.WordWrap
    }

    ShellButton {
        objectName: "viewFollowUpButton"
        visible: Boolean(root.job?.followUp?.id)
        text: qsTr("View progress")
        Accessible.name: root.job?.followUp?.kind === "review" ? qsTr("View progress of the added review")
            : qsTr("View progress of the added analysis")
        onClicked: root.progressRequested(root.job.followUp)
    }

    Label {
        objectName: "originStatus"
        Layout.fillWidth: true
        visible: text !== ""
        text: words.origin(root.job)
        wrapMode: Text.WordWrap
    }

    ShellButton {
        objectName: "viewOriginButton"
        visible: Boolean(root.job?.origin)
        text: qsTr("View progress")
        Accessible.name: qsTr("View progress of the run that added this job")
        onClicked: root.progressRequested(root.job.origin)
    }

    GridLayout {
        visible: root.editable
        Layout.fillWidth: true
        columns: root.width < 435 ? 1 : 2
        columnSpacing: 10
        rowSpacing: 8

        CallLimitField {
            id: field
            Layout.fillWidth: true
            adaptive: true
            defaultLimit: root.defaultLimit
            showEstimate: false
            spent: (root.calls.used ?? 0) + (root.calls.reserved ?? 0)
            owner: root.job ? words.title(root.job) : ""
            draft: root.limitDraft ?? root.savedLimit
            onEdited: value => root.limitDraft = value ?? String(root.defaultLimit)
            onAccepted: save.clicked()
        }
        ShellButton {
            id: save
            objectName: "saveLimitButton"
            Layout.alignment: Qt.AlignTop
            // Center it on the field row, above the field's messages.
            Layout.topMargin: Math.max(0, (field.fieldHeight - implicitHeight) / 2)
            text: qsTr("Save limit")
            Accessible.name: field.label(text)
            enabled: root.available && field.valid && Number(field.text) !== root.calls.limit
            onClicked: if (enabled) root.limitRequested(field.text)
        }
    }
}
