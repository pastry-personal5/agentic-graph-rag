pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

Item {
    id: root

    required property var controller
    required property bool upgradeRequired
    readonly property var view: JSON.parse(controller.view)
    property bool searchMode: false
    property bool askAvailable: false
    signal askRequested(var media)
    property bool graphAvailable: false
    property bool similarityAvailable: false
    signal findSimilar(string media, string account)
    signal showInGraph(string media, string account)
    signal correctRequested(string media, Item source)
    /// Show an item in Browse, together with historical records when needed.
    signal revealRequested(string media, string account, bool historical)
    property bool correctionsAvailable: false
    property bool reviewAvailable: false
    signal reviewRequested(string media)
    signal changeRequested(string change)
    readonly property bool multiSelection: (view.count ?? 0) > 1
        || (!searchMode && (Boolean(view.allSelected) || (Boolean(view.bulkSelection) && view.count === null)))
    readonly property var detail: multiSelection ? null : view.details
    readonly property var findings: detail?.findings ?? []
    readonly property var photo: detail?.row
    readonly property var undo: JSON.parse(controller.transfers ?? "{}")
    readonly property bool undoing: Boolean(undo.progress)
    readonly property string currentItem: view.current ?? ""
    readonly property string graphMedia: graphAvailable && !view.bulkSelection ? photo?.id ?? "" : ""
    readonly property string graphAccount: view.account ?? ""
    readonly property string captureText: detail?.ownerCapture ?? capture.detailText
    readonly property RemoveItemSheet confirmation: removeSheetLoader.item as RemoveItemSheet
    readonly property bool confirmationOpen: (confirmation?.visible ?? false) || website.target !== null
    property var removalTarget: null

    onCurrentItemChanged: {
        const viewport = scroll?.contentItem as Flickable
        if (viewport)
            viewport.contentY = viewport.originY
    }

    function findingText(finding: var): string {
        const labels = {
            shows_activity: qsTr("Activity"),
            taken_during: qsTr("Event"),
            taken_at: qsTr("Place"),
            took_place_at: qsTr("Place"),
            captured_on: qsTr("Analysis finding"),
            has_theme: qsTr("Theme")
        }
        if (finding.predicate === "located_in")
            return qsTr("%1 is located in %2").arg(finding.subject ?? "").arg(finding.value)
        if (finding.predicate === "made_by")
            return qsTr("%1 is made by %2").arg(finding.subject ?? "").arg(finding.value)
        const label = labels[finding.predicate]
        return label ? qsTr("%1: %2").arg(label).arg(finding.value) : finding.value
    }

    Loader {
        id: removeSheetLoader
        active: root.removalTarget !== null
        onLoaded: (item as RemoveItemSheet).open()
        sourceComponent: RemoveItemSheet {
            target: root.removalTarget
            onAccepted: root.controller.requestRemoval(target.id, target.revision, target.libraryEpoch)
            onClosed: {
                root.removalTarget = null
                if (!root.view.removal?.busy)
                    removeButton.forceActiveFocus()
            }
        }
    }

    BrowseCapture {
        id: capture
        photo: root.photo
    }

    function detailRows(details: var): list<var> {
        if (!details?.row)
            return []
        const item = details.row
        const accounts = item.accounts ?? []
        const data = []
        if (accounts.length > 0)
            data.push({name: accounts.length > 1 ? qsTr("Source accounts") : qsTr("Source account"),
                value: accounts.map(GoogleAccounts.display).join(", ")})
        if (details.origin)
            data.push({name: qsTr("Capture source"),
                value: details.origin === "sidecar" ? qsTr("Google Takeout sidecar")
                    : details.origin === "viewer" ? qsTr("Google Photos") : qsTr("Embedded metadata")})
        if (details.caption)
            data.push({name: qsTr("Caption"), value: details.caption})
        // The accounts recorded different dates or captions.
        for (const seen of details.accountValues ?? [])
            data.push({name: qsTr("Recorded in %1").arg(GoogleAccounts.display(seen.account)),
                value: [capture.describe(seen), seen.caption].filter(Boolean).join(" · ")})
        if (details.location) {
            const coordinates = qsTr("%1°, %2°").arg(details.location.lat).arg(details.location.lon)
            const altitude = details.location.alt === null ? "" : qsTr(" · %1 m").arg(details.location.alt)
            data.push({name: details.location.fromViewer ? qsTr("Location from Google Photos") : qsTr("Location"),
                value: coordinates + altitude})
        }
        if (details.size)
            data.push({name: qsTr("Dimensions"), value: qsTr("%L1 × %L2 pixels").arg(details.size[0]).arg(details.size[1])})
        if (details.format)
            data.push({name: qsTr("Format"), value: details.format})
        if (details.duration != null)
            data.push({name: qsTr("Duration"), value: qsTr("%L1 s").arg(details.duration / 1000)})
        if (details.poster != null)
            data.push({name: qsTr("Poster at"), value: qsTr("%L1 s").arg(details.poster / 1000)})
        return data
    }

    function transferText(known: var): string {
        const source = GoogleAccounts.display(known.source)
        const destination = GoogleAccounts.display(known.destination)
        // Identical files share one record, so both accounts are in this item.
        if (known.link === null)
            return (known.decision === "move" ? qsTr("Moved from %1 to %2") : known.decision === "copy"
                ? qsTr("Copied from %1 to %2") : qsTr("Not a match: %1 and %2")).arg(source).arg(destination)
        if (known.decision === "move")
            return known.outgoing ? qsTr("Moved to %1").arg(destination) : qsTr("Moved from %1").arg(source)
        if (known.decision === "copy")
            return known.outgoing ? qsTr("Copied to %1").arg(destination) : qsTr("Copied from %1").arg(source)
        return qsTr("Not a match with the item in %1").arg(known.outgoing ? destination : source)
    }

    JobText { id: words }

    component CardHeading: Label {
        Layout.fillWidth: true
        font.weight: Font.DemiBold
        Accessible.role: Accessible.Heading
    }

    component MetadataRow: ColumnLayout {
        id: metadata

        property string name
        required property string value

        Layout.fillWidth: true
        spacing: 2

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: metadata.name
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: palette.placeholderText
        }

        Label {
            Layout.fillWidth: true
            text: metadata.value
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
    }

    component FindingRows: RowList {
        required property var matchesPredicate
        model: root.findings.map((finding, index) => ({finding, index}))
            .filter(entry => matchesPredicate(entry.finding.predicate))

        actionable: root.reviewAvailable && model.some(entry => entry.finding.change && !entry.finding.owner)
        Accessible.name: qsTr("Findings")

        delegate: ActionRow {
            id: entry

            required property var modelData
            objectName: "browseFinding" + modelData.index
            topPadding: 4
            bottomPadding: 4
            leftInset: -6
            rightInset: -6
            Accessible.name: root.findingText(modelData.finding)

            contentItem: ColumnLayout {
                spacing: 2

                Label {
                    objectName: "browseFindingText"
                    Layout.fillWidth: true
                    text: root.findingText(entry.modelData.finding)
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }

                Label {
                    Layout.fillWidth: true
                    visible: entry.modelData.finding.owner ?? false
                    objectName: "browseFindingOwner"
                    text: entry.modelData.finding.rejected ? qsTr("Rejected by owner")
                        : entry.modelData.finding.restored ? qsTr("Restored by you") : qsTr("Owner correction · authoritative")
                    color: palette.placeholderText
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: Boolean(entry.modelData.finding.change) && !entry.modelData.finding.owner

                    Label {
                        objectName: "browseFindingReview"
                        Layout.fillWidth: true
                        text: entry.modelData.finding.rejected ? qsTr("Removed by review") : qsTr("Changed by review")
                        wrapMode: Text.WordWrap
                        color: palette.placeholderText
                    }
                    ShellButton {
                        objectName: "browseViewChange"
                        actionId: "view_review_change"
                        actionRow: entry
                        visible: root.reviewAvailable
                        compact: true
                        text: qsTr("View change")
                        Accessible.name: qsTr("View change, %1").arg(root.findingText(entry.modelData.finding))
                        onClicked: root.changeRequested(entry.modelData.finding.change)
                    }
                }

                Label {
                    Layout.fillWidth: true
                    visible: (entry.modelData.finding.competing?.length ?? 0) > 0
                    text: qsTr("Competing findings · %1").arg(entry.modelData.finding.competing?.join(", ") ?? "")
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: palette.placeholderText
                }

                Label {
                    Layout.fillWidth: true
                    visible: (entry.modelData.finding.unresolved?.length ?? 0) > 0
                    text: qsTr("Unresolved occurrences · %1").arg(entry.modelData.finding.unresolved?.join(", ") ?? "")
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: palette.placeholderText
                }

                Label {
                    objectName: "browseFindingTimestamps"
                    Layout.fillWidth: true
                    visible: entry.modelData.finding.timestamps.length > 0
                    text: qsTr("Seen at %1").arg(entry.modelData.finding.timestamps.join(", "))
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: palette.placeholderText
                }

                Repeater {
                    model: entry.modelData.finding.web ?? []
                    delegate: WebSource {
                        required property var modelData
                        Layout.fillWidth: true
                        source: modelData
                        onOpenRequested: (url, button) => website.ask(url, button)
                    }
                }
            }
        }
    }

    OpenWebsite {
        id: website
        host: root
    }

    ScrollView {
        id: scroll
        objectName: "browseDetailsScroll"

        anchors.fill: parent
        contentWidth: availableWidth
        contentHeight: detailsBody.height + 40
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        ColumnLayout {
            id: detailsBody

            width: Math.max(0, Math.min(1040, scroll.availableWidth - 32))
            x: (scroll.availableWidth - width) / 2
            y: 20
            spacing: 12

            Label {
                visible: !root.searchMode
                text: qsTr("Item details")
                font.pixelSize: 24
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            ToolBar {
                id: photoActions

                objectName: "browseItemToolbar"
                Layout.fillWidth: true
                visible: !root.upgradeRequired && root.view.status !== "unavailable"
                    && Boolean(root.photo)
                padding: 6
                Accessible.name: qsTr("Item actions")

                background: Rectangle {
                    radius: 8
                    color: photoActions.palette.window
                    border.color: photoActions.palette.mid
                }

                contentItem: Flow {
                    spacing: 4

                    ShellButton {
                        objectName: "findSimilarPhotos"
                        actionId: "find_similar_photos"
                        visible: root.similarityAvailable && root.photo?.kind === "photo" && !root.view.bulkSelection
                        quiet: true
                        compact: true
                        icon.source: "icons/search.png"
                        text: qsTr("Find similar photos")
                        onClicked: root.findSimilar(root.photo.id, root.view.account ?? "")
                    }

                    ShellButton {
                        objectName: "askAboutItem"
                        actionId: "ask_about_item"
                        visible: root.askAvailable && Boolean(root.photo) && !root.view.bulkSelection
                        quiet: true
                        compact: true
                        icon.source: "icons/ask.png"
                        text: qsTr("Ask about this item")
                        onClicked: root.askRequested({id:root.photo.id, title:root.photo.title || root.photo.localTime, image:root.photo.image,
                            accounts:(root.photo.accounts ?? []).map(a => a.id)})
                    }

                    ShellButton {
                        objectName: "showInGraph"
                        visible: root.graphMedia !== ""
                        quiet: true
                        compact: true
                        icon.source: "icons/graph.png"
                        text: qsTr("Show in Graph")
                        ToolTip.text: text
                        ToolTip.visible: hovered
                        onClicked: root.showInGraph(root.graphMedia, root.graphAccount)
                    }

                    ShellButton {
                        id: correctButton
                        objectName: "correctDetailsAction"
                        actionId: "correct_details"
                        visible: root.correctionsAvailable && Boolean(root.photo) && !root.view.bulkSelection
                        quiet: true
                        compact: true
                        text: qsTr("Correct details…")
                        onClicked: root.correctRequested(root.photo.id, correctButton)
                    }

                    ShellButton {
                        objectName: "reviewItemAction"
                        actionId: "review_items"
                        visible: root.reviewAvailable && Boolean(root.photo) && !root.view.bulkSelection
                        quiet: true
                        compact: true
                        icon.source: "icons/review.png"
                        text: qsTr("Review…")
                        onClicked: root.reviewRequested(root.photo.id)
                    }

                    ShellButton {
                        id: removeButton
                        objectName: "removeFromLibraryAction"
                        actionId: "remove_from_library"
                        visible: Boolean(root.photo)
                        enabled: !root.view.removal?.busy && Boolean(root.view.removeRevision)
                        quiet: true
                        compact: true
                        icon.source: "icons/trash.png"
                        text: qsTr("Remove from library…")
                        onClicked: root.removalTarget = {
                            id: root.photo.id, revision: root.view.removeRevision,
                            libraryEpoch: root.view.libraryEpoch,
                            returns: root.detail?.returns ?? 0,
                            description: capture.title,
                            accounts: root.photo.accounts, image: root.photo.image
                        }
                    }
                }
            }

            Label {
                visible: Boolean(root.view.removal?.notice)
                Layout.fillWidth: true
                color: palette.placeholderText
                wrapMode: Text.WordWrap
                text: root.view.removal?.notice === "stale" ? qsTr("The library changed. Review the item and confirm again.")
                    : root.view.removal?.notice === "missing" ? qsTr("This item is no longer in the library.")
                    : qsTr("The library could not confirm the change. Refresh and try again.")
            }

            RowLayout {
                objectName: "browseHiddenNotice"
                Layout.fillWidth: true
                visible: root.view.notice === "hidden" && Boolean(root.photo)
                spacing: 10

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                    text: qsTr("The timeline hides this historical record.")
                }
                ShellButton {
                    objectName: "showHistoricalRecords"
                    text: qsTr("Show historical records")
                    onClicked: root.revealRequested(root.photo.id, "", true)
                }
            }

            DetailCard {
                visible: !root.searchMode && root.multiSelection
                contentItem: Label {
                    objectName: "browseBulkDetails"
                    wrapMode: Text.Wrap
                    text: root.view.count === null
                        ? (root.view.allSelected ? qsTr("All items selected") : qsTr("Counting selection…"))
                        : root.view.allSelected && root.view.count > 0 ? qsTr("All %L1 selected").arg(root.view.count)
                        : qsTr("%L1 selected").arg(root.view.count ?? 0)
                }
            }

            Label {
                visible: !root.photo && !root.multiSelection && (!root.searchMode || Boolean(root.view.current))
                Layout.fillWidth: true
                color: palette.placeholderText
                wrapMode: Text.WordWrap
                text: {
                    if (root.searchMode)
                        return root.view.search?.detailFailed ? qsTr("Item details could not be loaded.")
                            : qsTr("Loading item details…")
                    if (root.upgradeRequired)
                        return qsTr("Upgrade the local library in Import to browse your photos and videos.")
                    if (root.view.notice === "outside")
                        return qsTr("The item is outside the selected account.")
                    if (root.view.notice === "missing")
                        return qsTr("The item is no longer in this library.")
                    if (root.view.status === "error")
                        return qsTr("Refresh the timeline to reload item details.")
                    if (root.view.status === "loading")
                        return qsTr("Loading the library timeline…")
                    if (root.view.current)
                        return qsTr("Loading item details…")
                    return qsTr("Select a photo or video in the timeline.")
                }
            }

            GridLayout {
                visible: Boolean(root.photo)
                Layout.fillWidth: true
                columns: root.searchMode && detailsBody.width >= 560 ? 2 : 1
                columnSpacing: 16
                rowSpacing: 12

                DetailCard {
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredWidth: 320

                    contentItem: ColumnLayout {
                        spacing: 8

                        CardHeading { text: capture.kindText }

                        Item {
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.max(180, Math.min(460, scroll.height * 0.52))

                            Rectangle {
                                anchors.fill: parent
                                radius: 6
                                color: palette.base
                            }

                            Image {
                                id: preview
                                anchors.fill: parent
                                anchors.margins: 4
                                source: root.photo?.image ?? ""
                                cache: false
                                asynchronous: true
                                sourceSize: Qt.size(512, 512)
                                fillMode: Image.PreserveAspectFit
                                Accessible.name: capture.kindText
                            }

                            Label {
                                objectName: "browsePreviewPlaceholder"
                                anchors.centerIn: parent
                                visible: preview.status !== Image.Ready
                                color: palette.placeholderText
                                text: preview.status === Image.Loading ? qsTr("Loading preview…") : qsTr("Preview unavailable")
                            }

                            Label {
                                anchors.bottom: parent.bottom
                                anchors.right: parent.right
                                anchors.margins: 8
                                visible: root.photo?.kind === "video"
                                padding: 6
                                text: qsTr("Video poster")
                                background: Rectangle {
                                    radius: 4
                                    color: palette.alternateBase
                                }
                            }
                        }

                        Label {
                            objectName: "browseGeneratedTitle"
                            Layout.fillWidth: true
                            visible: !root.searchMode && text !== capture.kindText
                            text: capture.title
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            font.pixelSize: 17
                            font.weight: Font.DemiBold
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredWidth: 280
                    Layout.alignment: Qt.AlignTop
                    spacing: 12

                    Label {
                        visible: root.searchMode
                        Layout.fillWidth: true
                        text: capture.title
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        font.pixelSize: 20
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }

                    HistoricalBadge {
                        Layout.maximumWidth: parent.width
                        photo: root.photo
                    }

                    Label {
                        visible: root.detail?.ownerTitle ?? false
                        text: qsTr("Owner correction · authoritative")
                        color: palette.placeholderText
                    }

                    DetailCard {
                        visible: Boolean(root.detail?.description) || summaryFindings.count > 0
                        contentItem: ColumnLayout {
                            spacing: 6
                            CardHeading { text: qsTr("Findings") }
                            Label {
                                objectName: "browseGeneratedDescription"
                                Layout.fillWidth: true
                                visible: text !== ""
                                text: root.detail?.description ?? ""
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                            }
                            Label {
                                visible: root.detail?.ownerDescription ?? false
                                text: qsTr("Owner correction · authoritative")
                                color: palette.placeholderText
                            }
                            FindingRows {
                                id: summaryFindings
                                matchesPredicate: predicate => predicate !== "depicts" && predicate !== "captured_on"
                            }
                        }
                    }

                    DetailCard {
                        contentItem: ColumnLayout {
                            spacing: 6
                            CardHeading { text: qsTr("Captured on") }
                            MetadataRow { value: root.captureText }
                            Label {
                                visible: Boolean(root.detail?.ownerCapture)
                                text: qsTr("Owner correction · authoritative")
                                color: palette.placeholderText
                            }
                            FindingRows { matchesPredicate: predicate => predicate === "captured_on" }

                            MetadataRow {
                                visible: Boolean(root.detail?.capturePlace)
                                name: qsTr("Capture place")
                                value: root.detail?.capturePlace ?? ""
                            }

                            Label {
                                visible: root.detail?.ownerPlace ?? false
                                text: qsTr("Owner correction · authoritative")
                                color: palette.placeholderText
                            }

                            Flow {
                                visible: Boolean(root.detail?.capturePlace) && !root.detail?.ownerPlace
                                Layout.fillWidth: true
                                spacing: 10

                                WebLink {
                                    onOpenRequested: (url, button) => website.ask(url, button)
                                    label: qsTr("Powered by Geoapify")
                                    buttonName: "capturePlaceProviderCredit"
                                    url: "https://www.geoapify.com/"
                                }

                                WebLink {
                                    onOpenRequested: (url, button) => website.ask(url, button)
                                    label: qsTr("© OpenStreetMap contributors")
                                    buttonName: "capturePlaceSourceCredit"
                                    url: "https://www.openstreetmap.org/copyright"
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                visible: Boolean(root.detail?.capturePlace) && text !== ""
                                    && !text.toLowerCase().includes("openstreetmap")
                                text: root.detail?.capturePlaceAttribution ?? ""
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                color: palette.placeholderText
                                font.pixelSize: 11
                            }
                        }
                    }

                    DetailCard {
                        objectName: "browseMovement"
                        visible: movement.count > 0
                        contentItem: ColumnLayout {
                            spacing: 8
                            CardHeading { text: qsTr("Moves and copies") }

                            RowList {
                                id: movement
                                objectName: "browseTransfers"
                                actionable: model.some(transfer => !transfer.ended)
                                Accessible.name: qsTr("Moves and copies")
                                model: root.detail?.transfers ?? []

                                delegate: ActionRow {
                                    id: transfer

                                    required property var modelData
                                    topPadding: 4
                                    bottomPadding: 4
                                    leftInset: -6
                                    rightInset: -6
                                    Accessible.name: root.transferText(modelData)

                                    contentItem: ColumnLayout {
                                        spacing: 4

                                        MetadataRow {
                                            objectName: "browseTransferText"
                                            name: [words.when(transfer.modelData.time), transfer.modelData.ended
                                                ? qsTr("ended %1").arg(words.when(transfer.modelData.ended)) : ""].filter(Boolean).join(" · ")
                                            value: root.transferText(transfer.modelData)
                                        }
                                        Label {
                                            objectName: "browseSeenAgain"
                                            Layout.fillWidth: true
                                            visible: transfer.modelData.seenAgain && !transfer.modelData.ended
                                                && transfer.modelData.decision === "move"
                                            text: qsTr("Seen again in %1").arg(GoogleAccounts.display(transfer.modelData.source))
                                            textFormat: Text.PlainText
                                            wrapMode: Text.Wrap
                                            color: "#f0cb93"
                                        }
                                        Flow {
                                            Layout.fillWidth: true
                                            spacing: 8

                                            ShellButton {
                                                objectName: "openTransferLink"
                                                visible: Boolean(transfer.modelData.link)
                                                compact: true
                                                text: qsTr("Open other item")
                                                onClicked: root.revealRequested(transfer.modelData.link, "", false)
                                            }
                                            ShellButton {
                                                objectName: "undoTransfer"
                                                actionId: "undo_transfer"
                                                actionRow: transfer
                                                visible: !transfer.modelData.ended
                                                enabled: root.correctionsAvailable && !root.undoing
                                                compact: true
                                                text: qsTr("Undo")
                                                Accessible.name: qsTr("Undo, %1").arg(root.transferText(transfer.modelData))
                                                onClicked: root.controller.undoTransfer(transfer.modelData.key)
                                            }
                                        }
                                    }
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                visible: root.undoing && root.undo.status === "error"
                                spacing: 8

                                Label {
                                    objectName: "browseUndoError"
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    color: "#f0cb93"
                                    text: qsTr("The library could not confirm the change.")
                                }
                                ShellButton {
                                    objectName: "retryUndo"
                                    compact: true
                                    text: qsTr("Try again")
                                    onClicked: root.controller.retryTransfers()
                                }
                            }
                        }
                    }

                    DetailCard {
                        visible: visualFindings.count > 0
                        contentItem: ColumnLayout {
                            spacing: 6
                            CardHeading { text: qsTr("Shows") }
                            FindingRows {
                                id: visualFindings
                                objectName: "browseVisualFindings"
                                matchesPredicate: predicate => predicate === "depicts"
                            }
                        }
                    }

                    DetailCard {
                        visible: metadata.count > 0
                        contentItem: ColumnLayout {
                            spacing: 8
                            CardHeading { text: qsTr("Other metadata") }
                            Repeater {
                                id: metadata
                                model: root.detailRows(root.detail)
                                delegate: MetadataRow {
                                    required property var modelData
                                    name: modelData.name
                                    value: modelData.value
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
