import QtQuick
import QtQuick.Layouts

/// A list that shows all its rows inside a page that scrolls. The page follows
/// the current row.
ListView {
    id: root

    /// Whether any row has an action. Otherwise the rows take no focus.
    property bool actionable: true

    function reveal(): void {
        let ancestor = parent
        while (ancestor && !(ancestor instanceof Flickable))
            ancestor = ancestor.parent
        const page = ancestor as Flickable
        if (!page || !activeFocus || !currentItem)
            return
        const top = currentItem.mapToItem(page.contentItem, 0, 0).y
        if (top < page.contentY || currentItem.height > page.height)
            page.contentY = top
        else if (top + currentItem.height > page.contentY + page.height)
            page.contentY = top + currentItem.height - page.height
    }

    Layout.fillWidth: true
    implicitHeight: contentHeight
    visible: count > 0
    interactive: false
    highlightFollowsCurrentItem: false
    activeFocusOnTab: actionable && count > 0 || activeFocus
    keyNavigationEnabled: true
    Accessible.role: Accessible.List
    onCurrentItemChanged: reveal()
    onActiveFocusChanged: reveal()
}
