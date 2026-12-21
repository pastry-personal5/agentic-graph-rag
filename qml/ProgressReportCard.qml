pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ProgressCard {
    id: root

    default property alias reportContents: rows.data
    property string reportKey: ""

    headingSize: 14

    onReportKeyChanged: if (viewport) viewport.contentY = 0

    contents: [ScrollView {
        id: scroll
        objectName: root.objectName + "Scroll"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(viewport.contentHeight,
            Math.max(240, 16 * scroll.font.pointSize))
        contentWidth: availableWidth
        activeFocusOnTab: viewport.contentHeight > viewport.height
        Accessible.name: root.title
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        Flickable {
            id: viewport
            contentWidth: width
            contentHeight: rows.implicitHeight
            clip: true
            focus: true
            boundsBehavior: Flickable.StopAtBounds
            Keys.onUpPressed: event => {
                event.accepted = viewport.contentY > 0
                if (event.accepted)
                    viewport.contentY = Math.max(0, viewport.contentY - 24)
            }
            Keys.onDownPressed: event => {
                const limit = Math.max(0, viewport.contentHeight - viewport.height)
                event.accepted = viewport.contentY < limit
                if (event.accepted)
                    viewport.contentY = Math.min(limit, viewport.contentY + 24)
            }

            ColumnLayout {
                id: rows
                width: Math.max(0, viewport.width - 12)
                spacing: 12
            }
        }
    }]
}
