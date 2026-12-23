import QtQuick
import QtQuick.Controls.Fusion
import "google-accounts.js" as GoogleAccounts

/// Marks an item that a confirmed move left behind, in every account or in some.
Label {
    id: root

    required property var photo
    readonly property var formerAccounts: photo?.historicalAccounts ?? []

    objectName: "historicalRecordBadge"
    visible: text !== ""
    text: photo?.historical ? qsTr("Historical record")
        : formerAccounts.length > 0 ? qsTr("Historical record in %1").arg(formerAccounts.map(GoogleAccounts.display).join(", ")) : ""
    textFormat: Text.PlainText
    elide: Text.ElideRight
    font.pixelSize: 11
    leftPadding: 7
    rightPadding: 7
    topPadding: 3
    bottomPadding: 3

    background: Rectangle {
        radius: 5
        color: root.palette.button
        border.color: root.palette.mid
    }
}
