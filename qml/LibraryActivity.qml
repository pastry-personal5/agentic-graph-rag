pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ListView {
    id: root

    readonly property int historyLimit: 200

    signal progressRequested(string jobId)

    function record(severity: string, message: string, jobId = ""): void {
        const follow = root.atYEnd || events.count === 0
        const visibleRow = root.indexAt(1, Math.max(root.originY, root.contentY))
        const visibleItem = root.itemAtIndex(visibleRow)
        const offset = visibleItem ? root.contentY - visibleItem.y : 0
        const removed = events.count === historyLimit ? 1 : 0

        if (removed)
            events.remove(0)
        events.append({
            time: new Date().toLocaleTimeString(Qt.locale(), Locale.ShortFormat),
            level: severity,
            message: message,
            jobId: jobId
        })
        root.forceLayout()

        if (follow) {
            root.positionViewAtEnd()
        } else if (removed && visibleRow >= 0) {
            const retainedRow = Math.max(0, visibleRow - removed)
            root.positionViewAtIndex(retainedRow, ListView.Beginning)
            root.contentY += visibleRow < removed ? 0 : offset
            root.returnToBounds()
        }
    }

    // The list follows new entries, so start from one that is on screen.
    onActiveFocusChanged: {
        const y = (currentItem?.y ?? originY) - contentY
        if (activeFocus && (y < 0 || y >= height))
            currentIndex = Math.max(0, indexAt(1, contentY + height - 1))
    }

    clip: true
    reuseItems: true
    boundsBehavior: Flickable.StopAtBounds
    activeFocusOnTab: visible && count > 0
    keyNavigationEnabled: true
    objectName: "libraryActivity"
    Accessible.name: qsTr("Library activity")
    model: ListModel { id: events }

    ScrollBar.vertical: ScrollBar {}

    delegate: ActionRow {
        id: row

        required property string time
        required property string level
        required property string message
        required property string jobId

        implicitHeight: Math.max(28, implicitContentHeight + topPadding + bottomPadding)
        leftPadding: 0
        rightPadding: 10
        topPadding: 2
        bottomPadding: 2
        Accessible.name: qsTr("%1, %2, %3").arg(time).arg(level).arg(message)

        contentItem: RowLayout {
            spacing: 8
            Label {
                Layout.preferredWidth: 76
                text: row.time
                font.pixelSize: 12
                color: row.palette.placeholderText
            }
            Label {
                Layout.preferredWidth: 104
                text: row.level
                font.weight: Font.DemiBold
                font.pixelSize: 12
                color: row.level === qsTr("Info") ? "#a1e5c2" : "#f0cb93"
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                textFormat: Text.PlainText
                text: row.message
                font.pixelSize: 12
            }
            ShellButton {
                objectName: "viewProgressButton"
                actionId: "view_progress"
                actionRow: row
                visible: row.jobId !== ""
                compact: true
                text: qsTr("View progress")
                Accessible.name: qsTr("%1, %2").arg(text).arg(row.message)
                onClicked: root.progressRequested(row.jobId)
            }
        }

        background: Rectangle {
            color: "transparent"
            border.width: row.current ? 2 : 0
            border.color: row.palette.accent

            Rectangle {
                width: parent.width
                height: 1
                visible: !row.current
                color: row.palette.mid
            }
        }
    }

    Label {
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.margins: 8
        visible: root.count === 0
        text: qsTr("No library activity yet.")
        font.pixelSize: 12
        color: root.palette.placeholderText
    }
}
