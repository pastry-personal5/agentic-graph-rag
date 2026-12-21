pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// Items of a finished import that other accounts also hold.
ColumnLayout {
    id: root

    required property var page
    property string mode: "import"
    property bool showHeading: true
    readonly property string heading: mode === "likely" ? qsTr("Likely copies")
        : mode === "confirmed" ? qsTr("Confirmed copies") : qsTr("Duplicates")
    readonly property string summary: mode === "likely"
        ? (page.total ? qsTr("%L1 possible matches in other accounts.").arg(page.total) : qsTr("No likely copies found."))
        : mode === "confirmed" && page.total > 0 ? qsTr("%L1 visited items are also in another account.").arg(page.total)
        : page.total === 1
        ? qsTr("1 item in this export is also in another account.")
        : page.total > 1 ? qsTr("%L1 items in this export are also in another account.").arg(page.total)
        : page.otherAccounts > 0 ? qsTr("No copies found in other accounts.")
        : qsTr("There is no other imported account to compare.")
    signal moreRequested()

    spacing: 6

    Label {
        visible: root.showHeading
        text: root.heading
        font.pointSize: 11
        font.weight: Font.DemiBold
        Accessible.role: Accessible.Heading
    }
    Label {
        objectName: "duplicatesSummary"
        font.pointSize: 11
        Layout.fillWidth: true
        text: root.summary
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
    }

    Repeater {
        model: root.page.rows

        delegate: RowLayout {
            id: row

            required property var modelData
            readonly property string title: capture.title
            readonly property string accounts: modelData.accounts.map(GoogleAccounts.display).join(", ")

            objectName: "duplicate-" + modelData.id
            Layout.fillWidth: true
            Layout.topMargin: 6
            spacing: 10
            Accessible.role: Accessible.ListItem
            Accessible.name: [title, accounts, differs.visible ? differs.text : ""].filter(Boolean).join(", ")

            BrowseCapture {
                id: capture
                photo: row.modelData
            }

            Rectangle {
                Layout.preferredWidth: 44
                Layout.preferredHeight: 44
                Layout.alignment: Qt.AlignTop
                radius: 4
                color: palette.dark
                Accessible.ignored: true

                Image {
                    id: thumbnail
                    anchors.fill: parent
                    source: row.modelData.image
                    asynchronous: true
                    cache: false
                    sourceSize: Qt.size(88, 88)
                    fillMode: Image.PreserveAspectFit
                    Accessible.ignored: true
                }
                Label {
                    anchors.centerIn: parent
                    visible: thumbnail.status !== Image.Ready
                    text: capture.kindText
                    font.pixelSize: 10
                    color: palette.placeholderText
                    Accessible.ignored: true
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                Label {
                    objectName: "duplicateTitle"
                    Layout.fillWidth: true
                    text: row.title
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    font.pointSize: 11
                    Accessible.ignored: true
                }
                Label {
                    objectName: "duplicateAccounts"
                    Layout.fillWidth: true
                    text: row.accounts
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: palette.placeholderText
                    font.pointSize: 11
                    Accessible.ignored: true
                }
                Label {
                    id: differs
                    objectName: "duplicateDiffers"
                    Layout.fillWidth: true
                    visible: row.modelData.differs
                    text: qsTr("The accounts recorded different dates or captions.")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                    font.pointSize: 11
                    Accessible.ignored: true
                }
            }
        }
    }

    ShellButton {
        objectName: "moreDuplicatesButton"
        font.pointSize: 11
        visible: root.page.more ?? false
        text: qsTr("Show more")
        Accessible.name: qsTr("%1, %2").arg(text).arg(root.heading)
        onClicked: root.moreRequested()
    }
    Label {
        Layout.fillWidth: true
        visible: root.page.total > 0 && root.mode !== "confirmed"
        text: root.mode === "likely" ? qsTr("The date, filename and dimensions match. The original files may differ.")
            : qsTr("This list reflects imported exports. It cannot see photos you delete later in Google Photos.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: palette.placeholderText
        font.pointSize: 11
    }
}
