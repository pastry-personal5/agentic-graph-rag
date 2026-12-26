pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

Frame {
    id: root
    required property var row
    required property var columns
    required property var metricValue
    property bool summary: false
    property bool ready: true
    readonly property int accountColumnWidth: 190
    readonly property int actionsColumnWidth: 132
    readonly property int columnSpacing: 10
    signal detailsRequested(string account)
    signal taskRequested(string task, var account)

    padding: 6
    background: Rectangle {
        color: root.summary ? root.palette.alternateBase : root.palette.base
        border.color: root.palette.mid
        border.width: root.summary ? 1 : 0
        radius: 4
    }

    contentItem: RowLayout {
        spacing: root.columnSpacing

        ShellButton {
            visible: !root.summary
            Layout.fillWidth: true
            Layout.minimumWidth: root.accountColumnWidth
            quiet: true
            text: GoogleAccounts.display(root.row.address)
            Accessible.name: qsTr("Show status for %1").arg(root.row.address)
            ToolTip.text: root.row.address
            ToolTip.visible: hovered
            onClicked: root.detailsRequested(root.row.id)
        }
        Label {
            visible: root.summary
            Layout.fillWidth: true
            Layout.minimumWidth: root.accountColumnWidth
            text: qsTr("Unique library")
            font.weight: Font.DemiBold
        }

        Repeater {
            model: root.columns
            Label {
                required property var modelData
                readonly property var value: root.metricValue(root.row, modelData.key)
                objectName: "statusMetric_" + modelData.key + "_" + (root.summary ? "unique" : root.row.id)
                Layout.preferredWidth: modelData.width
                horizontalAlignment: Text.AlignRight
                text: value === null ? "—"
                    : modelData.key === "indexed" ? qsTr("%L1 / %L2").arg(value).arg(root.row.counts.photos)
                    : qsTr("%L1").arg(value)
                Accessible.name: qsTr("%1, %2", "Status metric and displayed value").arg(modelData.label).arg(text)
                font.weight: root.summary ? Font.DemiBold : Font.Normal
            }
        }

        StatusActions {
            visible: !root.summary
            Layout.preferredWidth: root.actionsColumnWidth
            account: root.row
            ready: root.ready
            onRequested: (task, account) => root.taskRequested(task, account)
        }
        Item {
            visible: root.summary
            Layout.preferredWidth: root.actionsColumnWidth
        }
    }
}
