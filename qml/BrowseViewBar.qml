pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Icon-only strip that switches Browse between its two views.
Rectangle {
    id: root

    required property string order
    property bool enabledViews: true
    signal chosen(string order)

    objectName: "browseViewBar"
    implicitWidth: 44
    color: palette.window
    Accessible.role: Accessible.ToolBar
    Accessible.name: qsTr("Browse views")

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
            model: [
                {order: "capture", name: "browseByCaptureTime", label: qsTr("Browse by capture time"), icon: "icons/browse_time.png"},
                {order: "viewer", name: "browseByGooglePhotosOrder", label: qsTr("Browse by Google Photos order"), icon: "icons/browse_order.png"},
            ]

            delegate: ToolButton {
                id: button
                required property var modelData
                objectName: modelData.name
                Layout.preferredWidth: 32
                Layout.preferredHeight: 32
                display: AbstractButton.IconOnly
                icon.source: modelData.icon
                icon.width: 18
                icon.height: 18
                icon.color: "transparent"
                checkable: true
                checked: root.order === modelData.order
                enabled: root.enabledViews
                text: modelData.label
                ToolTip.visible: hovered
                ToolTip.delay: 600
                ToolTip.text: modelData.label
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData.label
                Accessible.checked: checked
                onClicked: {
                    // The order changes only through the controller.
                    checked = Qt.binding(() => root.order === button.modelData.order)
                    root.chosen(modelData.order)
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
