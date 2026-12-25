import QtQuick
import QtQuick.Controls.Fusion

/// A list row whose actions can have shortcuts. They run on the current row of
/// the list that has the focus. macOS skips buttons in the Tab order unless the
/// owner turns on keyboard navigation, so the list takes the focus.
Control {
    id: root

    readonly property bool current: ListView.isCurrentItem && (ListView.view?.activeFocus ?? false)

    width: ListView.view?.width ?? 0
    Accessible.role: Accessible.ListItem

    background: Rectangle {
        radius: 4
        color: "transparent"
        border.width: root.current ? 2 : 0
        border.color: root.palette.accent
    }

    TapHandler {
        enabled: root.ListView.view !== null && ((root.ListView.view as RowList)?.actionable ?? true)
        onTapped: {
            const list = root.ListView.view
            list.currentIndex = list.indexAt(root.x + 1, root.y + 1)
            list.forceActiveFocus()
        }
    }
}
