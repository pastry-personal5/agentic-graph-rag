pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property var task
    required property string taskName
    required property string taskStatus
    required property var catalog
    required property var typeLabel
    required property var controller
    required property color mutedText
    required property color separatorColor
    required property var effortName

    readonly property var effortItems: {
        if (!task.backend || !(task.model || task.pinnedModel))
            return []
        const items = task.efforts.map(effort => ({value: effort, text: effort === "default" && task.inheritedEffort ? qsTr("Use backend default (%1)").arg(effortName(task.inheritedEffort)) : effortName(effort)}))
        if (task.effort && !task.efforts.includes(task.effort)) {
            const backend = catalog.find(row => row.id === task.backend)
            const unknown = !backend || backend.listing || !backend.models.some(model => model.id === (task.model || task.pinnedModel))
            items.unshift({value: task.effort, text: (unknown ? qsTr("%1 (saved)") : qsTr("%1 (not offered)")).arg(effortName(task.effort))})
        }
        if (!task.effort && items.length > 0)
            items.unshift({value: "", text: qsTr("Choose effort")})
        return items
    }

    objectName: "taskCard:" + task.id
    Layout.fillWidth: true
    padding: 16
    background: Rectangle {
        radius: 10
        color: root.palette.base
        border.width: 1
        border.color: root.separatorColor
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 12

        Label {
            Layout.fillWidth: true
            text: root.taskName
            font.pixelSize: 15
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.Heading
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 20

            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 800
                Layout.alignment: Qt.AlignTop
                spacing: 6

                Label { text: qsTr("AI Backend and Model"); color: root.mutedText }
                SettingsModelTree {
                    Layout.fillWidth: true
                    catalog: root.catalog
                    task: root.task
                    taskName: root.taskName
                    typeLabel: root.typeLabel
                    controller: root.controller
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 340
                Layout.alignment: Qt.AlignTop
                spacing: 6

                Label { text: qsTr("Reasoning Effort"); color: root.mutedText }
                ComboBox {
                    objectName: "taskEffortBox"
                    Layout.fillWidth: true
                    enabled: root.task.efforts.length > 0
                    model: root.effortItems.length > 0 ? root.effortItems : [{value: "", text: "—"}]
                    textRole: "text"
                    valueRole: "value"
                    currentIndex: Math.max(0, root.effortItems.findIndex(item => item.value === (root.task.effort ?? "")))
                    Accessible.name: qsTr("%1, Reasoning Effort").arg(root.taskName)
                    onActivated: {
                        if (currentValue !== "" && currentValue !== root.task.effort && root.task.efforts.includes(currentValue))
                            root.controller?.setEffort(root.task.id, currentValue)
                    }
                }
                Label {
                    Layout.topMargin: 12
                    text: qsTr("Task status")
                    color: root.mutedText
                }
                Label {
                    objectName: "taskStatus"
                    Layout.fillWidth: true
                    text: root.taskStatus
                    color: root.task.status === "waiting" ? "#ffb86b" : root.palette.text
                    wrapMode: Text.Wrap
                }
            }
        }
    }
}
