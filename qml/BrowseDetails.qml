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
    property bool graphAvailable: false
    property bool similarityAvailable: false
    signal findSimilar(string media, string account)
    signal showInGraph(string media, string account)
    readonly property var detail: searchMode && (view.count ?? 0) > 1 ? null : view.details
    readonly property var photo: detail?.row
    readonly property string graphMedia: graphAvailable && !showingRemoved
        && !view.bulkSelection && (view.count ?? 0) <= 1 ? photo?.id ?? "" : ""
    readonly property string graphAccount: view.account ?? ""
    readonly property string captureText: capture.detailText
    readonly property RemoveItemSheet confirmation: removeSheetLoader.item as RemoveItemSheet
    readonly property bool confirmationOpen: confirmation?.visible ?? false
    readonly property bool removalBusy: view.removal?.busy ?? false
    property bool showingRemoved: false
    property bool removedItemsNeedRefresh: false
    property var removalTarget: null

    function findingText(finding: var): string {
        const labels = {
            depicts: qsTr("Shows"),
            shows_activity: qsTr("Activity"),
            taken_during: qsTr("Event"),
            taken_at: qsTr("Place"),
            took_place_at: qsTr("Place"),
            captured_on: qsTr("Captured on"),
            has_theme: qsTr("Theme")
        }
        const label = labels[finding.predicate]
        return label ? qsTr("%1: %2").arg(label).arg(finding.value) : finding.value
    }

    function refreshRemovedItems(): void {
        if (showingRemoved) {
            removedItemsNeedRefresh = true
            Qt.callLater(reloadRemovedItems)
        }
    }

    function reloadRemovedItems(): void {
        if (removedItemsNeedRefresh && !removalBusy) {
            removedItemsNeedRefresh = false
            if (showingRemoved)
                controller.loadRemoved(false)
        }
    }

    onRemovalBusyChanged: if (!removalBusy && removedItemsNeedRefresh) Qt.callLater(reloadRemovedItems)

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

    Loader {
        id: removedLoader
        anchors.fill: parent
        active: root.showingRemoved
        onLoaded: (item as RemovedItems).focusBack()
        sourceComponent: RemovedItems {
            removal: root.view.removal ?? ({})
            onBackRequested: {
                root.showingRemoved = false
                removedButton.forceActiveFocus()
            }
            onMoreRequested: root.controller.loadRemoved(true)
            onAllowRequested: id => root.controller.allowReimport(id)
        }
    }

    BrowseCapture {
        id: capture
        photo: root.photo
    }

    function detailRows(details: var, captureText: string): list<var> {
        if (!details?.row)
            return []
        const item = details.row
        const data = [
            {name: item.accounts.length > 1 ? qsTr("Source accounts") : qsTr("Source account"),
                value: item.accounts.map(GoogleAccounts.display).join(", ")},
            {name: qsTr("Capture date and time"), value: captureText}
        ]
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
        if (details.duration !== null)
            data.push({name: qsTr("Duration"), value: qsTr("%L1 s").arg(details.duration / 1000)})
        if (details.poster !== null)
            data.push({name: qsTr("Poster at"), value: qsTr("%L1 s").arg(details.poster / 1000)})
        return data
    }

    ScrollView {
        id: scroll
        anchors.fill: parent
        visible: !root.showingRemoved
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        ColumnLayout {
            width: Math.min(1040, scroll.availableWidth - 56)
            x: (scroll.availableWidth - width) / 2
            y: 22
            spacing: 14

            Label {
                visible: !root.searchMode
                text: qsTr("Item details")
                font.pixelSize: 24
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !root.upgradeRequired && root.view.status !== "unavailable" && (!root.searchMode || Boolean(root.photo))
                spacing: 12

                ShellButton {
                    objectName: "findSimilarPhotos"
                    visible: root.similarityAvailable && root.photo?.kind === "photo"
                        && !root.view.bulkSelection && (root.view.count ?? 0) <= 1
                    text: qsTr("Find similar photos")
                    onClicked: root.findSimilar(root.photo.id, root.view.account ?? "")
                }

                ShellButton {
                    objectName: "showInGraph"
                    visible: root.graphMedia !== ""
                    display: AbstractButton.IconOnly
                    icon.source: "icons/graph.png"
                    text: qsTr("Show in Graph")
                    Accessible.name: text
                    ToolTip.text: text
                    ToolTip.visible: hovered
                    onClicked: root.showInGraph(root.graphMedia, root.graphAccount)
                }

                ShellButton {
                    id: removeButton
                    objectName: "removeFromLibraryAction"
                    visible: Boolean(root.photo)
                    enabled: !root.view.removal?.busy && Boolean(root.view.removeRevision)
                    text: qsTr("Remove from library…")
                    onClicked: root.removalTarget = {
                        id: root.photo.id, revision: root.view.removeRevision,
                        libraryEpoch: root.view.libraryEpoch,
                        description: capture.title,
                        accounts: root.photo.accounts, image: root.photo.image
                    }
                }

                ShellButton {
                    id: removedButton
                    objectName: "removedItemsAction"
                    visible: !root.searchMode
                    enabled: !root.view.removal?.busy
                    text: qsTr("Removed items")
                    onClicked: {
                        root.showingRemoved = true
                        root.controller.loadRemoved(false)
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

            Label {
                visible: !root.photo && (!root.searchMode || Boolean(root.view.current) && (root.view.count ?? 0) <= 1)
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
                columns: root.searchMode ? 2 : 1
                columnSpacing: 18
                rowSpacing: 14

                Rectangle {
                    visible: Boolean(root.photo)
                    Layout.fillWidth: true
                    Layout.minimumWidth: root.searchMode ? 200 : 0
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredHeight: Math.max(220, Math.min(520, scroll.height * 0.58))
                    color: palette.base
                    border.color: palette.mid
                    radius: 8
                    clip: true

                    Image {
                        id: preview
                        anchors.fill: parent
                        anchors.margins: 10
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
                        anchors.margins: 10
                        visible: root.photo?.kind === "video"
                        padding: 6
                        text: qsTr("Video poster")
                        background: Rectangle {
                            radius: 4
                            color: palette.alternateBase
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: root.searchMode ? 200 : 0
                    Layout.preferredWidth: root.searchMode ? 290 : -1
                    Layout.alignment: Qt.AlignTop
                    spacing: 14

                    Label {
                        visible: root.searchMode
                        Layout.fillWidth: true
                        text: capture.title
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        font.pixelSize: 22
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }

                    ColumnLayout {
                        visible: Boolean(root.detail?.description) || (root.detail?.findings?.length ?? 0) > 0
                        spacing: 6
                        Layout.fillWidth: true

                        Label {
                            text: qsTr("Findings")
                            font.weight: Font.DemiBold
                            Accessible.role: Accessible.Heading
                        }

                        Label {
                            objectName: "browseGeneratedTitle"
                            visible: !root.searchMode
                            text: capture.title
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            font.weight: Font.DemiBold
                            Layout.fillWidth: true
                        }

                        Label {
                            objectName: "browseGeneratedDescription"
                            visible: text !== ""
                            text: root.detail?.description ?? ""
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                        }

                        Repeater {
                            objectName: "browseFindings"
                            model: root.detail?.findings ?? []

                            delegate: ColumnLayout {
                                id: finding
                                required property var modelData
                                required property int index
                                objectName: "browseFinding" + index
                                spacing: 2
                                Layout.fillWidth: true
                                Layout.topMargin: 4

                                Label {
                                    objectName: "browseFindingText"
                                    text: root.findingText(finding.modelData)
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                }

                                Label {
                                    objectName: "browseFindingTimestamps"
                                    visible: finding.modelData.timestamps.length > 0
                                    text: qsTr("Seen at %1").arg(finding.modelData.timestamps.join(", "))
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    color: palette.placeholderText
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                }
                            }
                        }
                    }

                    ColumnLayout {
                        visible: Boolean(root.photo)
                        Layout.fillWidth: true
                        spacing: 8

                        Label {
                            visible: root.searchMode
                            text: qsTr("Metadata")
                            font.weight: Font.DemiBold
                            Accessible.role: Accessible.Heading
                        }

                        Repeater {
                            model: root.detailRows(root.detail, root.captureText)

                            delegate: RowLayout {
                                id: metadata
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: 18

                                Label {
                                    Layout.preferredWidth: root.searchMode ? 104 : 160
                                    Layout.alignment: Qt.AlignTop
                                    text: metadata.modelData.name
                                    wrapMode: Text.WordWrap
                                    color: palette.placeholderText
                                }

                                Label {
                                    Layout.fillWidth: true
                                    text: metadata.modelData.value
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                }
                            }
                        }

                        RowLayout {
                            visible: Boolean(root.detail?.capturePlace)
                            Layout.fillWidth: true
                            spacing: 18

                            Label {
                                Layout.preferredWidth: root.searchMode ? 104 : 160
                                Layout.alignment: Qt.AlignTop
                                text: qsTr("Capture place")
                                wrapMode: Text.WordWrap
                                color: palette.placeholderText
                            }

                            Label {
                                Layout.fillWidth: true
                                text: root.detail?.capturePlace ?? ""
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                            }
                        }

                        Flow {
                            visible: Boolean(root.detail?.capturePlace)
                            Layout.fillWidth: true
                            spacing: 8

                            ShellButton {
                                objectName: "capturePlaceProviderCredit"
                                text: qsTr("Powered by Geoapify")
                                onClicked: Qt.openUrlExternally("https://www.geoapify.com/")
                            }

                            ShellButton {
                                objectName: "capturePlaceSourceCredit"
                                text: qsTr("© OpenStreetMap contributors")
                                onClicked: Qt.openUrlExternally("https://www.openstreetmap.org/copyright")
                            }

                            Label {
                                visible: text !== "" && !text.toLowerCase().includes("openstreetmap")
                                text: root.detail?.capturePlaceAttribution ?? ""
                                textFormat: Text.PlainText
                            }
                        }
                    }
                }
            }

            Item {
                implicitHeight: 16
            }
        }
    }
}
