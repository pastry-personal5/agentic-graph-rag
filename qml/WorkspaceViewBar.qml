pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Bitmap buttons that switch views within a workspace destination.
Rectangle {
    id: root

    required property string selectedView
    required property var views
    property bool enabledViews: true
    signal chosen(string view)

    implicitWidth: 44
    color: palette.window
    Accessible.role: Accessible.ToolBar

    Rectangle {
        anchors.right: parent.right
        width: 1
        height: parent.height
        color: palette.mid
    }

    ColumnLayout {
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.topMargin: 10
        spacing: 6

        Repeater {
            model: root.views

            delegate: ToolButton {
                id: button
                required property var modelData
                objectName: modelData.name
                readonly property string actionId: modelData.actionId ?? ""
                Layout.preferredWidth: 32
                Layout.preferredHeight: 32
                display: AbstractButton.IconOnly
                icon.source: modelData.icon
                icon.width: 18
                icon.height: 18
                icon.color: "transparent"
                checkable: true
                checked: root.selectedView === modelData.id
                enabled: root.enabledViews
                text: modelData.label
                ToolTip.visible: hovered
                ToolTip.delay: 600
                ToolTip.text: modelData.label
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData.label
                Accessible.checked: checked
                onClicked: {
                    // The destination owns the selected view.
                    checked = Qt.binding(() => root.selectedView === button.modelData.id)
                    root.chosen(modelData.id)
                }

                background: Rectangle {
                    radius: 7
                    color: button.checked ? button.palette.highlight
                        : button.hovered ? button.palette.alternateBase : "transparent"
                    border.width: button.activeFocus ? 2 : 0
                    border.color: button.palette.accent
                }
            }
        }
    }
}
