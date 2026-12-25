pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

FocusScope {
    id: root

    required property var removal
    signal backRequested()
    signal moreRequested()
    signal allowRequested(string id)

    function focusBack(): void { back.forceActiveFocus() }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 28
        spacing: 14

        ShellButton {
            id: back
            objectName: "backFromRemovedItems"
            text: qsTr("Back to item details")
            onClicked: root.backRequested()
        }

        Label {
            text: qsTr("Removed items")
            font.pixelSize: 24
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        Label {
            objectName: "removedItemsExplanation"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: qsTr("Allow reimport makes this group eligible for a future import or update. The library can recognize only sources it has already linked to the item, so an observation without a known source key can return.")
        }

        Label {
            Layout.fillWidth: true
            visible: (root.removal?.rows?.length ?? 0) === 0 || Boolean(root.removal?.notice)
            wrapMode: Text.WordWrap
            text: {
                if (root.removal?.notice === "missing")
                    return qsTr("This entry is no longer in Removed items.")
                if (root.removal?.notice)
                    return qsTr("Removed items could not be refreshed. Try opening this view again.")
                return root.removal?.busy ? qsTr("Loading removed items…") : qsTr("No removed items.")
            }
        }

        ListView {
            id: entries
            objectName: "removedItemsList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 1
            activeFocusOnTab: count > 0 || activeFocus
            keyNavigationEnabled: true
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Removed items")
            model: root.removal?.rows ?? []
            ScrollBar.vertical: ScrollBar {}

            delegate: ActionRow {
                id: row
                required property var modelData
                width: entries.width - 14
                padding: 9
                Accessible.name: [when.text].concat(modelData.accounts.map(account => GoogleAccounts.display(account.address))).join(", ")

                contentItem: RowLayout {
                    spacing: 20

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 5

                        Label {
                            id: when
                            font.weight: Font.DemiBold
                            text: new Date(row.modelData.time).toLocaleString(Qt.locale(), Locale.ShortFormat)
                        }

                        Repeater {
                            model: row.modelData.accounts

                            delegate: Label {
                                required property var modelData
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                text: {
                                    const kinds = []
                                    if (modelData.takeout)
                                        kinds.push(qsTr("Takeout"))
                                    if (modelData.viewer)
                                        kinds.push(qsTr("Google Photos"))
                                    return [GoogleAccounts.display(modelData.address), kinds.join(", ")].filter(Boolean).join(" · ")
                                }
                            }
                        }
                    }

                    ShellButton {
                        objectName: "allowReimportButton"
                        actionId: "allow_reimport"
                        actionRow: row
                        text: qsTr("Allow reimport")
                        enabled: !root.removal?.busy
                        onClicked: root.allowRequested(row.modelData.id)
                    }
                }
            }
        }

        ShellButton {
            objectName: "moreRemovedItemsAction"
            visible: root.removal?.more ?? false
            enabled: !root.removal?.busy
            text: qsTr("Show more")
            onClicked: root.moreRequested()
        }
    }
}
