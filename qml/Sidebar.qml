pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

FocusScope {
    id: root

    required property var entries
    required property int selectedIndex
    required property string accessibleLabel
    property bool compact: false
    signal chosen(int index)

    function focusSelection(): void {
        const row = rows.itemAt(root.selectedIndex)
        if (row)
            row.forceActiveFocus()
    }

    implicitWidth: 220
    Accessible.role: Accessible.List
    Accessible.name: root.accessibleLabel

    ColumnLayout {
        anchors.fill: parent
        spacing: 4

        Repeater {
            id: rows
            model: root.entries

            delegate: CheckDelegate {
                id: row
                required property int index
                required property var modelData

                Layout.fillWidth: true
                implicitHeight: 40
                leftPadding: root.compact ? Math.max(0, (width - 18) / 2) : 8
                rightPadding: leftPadding
                objectName: row.modelData.id
                text: row.modelData.label
                checkState: index === root.selectedIndex ? Qt.Checked : Qt.Unchecked
                // Selection changes only after the destination accepts the action.
                nextCheckState: () => row.checkState
                indicator: null
                focus: checked
                activeFocusOnTab: checked
                Accessible.role: Accessible.RadioButton
                Accessible.name: text
                Accessible.onPressAction: row.click()
                Accessible.onToggleAction: row.click()
                ToolTip.visible: root.compact && hovered
                ToolTip.delay: 600
                ToolTip.text: text
                onClicked: {
                    root.chosen(index)
                    row.forceActiveFocus()
                }
                Keys.onUpPressed: move(-1)
                Keys.onDownPressed: move(1)
                Keys.onReturnPressed: root.chosen(index)

                function move(step: int): void {
                    const next = index + step
                    if (next >= 0 && next < rows.count) {
                        root.chosen(next)
                        root.focusSelection()
                    }
                }

                contentItem: RowLayout {
                    spacing: 10
                    Image {
                        source: "icons/" + row.modelData.icon + ".png"
                        sourceSize.width: 48
                        sourceSize.height: 48
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        Accessible.ignored: true
                    }
                    Label {
                        visible: !root.compact
                        Layout.fillWidth: true
                        text: row.text
                        color: row.checked ? row.palette.highlightedText : row.palette.placeholderText
                        elide: Text.ElideRight
                        font.weight: row.checked ? Font.DemiBold : Font.Normal
                        Accessible.ignored: true
                    }
                }

                background: Rectangle {
                    radius: 8
                    color: row.checked ? row.palette.highlight : row.hovered ? row.palette.dark : "transparent"
                    border.width: row.activeFocus ? 2 : row.checked ? 1 : 0
                    border.color: row.activeFocus ? row.palette.accent : row.palette.midlight
                }
            }
        }

        Item { Layout.fillHeight: true }
    }
}
