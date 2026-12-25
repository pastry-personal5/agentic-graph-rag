pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Edits the whole shortcut list of one action. Nothing changes until Apply.
Dialog {
    id: root

    required property var controller
    required property color mutedText
    required property var problemText
    /// The table row being edited, and its action.
    property int row: -1
    property var action: null
    property var draft: []
    readonly property var shown: draft.length ? JSON.parse(controller.shortcutTexts(JSON.stringify(draft))) : []
    /// The position being recorded. One past the end adds a shortcut.
    property int target: -1
    readonly property bool recording: visible && target >= 0
    property string message: ""

    function start(index: int): void {
        row = index
        draft = action.current.map(entry => entry.binding)
        target = -1
        message = ""
        open()
    }

    function add(index: int): void {
        start(index)
        record(draft.length)
    }

    function edit(index: int, position: int): void {
        start(index)
        focusControl(position)
    }

    /// Focus a binding's Replace button, or Add shortcut past the end.
    function focusControl(position: int): void {
        const line = lines.itemAt(position) as DraftLine
        if (line)
            line.focusReplace()
        else
            addButton.forceActiveFocus()
    }

    function record(position: int): void {
        message = ""
        target = position
        recorder.forceActiveFocus()
    }

    function stop(): void {
        const position = target
        target = -1
        focusControl(position)
    }

    function take(key: int, modifiers: int): void {
        const binding = controller.shortcutBinding(key, modifiers)
        if (binding === "")
            return
        const next = draft.slice()
        next[target] = binding
        const problem = controller.checkShortcuts(action.id, JSON.stringify(next))
        if (problem) {
            message = problemText(JSON.parse(problem))
            return
        }
        message = ""
        draft = next
        stop()
    }

    function apply(): void {
        const problem = controller.setShortcuts(action.id, JSON.stringify(draft))
        if (problem)
            message = problemText(JSON.parse(problem))
        else
            close()
    }

    onAboutToHide: target = -1
    objectName: "shortcutEditor"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 460
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: action?.name ?? ""
    padding: 20
    background: Rectangle {
        radius: 14
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }

    header: Label {
        text: root.title
        padding: 20
        font.pixelSize: 17
        font.bold: true
        Accessible.role: Accessible.Heading

        background: Rectangle {
            anchors.bottom: parent.bottom
            height: 1
            color: root.palette.mid
        }
    }

    component DraftLine: RowLayout {
        id: line

        required property int index
        readonly property var binding: root.shown[index] ?? ({text: "", spoken: ""})

        function focusReplace(): void { replace.forceActiveFocus() }

        Layout.fillWidth: true
        spacing: 8

        Label {
            objectName: "draftShortcut"
            Layout.fillWidth: true
            text: line.binding.text
            Accessible.name: line.binding.spoken
        }
        ShellButton {
            id: replace
            objectName: "replaceShortcut"
            compact: true
            enabled: !root.recording
            text: qsTr("Replace")
            Accessible.name: qsTr("Replace %1").arg(line.binding.spoken)
            onClicked: root.record(line.index)
        }
        ShellButton {
            objectName: "deleteShortcut"
            compact: true
            enabled: !root.recording
            text: qsTr("Remove")
            Accessible.name: qsTr("Remove %1").arg(line.binding.spoken)
            onClicked: {
                root.message = ""
                root.draft = root.draft.filter((_, at) => at !== line.index)
                addButton.forceActiveFocus()
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: 10

        Label {
            visible: root.draft.length === 0
            text: qsTr("No shortcut")
            color: root.mutedText
        }

        Repeater {
            id: lines
            model: root.draft.length
            delegate: DraftLine {}
        }

        ShellButton {
            id: addButton
            objectName: "recordShortcut"
            visible: !root.recording
            compact: true
            text: qsTr("Add shortcut")
            onClicked: root.record(root.draft.length)
        }

        Rectangle {
            id: recorder
            objectName: "shortcutRecorder"
            Layout.fillWidth: true
            implicitHeight: 40
            visible: root.recording
            radius: 8
            color: root.palette.highlight
            border.width: 2
            border.color: root.palette.accent
            Accessible.role: Accessible.StaticText
            Accessible.name: prompt.text

            // Accepting the override keeps menus and Escape handling out.
            Keys.onShortcutOverride: event => event.accepted = true
            Keys.onPressed: event => {
                event.accepted = true
                if (event.isAutoRepeat)
                    return
                if (event.key === Qt.Key_Escape || event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab)
                    root.stop()
                else
                    root.take(event.key, event.modifiers)
            }
            onActiveFocusChanged: if (!activeFocus) root.target = -1

            Label {
                id: prompt
                anchors.centerIn: parent
                text: qsTr("Press a shortcut, or Escape to cancel")
            }
        }

        Label {
            objectName: "shortcutEditorMessage"
            Layout.fillWidth: true
            visible: text !== ""
            text: root.message
            color: "#ffb86b"
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }
    }

    footer: DialogButtonBox {
        background: null
        padding: 12

        ShellButton {
            objectName: "cancelShortcuts"
            text: qsTr("Cancel")
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        ShellButton {
            objectName: "applyShortcuts"
            text: qsTr("Apply")
            highlighted: true
            enabled: !root.recording
            // Closes only after the list is saved.
            onClicked: root.apply()
        }
    }
}
