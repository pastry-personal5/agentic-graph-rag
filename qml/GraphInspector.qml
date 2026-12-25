pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels
import "google-accounts.js" as GoogleAccounts

FocusScope {
    id: root

    required property var view
    required property var controller
    signal goToIndex()
    signal browseRequested(string media, string account)
    signal correctRequested(string media, string claim, Item source)
    property bool correctionsAvailable: false
    property bool reviewAvailable: false
    signal changeRequested(string change)
    signal relationshipRequested(string key)
    signal refocusRequested
    signal presentationChanged
    signal filtersCleared
    property int tab: 0
    property string revealedRelationship: ""
    property alias relationshipScroll: relationships.contentY
    property alias evidenceScroll: evidence.contentY
    readonly property bool confirmationOpen: evidenceBody.confirmationOpen
    readonly property var node: (view.nodes ?? []).find(item => item.key === view.selected)
    readonly property string branchState: view.states?.[view.selected] ?? ""
    readonly property bool selectedEdgeOnCanvas: (view.edges ?? []).some(edge => edge.key === view.selectedEdge)

    function focusDetails(): void {
        relationTab.forceActiveFocus()
    }

    function showRelationships(): void {
        tab = 0
        revealedRelationship = ""
        relationshipScroll = 0
        evidenceScroll = 0
    }

    function revealSelectedRelationship(): void {
        if (tab !== 0 || !view.selectedEdge)
            return
        for (let group = 0; group < relationshipGroups.count; ++group) {
            const block = relationshipGroups.itemAt(group) as DetailCard
            for (const row of block?.contentItem.children ?? []) {
                if (row.objectName !== "graphRelationship-" + view.selectedEdge)
                    continue
                const top = row.mapToItem(relationshipBody, 0, 0).y
                if (top < relationships.contentY)
                    relationships.contentY = top
                else if (top + row.height > relationships.contentY + relationships.height)
                    relationships.contentY = top + row.height - relationships.height
                revealedRelationship = view.selectedEdge
                return
            }
        }
    }

    function showEvidence(): void {
        tab = 1
        evidenceScroll = 0
    }

    onTabChanged: {
        presentationChanged()
        if (tab === 0 && view.selectedEdge && revealedRelationship !== view.selectedEdge)
            revealRelationship.restart()
    }

    Timer {
        id: revealRelationship
        interval: 0
        onTriggered: root.revealSelectedRelationship()
    }

    component DetailsTab: TabButton {
        id: tabButton

        implicitHeight: 31
        Accessible.onPressAction: tabButton.click()
        Accessible.onToggleAction: tabButton.click()
        contentItem: Label {
            text: tabButton.text
            color: tabButton.enabled ? tabButton.palette.text : tabButton.palette.placeholderText
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            font.weight: tabButton.checked ? Font.DemiBold : Font.Normal
        }
        background: Rectangle {
            color: tabButton.checked ? tabButton.palette.button : "transparent"
            radius: 4
            border.width: tabButton.activeFocus ? 2 : 0
            border.color: tabButton.palette.accent

            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 2
                visible: tabButton.checked
                color: tabButton.palette.accent
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: root.palette.base
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 9

        Label {
            text: qsTr("Graph details")
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        DetailCard {
            visible: Boolean(root.node)
            contentItem: ColumnLayout {
                spacing: 7

                RowLayout {
                    Layout.fillWidth: true

                    Image {
                        visible: source.toString() !== ""
                        source: root.node?.image ?? ""
                        sourceSize: Qt.size(96, 96)
                        Layout.preferredWidth: 54
                        Layout.preferredHeight: 42
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        cache: false
                    }

                    Label {
                        visible: Boolean(root.node && !root.node.media)
                        text: GraphLabels.icon(root.node?.kind ?? "")
                        color: GraphLabels.tint(root.node?.kind ?? "")
                        font.pixelSize: 22
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        HistoricalBadge {
                            Layout.maximumWidth: parent.width
                            photo: root.node
                        }
                        Label {
                            Layout.fillWidth: true
                            text: GraphLabels.title(root.node)
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font.weight: Font.DemiBold
                            ToolTip.text: text
                            ToolTip.visible: titleHover.hovered && truncated
                            HoverHandler { id: titleHover }
                        }
                        Label {
                            Layout.fillWidth: true
                            text: [GraphLabels.category(root.node?.kind ?? ""), root.node?.time, root.node?.context].filter(Boolean).join(" · ")
                            textFormat: Text.PlainText
                            color: palette.placeholderText
                            elide: Text.ElideRight
                        }
                    }
                }

                Label {
                    visible: root.node?.ownerName ?? false
                    text: qsTr("Owner correction · authoritative")
                    color: palette.placeholderText
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 5

                    ShellButton {
                        objectName: "graphShowInBrowse"
                        visible: Boolean(root.node?.media)
                        compact: true
                        icon.source: "icons/browse.png"
                        text: qsTr("Show in Browse")
                        Accessible.name: text
                        ToolTip.text: text
                        ToolTip.visible: hovered
                        onClicked: root.browseRequested(root.node.media, root.node.account ?? "")
                    }

                    ShellButton {
                        id: correctNode
                        objectName: "graphCorrectDetails"
                        // On the Evidence tab the shortcut corrects the shown claim.
                        actionId: evidenceBody.correctable ? "" : "correct_details"
                        visible: root.correctionsAvailable && Boolean(root.node?.media)
                        compact: true
                        text: qsTr("Correct details…")
                        onClicked: root.correctRequested(root.node.media, "", correctNode)
                    }

                    ShellButton {
                        compact: true
                        visible: root.node?.expand || root.branchState === "failed"
                        enabled: root.branchState !== "loading"
                        text: root.branchState === "failed" ? qsTr("Retry expansion")
                            : root.branchState === "loading" ? qsTr("Expanding…") : qsTr("Expand")
                        onClicked: root.branchState === "failed" ? root.controller.retry(root.node.key) : root.controller.expand(root.node.key)
                    }
                    ShellButton {
                        compact: true
                        visible: root.node?.collapse ?? false
                        icon.source: "icons/remove.png"
                        text: qsTr("Collapse")
                        onClicked: root.controller.collapse(root.node.key)
                    }
                    ShellButton {
                        compact: true
                        visible: root.view.selected !== root.view.root
                        text: qsTr("Focus here")
                        onClicked: root.refocusRequested()
                    }
                }
            }
        }

        RowLayout {
            objectName: "graphDetailTabs"
            Layout.fillWidth: true
            visible: Boolean(root.node)
            spacing: 0

            DetailsTab {
                id: relationTab
                objectName: "graphRelationshipTab"
                text: qsTr("Relationships")
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                checked: root.tab === 0
                onClicked: root.tab = 0
            }
            DetailsTab {
                objectName: "graphEvidenceTab"
                text: qsTr("Evidence")
                enabled: Boolean(root.view.selectedEdge)
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                checked: root.tab === 1
                onClicked: root.tab = 1
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Flickable {
                id: relationships
                objectName: "graphRelationships"
                anchors.fill: parent
                visible: root.tab === 0
                clip: true
                contentHeight: relationshipBody.height
                boundsBehavior: Flickable.StopAtBounds
                onMovementEnded: root.presentationChanged()
                ScrollBar.vertical: ScrollBar {}

                ColumnLayout {
                    id: relationshipBody
                    width: relationships.width - 9
                    spacing: 7

                    DetailCard {
                        visible: Boolean(root.node) && (analysisStatus.text !== "" || relationshipStatus.text !== ""
                            || similarityStatus.text !== "" || coverageStatus.text !== "")
                        contentItem: ColumnLayout {
                            spacing: 6

                            Label {
                                id: analysisStatus
                                objectName: "graphAnalysisStatus"
                                visible: text !== "" && Boolean(root.node)
                                Layout.fillWidth: true
                                wrapMode: Text.WordWrap
                                color: palette.placeholderText
                                text: root.node?.analysis === "description" ? qsTr("No description is available for analysis.")
                                    : root.node?.analysis === "analysis" ? qsTr("This item is waiting for analysis.")
                                    : root.node?.analysis === "analyzed" && root.view.noFindings ? qsTr("Analysis found no effective claims.")
                                    : ""
                            }

                            Label {
                                id: relationshipStatus
                                objectName: "graphRelationshipStatus"
                                Layout.fillWidth: true
                                visible: Boolean(root.node) && text !== ""
                                wrapMode: Text.WordWrap
                                color: palette.placeholderText
                                text: root.view.states?.list === "failed" ? qsTr("Relationships could not be loaded.")
                                    : root.view.states?.list === "loading" ? qsTr("Loading relationships…")
                                    : (root.view.groups?.length ?? 0) > 0 ? ""
                                    : root.view.hiddenRelationships ? qsTr("No relationships match the current filters.")
                                    : qsTr("No relationships have been saved for this item.")
                            }

                            ShellButton {
                                visible: root.view.states?.list === "failed"
                                compact: true
                                text: qsTr("Retry relationships")
                                onClicked: root.controller.retry("list")
                            }

                            ShellButton {
                                visible: root.view.hiddenRelationships ?? false
                                compact: true
                                text: qsTr("Clear filters")
                                onClicked: root.filtersCleared()
                            }

                            Label {
                                id: similarityStatus
                                Layout.fillWidth: true
                                visible: text !== ""
                                wrapMode: Text.WordWrap
                                color: palette.placeholderText
                                text: {
                                    switch (root.view.similarity) {
                                    case "unindexed": return qsTr("Index this photo to find similar photos.")
                                    case "exactEmpty": return qsTr("No similar photos in the indexed photos.")
                                    case "empty": return qsTr("No similar photos were retrieved.")
                                    case "populating": return qsTr("The similarity index is being built.")
                                    case "unavailable": return qsTr("The similarity index is unavailable.")
                                    case "failed": return qsTr("Similarity could not be checked.")
                                    default: return ""
                                    }
                                }
                            }
                            Label {
                                id: coverageStatus
                                Layout.fillWidth: true
                                visible: text !== ""
                                wrapMode: Text.WordWrap
                                color: palette.placeholderText
                                text: root.view.similarity && root.view.photoIndexCoverage ? qsTr("%L1 of %L2 photos indexed")
                                    .arg(root.view.photoIndexCoverage.indexed).arg(root.view.photoIndexCoverage.total) : ""
                            }
                            ShellButton {
                                compact: true
                                visible: root.view.similarity === "unindexed"
                                icon.source: "icons/photos.png"
                                text: qsTr("Go to Index")
                                onClicked: root.goToIndex()
                            }
                            ShellButton {
                                compact: true
                                visible: ["populating", "unavailable", "failed"].includes(root.view.similarity)
                                text: qsTr("Retry similarity")
                                onClicked: root.controller.retry("similarity")
                            }
                        }
                    }

                    Repeater {
                        id: relationshipGroups
                        model: root.view.groups ?? []
                        delegate: DetailCard {
                            id: group
                            required property var modelData
                            contentItem: ColumnLayout {
                                spacing: 5

                                Label {
                                    Layout.topMargin: 3
                                    font.weight: Font.DemiBold
                                    Accessible.role: Accessible.Heading
                                    text: {
                                        switch (group.modelData.key) {
                                        case "similarity": return qsTr("Similar photos")
                                        case "previous": return qsTr("Observed Next · Incoming")
                                        case "next": return qsTr("Observed Next · Outgoing")
                                        case "incoming": return qsTr("Claims · Incoming")
                                        case "outgoing": return qsTr("Claims · Outgoing")
                                        case "narrower": return qsTr("Concepts · Incoming")
                                        case "broader": return qsTr("Concepts · Outgoing")
                                        default: return qsTr("Selected relationship")
                                        }
                                    }
                                }
                                Repeater {
                                    model: group.modelData.rows
                                    delegate: ShellButton {
                                        required property var modelData
                                        readonly property string neighbor: modelData.from === root.view.selected ? modelData.to : modelData.from
                                        readonly property var related: root.view.relationshipNodes?.[neighbor]
                                        objectName: "graphRelationship-" + modelData.key
                                        Layout.fillWidth: true
                                        compact: true
                                        wrapCaption: true
                                        highlighted: root.view.selectedEdge === modelData.key
                                        text: qsTr("%1 %2 · %3").arg(modelData.kind === "similarity" ? "↔" : modelData.from === root.view.selected ? "→" : "←")
                                            .arg(GraphLabels.line(modelData)).arg(GraphLabels.title(related))
                                            + (modelData.kind === "similarity" ? qsTr(" · %1").arg(Number(modelData.score).toFixed(3)) : "")
                                            + (modelData.accountAddress ? qsTr(" · %1").arg(GoogleAccounts.display(modelData.accountAddress)) : "")
                                            + (highlighted && !root.selectedEdgeOnCanvas ? qsTr(" · Outside graph view") : "")
                                        Accessible.name: text
                                        ToolTip.text: text
                                        ToolTip.visible: hovered
                                        onClicked: root.relationshipRequested(modelData.key)
                                    }
                                }
                                ShellButton {
                                    objectName: "graphShowMore-" + group.modelData.key
                                    visible: group.modelData.more ?? false
                                    enabled: root.view.states?.list !== "loading"
                                    compact: true
                                    text: qsTr("Show more")
                                    onClicked: root.controller.loadMore(group.modelData.key)
                                }
                            }
                        }
                    }
                    ShellButton {
                        id: decisions
                        objectName: "graphDecisions"
                        visible: (root.view.decisions?.length ?? 0) > 0
                        checkable: true
                        compact: true
                        text: qsTr("Removed findings")
                        highlighted: checked
                    }

                    RowList {
                        objectName: "graphDecisionList"
                        actionable: root.reviewAvailable && model.some(decision => decision.origin === "review" && decision.change)
                        Accessible.name: qsTr("Removed findings")
                        model: decisions.checked ? root.view.decisions ?? [] : []
                        delegate: ActionRow {
                            id: decision
                            required property var modelData
                            readonly property bool review: modelData.origin === "review"
                            // The panel clips at its edge, so the outline stays inside.
                            padding: 4
                            leftPadding: 6
                            rightPadding: 6
                            Accessible.name: summary.text

                            contentItem: RowLayout {
                                Label {
                                    id: summary
                                    Layout.fillWidth: true
                                    wrapMode: Text.WordWrap
                                    textFormat: Text.PlainText
                                    text: [(decision.review ? qsTr("%1 · Removed by review") : qsTr("%1 · Rejected by owner"))
                                        .arg(GraphLabels.relation(decision.modelData.kind)), decision.modelData.value]
                                        .concat(decision.modelData.support ?? []).filter(Boolean).join(" · ")
                                }
                                ShellButton {
                                    objectName: "graphDecisionChange"
                                    actionId: "view_review_change"
                                    actionRow: decision
                                    visible: root.reviewAvailable && decision.review && Boolean(decision.modelData.change)
                                    compact: true
                                    text: qsTr("View change")
                                    Accessible.name: qsTr("View change, %1").arg(decision.modelData.value ?? "")
                                    onClicked: root.changeRequested(decision.modelData.change)
                                }
                            }
                        }
                    }

                    Label {
                        visible: decisions.checked && Boolean(root.view.moreDecisions)
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("Showing up to 12 removed findings.")
                        color: palette.placeholderText
                    }
                }
            }

            Flickable {
                id: evidence
                objectName: "graphEvidence"
                anchors.fill: parent
                visible: root.tab === 1
                clip: true
                contentHeight: evidenceBody.height
                boundsBehavior: Flickable.StopAtBounds
                onMovementEnded: root.presentationChanged()
                ScrollBar.vertical: ScrollBar {}

                GraphEvidence {
                    id: evidenceBody
                    width: evidence.width - 9
                    controller: root.controller
                    view: root.view
                    onBrowseRequested: (media, account) => root.browseRequested(media, account)
                    correctionsAvailable: root.correctionsAvailable
                    reviewAvailable: root.reviewAvailable
                    onChangeRequested: change => root.changeRequested(change)
                    onCorrectRequested: (media, claim, source) => root.correctRequested(media, claim, source)
                }
            }
        }
    }
}
