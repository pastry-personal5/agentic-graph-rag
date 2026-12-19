pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var controller
    required property var view
    required property string draft
    required property bool upgradeRequired
    property bool graphAvailable: false
    signal showInGraph(string media, string account)
    required property bool canRemove
    readonly property string graphMedia: details.graphMedia
    readonly property string graphAccount: details.graphAccount
    readonly property bool confirmationOpen: details.confirmationOpen || bulkSheet.confirmationOpen
    signal draftEdited(string value)

    function focusQuery(): void {
        searchField.forceActiveFocus()
    }

    function submit(): void {
        root.draftEdited(searchField.text)
        controller.submitSearch(searchField.text)
    }

    Label {
        Layout.topMargin: 20
        Layout.leftMargin: 24
        text: qsTr("Search photos")
        font.weight: Font.DemiBold
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
        spacing: 10

        ShellField {
            id: searchField
            objectName: "searchField"
            Layout.fillWidth: true
            text: root.draft
            enabled: !root.upgradeRequired && root.view.search?.status !== "unavailable"
            Accessible.name: qsTr("Search photos")
            Accessible.searchEdit: true
            onTextEdited: root.draftEdited(text)
            onAccepted: root.submit()
        }

        ShellButton {
            objectName: "searchButton"
            text: qsTr("Search")
            highlighted: true
            enabled: searchField.enabled
            onClicked: root.submit()
        }
    }

    Label {
        visible: root.upgradeRequired
        Layout.leftMargin: 24
        text: qsTr("Upgrade the local library in Import to search photos and videos.")
        color: palette.placeholderText
    }

    RowLayout {
        Layout.leftMargin: 24
        visible: (root.view.count ?? 0) > 1

        Label {
            objectName: "searchSelectionCount"
            text: qsTr("%L1 selected").arg(root.view.count ?? 0)
        }
        ShellButton {
            text: qsTr("Clear selection")
            onClicked: root.controller.clearSelection()
        }
        ShellButton {
            objectName: "searchBulkRemove"
            text: qsTr("Remove selected from library…")
            enabled: root.canRemove && !root.view.bulk?.resolving && !root.view.paging
                     && Boolean(root.view.removeRevision) && !root.view.changed
            onClicked: root.controller.prepareRemoval(false, qsTr("Search results"))
        }
    }

    ShellButton {
        objectName: "searchRetryDetails"
        visible: root.view.search?.detailFailed ?? false
        Layout.leftMargin: 24
        text: qsTr("Retry item details")
        onClicked: root.controller.retrySearch(true)
    }

    BulkRemovalSheet {
        id: bulkSheet
        objectName: "searchBulkConfirmation"
        controller: root.controller
        bulk: root.view.bulk
    }

    BrowseDetails {
        id: details
        Layout.fillWidth: true
        Layout.fillHeight: true
        controller: root.controller
        upgradeRequired: root.upgradeRequired
        searchMode: true
        graphAvailable: root.graphAvailable
        onShowInGraph: (id, account) => root.showInGraph(id, account)
    }
}
