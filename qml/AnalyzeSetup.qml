pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ScrollView {
    id: root
    objectName: "analyzeSetup"

    required property var setup
    required property int defaultLimit
    property string selectedAccount: ""
    readonly property var pending: setup.pending ?? null
    readonly property string account: pending?.account ?? selectedAccount
    readonly property var estimate: setup.estimate ?? ({})
    readonly property var accounts: [{id: "", address: qsTr("All accounts")}].concat(estimate.accounts ?? [])
    readonly property bool all: pending?.all ?? allItems.checked
    readonly property real count: (account === (setup.account ?? "") ? (all ? estimate.all : estimate.waiting) : null) ?? -1
    signal estimateRequested(string account)
    property var followUpDraft: null
    signal startRequested(string account, bool all, string limit, string followUp)
    signal importRequested()

    contentWidth: availableWidth
    contentHeight: content.implicitHeight + 52
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    JobText { id: words }

    function selectWaiting(target: string): void {
        selectedAccount = target
        waitingItems.checked = true
    }

    function focusFirst(): void {
        if (root.pending)
            start.forceActiveFocus()
        else
            accountChoice.forceActiveFocus()
    }

    Component.onCompleted: {
        if (pending?.all === true)
            allItems.checked = true
    }

    ColumnLayout {
        id: content

        x: (root.availableWidth - width) / 2
        y: 26
        width: Math.max(0, Math.min(root.availableWidth - 52, 740))
        spacing: 14

        Label {
            text: qsTr("New analysis")
            font.pixelSize: 27
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        GridLayout {
            Layout.fillWidth: true
            columns: width >= 710 ? 2 : 1
            columnSpacing: 14
            rowSpacing: 14
            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                contentItem: ColumnLayout {
                    Label { text: qsTr("Scope"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                    RowLayout {
                        Layout.fillWidth: true

                        Label {
                            id: accountLabel
                            text: qsTr("Account")
                            font.weight: Font.DemiBold
                        }
                        ComboBox {
                            id: accountChoice
                            objectName: "analysisAccount"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            model: GoogleAccounts.displayRows(root.accounts)
                            textRole: "address"
                            valueRole: "id"
                            currentIndex: root.accounts.findIndex(row => row.id === root.account)
                            enabled: !root.pending
                            Accessible.name: accountLabel.text
                            onActivated: {
                                root.selectedAccount = String(currentValue)
                                root.estimateRequested(root.account)
                            }
                        }
                    }

                    Label {
                        text: qsTr("Items")
                        font.weight: Font.DemiBold
                    }

                    ButtonGroup { id: scope }

                    RadioButton {
                        id: waitingItems
                        objectName: "analysisWaitingItems"
                        text: qsTr("Waiting items")
                        checked: true
                        enabled: !root.pending
                        ButtonGroup.group: scope
                    }
                    RadioButton {
                        id: allItems
                        objectName: "analysisAllItems"
                        text: qsTr("All items")
                        enabled: !root.pending
                        ButtonGroup.group: scope
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Analyzes completed items again and may use more AI calls. Owner corrections are kept. Review fixes are kept while the item and description are unchanged.")
                        wrapMode: Text.WordWrap
                        color: palette.placeholderText
                    }

                }
            }
            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                contentItem: ColumnLayout {
                    Label { text: qsTr("AI calls"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                    CallLimitField {
                        id: limit
                        Layout.fillWidth: true
                        adaptive: true
                        defaultLimit: root.pending?.limit ?? root.defaultLimit
                        locked: Boolean(root.pending)
                        showEstimate: root.count >= 0 && typeof root.estimate.metered === "boolean"
                        estimate: root.count < 0 ? -1 : root.estimate.metered === true ? root.count : 0
                        onAccepted: start.clicked()
                    }

                    Label {
                        objectName: "analysisWebSearch"
                        Layout.fillWidth: true
                        visible: typeof root.setup.webSearch === "boolean"
                        text: words.webSearch(root.setup.webSearch === true)
                        wrapMode: Text.WordWrap
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: root.count > 0 && typeof root.estimate.metered !== "boolean"
                        text: qsTr("The call estimate is unavailable. Check Graph extraction in Settings.")
                        wrapMode: Text.WordWrap
                    }

                    FollowUpOption {
                        id: followUp
                        objectName: "reviewFollowUp"
                        Layout.fillWidth: true
                        text: qsTr("Review when done")
                        optionName: "reviewWhenDoneCheckbox"
                        explanation: qsTr("Adds a separate review job to the end of the queue for the items this analysis completes.")
                        defaultLimit: root.defaultLimit
                        estimate: root.setup.reviewMetered === false ? 0 : root.count
                        draft: root.followUpDraft
                        locked: Boolean(root.pending)
                        savedLimit: root.pending?.followUp ?? null
                        onEdited: draft => root.followUpDraft = draft
                    }

                }
            }
        }

        DetailCard {
            contentItem: ColumnLayout {
                Label { text: qsTr("Ready to start"); font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Label {
                    objectName: "analysisEstimate"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: root.setup.estimateFailed ? qsTr("The item estimate is unavailable.")
                        : root.count < 0 ? qsTr("Checking items…")
                        : root.count > 0 ? qsTr("Estimated items: %L1").arg(root.count)
                        : root.estimate.photos === 0 ? qsTr("There are no items in this account selection.")
                        : root.estimate.all === 0 ? qsTr("The items in this selection need descriptions before analysis.")
                        : qsTr("All described items in this selection have been analyzed. Choose All items to analyze them again.")
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: width >= 460 ? 3 : 1

                    ShellButton {
                        id: start
                        objectName: "startAnalysis"
                        actionId: "start_analysis"
                        text: root.pending ? qsTr("Retry start") : qsTr("Start analysis")
                        highlighted: true
                        enabled: Boolean(root.pending) || (root.count > 0 && limit.valid && followUp.valid && root.accounts.some(row => row.id === root.account))
                        onClicked: if (enabled) root.startRequested(root.account, root.all, limit.text, followUp.value)
                    }

                    ShellButton {
                        objectName: "retryAnalysisEstimate"
                        visible: root.setup.estimateFailed ?? false
                        text: qsTr("Retry estimate")
                        onClicked: root.estimateRequested(root.account)
                    }

                    ShellButton {
                        objectName: "goToImportButton"
                        visible: root.count === 0 && root.estimate.all === 0
                        text: qsTr("Go to Import")
                        onClicked: root.importRequested()
                    }
                }
            }
        }
    }
}
