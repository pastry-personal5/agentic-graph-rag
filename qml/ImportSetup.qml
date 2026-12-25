pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ScrollView {
    id: root

    required property var setup
    required property var validAccount
    /// Another job is running or waiting.
    required property bool queueBusy
    property bool available: true
    property alias account: accountField.text
    property var limitDraft: null
    property bool reimportDraft: true
    property var followUpDraft: null
    readonly property bool accountValid: validAccount(account)
    readonly property bool exportValid: setup.names.length > 0 && !setup.error && !setup.checking
    readonly property bool canStart: available && accountValid && exportValid && limit.valid && followUp.valid
    readonly property bool startPending: (setup.pendingLimit ?? null) !== null
    signal exportRequested()
    signal recentFolderChosen(string path)
    signal recentAccountRemoved(string address)
    signal recentFolderRemoved(string path)
    signal recentFoldersRefreshRequested()

    function closeOtherHelp(button): void {
        for (const candidate of [accountHelpButton, exportHelpButton, optionsHelpButton, budgetHelpButton]) {
            if (candidate !== button)
                candidate.popup.close()
        }
    }
    signal startRequested(string account, string limit, bool reimport, string followUp)
    signal limitEdited(var value)
    signal reimportEdited(bool value)
    signal followUpEdited(var draft)

    function focusFirst(): void {
        accountField.forceActiveFocus()
    }

    function start(): void {
        if (canStart) {
            accountField.normalize()
            startRequested(account, limit.text, reimportPhotos.checked, followUp.value)
        }
    }

    objectName: "importSetup"
    contentWidth: availableWidth

    JobText { id: words }

    component SetupCard: Pane {
        id: frame
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredWidth: 480
        padding: 20

        background: Rectangle {
            radius: 10
            color: frame.palette.alternateBase
            border.color: frame.palette.mid
        }
    }

    Item {
        width: parent.width
        implicitHeight: content.implicitHeight + 54

        ColumnLayout {
            id: content
            width: Math.min(1024, parent.width - 72)
            x: Math.round((parent.width - width) / 2)
            y: 27
            spacing: 18

            Label {
                text: qsTr("Import Photos")
                font.pixelSize: 30
                font.bold: true
                Accessible.role: Accessible.Heading
            }

            GridLayout {
                Layout.fillWidth: true
                columns: width >= 880 ? 2 : 1
                columnSpacing: 16
                rowSpacing: 16

                SetupCard {
                    id: accountCard
                    objectName: "importAccountCard"

                    ColumnLayout {
                        width: accountCard.availableWidth
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 5

                            Label {
                                text: qsTr("Google account")
                                font.weight: Font.DemiBold
                                Accessible.role: Accessible.Heading
                            }
                            InfoHelpButton {
                                id: accountHelpButton
                                objectName: "googleAccountHelp"
                                text: qsTr("About Google accounts")
                                helpText: qsTr("Enter the Gmail name or full email address of the account that created the export. Choose a previous account with Recent Accounts… or press Tab or Right Arrow to accept a suggestion.")
                                onOpening: root.closeOtherHelp(accountHelpButton)
                            }
                            Item { Layout.fillWidth: true }
                        }

                        GoogleAccountField {
                            id: accountField
                            objectName: "importAccountField"
                            Layout.fillWidth: true
                            history: root.setup.accountHistory ?? []
                            readOnly: root.startPending
                            Accessible.name: qsTr("Google account")
                            onAccepted: root.start()
                        }

                        Label {
                            objectName: "accountHint"
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.account !== "" && !root.accountValid
                                ? qsTr("Enter a Gmail name or a valid email address.")
                                : accountField.completion !== "" ? qsTr("Press Tab or Right Arrow to complete the account.") : ""
                            color: root.account !== "" && !root.accountValid ? "#f0cb93" : palette.placeholderText
                            wrapMode: Text.WordWrap
                            font.pixelSize: 12
                        }

                        RecentImportList {
                            objectName: "recentImportAccounts"
                            title: qsTr("Recent Accounts")
                            emptyText: qsTr("No recent accounts")
                            clearPrompt: qsTr("Clear all recent accounts? Your import history and current account will be kept.")
                            entries: accountField.history.map(address => ({key: address, label: GoogleAccounts.display(address)}))
                            available: root.available && !root.startPending
                            busy: root.setup.accountHistoryPending ?? false
                            errorText: root.setup.accountHistoryError ? qsTr("Could not update recent accounts. Try again.") : ""
                            onChosen: address => {
                                accountField.text = GoogleAccounts.display(address)
                                accountField.forceActiveFocus()
                                accountField.cursorPosition = accountField.text.length
                            }
                            onRemoveRequested: address => root.recentAccountRemoved(address)
                        }
                    }
                }

                SetupCard {
                    id: exportCard
                    objectName: "importExportCard"

                    ColumnLayout {
                        width: exportCard.availableWidth
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 5

                            Label {
                                text: qsTr("Takeout export")
                                font.weight: Font.DemiBold
                                Accessible.role: Accessible.Heading
                            }
                            InfoHelpButton {
                                id: exportHelpButton
                                objectName: "takeoutExportHelp"
                                text: qsTr("About Takeout exports")
                                helpText: qsTr("Choose the extracted Google Takeout folder, select every ZIP or TGZ part of one export, or choose a previous folder with Recent Folders…. Keep the selected export available until the import finishes.")
                                onOpening: root.closeOtherHelp(exportHelpButton)
                            }
                            Item { Layout.fillWidth: true }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            ShellField {
                                objectName: "exportSummary"
                                Layout.fillWidth: true
                                readOnly: true
                                activeFocusOnTab: false
                                placeholderText: root.setup.checking ? qsTr("Checking the selection…") : qsTr("No export selected")
                                text: root.setup.checking || root.setup.error ? ""
                                    : root.setup.names.length > 1 ? qsTr("%L1 parts selected").arg(root.setup.names.length)
                                    : root.setup.names[0] ?? ""
                                Accessible.name: qsTr("Selected Takeout export")
                            }
                            ShellButton {
                                objectName: "chooseTakeoutExportButton"
                                text: qsTr("Choose Export…")
                                icon.source: "icons/folder.png"
                                enabled: root.available && !root.startPending
                                onClicked: root.exportRequested()
                            }
                        }

                        Label {
                            objectName: "exportError"
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.setup.error ? words.exportProblem(root.setup.error) : ""
                            color: "#f0cb93"
                            wrapMode: Text.WordWrap
                        }
                        Label {
                            objectName: "exportParts"
                            Layout.fillWidth: true
                            visible: root.setup.names.length > 1 && !root.setup.error
                            text: root.setup.names.join("\n")
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            color: palette.placeholderText
                            font.pixelSize: 12
                        }

                        RecentImportList {
                            objectName: "recentImportFolders"
                            title: qsTr("Recent Folders")
                            emptyText: qsTr("No recent folders")
                            clearPrompt: qsTr("Clear all recent folders? Your current selection and files will be kept.")
                            entries: (root.setup.folderHistory ?? []).map(path => ({
                                key: path, label: path.split("/").filter(part => part !== "").pop() ?? path,
                                detail: path
                            }))
                            available: root.available && !root.startPending
                            busy: root.setup.folderHistoryPending ?? false
                            errorText: root.setup.folderHistoryError ? qsTr("Could not update recent folders. Try again.") : ""
                            onChosen: path => root.recentFolderChosen(path)
                            onRemoveRequested: path => root.recentFolderRemoved(path)
                            refreshText: qsTr("Refresh recent folders")
                            onRefreshRequested: root.recentFoldersRefreshRequested()
                        }
                    }
                }

                SetupCard {
                    id: optionsCard
                    objectName: "importOptionsCard"

                    ColumnLayout {
                        width: optionsCard.availableWidth
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 5

                            Label {
                                text: qsTr("Import options")
                                font.weight: Font.DemiBold
                                Accessible.role: Accessible.Heading
                            }
                            InfoHelpButton {
                                id: optionsHelpButton
                                objectName: "importOptionsHelp"
                                text: qsTr("About import options")
                                helpText: qsTr("Applies to photos removed before this import is queued.")
                                onOpening: root.closeOtherHelp(optionsHelpButton)
                            }
                            Item { Layout.fillWidth: true }
                        }

                        ShellCheckBox {
                            id: reimportPhotos
                            objectName: "reimportRemovedPhotos"
                            Layout.fillWidth: true
                            text: qsTr("Reimport previously removed photos")
                            checked: root.setup.pendingReimport ?? root.reimportDraft
                            enabled: root.available && !root.startPending
                            onToggled: root.reimportEdited(checked)
                        }
                    }
                }

                SetupCard {
                    id: budgetCard
                    objectName: "importCallBudgetCard"

                    ColumnLayout {
                        width: budgetCard.availableWidth
                        spacing: 12

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 5

                            Label {
                                text: qsTr("AI call budget")
                                font.weight: Font.DemiBold
                                Accessible.role: Accessible.Heading
                            }
                            InfoHelpButton {
                                id: budgetHelpButton
                                objectName: "importBudgetHelp"
                                text: qsTr("About AI call budget")
                                helpText: qsTr("Remote AI calls count toward this limit. Local AI calls are unmetered.")
                                onOpening: root.closeOtherHelp(budgetHelpButton)
                            }
                            Item { Layout.fillWidth: true }
                        }

                        CallLimitField {
                            id: limit
                            Layout.fillWidth: true
                            defaultLimit: root.setup.callLimit ?? 10000
                            draft: root.limitDraft
                            estimate: root.setup.estimate ?? -1
                            prominentEstimate: true
                            locked: root.startPending
                            onAccepted: root.start()
                            onEdited: value => root.limitEdited(value)

                            Binding on text {
                                when: limit.locked
                                value: String(root.setup.pendingLimit)
                            }
                        }

                        FollowUpOption {
                            id: followUp
                            objectName: "analysisFollowUp"
                            Layout.fillWidth: true
                            text: qsTr("Analyze new items when done")
                            optionName: "analyzeWhenDoneCheckbox"
                            explanation: qsTr("Adds a separate analysis job to the end of the queue for the items this import describes.")
                            defaultLimit: root.setup.callLimit ?? 10000
                            estimate: root.setup.followUp?.estimate ?? -1
                            webSearch: root.setup.followUp?.webSearch
                            available: root.available
                            draft: root.followUpDraft
                            locked: root.startPending
                            savedLimit: root.setup.pendingFollowUp ?? null
                            onEdited: draft => root.followUpEdited(draft)
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 14

                Label {
                    objectName: "startHint"
                    Layout.fillWidth: true
                    text: root.startPending ? qsTr("Select Start Import again to retry the same request.")
                        : root.canStart && root.queueBusy ? qsTr("This import will join the queue and start after the jobs ahead of it.") : ""
                    color: root.palette.placeholderText
                    wrapMode: Text.WordWrap
                    visible: text !== ""
                }

                Item { Layout.fillWidth: true; visible: !root.startPending && (!root.queueBusy || !root.canStart) }

                ShellButton {
                    objectName: "startImportButton"
                    actionId: "start_import"
                    Layout.alignment: Qt.AlignRight
                    Layout.preferredWidth: 176
                    implicitHeight: 44
                    palette.accent: "#8ab9ff"
                    text: qsTr("Start Import")
                    highlighted: true
                    enabled: root.canStart
                    onClicked: root.start()
                }
            }
        }
    }
}
