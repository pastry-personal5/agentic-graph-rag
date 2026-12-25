pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

Item {
    id: root

    required property var controller
    readonly property var view: JSON.parse(controller.view)
    readonly property string accountData: JSON.stringify(view.accounts)
    readonly property var accounts: [{id: "", address: qsTr("All accounts")}].concat(JSON.parse(accountData))
    readonly property bool timelineHasFocus: timeline.activeFocus
    readonly property bool viewerOrder: view.order === "viewer"
    readonly property bool hasSelection: (view.count ?? 0) > 0
    readonly property RemoveItemSheet bulkSheet: bulkSheetLoader.item as RemoveItemSheet
    readonly property bool confirmationOpen: bulkSheetLoader.confirmationOpen
    property var rows: []
    property bool reviewAvailable: false
    property bool restoring: false
    property int lastScroll: 0
    property int lastReveal: 0

    function focusTimeline(): void {
        timeline.forceActiveFocus()
    }

    function removeSelected(): void {
        controller.prepareRemoval(false, "")
    }

    function indexFor(id: string): int {
        return id ? rows.findIndex(row => row.id === id) : -1
    }

    function updateRows(): void {
        restoring = true
        rows = JSON.parse(controller.rows)
        Qt.callLater(restoreViewport)
    }

    function restoreViewport(): void {
        timeline.forceLayout()
        const index = indexFor(view.viewport)
        if (index >= 0) {
            timeline.positionViewAtIndex(index, ListView.Beginning)
            timeline.forceLayout()
            const item = timeline.itemAtIndex(index)
            if (item) {
                const maximum = Math.max(timeline.originY, timeline.originY + timeline.contentHeight - timeline.height)
                timeline.contentY = Math.max(timeline.originY, Math.min(maximum, item.y + view.offset))
            }
        } else if (rows.length > 0) {
            const current = indexFor(view.current)
            timeline.positionViewAtIndex(Math.max(0, current), current >= 0 ? ListView.Center : ListView.Beginning)
        }
        restoring = false
        positionFocus()
        viewportMoved()
    }

    function positionFocus(): void {
        if (restoring)
            return
        const index = indexFor(view.scroll)
        if (index < 0)
            return
        if (lastReveal !== view.revealEpoch) {
            lastReveal = view.revealEpoch
            timeline.forceActiveFocus()
            timeline.positionViewAtIndex(index, ListView.Center)
        } else if (lastScroll !== view.scrollEpoch && timeline.activeFocus) {
            timeline.positionViewAtIndex(index, ListView.Contain)
        }
        lastScroll = view.scrollEpoch
    }

    function viewportMoved(): void {
        if (restoring || !visible || rows.length === 0)
            return
        const index = timeline.indexAt(2, Math.max(timeline.originY, timeline.contentY) + 1)
        const item = timeline.itemAtIndex(index)
        if (item)
            controller.rememberViewport(rows[index].id, timeline.contentY - item.y)
        if (timeline.moving)
            pageAtEdge()
    }

    function pageAtEdge(): void {
        if (restoring || rows.length === 0 || view.paging)
            return
        const margin = 300
        if (view.earlier && timeline.contentY + timeline.height >= timeline.originY + timeline.contentHeight - margin)
            controller.loadMore(true)
        else if (view.later && timeline.contentY <= timeline.originY + margin)
            controller.loadMore(false)
    }

    Component.onCompleted: {
        lastScroll = view.scrollEpoch
        lastReveal = view.revealEpoch
        updateRows()
    }

    onViewChanged: Qt.callLater(positionFocus)

    Connections {
        target: root.controller
        function onRowsChanged(): void { root.updateRows() }
    }

    ActionTarget {
        actionId: "review_items"
        // One item has its own button in Item details.
        enabled: root.reviewAvailable && Boolean(root.view.bulkSelection) && root.hasSelection && !root.view.bulk?.resolving
        onClicked: root.controller.prepareReview()
    }

    ActionTarget {
        actionId: "remove_selected_from_library"
        enabled: root.hasSelection && !root.view.bulk?.resolving
        onClicked: root.removeSelected()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 14
            spacing: 7

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                Label {
                    objectName: "browseTimelineHeading"
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                    text: root.viewerOrder ? qsTr("Google Photos order") : qsTr("Timeline")
                }

                ToolButton {
                    id: removeSelectedButton
                    objectName: "removeSelectedButton"
                    visible: root.viewerOrder
                    display: AbstractButton.IconOnly
                    icon.source: "icons/trash.png"
                    icon.color: "transparent"
                    icon.width: 16
                    icon.height: 16
                    text: qsTr("Remove selected from library…")
                    enabled: root.hasSelection && !root.view.bulk?.resolving
                    ToolTip.visible: hovered
                    ToolTip.delay: 600
                    ToolTip.text: text
                    Accessible.name: text
                    onClicked: root.removeSelected()
                }

                BitmapButton {
                    id: moreButton
                    objectName: "browseMoreButton"
                    text: qsTr("More")
                    icon.source: "icons/more.png"
                    enabled: root.view.status !== "unavailable"
                    onClicked: moreMenu.popup(moreButton, 0, moreButton.height)

                    Menu {
                        id: moreMenu
                        objectName: "browseMoreMenu"

                        MenuItem {
                            objectName: "browseSelectAll"
                            text: qsTr("Select all")
                            enabled: root.rows.length > 0
                            onTriggered: {
                                root.focusTimeline()
                                root.controller.selectAll()
                            }
                        }

                        MenuItem {
                            objectName: "browseMenuClearSelection"
                            text: qsTr("Clear selection")
                            enabled: root.hasSelection || (root.view.bulkSelection && root.view.count === null)
                            onTriggered: {
                                root.focusTimeline()
                                root.controller.clearSelection()
                            }
                        }

                        MenuSeparator {}

                        MenuItem {
                            objectName: "browseMenuReviewSelected"
                            text: qsTr("Review selected…")
                            enabled: root.reviewAvailable && root.hasSelection && !root.view.bulk?.resolving
                            onTriggered: root.controller.prepareReview()
                        }

                        MenuItem {
                            objectName: "browseMenuRemoveSelected"
                            text: qsTr("Remove selected from library…")
                            enabled: root.hasSelection && !root.view.bulk?.resolving
                            onTriggered: root.removeSelected()
                        }
                    }
                }
            }

            Label {
                objectName: "browseSelectedCount"
                Layout.fillWidth: true
                visible: text !== ""
                elide: Text.ElideRight
                font.pixelSize: 12
                color: palette.placeholderText
                font.weight: root.view.allSelected ? Font.DemiBold : Font.Normal
                text: root.view.allSelected && root.view.count === null ? qsTr("All items selected · counting…")
                    : root.view.allSelected && root.view.count > 0 ? qsTr("All %L1 selected").arg(root.view.count)
                    : root.view.count === null ? qsTr("Counting selection…")
                    : root.view.count > 0 ? qsTr("%L1 selected").arg(root.view.count) : ""
            }

            ComboBox {
                id: account
                objectName: "browseAccount"
                visible: root.viewerOrder
                Layout.fillWidth: true
                implicitHeight: 36
                leftPadding: 12
                rightPadding: 28
                model: GoogleAccounts.displayRows(root.accounts)
                textRole: "address"
                valueRole: "id"
                currentIndex: Math.max(0, root.accounts.findIndex(row => row.id === root.view.account))
                enabled: root.view.status !== "unavailable"
                Accessible.name: qsTr("Account")
                onActivated: root.controller.setAccount(currentValue)
                Accessible.description: qsTr("Google Photos order shows one account at a time.")
                Keys.onPressed: event => {
                    // Keep the combo box's type-ahead from treating Command–A as "A".
                    if (event.matches(StandardKey.SelectAll))
                        event.accepted = true
                }

                contentItem: Label {
                    text: account.displayText
                    textFormat: Text.PlainText
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                }

                background: Rectangle {
                    radius: 8
                    color: account.down || account.hovered ? account.palette.dark : account.palette.button
                    border.width: account.activeFocus ? 2 : 1
                    border.color: account.activeFocus ? account.palette.accent : account.palette.mid
                }

                delegate: ItemDelegate {
                    id: accountOption
                    required property int index
                    required property var modelData
                    width: account.width
                    text: modelData.address
                    highlighted: account.highlightedIndex === index

                    contentItem: Label {
                        text: accountOption.text
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        verticalAlignment: Text.AlignVCenter
                    }
                }
            }

            RowLayout {
                visible: root.view.changed || root.view.status === "error" || refresh.activeFocus
                Layout.fillWidth: true

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                    text: root.view.status === "error" ? qsTr("Timeline could not load.")
                        : root.view.changed ? qsTr("Library changes available") : ""
                }

                ShellButton {
                    id: refresh
                    objectName: "browseRefresh"
                    text: qsTr("Refresh")
                    onClicked: {
                        if (!root.view.paging)
                            root.controller.refresh()
                    }
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            color: palette.mid
        }

        ListView {
            id: timeline
            objectName: "browseTimeline"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: root.rows
            cacheBuffer: 150
            reuseItems: true
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            activeFocusOnTab: root.rows.length > 0
            Accessible.role: Accessible.List
            Accessible.name: root.view.order === "viewer" ? qsTr("Google Photos timeline") : qsTr("Capture timeline")

            onContentYChanged: root.viewportMoved()
            onMovementEnded: root.pageAtEdge()
            ScrollBar.vertical: ScrollBar {
                onPositionChanged: if (pressed) root.pageAtEdge()
            }

            Keys.onPressed: event => {
                if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
                    root.controller.step(event.key === Qt.Key_Down,
                        Boolean(event.modifiers & Qt.ShiftModifier),
                        Boolean(event.modifiers & Qt.ControlModifier))
                    event.accepted = true
                } else if (event.key === Qt.Key_Escape) {
                    root.controller.clearSelection()
                    event.accepted = true
                } else if (event.matches(StandardKey.SelectAll)) {
                    root.controller.selectAll()
                    event.accepted = true
                }
            }

            delegate: BrowseRow {
                required property int index
                required property var modelData
                width: timeline.width
                photo: modelData
                unknownHeading: !photo.group && photo.instant === null && (index === 0 || root.rows[index - 1]?.instant !== null)
                groupHeading: {
                    if (!photo.group || root.rows[index - 1]?.group === photo.group)
                        return ""
                    if (photo.group === "unverified")
                        return qsTr("Unverified order")
                    return index > 0 ? qsTr("Gap · Relative order unknown") : ""
                }
                selected: root.view.selected[photo.id] === true
                focused: timeline.activeFocus && (root.view.focus === photo.id
                    || (root.view.focus === "" && index === Math.max(0, root.indexFor(root.view.viewport))))
                onInvoked: (id, toggle, range) => {
                    root.focusTimeline()
                    root.controller.select(id, toggle, range)
                }
            }

            Label {
                anchors.centerIn: parent
                width: parent.width - 28
                visible: timeline.count === 0
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: palette.placeholderText
                text: {
                    if (root.view.order === "viewer" && !root.view.account && root.view.status === "empty")
                        return qsTr("Choose one account to see its Google Photos order.")
                    switch (root.view.status) {
                    case "loading": return qsTr("Loading timeline…")
                    case "empty": return qsTr("No photos or videos in this view.")
                    case "error": return qsTr("Use Refresh to try again.")
                    default: return qsTr("Timeline unavailable.")
                    }
                }
            }
        }

        Label {
            visible: root.view.paging
            Layout.fillWidth: true
            Layout.margins: 8
            text: qsTr("Loading timeline…")
            horizontalAlignment: Text.AlignHCenter
            color: palette.placeholderText
        }

    }

    BulkRemovalSheet {
        id: bulkSheetLoader
        bulk: root.view.bulk
        controller: root.controller
    }
}
