pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Item {
    id: root
    required property var controller
    required property string draft
    required property string account
    required property var reference
    property real savedScroll: 0
    property var disclosureState: ({})
    property Item citationSource: null
    property bool citationOpen: false
    readonly property var view: controller ? JSON.parse(controller.view) : ({})
    readonly property bool busy: Boolean(view.busy)
    readonly property bool accountAvailable: !account || (view.accounts ?? []).some(entry => entry.id === account)
    readonly property bool referenceCompatible: !reference?.id || !account
        || (reference.accounts ?? []).includes(account)
    signal draftEdited(string value)
    signal accountEdited(string value)
    signal referenceRemoved()
    signal scrollSaved(real value)
    signal disclosureEdited(var states)
    signal settingsRequested()

    function updateTurns(): void {
        const turns = view.turns ?? []
        if (turnModel.count > turns.length || (turns.length && turnModel.count
                && turnModel.get(0).turnId !== turns[0].id))
            turnModel.clear()
        for (let index = 0; index < turns.length; index++) {
            const encoded = JSON.stringify(turns[index])
            if (index === turnModel.count)
                turnModel.append({"turnId": turns[index].id, "turnJson": encoded})
            else if (turnModel.get(index).turnJson !== encoded)
                turnModel.setProperty(index, "turnJson", encoded)
        }
    }

    onViewChanged: {
        updateTurns()
        const wasOpen = citationOpen
        citationOpen = Boolean(view.citation)
        if (wasOpen && !citationOpen) {
            const source = citationSource
            citationSource = null
            Qt.callLater(() => (source || composer).forceActiveFocus())
        }
    }

    ListModel { id: turnModel }

    function focusComposer(): void {
        composer.forceActiveFocus()
    }

    function send(): void {
        if (busy || composer.text.trim() === "" || !accountAvailable || !referenceCompatible)
            return
        controller.submit(composer.text, account, reference?.id ?? "")
        draftEdited("")
        referenceRemoved()
        transcript.follow = true
        transcript.positionViewAtEnd()
        focusComposer()
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 20
        spacing: 12
        visible: !root.view.citation

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("Account") }
            ComboBox {
                id: accountSelector
                objectName: "askAccount"
                Layout.preferredWidth: 260
                textRole: "address"
                valueRole: "id"
                model: [{"id":"","address":qsTr("All accounts")}].concat(root.view.accounts ?? [],
                    root.accountAvailable ? [] : [{"id":root.account,"address":qsTr("Unavailable account")}])
                currentIndex: Math.max(0, model.findIndex(entry => entry.id === root.account))
                onActivated: root.accountEdited(currentValue)
                Accessible.name: qsTr("Account scope")
            }
            Item { Layout.fillWidth: true }
            ShellButton {
                objectName: "askNewChat"
                text: qsTr("New Chat")
                enabled: (root.view.turns ?? []).length > 0 || root.draft.length > 0
                onClicked: resetDialog.open()
            }
        }

        Label {
            Layout.fillWidth: true
            visible: Boolean(root.view.error)
            text: root.view.error ?? ""
            textFormat: Text.PlainText
            color: palette.placeholderText
            wrapMode: Text.Wrap
        }

        ListView {
            id: transcript
            objectName: "askTranscript"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 22
            model: turnModel
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {
                id: transcriptScrollBar
                onPressedChanged: {
                    if (pressed)
                        transcript.follow = false
                    else
                        transcript.follow = transcript.nearBottom
                }
            }
            property bool follow: true
            property bool initialized: false
            readonly property bool nearBottom: atYEnd || contentHeight - height - contentY < 60
            onMovementStarted: follow = false
            onMovementEnded: follow = nearBottom
            onContentHeightChanged: if (initialized && follow) Qt.callLater(positionViewAtEnd)
            onContentYChanged: if (initialized) root.scrollSaved(contentY)
            Component.onCompleted: Qt.callLater(() => {
                const restoreY = root.savedScroll
                root.updateTurns()
                forceLayout()
                if (restoreY > 0) {
                    contentY = restoreY
                    follow = nearBottom
                } else {
                    positionViewAtBeginning()
                    follow = nearBottom
                }
                initialized = true
            })
            delegate: Item {
                id: holder
                required property string turnJson
                width: transcript.width - 14
                height: reply.implicitHeight
                AskTurn {
                    id: reply
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: Math.min(holder.width - 16, 760)
                    turn: JSON.parse(holder.turnJson)
                    busy: root.busy
                    reasoningOpen: Boolean(root.disclosureState[turn.id])
                    onReasoningToggled: opened => {
                        const state = Object.assign({}, root.disclosureState)
                        state[turn.id] = opened
                        root.disclosureEdited(state)
                    }
                    onCitationRequested: (turnId, block, citation, source) => {
                        root.controller.openCitation(turnId, block, citation)
                        root.citationSource = source
                    }
                    onAccountRequested: (accountId, question) => {
                        root.accountEdited(accountId)
                        if (!root.draft)
                            root.draftEdited(question)
                        root.focusComposer()
                    }
                    onRetryRequested: turnId => root.controller.retry(turnId)
                    onMoreRequested: turnId => root.controller.loadMore(turnId)
                    onSettingsRequested: root.settingsRequested()
                }
            }
        }

        ShellButton {
            objectName: "askJumpToLatest"
            Layout.alignment: Qt.AlignHCenter
            visible: !transcript.follow && !transcript.atYEnd
            text: qsTr("Jump to Latest")
            onClicked: {
                transcript.follow = true
                transcript.positionViewAtEnd()
            }
        }

        ColumnLayout {
            Layout.alignment: Qt.AlignHCenter
            Layout.fillWidth: false
            Layout.preferredWidth: Math.min(root.width - 40, 760)
            Layout.maximumWidth: 760
            spacing: 6

            RowLayout {
                visible: Boolean(root.reference?.id)
                Layout.fillWidth: true
                Image {
                    Layout.preferredWidth: 40
                    Layout.preferredHeight: 40
                    source: root.reference?.image ?? ""
                    fillMode: Image.PreserveAspectFit
                    sourceSize: Qt.size(80,80)
                    cache: false
                    asynchronous: true
                }
                Label {
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    text: qsTr("Reference: %1").arg(root.reference?.title || qsTr("Selected item"))
                    textFormat: Text.PlainText
                }
                ShellButton {
                    compact: true
                    text: qsTr("Remove reference")
                    onClicked: root.referenceRemoved()
                }
            }
            Label {
                visible: !root.accountAvailable
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: palette.placeholderText
                text: qsTr("Choose an available account to send this question.")
            }
            Label {
                visible: !root.referenceCompatible
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: palette.placeholderText
                text: qsTr("Choose an account that holds the reference, or All accounts.")
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(132, Math.max(46, root.height * 0.25),
                                                     Math.max(46, composer.contentHeight + 20))
                    contentWidth: availableWidth
                    TextArea {
                        id: composer
                        objectName: "questionField"
                        text: root.draft
                        placeholderText: qsTr("Ask a question…")
                        Accessible.name: qsTr("Ask a question")
                        wrapMode: TextEdit.Wrap
                        textFormat: TextEdit.PlainText
                        selectByMouse: true
                        onTextChanged: if (text !== root.draft) root.draftEdited(text)
                        Keys.onPressed: event => {
                            if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                                    && !(event.modifiers & Qt.ShiftModifier) && !inputMethodComposing) {
                                event.accepted = true
                                root.send()
                            }
                        }
                    }
                }
                ShellButton {
                    objectName: "askSend"
                    Layout.alignment: Qt.AlignBottom
                    highlighted: true
                    text: root.busy ? qsTr("Stop") : qsTr("Send")
                    enabled: root.busy || (composer.text.trim() !== "" && root.accountAvailable && root.referenceCompatible)
                    onClicked: root.busy ? root.controller.stop() : root.send()
                }
            }
        }
    }

    AskCitation {
        anchors.fill: parent
        visible: Boolean(root.view.citation)
        citation: root.view.citation ?? ({})
        onBackRequested: root.controller.closeCitation()
    }

    Dialog {
        id: resetDialog
        anchors.centerIn: parent
        modal: true
        title: qsTr("Start a new chat?")
        standardButtons: Dialog.Cancel | Dialog.Ok
        Label { text: qsTr("Clear this conversation and its draft?") }
        onAccepted: {
            root.controller.newChat()
            root.draftEdited("")
            root.referenceRemoved()
            root.disclosureEdited({})
            root.focusComposer()
        }
    }
}
