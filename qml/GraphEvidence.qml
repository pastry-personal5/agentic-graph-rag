pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

ColumnLayout {
    id: root

    required property var view
    required property var controller
    signal browseRequested(string media, string account)
    signal correctRequested(string media, string claim, Item source)
    property bool correctionsAvailable: false
    property bool reviewAvailable: false
    signal changeRequested(string change)
    readonly property alias correctable: correctClaim.visible
    readonly property bool confirmationOpen: website.target !== null
    readonly property var evidence: view.evidence?.citations
    readonly property var header: evidence?.header
    readonly property var relation: header?.relation
    readonly property var claim: header?.claim
    readonly property string stateText: view.states?.citations ?? ""
    readonly property string selectedRelationship: view.selectedEdge ?? ""
    readonly property var linkedGroups: ["competition", "history"]

    onSelectedRelationshipChanged: provenance.checked = false

    spacing: 9

    Label {
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        text: !root.view.selectedEdge ? qsTr("Select a relationship to see what supports it.")
            : root.stateText === "loading" && !root.header ? qsTr("Loading evidence…")
            : root.stateText === "failed" ? qsTr("Evidence could not be loaded.")
            : root.view.evidenceMissing ? qsTr("This relationship is no longer available.") : ""
        visible: text !== ""
        color: palette.placeholderText
    }

    ShellButton {
        objectName: "graphRetryEvidence"
        visible: root.stateText === "failed"
        compact: true
        text: qsTr("Retry evidence")
        onClicked: root.controller.retry("citations")
    }

    ShellButton {
        id: correctClaim
        objectName: "graphCorrectClaim"
        actionId: "correct_details"
        visible: root.correctionsAvailable && Boolean(root.claim?.id) && Boolean(root.relation?.owner)
        compact: true
        text: qsTr("Correct details…")
        onClicked: root.correctRequested(root.relation.owner, root.claim.id, correctClaim)
    }

    DetailCard {
        visible: Boolean(root.relation)
        contentItem: ColumnLayout {
            spacing: 5

            Label {
                visible: Boolean(root.relation)
                Layout.fillWidth: true
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                text: root.relation ? (root.relation.kind === "similarity"
                    ? qsTr("%1 ↔ %2 ↔ %3") : qsTr("%1 → %2 → %3")).arg(GraphLabels.title(root.header.from))
                    .arg(GraphLabels.relation(root.relation.kind)).arg(GraphLabels.title(root.header.to)) : ""
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            Label {
                visible: Boolean(root.relation)
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                textFormat: Text.PlainText
                text: root.claim ? GraphLabels.status(root.claim.origin, root.claim.provisional, root.claim.restored && !root.claim.rejected)
                    : root.relation?.kind === "similarity" ? qsTr("Visual resemblance · cosine %1").arg(Number(root.relation.score).toFixed(3))
                    : root.relation?.kind === "next" ? root.relation.accountAddress ?? qsTr("Observed in Google Photos") : ""
                color: palette.placeholderText
            }
        }
    }

    ShellButton {
        objectName: "graphViewChange"
        actionId: "view_review_change"
        visible: root.reviewAvailable && Boolean(root.claim?.change) && root.claim?.origin !== "owner"
        compact: true
        text: qsTr("View change")
        onClicked: root.changeRequested(root.claim.change)
    }

    Repeater {
        model: root.evidence?.rows ?? []
        delegate: DetailCard {
            id: citation

            required property var modelData
            contentItem: ColumnLayout {
                spacing: 6

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    textFormat: Text.PlainText
                    text: GraphLabels.title(citation.modelData.media)
                        + (typeof citation.modelData.seconds === "number" ? qsTr(" · %L1 s").arg(citation.modelData.seconds) : "")
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: citation.modelData.context ? qsTr("“%1”").arg(citation.modelData.quote)
                        : qsTr("Saved quote · “%1”").arg(citation.modelData.quote)
                    font.weight: citation.modelData.context ? Font.DemiBold : Font.Normal
                }
                ShellButton {
                    id: sourceContext
                    visible: Boolean(citation.modelData.context)
                    checkable: true
                    compact: true
                    text: qsTr("Source context")
                    highlighted: checked
                }
                Label {
                    Layout.fillWidth: true
                    visible: !citation.modelData.context || sourceContext.checked
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    color: palette.placeholderText
                    text: citation.modelData.context ? citation.modelData.context[0] + citation.modelData.quote + citation.modelData.context[1]
                        : qsTr("The cited source could not be verified.")
                }
                RowLayout {
                    Image {
                        visible: source.toString() !== ""
                        source: citation.modelData.media.image ?? ""
                        sourceSize: Qt.size(80, 80)
                        Layout.preferredWidth: 48
                        Layout.preferredHeight: 36
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        cache: false
                    }
                    ShellButton {
                        compact: true
                        icon.source: "icons/browse.png"
                        text: qsTr("Show in Browse")
                        Accessible.name: qsTr("Show %1 in Browse").arg(GraphLabels.title(citation.modelData.media))
                        ToolTip.text: Accessible.name
                        ToolTip.visible: hovered
                        onClicked: root.browseRequested(citation.modelData.media.media, citation.modelData.media.account ?? "")
                    }
                }
            }
        }
    }

    OpenWebsite {
        id: website
        visible: false
        host: root
    }

    Repeater {
        model: root.evidence?.web ?? []
        delegate: DetailCard {
            id: page

            required property var modelData
            contentItem: WebSource {
                source: page.modelData
                onOpenRequested: (url, button) => website.ask(url, button)
            }
        }
    }

    ShellButton {
        visible: root.evidence?.more ?? false
        compact: true
        enabled: root.stateText !== "loading"
        text: qsTr("More evidence")
        onClicked: root.controller.loadEvidence("citations")
    }

    Label {
        objectName: "graphNoExcerpt"
        Layout.fillWidth: true
        visible: Boolean(root.claim) && (root.evidence?.rows?.length ?? 0) === 0 && (root.evidence?.web?.length ?? 0) === 0
        wrapMode: Text.WordWrap
        color: palette.placeholderText
        text: qsTr("No supporting excerpt is available.")
    }

    Repeater {
        model: root.header?.media ?? []
        delegate: ShellButton {
            required property var modelData
            Layout.maximumWidth: root.width
            compact: true
            icon.source: "icons/browse.png"
            text: GraphLabels.title(modelData)
            wrapCaption: true
            Accessible.name: qsTr("Show %1 in Browse").arg(text)
            ToolTip.text: Accessible.name
            ToolTip.visible: hovered
            onClicked: root.browseRequested(modelData.media, modelData.account ?? "")
        }
    }

    ShellButton {
        id: provenance
        visible: Boolean(root.header)
        compact: true
        checkable: true
        text: checked ? qsTr("Hide provenance") : qsTr("Show provenance")
    }

    Label {
        Layout.fillWidth: true
        visible: Boolean(root.header) && provenance.checked
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        text: {
            const claim = root.claim
            const relation = root.relation
            const values = claim ? [
                claim.job ? qsTr("Job %1").arg(claim.job) : "",
                claim.attempt ? qsTr("Attempt %1").arg(claim.attempt) : "",
                claim.model ? qsTr("Model %1").arg(claim.model) : "",
                claim.prompt ? qsTr("Prompt %1").arg(claim.prompt) : "",
                claim.created != null ? qsTr("Recorded %1").arg(new Date(claim.created).toLocaleString()) : ""
            ] : [
                relation?.profile ? qsTr("Encoder %1").arg(relation.profile) : "",
                relation?.recipe != null ? qsTr("Thumbnail recipe %L1").arg(relation.recipe) : "",
                relation?.firstThumbnail ? qsTr("Source thumbnail %1").arg(relation.firstThumbnail) : "",
                relation?.secondThumbnail ? qsTr("Related thumbnail %1").arg(relation.secondThumbnail) : "",
                relation?.account ? qsTr("Account %1").arg(relation.account) : "",
                relation?.job ? qsTr("Job %1").arg(relation.job) : "",
                relation?.step != null ? qsTr("Step %L1").arg(relation.step) : "",
                relation?.seen != null ? qsTr("Observed %1").arg(new Date(relation.seen).toLocaleString()) : ""
            ]
            for (const citation of root.evidence?.rows ?? [])
                values.push(qsTr("%1 · Version %2 · Bytes %L3–%L4").arg(citation.field).arg(citation.version).arg(citation.start).arg(citation.end))
            return values.filter(Boolean).join("\n") || qsTr("No technical provenance is available.")
        }
    }

    Repeater {
        model: root.linkedGroups
        delegate: ColumnLayout {
            id: disclosure
            required property string modelData
            readonly property var entry: root.view.evidence?.[modelData]
            readonly property string status: root.view.states?.[modelData] ?? ""
            visible: Boolean(root.claim) && (modelData === "history" || Boolean(root.relation?.competing))

            Connections {
                target: root
                function onSelectedRelationshipChanged() { toggle.checked = false }
            }

            ShellButton {
                id: toggle
                compact: true
                checkable: true
                text: disclosure.modelData === "history" ? qsTr("Claim history")
                    : qsTr("Competing findings (%L1)").arg(root.relation?.competing ?? 0)
                highlighted: checked
                onToggled: if (checked && !disclosure.entry) root.controller.loadEvidence(disclosure.modelData)
            }

            Label {
                visible: toggle.checked && (disclosure.entry?.rows?.length ?? 0) === 0 && disclosure.status !== "failed"
                text: disclosure.status === "loading" ? qsTr("Loading…") : qsTr("No linked findings.")
                color: palette.placeholderText
            }
            Repeater {
                model: toggle.checked ? disclosure.entry?.rows ?? [] : []
                delegate: Label {
                    required property var modelData
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: [modelData.value || GraphLabels.relation(modelData.kind),
                        GraphLabels.status(modelData.origin, modelData.provisional, modelData.restored && !modelData.rejected),
                        modelData.rejected ? qsTr("Rejected")
                            : modelData.unresolved ? qsTr("Unresolved occurrence")
                            : disclosure.modelData === "history" && !modelData.effective ? qsTr("Retired") : "",
                        ...(modelData.support ?? [])].filter(Boolean).join(" · ")
                }
            }
            ShellButton {
                visible: toggle.checked && (disclosure.entry?.more || disclosure.status === "failed")
                enabled: disclosure.status !== "loading"
                compact: true
                text: disclosure.status === "failed" ? qsTr("Retry") : qsTr("More findings")
                onClicked: disclosure.status === "failed" ? root.controller.retry(disclosure.modelData)
                    : root.controller.loadEvidence(disclosure.modelData)
            }
        }
    }
}
