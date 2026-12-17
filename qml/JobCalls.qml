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
    readonly property bool editable: job?.kind === "import" && ["queued", "stopped"].includes(job?.state)
    signal limitRequested(string limit)

    spacing: 8

    JobText { id: words }

    Label {
        objectName: "callUsage"
        Layout.fillWidth: true
        text: words.calls(root.job)
        wrapMode: Text.WordWrap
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
