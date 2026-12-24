pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ShellButton {
    id: root

    required property string title
    required property string emptyText
    required property string clearPrompt
    required property var entries
    property bool available: true
    property bool busy: false
    property string errorText: ""
    /// Labels the retry action beside an error. Empty when there is none.
    property string refreshText: ""
    signal chosen(string key)
    signal removeRequested(string key)
    signal refreshRequested()

    text: qsTr("%1…").arg(title)
    enabled: available
    onClicked: recent.open()
    onAvailableChanged: if (!available) recent.close()

    Dialog {
        id: recent
        objectName: root.objectName + "Dialog"
        parent: Overlay.overlay
        x: Math.round((parent.width - width) / 2)
        y: 64
        width: Math.min(560, parent.width - 32)
        padding: 20
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape
        title: root.title
        onOpened: closeButton.forceActiveFocus()
        onClosed: root.forceActiveFocus()

        contentItem: ColumnLayout {
            spacing: 10

            RowLayout {
                Layout.fillWidth: true

                ShellButton {
                    objectName: root.objectName + "Clear"
                    text: qsTr("Clear all")
                    icon.source: "icons/trash.png"
                    enabled: root.available && !root.busy && root.entries.length > 0
                    onClicked: confirmation.open()
                }
                Item { Layout.fillWidth: true }
                ShellButton {
                    id: closeButton
                    objectName: root.objectName + "Close"
                    text: qsTr("Close")
                    onClicked: recent.close()
                }
            }

            Label {
                objectName: root.objectName + "Empty"
                Layout.fillWidth: true
                visible: root.entries.length === 0
                text: root.emptyText
                color: root.palette.placeholderText
            }

            ListView {
                id: list
                objectName: root.objectName + "Rows"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: Math.min(contentHeight, 8 * 48)
                visible: count > 0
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
                        enabled: root.available && !root.busy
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
                        onClicked: {
                            recent.close()
                            root.chosen(row.modelData.key)
                        }
                    }

                    BitmapButton {
                        objectName: root.objectName + "Remove:" + row.index
                        Layout.alignment: Qt.AlignVCenter
                        icon.source: "icons/trash.png"
                        text: qsTr("Remove %1 from recent list").arg(row.modelData.detail ?? row.modelData.label)
                        enabled: root.available && !root.busy
                        onClicked: {
                            closeButton.forceActiveFocus()
                            root.removeRequested(row.modelData.key)
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: root.errorText !== ""

                Label {
                    objectName: root.objectName + "Error"
                    Layout.fillWidth: true
                    text: root.errorText
                    color: "#f0cb93"
                    wrapMode: Text.WordWrap
                }
                ShellButton {
                    objectName: root.objectName + "Refresh"
                    visible: root.refreshText !== ""
                    text: root.refreshText
                    enabled: root.available && !root.busy
                    onClicked: root.refreshRequested()
                }
            }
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
        onRejected: closeButton.forceActiveFocus()
        onAccepted: {
            closeButton.forceActiveFocus()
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
