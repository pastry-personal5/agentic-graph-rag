pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var view
    required property var controller
    required property color mutedText
    required property color separatorColor
    required property var typeLabel

    function taskName(id: string): string {
        switch (id) {
        case "photo_description": return qsTr("Generate photo title and description")
        case "video_description": return qsTr("Generate video title and description")
        case "build_triples": return qsTr("Build graph triples from descriptions")
        case "review_triples": return qsTr("Review graph triples")
        case "answer": return qsTr("Answer questions about the library")
        default: return id
        }
    }

    function effortName(code: string): string {
        switch (code) {
        case "off": return qsTr("Off")
        case "on": return qsTr("On")
        case "default": return qsTr("Use backend default")
        case "minimal": return qsTr("Minimal")
        case "max": return qsTr("Maximum")
        case "low": return qsTr("Low")
        case "medium": return qsTr("Medium")
        case "high": return qsTr("High")
        case "xhigh": return qsTr("Extra High")
        default: return code.startsWith("level:") ? code.slice(6) : code
        }
    }

    function statusText(task: var): string {
        switch (task.status) {
        case "supported": return qsTr("Supported. Dispatch starts when this task's workflow is available.")
        case "checking": return qsTr("Checking support…")
        case "listing": return qsTr("Waiting for the model list…")
        }
        return words.waitReason(task.reason)
    }

    JobText { id: words }

    property string sourceTaskId: ""
    readonly property var catalog: view.catalog ?? []
    readonly property var sourceTask: view.tasks.find(task => task.id === sourceTaskId)
    readonly property var sourceBackend: catalog.find(backend => backend.id === sourceTask?.backend)
    readonly property string sourceModel: sourceTask?.pinnedModel ?? sourceTask?.model ?? ""

    objectName: "settingsTasks"
    Layout.fillWidth: true
    spacing: 12

    Label {
        text: qsTr("Task assignments")
        font.bold: true
        font.pixelSize: 17
        Accessible.role: Accessible.Heading
    }

    Repeater {
        model: root.view.tasks.length
        delegate: SettingsTaskCard {
            required property int index
            task: root.view.tasks[index]
            taskName: root.taskName(task.id)
            taskStatus: root.statusText(task)
            catalog: root.catalog
            typeLabel: root.typeLabel
            controller: root.controller
            mutedText: root.mutedText
            separatorColor: root.separatorColor
            effortName: root.effortName
        }
    }

    Pane {
        Layout.fillWidth: true
        Layout.topMargin: 10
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
            spacing: 8

            Label {
                text: qsTr("Copy task assignment")
                font.bold: true
                font.pixelSize: 17
                Accessible.role: Accessible.Heading
            }
            RowLayout {
                Layout.fillWidth: true
                ShellButton {
                    objectName: "applyAllButton"
                    text: qsTr("Apply selected backend and model to all tasks")
                    enabled: root.sourceTask?.copyReady ?? false
                    onClicked: root.controller?.copyTaskAssignment(root.sourceTaskId)
                }
                Label {
                    Layout.fillWidth: true
                    visible: root.sourceTaskId !== ""
                    text: root.sourceTask?.copyReady
                        ? qsTr("%1 · %2").arg(root.sourceBackend?.alias ?? "").arg(root.sourceModel)
                        : qsTr("Select a task with an available backend and model.")
                    wrapMode: Text.Wrap
                    color: root.mutedText
                }
            }

            ButtonGroup { id: sourceGroup }
            Repeater {
                model: root.view.tasks.length
                delegate: RadioButton {
                    id: radio
                    required property int index
                    readonly property string taskId: root.view.tasks[index].id
                    objectName: "copyTaskRadio:" + taskId
                    Layout.fillWidth: true
                    ButtonGroup.group: sourceGroup
                    text: root.taskName(taskId)
                    checked: root.sourceTaskId === taskId
                    onClicked: root.sourceTaskId = taskId
                }
            }
        }
    }
}
