pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ColumnLayout {
    id: root

    required property var controller
    required property var view
    readonly property var search: view.search ?? ({})
    readonly property var similarity: search.similar ?? null
    function scrollPosition(): real { return results.contentY }
    function restoreScroll(position: real): void {
        results.contentY = Math.max(results.originY, Math.min(position, results.originY
            + Math.max(0, results.contentHeight - results.height)))
    }
    readonly property var rows: JSON.parse(controller.rows)
    readonly property bool resultsHaveFocus: results.activeFocus
    readonly property string accountData: JSON.stringify(view.accounts ?? [])
    readonly property var accounts: [{id: "", address: qsTr("All accounts")}].concat(JSON.parse(accountData))
    readonly property int focusIndex: rows.findIndex(row => row.id === view.focus)

    spacing: 8

    function updateModel(): void {
        const shared = Math.min(resultModel.count, rows.length)
        let index = 0
        while (index < shared && resultModel.get(index).rowId === rows[index].id) {
            const data = JSON.stringify(rows[index])
            if (data !== resultModel.get(index).rowJson)
                resultModel.setProperty(index, "rowJson", data)
            index++
        }
        if (index < resultModel.count)
            resultModel.remove(index, resultModel.count - index)
        for (; index < rows.length; index++)
            resultModel.append({rowId: rows[index].id, rowJson: JSON.stringify(rows[index])})
    }

    ListModel { id: resultModel }

    onRowsChanged: updateModel()
    Component.onCompleted: updateModel()

    Label {
        Layout.topMargin: 20
        Layout.leftMargin: 14
        text: root.similarity ? qsTr("Similar photos") : qsTr("Search results")
        font.weight: Font.DemiBold
        Accessible.role: Accessible.Heading
    }

    ComboBox {
        objectName: "searchAccount"
        Layout.fillWidth: true
        Layout.leftMargin: 14
        Layout.rightMargin: 14
        model: GoogleAccounts.displayRows(root.accounts)
        textRole: "address"
        valueRole: "id"
        currentIndex: Math.max(0, indexOfValue(root.view.account ?? ""))
        enabled: root.accounts.length > 1
        Accessible.name: qsTr("Account")
        onActivated: root.controller.setAccount(currentValue)
    }

    Label {
        objectName: "liveSearchStatus"
        Layout.fillWidth: true
        Layout.leftMargin: 14
        Layout.rightMargin: 14
        wrapMode: Text.WordWrap
        color: palette.placeholderText
        visible: text !== ""
        text: {
            if (root.search.status !== "loading" && root.search.status !== "failed") {
                switch (root.similarity?.reason) {
                case "anchorMissing": return qsTr("The source photo is no longer available.")
                case "anchorUnindexed": return qsTr("The source photo needs indexing.")
                case "indexPopulating": return qsTr("The similarity index is being built.")
                case "indexUnavailable": return qsTr("The similarity index is unavailable.")
                }
            }
            switch (root.search.status) {
            case "loading": return qsTr("Searching…")
            case "libraryEmpty": return qsTr("The library has no photos or videos yet.")
            case "empty": return root.similarity
                ? (root.similarity.coverage?.indexed === 0 ? qsTr("No photos are indexed in this account scope.")
                    : root.similarity.approximate ? qsTr("No similar photos were retrieved.") : qsTr("No similar photos in the indexed photos."))
                : qsTr("No matching photos or videos.")
            case "failed": return root.rows.length ? qsTr("More results could not be loaded.") : qsTr("Search could not load results.")
            case "refreshPending": return qsTr("The library is changing. Similar photos will refresh automatically.")
            case "refreshFailed": return qsTr("The library could not be checked for changes.")
            case "unavailable": return qsTr("Search is unavailable until the library is ready.")
            case "invalid": return qsTr("Use up to 256 characters and 16 distinct words.")
            case "idle": return qsTr("Enter words from a photo or video’s saved details.")
            default: return root.search.loadingMore ? qsTr("Loading more results…") : ""
            }
        }
    }

    Label {
        Layout.fillWidth: true
        Layout.leftMargin: 14
        Layout.rightMargin: 14
        visible: Boolean(root.similarity?.coverage)
        wrapMode: Text.WordWrap
        text: qsTr("%L1 of %L2 photos indexed")
            .arg(root.similarity?.coverage?.indexed ?? 0).arg(root.similarity?.coverage?.total ?? 0)
    }

    Label {
        Layout.fillWidth: true
        Layout.leftMargin: 14
        Layout.rightMargin: 14
        visible: root.similarity?.approximate === true || root.similarity?.capped === true
        wrapMode: Text.WordWrap
        text: qsTr("This list may omit more matches.")
    }

    ListView {
        id: results

        objectName: "liveSearchResults"
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.leftMargin: 8
        Layout.rightMargin: 8
        clip: true
        reuseItems: true
        keyNavigationEnabled: false
        activeFocusOnTab: count > 0
        Accessible.role: Accessible.List
        Accessible.name: qsTr("Search results")
        model: resultModel

        Connections {
            target: root
            function onFocusIndexChanged(): void {
                if (results.activeFocus && root.focusIndex >= 0)
                    results.positionViewAtIndex(root.focusIndex, ListView.Contain)
            }
        }

        Keys.onPressed: event => {
            if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
                root.controller.step(event.key === Qt.Key_Down, Boolean(event.modifiers & Qt.ShiftModifier), false)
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
            required property string rowJson
            width: results.width
            photo: JSON.parse(rowJson)
            unknownHeading: false
            selected: root.view.selected?.[photo.id] === true
            focused: results.activeFocus && index === Math.max(0, root.focusIndex)
            onInvoked: (id, toggle, range) => {
                results.forceActiveFocus()
                root.controller.select(id, toggle, range)
            }
        }

        ScrollBar.vertical: ScrollBar {}
    }

    ShellButton {
        objectName: "searchNextPage"
        Layout.alignment: Qt.AlignRight
        Layout.rightMargin: 14
        Layout.bottomMargin: 12
        visible: root.search.more || root.search.status === "failed" || root.search.status === "refreshFailed" || retryIndex
        readonly property bool retryIndex: ["indexPopulating", "indexUnavailable"].includes(root.similarity?.reason)
        enabled: !root.search.loadingMore
        text: retryIndex || root.search.status === "failed" || root.search.status === "refreshFailed" ? qsTr("Retry") : qsTr("Load more")
        onClicked: {
            if (retryIndex || root.search.status === "failed" || root.search.status === "refreshFailed")
                root.controller.retrySearch(false)
            else
                root.controller.loadMore(true)
        }
    }
}
