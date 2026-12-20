pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root
    required property string heading
    required property var rows
    property bool showProgress: false
    property int completed: 0
    property int total: 0
    property string unit: qsTr("items")
    default property alias actions: actionArea.data

    padding: 18
    background: Rectangle {
        color: root.palette.alternateBase
        border.color: root.palette.mid
        radius: 10
    }

    contentItem: ColumnLayout {
        spacing: 9

        Label {
            text: root.heading
            font.pixelSize: 20
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        Label {
            visible: root.showProgress
            text: root.total > 0 ? qsTr("%L1 of %L2 %3").arg(root.completed).arg(root.total).arg(root.unit)
                : root.unit === qsTr("photos") ? qsTr("No photos to index") : qsTr("No items")
            font.weight: Font.DemiBold
        }
        ProgressBar {
            visible: root.showProgress && root.total > 0
            Layout.fillWidth: true
            from: 0
            to: Math.max(1, root.total)
            value: root.completed
            Accessible.name: root.heading
        }

        Repeater {
            model: root.rows
            RowLayout {
                id: metric
                required property var modelData
                Layout.fillWidth: true
                Label {
                    Layout.fillWidth: true
                    text: metric.modelData[0]
                    wrapMode: Text.WordWrap
                }
                Label {
                    text: typeof metric.modelData[1] === "number" ? qsTr("%L1").arg(metric.modelData[1]) : String(metric.modelData[1])
                    horizontalAlignment: Text.AlignRight
                }
            }
        }
        RowLayout {
            id: actionArea
            Layout.fillWidth: true
        }
    }
}
