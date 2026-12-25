pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ScrollView {
    id: root
    objectName: "indexSetup"

    required property var setup
    property string account: setup?.account ?? ""
    readonly property bool current: setup?.eligible !== undefined && (setup?.account ?? "") === account
    readonly property var accounts: [{id: "", address: qsTr("All accounts")}].concat(setup?.accounts ?? [])
    signal estimateRequested(string account)
    signal startRequested(string account)

    contentWidth: availableWidth
    contentHeight: content.implicitHeight + 52
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    function focusFirst(): void { accountChoice.forceActiveFocus() }

    ColumnLayout {
        id: content
        width: Math.max(0, Math.min(root.availableWidth - 52, 740))
        x: (root.availableWidth - width) / 2
        y: 26
        spacing: 14

        Label {
            text: qsTr("New index")
            font.pixelSize: 27
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        RowLayout {
            Layout.fillWidth: true
            Label { text: qsTr("Account") }
            ComboBox {
                id: accountChoice
                objectName: "indexAccount"
                Layout.fillWidth: true
                model: GoogleAccounts.displayRows(root.accounts)
                textRole: "address"
                valueRole: "id"
                currentIndex: root.accounts.findIndex(row => row.id === root.account)
                enabled: !root.setup.pending
                Accessible.name: qsTr("Account")
                onActivated: {
                    root.account = String(currentValue)
                    root.estimateRequested(root.account)
                }
            }
        }

        Label {
            objectName: "indexCoverage"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: root.setup?.failed ? qsTr("Photo coverage could not be read.")
                : !root.current ? qsTr("Checking photos…")
                : qsTr("%L1 of %L2 photos indexed · %L3 waiting for indexing")
                    .arg(root.setup.indexed).arg(root.setup.total).arg(root.setup.eligible)
        }

        Label {
            visible: root.current && root.setup.unavailable > 0
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("%L1 photos need thumbnails. Import or update the photos to repair their thumbnails.")
                .arg(root.setup?.unavailable ?? 0)
        }

        Label {
            visible: root.current && !root.setup.modelConfigured
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: qsTr("Set up the verified local DINOv2 model to begin indexing.")
        }

        RowLayout {
            ShellButton {
                objectName: "startIndexingButton"
                actionId: "start_indexing"
                text: root.setup.pending ? qsTr("Retry start") : qsTr("Start indexing")
                highlighted: true
                enabled: Boolean(root.setup.pending) || (root.current && root.setup.modelConfigured && root.setup.eligible > 0 && root.accounts.some(row => row.id === root.account))
                onClicked: root.startRequested(root.setup.pending?.account ?? root.account)
            }
            ShellButton {
                visible: root.setup?.failed ?? false
                text: qsTr("Retry")
                onClicked: root.estimateRequested(root.account)
            }
        }
    }
}
