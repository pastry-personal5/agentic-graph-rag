pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property string title
    required property string emptyText
    required property string clearPrompt
    required property var entries
    property bool available: true
    property bool busy: false
    property string errorText: ""
    property bool expanded: false
    signal chosen(string key)
    signal removeRequested(string key)

    padding: 6

    background: Rectangle {
        radius: 8
        color: root.palette.base
        border.color: root.palette.mid
    }

    contentItem: ColumnLayout {
        spacing: 4

        RowLayout {
            Layout.fillWidth: true
            spacing: 4

            ShellButton {
                id: disclosure
                objectName: root.objectName + "Disclosure"
                Layout.fillWidth: true
                quiet: true
                text: (root.expanded ? "▾  " : "▸  ") + root.title
                Accessible.name: root.title
                Accessible.description: root.expanded ? qsTr("Expanded") : qsTr("Collapsed")
                onClicked: root.expanded = !root.expanded
            }

            ShellButton {
                objectName: root.objectName + "Clear"
                text: qsTr("Clear all")
                icon.source: "icons/trash.png"
                enabled: root.available && !root.busy && root.entries.length > 0
                onClicked: confirmation.open()
            }
        }

        Label {
            Layout.fillWidth: true
            Layout.margins: 6
            visible: root.expanded && root.entries.length === 0
            text: root.emptyText
            color: root.palette.placeholderText
        }

        ListView {
            id: list
            objectName: root.objectName + "Rows"
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 4 * 48)
            visible: root.expanded && count > 0
            clip: true
            model: root.entries
            spacing: 2
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            Accessible.name: root.title
            ScrollBar.vertical: ScrollBar { id: scrollBar }

            delegate: RowLayout {
                id: row

                required property var modelData
                required property int index

                width: Math.max(0, list.width - (scrollBar.visible ? scrollBar.width : 0))
                height: Math.max(36, selection.implicitHeight)
                spacing: 2

                Button {
                    id: selection
                    objectName: root.objectName + "Select:" + row.index
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    enabled: root.available
                    text: row.modelData.label
                    Accessible.name: row.modelData.detail ?? text
                    leftPadding: 10
                    rightPadding: 8
                    topPadding: 5
                    bottomPadding: 5
                    ToolTip.text: row.modelData.detail ?? text
                    ToolTip.visible: hovered && !down && (primary.truncated || secondary.truncated)
                    ToolTip.delay: 600

                    contentItem: ColumnLayout {
                        spacing: 2
                        Label {
                            id: primary
                            Layout.fillWidth: true
                            text: selection.text
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                        Label {
                            id: secondary
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: row.modelData.detail ?? ""
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                            color: root.palette.placeholderText
                            font.pixelSize: 12
                        }
                    }
                    background: Rectangle {
                        radius: 6
                        color: selection.hovered || selection.down ? root.palette.dark : root.palette.alternateBase
                        border.width: selection.activeFocus ? 2 : 0
                        border.color: root.palette.accent
                    }
                    onClicked: root.chosen(row.modelData.key)
                }

                BitmapButton {
                    objectName: root.objectName + "Remove:" + row.index
                    Layout.alignment: Qt.AlignVCenter
                    icon.source: "icons/trash.png"
                    text: qsTr("Remove %1 from recent list").arg(row.modelData.detail ?? row.modelData.label)
                    enabled: root.available && !root.busy
                    onClicked: {
                        disclosure.forceActiveFocus()
                        root.removeRequested(row.modelData.key)
                    }
                }
            }
        }

        Label {
            Layout.fillWidth: true
            Layout.margins: 6
            visible: root.errorText !== ""
            text: root.errorText
            color: "#f0cb93"
            wrapMode: Text.WordWrap
        }
    }

    Dialog {
        id: confirmation
        objectName: root.objectName + "ClearDialog"
        parent: Overlay.overlay
        x: Math.round((parent.width - width) / 2)
        y: 64
        width: Math.min(440, parent.width - 32)
        padding: 20
        modal: true
        focus: true
        enabled: root.available && !root.busy
        closePolicy: Popup.CloseOnEscape
        title: qsTr("Clear all?")

        onEnabledChanged: if (!enabled && visible) close()
        onOpened: keep.forceActiveFocus()
        onRejected: disclosure.forceActiveFocus()
        onAccepted: {
            disclosure.forceActiveFocus()
            root.removeRequested("")
        }

        contentItem: Label {
            text: root.clearPrompt
            wrapMode: Text.WordWrap
        }
        footer: DialogButtonBox {
            padding: 12
            ShellButton {
                id: keep
                objectName: root.objectName + "CancelClear"
                text: qsTr("Cancel")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            ShellButton {
                objectName: root.objectName + "ConfirmClear"
                text: qsTr("Clear all")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
    }
}
