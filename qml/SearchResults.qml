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
        text: qsTr("Search results")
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
            switch (root.search.status) {
            case "loading": return qsTr("Searching…")
            case "libraryEmpty": return qsTr("The library has no photos or videos yet.")
            case "empty": return qsTr("No matching photos or videos.")
            case "failed": return root.rows.length ? qsTr("More results could not be loaded.") : qsTr("Search could not load results.")
            case "refreshFailed": return qsTr("The library could not be checked for changes.")
            case "unavailable": return qsTr("Search is unavailable until the library is ready.")
            case "invalid": return qsTr("Use up to 256 characters and 16 distinct words.")
            case "idle": return qsTr("Enter words from a photo or video’s saved details.")
            default: return root.search.loadingMore ? qsTr("Loading more results…") : ""
            }
        }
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
        visible: root.search.more || root.search.status === "failed" || root.search.status === "refreshFailed"
        enabled: !root.search.loadingMore
        text: root.search.status === "failed" || root.search.status === "refreshFailed" ? qsTr("Retry") : qsTr("Load more")
        onClicked: {
            if (root.search.status === "failed" || root.search.status === "refreshFailed")
                root.controller.retrySearch(false)
            else
                root.controller.loadMore(true)
        }
    }
}
