pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Every app action with its factory and current shortcuts. The header stays in
/// place while the rows scroll.
ColumnLayout {
    id: root

    required property var controller
    required property string title
    required property string fileMessage
    required property color mutedText
    required property color separatorColor
    readonly property var actions: JSON.parse(controller?.shortcuts ?? '{"actions":[]}').actions
    readonly property alias recording: editor.recording
    property string message: ""

    readonly property int actionWidth: 210
    readonly property int originalWidth: 80
    readonly property int currentWidth: 220
    readonly property int buttonWidth: 44

    function problemText(problem: var): string {
        const other = !problem.other ? "" : problem.other.context
            ? qsTr("%1 (%2)").arg(problem.other.name).arg(problem.other.context) : problem.other.name
        switch (problem.code) {
        case "unsafe": return qsTr("Use a key with Command or Control, or a function key.")
        case "editing": return qsTr("%1 is reserved for text editing.").arg(problem.text)
        case "window": return qsTr("%1 is reserved for a standard app or window command.").arg(problem.text)
        case "system": return qsTr("%1 is reserved for macOS.").arg(problem.text)
        case "repeated": return qsTr("%1 is already on this action.").arg(problem.text)
        case "used": return qsTr("%1 is used by %2.").arg(problem.text).arg(other)
        default: return qsTr("The change could not be saved. The previous shortcuts are kept.")
        }
    }

    /// Save a list, or the factory list for empty text, and return to the row.
    function save(index: int, bindings: string): void {
        const action = actions[index]
        const problem = controller.setShortcuts(action.id, bindings)
        message = problem ? qsTr("%1: %2").arg(action.name).arg(problemText(JSON.parse(problem))) : ""
        focusRow(index)
    }

    function focusRow(index: int): void {
        list.positionViewAtIndex(index, ListView.Contain);
        (list.itemAtIndex(index) as ShortcutRow)?.focusCurrent()
    }

    onVisibleChanged: message = ""
    objectName: "shortcutSettingsPane"
    spacing: 10

    Label {
        text: root.title
        font.pixelSize: 21
        font.bold: true
        Accessible.role: Accessible.Heading
    }

    Label {
        objectName: "shortcutMessage"
        Layout.fillWidth: true
        visible: text !== ""
        text: root.message || root.fileMessage
        color: "#ffb86b"
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.AlertMessage
    }

    component Cell: Label {
        font.pointSize: 11
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    component HeaderCell: Cell {
        color: root.mutedText
        font.weight: Font.DemiBold
    }

    component ShortcutRow: Rectangle {
        id: row

        required property int index
        // Removing the last binding leaves the row, so read through the index.
        readonly property var action: root.actions[index]

        function focusCurrent(): void {
            const first = bindings.itemAt(0)
            if (first)
                (first as BindingLine).focusBinding()
            else
                none.forceActiveFocus()
        }

        objectName: "shortcutRow:" + action.id
        implicitWidth: ListView.view.width
        implicitHeight: cells.implicitHeight + 12
        color: index % 2 ? "transparent" : palette.alternateBase
        Accessible.role: Accessible.Row
        Accessible.name: action.name

        RowLayout {
            id: cells
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 12

            ColumnLayout {
                Layout.preferredWidth: root.actionWidth
                Layout.maximumWidth: root.actionWidth
                spacing: 1

                Cell {
                    Layout.fillWidth: true
                    text: row.action.name
                    font.weight: Font.DemiBold
                }
                Cell {
                    objectName: "shortcutContext"
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: row.action.context
                    color: root.mutedText
                }
            }

            Cell {
                objectName: "originalShortcuts"
                Layout.preferredWidth: root.originalWidth
                text: row.action.factory.join("\n") || qsTr("None")
                color: row.action.factory.length ? palette.text : root.mutedText
            }

            ColumnLayout {
                Layout.preferredWidth: root.currentWidth
                Layout.maximumWidth: root.currentWidth
                spacing: 4

                Repeater {
                    id: bindings
                    model: row.action.current.length

                    delegate: BindingLine {
                        action: row.action
                        row: row.index
                    }
                }

                ShellButton {
                    id: none
                    objectName: "currentShortcut"
                    visible: row.action.current.length === 0
                    compact: true
                    quiet: true
                    text: qsTr("None")
                    Accessible.name: qsTr("%1, no shortcut").arg(row.action.name)
                    onClicked: editor.edit(row.index, 0)
                }
            }

            Cell {
                Layout.fillWidth: true
                // Without this, a long text takes width from the other columns.
                Layout.preferredWidth: 1
                text: row.action.explanation
                color: root.mutedText
            }

            Item {
                Layout.preferredWidth: root.buttonWidth
                implicitHeight: add.implicitHeight

                BitmapButton {
                    id: add
                    objectName: "addShortcutButton"
                    anchors.centerIn: parent
                    text: qsTr("Add shortcut")
                    icon.source: "icons/add.png"
                    Accessible.name: qsTr("Add shortcut for %1").arg(row.action.name)
                    onClicked: editor.add(row.index)
                }
            }

            Item {
                Layout.preferredWidth: root.buttonWidth
                implicitHeight: reset.implicitHeight

                BitmapButton {
                    id: reset
                    objectName: "resetShortcutButton"
                    anchors.centerIn: parent
                    enabled: row.action.custom
                    opacity: enabled ? 1 : 0.4
                    text: qsTr("Reset to Factory Default")
                    icon.source: "icons/reset.png"
                    Accessible.name: qsTr("Reset to Factory Default for %1").arg(row.action.name)
                    onClicked: root.save(row.index, "")
                }
            }
        }
    }

    component BindingLine: ColumnLayout {
        id: line

        required property int index
        required property var action
        required property int row
        // The repeater drops a line only after the list has shrunk.
        readonly property var binding: action.current[index] ?? ({text: "", spoken: "", problem: null})

        function focusBinding(): void { show.forceActiveFocus() }

        Layout.fillWidth: true
        spacing: 1

        RowLayout {
            Layout.fillWidth: true
            spacing: 6

            ShellButton {
                id: show
                objectName: "currentShortcut"
                Layout.fillWidth: true
                compact: true
                quiet: true
                text: line.binding.text
                Accessible.name: qsTr("%1, %2").arg(line.action.name).arg(line.binding.spoken)
                onClicked: editor.edit(line.row, line.index)
            }
            BitmapButton {
                objectName: "removeShortcutButton"
                text: qsTr("Remove shortcut")
                icon.source: "icons/remove.png"
                Accessible.name: qsTr("Remove %1 from %2").arg(line.binding.spoken).arg(line.action.name)
                onClicked: root.save(line.row, JSON.stringify(line.action.current
                    .filter((_, at) => at !== line.index).map(entry => entry.binding)))
            }
        }

        Cell {
            objectName: "inactiveShortcut"
            Layout.fillWidth: true
            Layout.leftMargin: 8
            visible: Boolean(line.binding.problem)
            text: line.binding.problem ? qsTr("Not active. %1").arg(root.problemText(line.binding.problem)) : ""
            color: "#ffb86b"
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: 10
        color: palette.base
        border.color: root.separatorColor

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 1
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 12
                Layout.rightMargin: 12
                Layout.topMargin: 9
                Layout.bottomMargin: 9
                spacing: 12

                HeaderCell { text: qsTr("Action"); Layout.preferredWidth: root.actionWidth; Layout.maximumWidth: root.actionWidth }
                HeaderCell { text: qsTr("Original"); Layout.preferredWidth: root.originalWidth }
                HeaderCell { text: qsTr("Current"); leftPadding: 8; Layout.preferredWidth: root.currentWidth; Layout.maximumWidth: root.currentWidth }
                HeaderCell { text: qsTr("Explanation"); Layout.fillWidth: true; Layout.preferredWidth: 1 }
                HeaderCell { text: qsTr("Add"); horizontalAlignment: Text.AlignHCenter; Layout.preferredWidth: root.buttonWidth }
                HeaderCell { text: qsTr("Reset"); horizontalAlignment: Text.AlignHCenter; Layout.preferredWidth: root.buttonWidth }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: root.separatorColor
            }

            ListView {
                id: list
                objectName: "shortcutTable"
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // A count keeps the rows, their focus and the scroll position when a list changes.
                model: root.actions.length
                Accessible.role: Accessible.Table
                Accessible.name: root.title
                ScrollBar.vertical: ScrollBar {}
                delegate: ShortcutRow {}
            }
        }
    }

    ShortcutEditor {
        id: editor
        controller: root.controller
        mutedText: root.mutedText
        problemText: root.problemText
        action: root.actions[row] ?? null
        onClosed: root.focusRow(row)
    }
}
