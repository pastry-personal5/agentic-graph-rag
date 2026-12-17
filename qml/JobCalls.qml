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
    readonly property bool analysis: job?.kind === "analyze"
    readonly property bool editable: job?.state === "stopped"
        || (analysis || job?.kind === "import") && job?.state === "queued"
    signal limitRequested(string limit)
    signal analyzeRequested()

    spacing: 8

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
        text: root.calls.failed === 1 ? qsTr("1 photo could not be described")
            : qsTr("%L1 photos could not be described").arg(root.calls.failed ?? 0)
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
        enabled: root.available
        text: qsTr("Go to Analyze")
        onClicked: root.analyzeRequested()
    }

    RowLayout {
        visible: root.editable
        spacing: 10

        CallLimitField {
            id: field
            defaultLimit: root.defaultLimit
            showEstimate: false
            spent: (root.calls.used ?? 0) + (root.calls.reserved ?? 0)
            owner: root.job ? words.title(root.job) : ""
            text: String(root.calls.limit ?? root.defaultLimit)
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
