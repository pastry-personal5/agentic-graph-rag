pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var turn
    property bool busy: false
    property bool reasoningOpen: false
    signal reasoningToggled(bool opened)
    signal citationRequested(string turnId, int block, int citation, Item source)
    signal accountRequested(string accountId, string question)
    signal retryRequested(string turnId)
    signal moreRequested(string turnId)
    signal settingsRequested()
    readonly property var answer: turn.answer ?? ({})
    spacing: 9

    function escapeHtml(text: string): string {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;")
    }

    Rectangle {
        Layout.alignment: Qt.AlignRight
        Layout.maximumWidth: root.width * 0.86
        implicitWidth: question.implicitWidth + 24
        implicitHeight: question.implicitHeight + 18
        radius: 9
        color: palette.alternateBase

        TextEdit {
            id: question
            anchors.fill: parent
            anchors.margins: 10
            readOnly: true
            selectByMouse: true
            wrapMode: TextEdit.Wrap
            color: root.palette.text
            font.pixelSize: 14
            textFormat: TextEdit.PlainText
            text: root.turn.question ?? ""
        }
    }

    Label {
        Layout.alignment: Qt.AlignRight
        visible: Boolean(root.turn.reference)
        text: qsTr("Reference: %1").arg(root.turn.reference ?? "")
        textFormat: Text.PlainText
        color: palette.placeholderText
    }

    Label {
        Layout.alignment: Qt.AlignRight
        text: root.turn.account ?? qsTr("All accounts")
        textFormat: Text.PlainText
        font.pixelSize: 11
        color: palette.placeholderText
    }

    Label {
        text: qsTr("Ask")
        font.weight: Font.DemiBold
    }

    ShellButton {
        objectName: "askReasoning"
        quiet: true
        compact: true
        text: (root.reasoningOpen ? "▾ " : "▸ ") + qsTr("Reasoning")
            + (root.turn.pending && (root.answer.reasoning ?? []).length > 0
                ? " · " + root.answer.reasoning[root.answer.reasoning.length - 1] : "")
        Accessible.name: qsTr("Reasoning")
        onClicked: root.reasoningToggled(!root.reasoningOpen)
    }

    Label {
        Layout.fillWidth: true
        visible: root.reasoningOpen
        text: (root.answer.reasoning ?? []).join("\n")
        color: palette.placeholderText
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }

    BusyIndicator {
        visible: root.turn.pending && (root.answer.blocks ?? []).length === 0
        running: visible
        Layout.preferredWidth: 24
        Layout.preferredHeight: 24
    }

    TextEdit {
        Layout.fillWidth: true
        visible: text !== ""
        text: root.answer.text ?? ""
        textFormat: TextEdit.PlainText
        readOnly: true
        selectByMouse: true
        wrapMode: TextEdit.Wrap
        color: root.palette.text
        font.pixelSize: 14
    }

    Repeater {
        model: root.answer.blocks ?? []
        delegate: TextEdit {
            id: block
            required property var modelData
            required property int index
            objectName: "askAnswerBlock" + index
            Layout.fillWidth: true
            textFormat: TextEdit.RichText
            readOnly: true
            selectByMouse: true
            wrapMode: TextEdit.Wrap
            color: root.palette.text
            font.pixelSize: 14
            text: root.escapeHtml(modelData.text ?? "") + (modelData.citations ?? []).map((cite,i) =>
                ' <a href="' + i + '" style="color:' + root.palette.link + '">[' + (i + 1) + ']</a>').join("")
            onLinkActivated: link => root.citationRequested(root.turn.id, index, Number(link), block)
        }
    }

    Flow {
        visible: (root.turn.supporting ?? root.answer.evidence?.rows ?? []).length > 0
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: root.turn.supporting ?? (root.answer.evidence?.rows ?? []).map((media,index) => ({media:media,block:-1,citation:index}))
            delegate: Button {
                id: card
                required property var modelData
                width: 120
                height: 100
                text: modelData.media.title || modelData.media.date || qsTr("Library item")
                Accessible.name: text
                onClicked: root.citationRequested(root.turn.id, modelData.block, modelData.citation, card)
                background: Rectangle {
                    radius: 7
                    color: card.hovered ? card.palette.highlight : card.palette.alternateBase
                    border.width: card.activeFocus ? 2 : 0
                    border.color: card.palette.accent
                }
                contentItem: ColumnLayout {
                    spacing: 4
                    Image {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 65
                        source: card.modelData.media.image ?? ""
                        sourceSize: Qt.size(220, 130)
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        cache: false

                        HistoricalBadge {
                            width: Math.min(implicitWidth, parent.width)
                            photo: card.modelData.media
                        }
                    }
                    Label {
                        Layout.fillWidth: true
                        text: card.text + (typeof card.modelData.media.score_millionths === "number"
                            ? qsTr(" · %1").arg((card.modelData.media.score_millionths / 1000000).toFixed(2))
                            : typeof card.modelData.frame_ms === "number"
                                ? qsTr(" · %1 s").arg(card.modelData.frame_ms / 1000) : "")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        ToolTip.visible: hover.hovered
                        ToolTip.text: text
                        HoverHandler { id: hover }
                    }
                }
            }
        }
    }

    Flow {
        visible: (root.answer.account_choices ?? []).length > 0
        Layout.fillWidth: true
        spacing: 6
        Repeater {
            model: root.answer.account_choices ?? []
            delegate: ShellButton {
                required property var modelData
                compact: true
                enabled: !root.busy
                text: modelData.address
                onClicked: root.accountRequested(modelData.id, root.turn.question)
            }
        }
    }

    RowLayout {
        ShellButton {
            compact: true
            visible: Boolean(root.answer.evidence?.more) && root.answer.plan?.operation !== "similar"
            text: qsTr("Load more")
            enabled: !root.turn.loadingMore && !root.busy
            onClicked: root.moreRequested(root.turn.id)
        }
        ShellButton {
            compact: true
            visible: !root.turn.pending && ["unavailable","failed","stopped","changed","refresh","clarify"].includes(root.answer.status)
            enabled: !root.busy
            text: qsTr("Retry")
            onClicked: root.retryRequested(root.turn.id)
        }
        ShellButton {
            compact: true
            visible: root.answer.status === "unavailable"
            text: qsTr("Open AI Task Settings")
            onClicked: root.settingsRequested()
        }
    }
}
