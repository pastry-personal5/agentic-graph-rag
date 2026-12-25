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
    property bool similarityAvailable: false
    property bool askAvailable: false
    signal askRequested(var media)
    readonly property var similarity: view.search?.similar ?? null
    readonly property var theme: view.search?.themes ?? null
    signal findSimilar(string media, string account)
    signal backToSearch()
    signal goToIndex()
    signal showInGraph(string media, string account)
    signal correctRequested(string media, Item source)
    signal revealRequested(string media, string account, bool historical)
    property bool correctionsAvailable: false
    property bool reviewAvailable: false
    signal reviewRequested(string media)
    signal changeRequested(string change)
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

    BrowseCapture {
        id: sourceCapture
        photo: root.similarity?.source ?? null
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.topMargin: 20
        Layout.leftMargin: 24
        Layout.rightMargin: 24
        visible: Boolean(root.similarity)
        spacing: 12

        ShellButton {
            objectName: "backToSearch"
            text: qsTr("Back to search")
            onClicked: root.backToSearch()
        }
        Image {
            visible: source.toString() !== ""
            source: root.similarity?.source?.image ?? ""
            Layout.preferredWidth: 56
            Layout.preferredHeight: 56
            fillMode: Image.PreserveAspectFit
            sourceSize: Qt.size(112, 112)
            cache: false
            asynchronous: true
        }
        Label {
            Layout.fillWidth: true
            text: qsTr("Similar to %1").arg(root.similarity?.source
                ? sourceCapture.title : qsTr("selected photo"))
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }
        ShellButton {
            visible: root.similarity?.reason === "anchorUnindexed"
            text: qsTr("Go to Index")
            onClicked: root.goToIndex()
        }
    }

    Label {
        visible: !root.similarity && !root.theme
        Layout.topMargin: 20
        Layout.leftMargin: 24
        text: qsTr("Search photos")
        font.weight: Font.DemiBold
    }

    RowLayout {
        visible: !root.similarity && !root.theme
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
        visible: root.upgradeRequired && !root.theme
        Layout.leftMargin: 24
        text: qsTr("Upgrade the local library in Import to search photos and videos.")
        color: palette.placeholderText
    }

    // A theme has no query row above these.
    Item {
        visible: root.theme !== null && ((root.view.count ?? 0) > 1 || root.view.search?.detailFailed === true)
        implicitHeight: 14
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
            objectName: "searchBulkReview"
            actionId: "review_items"
            visible: root.reviewAvailable
            text: qsTr("Review selected…")
            enabled: !root.view.bulk?.resolving && !root.view.paging && !root.view.changed
            onClicked: root.controller.prepareReview()
        }
        ShellButton {
            objectName: "searchBulkRemove"
            actionId: "remove_selected_from_library"
            text: qsTr("Remove selected from library…")
            enabled: root.canRemove && !root.view.bulk?.resolving && !root.view.paging
                     && Boolean(root.view.removeRevision) && !root.view.changed
            onClicked: root.controller.prepareRemoval(false, root.theme?.name ?? qsTr("Search results"))
        }
    }

    Label {
        objectName: "themesUpdating"
        Layout.leftMargin: 24
        Layout.rightMargin: 24
        visible: (root.view.count ?? 0) > 1 && root.theme?.updating === true
        text: qsTr("Themes are updating.")
        color: palette.placeholderText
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
        similarityAvailable: root.similarityAvailable
        askAvailable: root.askAvailable
        onAskRequested: media => root.askRequested(media)
        onFindSimilar: (id, account) => root.findSimilar(id, account)
        correctionsAvailable: root.correctionsAvailable
        reviewAvailable: root.reviewAvailable
        onReviewRequested: media => root.reviewRequested(media)
        onChangeRequested: change => root.changeRequested(change)
        onCorrectRequested: (media, source) => root.correctRequested(media, source)
        onShowInGraph: (id, account) => root.showInGraph(id, account)
        onRevealRequested: (media, account, historical) => root.revealRequested(media, account, historical)
    }
}
