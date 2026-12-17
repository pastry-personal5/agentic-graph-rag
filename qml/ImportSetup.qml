pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ScrollView {
    id: root

    required property var setup
    required property var validAccount
    /// Another job is running or waiting.
    required property bool queueBusy
    property bool available: true
    property alias account: accountField.text
    readonly property bool accountValid: validAccount(account)
    readonly property bool exportValid: setup.names.length > 0 && !setup.error && !setup.checking
    readonly property bool canStart: available && accountValid && exportValid && limit.valid
    signal exportRequested()
    signal startRequested(string account, string limit)

    function focusFirst(): void {
        accountField.forceActiveFocus()
    }

    function start(): void {
        if (canStart)
            startRequested(account, limit.text)
    }

    objectName: "importSetup"
    contentWidth: availableWidth

    JobText { id: words }

    Item {
        width: parent.width
        implicitHeight: content.implicitHeight + 54

        ColumnLayout {
            id: content
            x: 45
            y: 27
            width: Math.min(640, parent.width - 90)
            spacing: 20

            Label {
                text: qsTr("New import")
                font.pixelSize: 30
                font.bold: true
                Accessible.role: Accessible.Heading
            }

            Pane {
                id: card
                Layout.fillWidth: true
                padding: 24
                background: Rectangle {
                    radius: 10
                    color: card.palette.alternateBase
                    border.color: card.palette.mid
                }

                ColumnLayout {
                    width: card.availableWidth
                    spacing: 10

                    Label {
                        text: qsTr("Google account")
                        font.weight: Font.DemiBold
                    }
                    ShellField {
                        id: accountField
                        objectName: "importAccountField"
                        Layout.fillWidth: true
                        maximumLength: 320
                        inputMethodHints: Qt.ImhEmailCharactersOnly | Qt.ImhNoAutoUppercase
                        placeholderText: qsTr("name@example.com")
                        Accessible.name: qsTr("Google account")
                        onAccepted: root.start()
                    }
                    Label {
                        objectName: "accountHint"
                        Layout.fillWidth: true
                        text: root.account !== "" && !root.accountValid
                            ? qsTr("Enter a full email address.")
                            : qsTr("Enter the email address of the account that created the export.")
                        color: root.account !== "" && !root.accountValid ? "#f0cb93" : card.palette.placeholderText
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                    }

                    Label {
                        Layout.topMargin: 14
                        text: qsTr("Takeout export")
                        font.weight: Font.DemiBold
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Choose the extracted folder, or every ZIP or TGZ part of one export.")
                        color: card.palette.placeholderText
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                    }
                    ShellButton {
                        objectName: "chooseTakeoutExportButton"
                        text: qsTr("Choose Export…")
                        enabled: root.available
                        onClicked: root.exportRequested()
                    }
                    Label {
                        objectName: "exportSummary"
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: root.setup.checking ? qsTr("Checking the selection…")
                            : root.setup.error ? words.exportProblem(root.setup.error)
                            : root.setup.names.length > 1 ? qsTr("%L1 parts selected").arg(root.setup.names.length)
                            : root.setup.names[0] ?? ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: root.setup.error ? "#f0cb93" : card.palette.text
                    }
                    Label {
                        objectName: "exportParts"
                        Layout.fillWidth: true
                        visible: root.setup.names.length > 1
                        text: root.setup.names.join("\n")
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: card.palette.placeholderText
                        font.pixelSize: 12
                    }
                }
            }

            CallLimitField {
                id: limit
                Layout.fillWidth: true
                defaultLimit: root.setup.callLimit ?? 10000
                estimate: root.setup.estimate ?? -1
                locked: root.setup.pendingLimit != null
                onAccepted: root.start()

                // An unconfirmed start keeps its limit, so show that one.
                Binding on text {
                    when: limit.locked
                    value: String(root.setup.pendingLimit)
                }
            }

            RowLayout {
                spacing: 14

                ShellButton {
                    objectName: "startImportButton"
                    text: qsTr("Start import")
                    highlighted: true
                    enabled: root.canStart
                    onClicked: root.start()
                }
                Label {
                    objectName: "startHint"
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: !limit.valid ? ""
                        : !root.accountValid && !root.exportValid ? qsTr("Enter the account and choose an export to start.")
                        : !root.accountValid ? qsTr("Enter the account to start.")
                        : !root.exportValid ? qsTr("Choose an export to start.")
                        : root.queueBusy ? qsTr("This import will join the queue and start after the jobs ahead of it.") : ""
                    color: root.palette.placeholderText
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
