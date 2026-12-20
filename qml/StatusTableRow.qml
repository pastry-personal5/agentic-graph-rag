pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

Frame {
    id: root
    required property var row
    property bool summary: false
    property bool ready: true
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
        spacing: 10

        ShellButton {
            visible: !root.summary
            Layout.fillWidth: true
            Layout.minimumWidth: 190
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
            Layout.minimumWidth: 190
            text: qsTr("Unique library")
            font.weight: Font.DemiBold
        }

        Repeater {
            model: [root.row.counts.total, root.row.counts.waiting, root.row.counts.described,
                root.row.counts.analyzed, root.row.counts.indexed,
                root.row.takeout?.counts?.photos ?? null, root.row.takeout?.counts?.videos ?? null]
            Label {
                required property var modelData
                required property int index
                Layout.preferredWidth: index >= 5 ? 132 : index === 4 ? 142 : 100
                horizontalAlignment: Text.AlignRight
                text: modelData === null ? "—" : index === 4 ? qsTr("%L1 / %L2").arg(modelData).arg(root.row.counts.photos)
                                  : qsTr("%L1").arg(modelData)
                font.weight: root.summary ? Font.DemiBold : Font.Normal
            }
        }

        StatusActions {
            visible: !root.summary
            Layout.preferredWidth: 132
            account: root.row
            ready: root.ready
            onRequested: (task, account) => root.taskRequested(task, account)
        }
        Item {
            visible: root.summary
            Layout.preferredWidth: 132
        }
    }
}
