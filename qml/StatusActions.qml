pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

RowLayout {
    id: root
    required property var account
    property bool ready: true
    property bool sourceActions: true
    property bool analyzeAction: true
    property bool indexAction: true
    signal requested(string task, var account)

    spacing: 3

    Repeater {
        model: [
            {task: "import", label: qsTr("Import Photos"), icon: "import", shown: root.sourceActions, eligible: true},
            {task: "update", label: qsTr("Update library"), icon: "update", shown: root.sourceActions, eligible: true},
            {task: "analyze", label: qsTr("Analyze waiting items"), icon: "analyze", shown: root.analyzeAction,
                eligible: root.account.counts.analysis_eligible > 0},
            {task: "index", label: qsTr("Index waiting photos"), icon: "browse", shown: root.indexAction,
                eligible: root.account.counts.index_eligible > 0}
        ]

        BitmapButton {
            required property var modelData
            objectName: "status_" + modelData.task + "_" + root.account.id
            visible: modelData.shown
            enabled: root.ready && modelData.eligible
            opacity: enabled ? 1 : 0.4
            text: qsTr("%1 for %2").arg(modelData.label).arg(root.account.address)
            icon.source: "icons/" + modelData.icon + ".png"
            onClicked: root.requested(modelData.task, root.account)
        }
    }
}
