pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property var view
    required property var controller
    required property color mutedText
    required property color separatorColor
    required property var typeLabel

    readonly property Dialog applyDialog: applyDialog
    readonly property var savedBackends: view.backends.filter(backend => backend.saved)

    function taskName(id: string): string {
        switch (id) {
        case "photo_title": return qsTr("Generate photo title")
        case "photo_description": return qsTr("Generate photo description")
        case "video_title": return qsTr("Generate video title")
        case "video_description": return qsTr("Generate video description")
        case "build_triples": return qsTr("Build graph triples from descriptions")
        case "review_triples": return qsTr("Review graph triples")
        case "answer": return qsTr("Answer questions about the library")
        default: return id
        }
    }

    function effortName(code: string): string {
        switch (code) {
        case "low": return qsTr("Low")
        case "medium": return qsTr("Medium")
        case "high": return qsTr("High")
        case "xhigh": return qsTr("Extra High")
        default: return code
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

    objectName: "settingsTasks"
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
        spacing: 10

        RowLayout {
            Layout.fillWidth: true

            Label {
                Layout.fillWidth: true
                text: qsTr("Task assignments")
                font.bold: true
                font.pixelSize: 15
                Accessible.role: Accessible.Heading
            }

            ShellButton {
                objectName: "applyAllButton"
                quiet: true
                text: qsTr("Apply backend to all tasks…")
                enabled: root.savedBackends.length > 0
                onClicked: applyDialog.open()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10

            Label { text: qsTr("Task"); color: root.mutedText; Layout.fillWidth: true }
            Label { text: qsTr("AI Backend"); color: root.mutedText; Layout.preferredWidth: 220 }
            Label { text: qsTr("Model"); color: root.mutedText; Layout.preferredWidth: 220 }
            Label { text: qsTr("Reasoning Effort"); color: root.mutedText; Layout.preferredWidth: 150 }
        }

        Repeater {
            model: root.view.tasks.length

            delegate: RowLayout {
                id: row

                required property int index
                readonly property var task: root.view.tasks[index]
                readonly property string name: root.taskName(task.id)
                readonly property bool assignedSaved: root.savedBackends.some(backend => backend.id === task.backend)
                readonly property var backendItems: {
                    const items = root.savedBackends.map(backend => ({
                        value: backend.id,
                        text: qsTr("%1 (%2)").arg(backend.savedAlias).arg(root.typeLabel(backend.type))
                    }))
                    if (!task.backend)
                        items.unshift({value: "", text: qsTr("Choose backend")})
                    else if (!assignedSaved)
                        items.unshift({value: task.backend, text: qsTr("Unavailable backend")})
                    return items
                }
                readonly property var modelItems: {
                    const items = task.models.map(model => ({value: model.id, text: model.name}))
                    if (task.model && !items.some(item => item.value === task.model))
                        items.unshift({value: task.model, text: qsTr("%1 (not listed)").arg(task.model)})
                    if (!task.model)
                        items.unshift({value: "", text: qsTr("Choose model")})
                    return items
                }
                readonly property var effortItems: {
                    const items = task.efforts.map(effort => ({value: effort, text: root.effortName(effort)}))
                    if (task.effort && !task.efforts.includes(task.effort))
                        items.unshift({value: task.effort, text: qsTr("%1 (not offered)").arg(root.effortName(task.effort))})
                    if (!task.effort && items.length > 0)
                        items.unshift({value: "", text: qsTr("Choose effort")})
                    return items
                }

                Layout.fillWidth: true
                spacing: 10

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        Layout.fillWidth: true
                        text: row.name
                        wrapMode: Text.WordWrap
                    }

                    Label {
                        objectName: "taskStatus"
                        Layout.fillWidth: true
                        text: root.statusText(row.task)
                        color: row.task.status === "waiting" ? "#ffb86b" : root.mutedText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }

                ComboBox {
                    objectName: "taskBackendBox"
                    Layout.preferredWidth: 220
                    model: row.backendItems
                    textRole: "text"
                    valueRole: "value"
                    currentIndex: Math.max(0, row.backendItems.findIndex(item => item.value === (row.task.backend ?? "")))
                    Accessible.name: qsTr("%1, AI Backend").arg(row.name)
                    onActivated: {
                        if (currentValue !== "" && row.task.backend !== currentValue)
                            root.controller?.assign(row.task.id, currentValue)
                    }
                }

                Item {
                    Layout.preferredWidth: 220
                    implicitHeight: modelBox.implicitHeight

                    ComboBox {
                        id: modelBox
                        objectName: "taskModelBox"
                        anchors.fill: parent
                        visible: row.assignedSaved && !row.task.pinnedModel
                        model: row.modelItems
                        textRole: "text"
                        valueRole: "value"
                        currentIndex: Math.max(0, row.modelItems.findIndex(item => item.value === (row.task.model ?? "")))
                        Accessible.name: qsTr("%1, Model").arg(row.name)
                        onActivated: {
                            if (currentValue !== "" && currentValue !== row.task.model)
                                root.controller?.setModel(row.task.id, currentValue)
                        }
                    }

                    Label {
                        objectName: "pinnedModel"
                        anchors.verticalCenter: parent.verticalCenter
                        visible: !modelBox.visible
                        text: row.assignedSaved ? (row.task.pinnedModel ?? "") : ""
                        color: root.mutedText
                    }
                }

                Item {
                    Layout.preferredWidth: 150
                    implicitHeight: effortBox.implicitHeight

                    ComboBox {
                        id: effortBox
                        objectName: "taskEffortBox"
                        anchors.fill: parent
                        visible: modelBox.visible && row.effortItems.length > 0
                        model: row.effortItems
                        textRole: "text"
                        valueRole: "value"
                        currentIndex: Math.max(0, row.effortItems.findIndex(item => item.value === (row.task.effort ?? "")))
                        Accessible.name: qsTr("%1, Reasoning Effort").arg(row.name)
                        onActivated: {
                            if (currentValue !== "" && currentValue !== row.task.effort)
                                root.controller?.setEffort(row.task.id, currentValue)
                        }
                    }

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: !effortBox.visible
                        text: "—"
                        color: root.mutedText
                        Accessible.name: qsTr("No reasoning effort")
                    }
                }
            }
        }
    }

    Dialog {
        id: applyDialog
        objectName: "applyAllDialog"
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        title: qsTr("Apply backend to all tasks")
        standardButtons: Dialog.Cancel | Dialog.Apply
        onAboutToShow: applyBox.currentIndex = 0
        onApplied: {
            root.controller?.applyToAll(applyBox.currentValue)
            close()
        }

        ColumnLayout {
            spacing: 8

            Label {
                text: qsTr("Every task will use this backend. Tasks that change backend need their model and effort chosen again.")
                wrapMode: Text.WordWrap
                Layout.preferredWidth: 360
            }

            ComboBox {
                id: applyBox
                objectName: "applyAllBox"
                Layout.fillWidth: true
                model: root.savedBackends.map(backend => ({
                    value: backend.id,
                    text: qsTr("%1 (%2)").arg(backend.savedAlias).arg(root.typeLabel(backend.type))
                }))
                textRole: "text"
                valueRole: "value"
                Accessible.name: qsTr("Backend for all tasks")
            }
        }
    }
}
