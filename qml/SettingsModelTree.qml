pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

FocusScope {
    id: root

    required property var catalog
    required property var task
    required property string taskName
    required property var typeLabel
    required property var controller

    readonly property string assignedBackend: task.backend ?? ""
    readonly property string assignedModel: task.pinnedModel ?? task.model ?? ""
    property bool rootExpanded: true
    property var expanded: ({})
    property string focusKey: ""

    function backendExpanded(id: string): bool {
        return expanded[id] ?? (assignedBackend === id)
    }

    function setExpanded(id: string, open: bool): void {
        const next = Object.assign({}, expanded)
        next[id] = open
        expanded = next
    }

    onAssignedBackendChanged: {
        if (assignedBackend !== "") {
            rootExpanded = true
            setExpanded(assignedBackend, true)
            Qt.callLater(revealSelection)
        }
    }

    readonly property var visibleRows: {
        const rows = [{key: "root", depth: 0, text: qsTr("AI backends"), branch: true, open: rootExpanded}]
        if (!rootExpanded)
            return rows
        const backends = catalog.slice()
        if (assignedBackend && !backends.some(backend => backend.id === assignedBackend))
            backends.unshift({id: assignedBackend, alias: qsTr("Unavailable backend"), type: "", models: [], unavailable: true})
        for (const backend of backends) {
            const open = backendExpanded(backend.id)
            const selected = assignedBackend === backend.id
            const branchKey = JSON.stringify([backend.id])
            rows.push({key: branchKey, depth: 1, backend: backend.id, branch: true, open: open,
                text: backend.unavailable ? backend.alias : qsTr("%1 (%2)").arg(backend.alias).arg(typeLabel(backend.type)),
                selectable: !backend.unavailable, selected: selected && (!assignedModel || !open)})
            if (!open)
                continue
            const models = backend.pinnedModel ? [{id: backend.pinnedModel, name: backend.pinnedModel}] : backend.models
            if (selected && assignedModel && !models.some(model => model.id === assignedModel)) {
                rows.push({key: JSON.stringify([backend.id, assignedModel]), depth: 2,
                    text: backend.listing ? qsTr("%1 (saved)").arg(assignedModel) : qsTr("%1 (not listed)").arg(assignedModel), selected: true})
            }
            for (const model of models) {
                rows.push({key: JSON.stringify([backend.id, model.id]), depth: 2,
                    backend: backend.id, model: model.id, text: model.name,
                    selectable: true, selected: selected && assignedModel === model.id})
            }
            if (backend.listing || models.length === 0) {
                const message = backend.unavailable ? qsTr("Choose another backend.")
                    : backend.listing === "listing" ? qsTr("Loading models…")
                    : backend.listing ? words.waitReason(backend.listing) : qsTr("No models listed.")
                rows.push({key: JSON.stringify([backend.id, "status", null]), depth: 2, text: message})
            }
        }
        if (backends.length === 0)
            rows.push({key: "empty", depth: 1, text: qsTr("Add a backend in AI backends.")})
        return rows
    }

    function toggle(row: var): void {
        if (row.depth === 0)
            rootExpanded = !rootExpanded
        else
            setExpanded(row.backend, !row.open)
    }

    function activate(row: var): void {
        if (row.depth === 0) {
            toggle(row)
        } else if (row.selectable) {
            if (row.depth === 1) {
                setExpanded(row.backend, true)
                controller?.assign(task.id, row.backend)
            } else {
                controller?.selectModel(task.id, row.backend, row.model)
            }
        }
    }

    function revealSelection(): void {
        const index = visibleRows.findIndex(row => row.selected)
        if (index >= 0)
            tree.positionViewAtIndex(index, ListView.Contain)
    }

    onAssignedModelChanged: Qt.callLater(revealSelection)
    Component.onCompleted: Qt.callLater(revealSelection)

    objectName: "modelTree:" + task.id
    implicitHeight: 224
    JobText { id: words }

    Rectangle {
        anchors.fill: parent
        color: palette.window
        radius: 6
        border.width: 1
        border.color: tree.activeFocus ? palette.accent : palette.mid
    }

    ListView {
        id: tree
        anchors.fill: parent
        anchors.margins: 4
        clip: true
        model: root.visibleRows
        boundsBehavior: Flickable.StopAtBounds
        keyNavigationEnabled: false
        focus: true
        activeFocusOnTab: true
        Accessible.role: Accessible.Tree
        Accessible.name: qsTr("%1, AI Backend and Model").arg(root.taskName)
        ScrollBar.vertical: ScrollBar {}

        Keys.onPressed: event => {
            const rows = root.visibleRows
            const keys = rows.map(row => row.key)
            const selected = rows.findIndex(row => row.selected)
            const at = Math.max(0, root.focusKey ? keys.indexOf(root.focusKey) : selected)
            const row = rows[at]
            let next = at
            switch (event.key) {
            case Qt.Key_Down: next = Math.min(rows.length - 1, at + 1); break
            case Qt.Key_Up: next = Math.max(0, at - 1); break
            case Qt.Key_Right:
                if (row.branch && !row.open)
                    root.toggle(row)
                else if (row.branch && row.open && rows[at + 1]?.depth > row.depth)
                    next = at + 1
                break
            case Qt.Key_Left:
                if (row.branch && row.open)
                    root.toggle(row)
                else {
                    for (let i = at - 1; i >= 0; --i) {
                        if (rows[i].depth < row.depth) {
                            next = i
                            break
                        }
                    }
                }
                break
            case Qt.Key_Return:
            case Qt.Key_Enter:
            case Qt.Key_Space: root.activate(row); break
            default: return
            }
            root.focusKey = keys[next]
            tree.positionViewAtIndex(next, ListView.Contain)
            event.accepted = true
        }

        delegate: Item {
            id: node
            required property int index
            required property var modelData
            readonly property bool selected: modelData.selected ?? false
            readonly property bool focused: tree.activeFocus && (root.focusKey === modelData.key
                || root.focusKey === "" && (selected || index === 0 && !root.visibleRows.some(row => row.selected)))
            width: ListView.view.width
            height: Math.max(30, rowLabel.implicitHeight + 10)
            objectName: "modelNode:" + root.task.id + ":" + modelData.key
            Accessible.role: Accessible.TreeItem
            Accessible.name: modelData.branch ? qsTr("%1, %2").arg(modelData.text)
                .arg(modelData.open ? qsTr("expanded") : qsTr("collapsed")) : modelData.text
            Accessible.selectable: modelData.selectable ?? false
            Accessible.selected: selected
            Accessible.onPressAction: root.activate(modelData)

            Rectangle {
                anchors.fill: parent
                anchors.rightMargin: 12
                radius: 4
                visible: node.selected || node.focused || hover.hovered
                color: node.selected ? palette.highlight : palette.alternateBase
                border.width: node.focused ? 1 : 0
                border.color: palette.accent
            }
            HoverHandler { id: hover }
            MouseArea {
                anchors.fill: parent
                onClicked: {
                    tree.forceActiveFocus()
                    root.focusKey = node.modelData.key
                    root.activate(node.modelData)
                }
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 8 + node.modelData.depth * 20
                anchors.rightMargin: 20
                spacing: 6

                Label {
                    objectName: "modelDisclosure:" + root.task.id + ":" + node.modelData.key
                    Layout.preferredWidth: 20
                    Layout.fillHeight: true
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    text: node.modelData.branch ? (node.modelData.open ? "▾" : "▸") : node.selected ? "✓" : ""
                    color: node.selected ? palette.accent : palette.placeholderText
                    Accessible.ignored: true
                    MouseArea {
                        anchors.fill: parent
                        enabled: node.modelData.branch ?? false
                        onClicked: {
                            tree.forceActiveFocus()
                            root.focusKey = node.modelData.key
                            root.toggle(node.modelData)
                        }
                    }
                }
                Label {
                    id: rowLabel
                    Layout.fillWidth: true
                    text: node.modelData.text
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    font.weight: node.modelData.depth === 0 ? Font.DemiBold : Font.Normal
                    color: node.selected || node.modelData.branch || node.modelData.selectable
                        ? palette.text : palette.placeholderText
                }
            }
        }
    }
}
