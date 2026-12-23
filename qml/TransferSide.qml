pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// One account's copy in a possible or decided move or copy.
RowLayout {
    id: root

    required property var photo
    required property string role
    readonly property string summary: [role, account.text, time.text, size.text, moved.text, badge.text]
        .filter(Boolean).join(", ")

    spacing: 10
    Accessible.role: Accessible.StaticText
    Accessible.name: summary

    BrowseCapture {
        id: capture
        photo: root.photo
    }

    Rectangle {
        Layout.preferredWidth: 96
        Layout.preferredHeight: 96
        Layout.alignment: Qt.AlignTop
        radius: 6
        color: palette.dark
        Accessible.ignored: true

        Image {
            id: thumbnail
            anchors.fill: parent
            anchors.margins: 2
            source: root.photo.image ?? ""
            asynchronous: true
            cache: false
            sourceSize: Qt.size(192, 192)
            fillMode: Image.PreserveAspectFit
            Accessible.ignored: true
        }
        Label {
            anchors.centerIn: parent
            visible: thumbnail.status !== Image.Ready
            text: capture.kindText
            color: palette.placeholderText
            Accessible.ignored: true
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.alignment: Qt.AlignTop
        spacing: 2

        Label {
            text: root.role
            color: palette.placeholderText
            font.pointSize: 11
            Accessible.ignored: true
        }
        Label {
            id: account
            objectName: "transferAccount"
            Layout.fillWidth: true
            text: GoogleAccounts.display(root.photo.account)
            textFormat: Text.PlainText
            wrapMode: Text.WrapAnywhere
            font.weight: Font.DemiBold
            Accessible.ignored: true
        }
        Label {
            id: time
            Layout.fillWidth: true
            text: capture.detailText
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            font.pointSize: 11
            Accessible.ignored: true
        }
        Label {
            id: size
            Layout.fillWidth: true
            visible: text !== ""
            text: [root.photo.size ? qsTr("%L1 × %L2 pixels").arg(root.photo.size[0]).arg(root.photo.size[1]) : "",
                typeof root.photo.duration === "number" ? qsTr("%L1 s").arg(root.photo.duration / 1000) : ""]
                .filter(Boolean).join(" · ")
            wrapMode: Text.WordWrap
            font.pointSize: 11
            Accessible.ignored: true
        }
        Label {
            id: moved
            Layout.fillWidth: true
            visible: text !== ""
            text: root.photo.movedTo ? qsTr("Already moved to %1").arg(GoogleAccounts.display(root.photo.movedTo)) : ""
            textFormat: Text.PlainText
            wrapMode: Text.WrapAnywhere
            font.pointSize: 11
            Accessible.ignored: true
        }
        HistoricalBadge {
            id: badge
            Layout.maximumWidth: parent.width
            photo: ({historical: root.photo.historical})
            Accessible.ignored: true
        }
    }
}
