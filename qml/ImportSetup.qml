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
    readonly property bool accountValid: validAccount(account)
    readonly property bool exportValid: setup.names.length > 0 && !setup.error && !setup.checking
    readonly property bool canStart: available && accountValid && exportValid && limit.valid
    readonly property bool startPending: (setup.pendingLimit ?? null) !== null
    signal exportRequested()
    signal startRequested(string account, string limit, bool reimport)
    signal limitEdited(var value)
    signal reimportEdited(bool value)

    function focusFirst(): void {
        accountField.forceActiveFocus()
    }

    function start(): void {
        if (canStart) {
            accountField.normalize()
            startRequested(account, limit.text, reimportPhotos.checked)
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
                                helpText: qsTr("Enter the Gmail name or full email address of the account that created the export. Choose a previous account from Recent accounts or press Tab or Right Arrow to accept a suggestion.")
                                onOpening: exportHelpButton.popup.close()
                            }
                            Item { Layout.fillWidth: true }
                        }

                        RowLayout {
                            Layout.fillWidth: true

                            GoogleAccountField {
                                id: accountField
                                objectName: "importAccountField"
                                Layout.fillWidth: true
                                history: root.setup.accountHistory ?? []
                                readOnly: root.startPending
                                Accessible.name: qsTr("Google account")
                                onAccepted: root.start()
                            }

                            ComboBox {
                                id: recentAccounts
                                objectName: "recentImportAccounts"
                                Layout.preferredWidth: 154
                                Layout.preferredHeight: accountField.implicitHeight
                                visible: count > 0
                                enabled: root.available && !root.startPending
                                model: accountField.history.map(address => GoogleAccounts.display(address))
                                displayText: qsTr("Recent accounts")
                                currentIndex: -1
                                popup.width: Math.min(320, accountCard.availableWidth)
                                popup.x: width - popup.width
                                popup.y: height + 4
                                Accessible.name: displayText
                                onActivated: index => {
                                    accountField.text = model[index]
                                    accountField.forceActiveFocus()
                                    accountField.cursorPosition = accountField.text.length
                                    currentIndex = -1
                                }

                                background: Rectangle {
                                    radius: 8
                                    color: recentAccounts.down || recentAccounts.hovered
                                        ? recentAccounts.palette.dark : recentAccounts.palette.button
                                    border.width: recentAccounts.activeFocus ? 2 : 1
                                    border.color: recentAccounts.activeFocus
                                        ? recentAccounts.palette.accent : recentAccounts.palette.mid
                                }
                            }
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
                                helpText: qsTr("Choose the extracted Google Takeout folder, or select every ZIP or TGZ part of one export. Keep the selected export available until the import finishes.")
                                onOpening: accountHelpButton.popup.close()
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
                    }
                }

                SetupCard {
                    id: optionsCard
                    objectName: "importOptionsCard"

                    ColumnLayout {
                        width: optionsCard.availableWidth
                        spacing: 12

                        Label {
                            text: qsTr("Import options")
                            font.weight: Font.DemiBold
                            Accessible.role: Accessible.Heading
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

                        Label {
                            Layout.fillWidth: true
                            text: qsTr("Applies to photos removed before this import is queued.")
                            color: palette.placeholderText
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                SetupCard {
                    id: budgetCard
                    objectName: "importCallBudgetCard"

                    ColumnLayout {
                        width: budgetCard.availableWidth
                        spacing: 12

                        Label {
                            text: qsTr("AI call budget")
                            font.weight: Font.DemiBold
                            Accessible.role: Accessible.Heading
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

                        Label {
                            Layout.fillWidth: true
                            text: qsTr("Remote AI calls count toward this limit. Local AI calls are unmetered.")
                            color: palette.placeholderText
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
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
