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
            {task: "import", label: qsTr("Import Photos"), icon: "import"},
            {task: "update", label: qsTr("Update library"), icon: "update"},
            {task: "analyze", label: qsTr("Analyze waiting items"), icon: "analyze"},
            {task: "index", label: qsTr("Index waiting photos"), icon: "browse"}
        ]

        BitmapButton {
            required property var modelData
            objectName: "status_" + modelData.task + "_" + root.account.id
            visible: modelData.task === "analyze" ? root.analyzeAction
                : modelData.task === "index" ? root.indexAction : root.sourceActions
            enabled: root.ready && (modelData.task === "analyze" ? root.account.counts.analysis_eligible > 0
                : modelData.task === "index" ? root.account.counts.index_eligible > 0 : true)
            opacity: enabled ? 1 : 0.4
            text: qsTr("%1 for %2").arg(modelData.label).arg(root.account.address)
            icon.source: "icons/" + modelData.icon + ".png"
            onClicked: root.requested(modelData.task, root.account)
        }
    }
}
