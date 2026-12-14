pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property var viewer
    required property var accounts
    required property bool qualified
    property string previewSource: ""
    signal openBrowserRequested()
    signal confirmRequested(string account, string document)

    readonly property var importedAccounts: root.accounts.filter(account => account.imported)
    readonly property bool unclearItem: viewer.state === "account_unclear" && Boolean(viewer.item)
    readonly property bool eligible: viewer.state === "verified" && viewer.imported
        || unclearItem && Boolean(viewer.confirmedAccount)
    readonly property string address: viewer.address ?? viewer.confirmedAddress ?? ""

    function prerequisite(): string {
        if (importedAccounts.length === 0)
            return qsTr("Finish importing a Google Takeout export first.")
        if (viewer.state === "account_not_in_library" || viewer.state === "verified" && !viewer.imported)
            return qsTr("The open Google Photos account needs a completed import.")
        if (unclearItem && !viewer.confirmedAccount)
            return qsTr("Confirm the account that holds the open item.")
        if (!eligible || viewer.kind !== "photo")
            return qsTr("Open a photo in the main Google Photos timeline.")
        return ""
    }

    padding: 26

    ColumnLayout {
        anchors.top: parent.top
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, 940)
        spacing: 14

        Label {
            text: qsTr("Update library")
            font.pixelSize: 27
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        Label {
            visible: root.address !== ""
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: root.address
        }

        Label {
            visible: root.eligible
            text: root.viewer.kind === "video" ? qsTr("Video open")
                : root.viewer.kind === "photo" ? qsTr("Photo open") : qsTr("Item open")
        }

        Image {
            id: preview
            visible: root.eligible && status === Image.Ready
            Layout.preferredWidth: 180
            Layout.preferredHeight: 120
            sourceSize: Qt.size(360, 240)
            source: root.eligible ? root.previewSource : ""
            asynchronous: true
            fillMode: Image.PreserveAspectFit
            Accessible.ignored: true
        }

        Label {
            objectName: "updatePrerequisite"
            visible: text !== ""
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: root.prerequisite()
        }

        RowLayout {
            visible: root.unclearItem && root.importedAccounts.length > 0
            Layout.fillWidth: true

            ComboBox {
                id: picker
                Layout.preferredWidth: 280
                model: root.importedAccounts
                textRole: "address"
                valueRole: "id"
                Accessible.name: qsTr("Confirm Google Photos account")
            }

            ShellButton {
                objectName: "confirmUpdateAccountButton"
                text: qsTr("Confirm account")
                enabled: Boolean(picker.currentValue)
                onClicked: root.confirmRequested(picker.currentValue, String(root.viewer.document))
            }
        }

        Label {
            visible: !root.qualified
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: qsTr("Automatic updates from Google Photos are not available yet.")
        }

        ShellButton {
            text: qsTr("Open Google Photos")
            onClicked: root.openBrowserRequested()
        }
    }
}
