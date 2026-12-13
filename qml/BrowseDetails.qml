pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Item {
    id: root

    required property var controller
    required property bool upgradeRequired
    readonly property var view: JSON.parse(controller.view)
    readonly property var detail: view.details
    readonly property var photo: detail?.row
    readonly property string captureText: capture.detailText

    BrowseCapture {
        id: capture
        photo: root.photo
    }

    function detailRows(details: var, captureText: string): list<var> {
        if (!details?.row)
            return []
        const item = details.row
        const data = [
            {name: item.accounts.length > 1 ? qsTr("Source accounts") : qsTr("Source account"),
                value: item.accounts.join(", ")},
            {name: qsTr("Capture date and time"), value: captureText}
        ]
        if (details.origin)
            data.push({name: qsTr("Capture source"),
                value: details.origin === "sidecar" ? qsTr("Google Takeout sidecar")
                    : qsTr("Embedded metadata")})
        if (details.caption)
            data.push({name: qsTr("Caption"), value: details.caption})
        // The accounts recorded different dates or captions.
        for (const seen of details.accountValues ?? [])
            data.push({name: qsTr("Recorded in %1").arg(seen.account),
                value: [capture.describe(seen), seen.caption].filter(Boolean).join(" · ")})
        if (details.location) {
            const coordinates = qsTr("%1°, %2°").arg(details.location.lat).arg(details.location.lon)
            const altitude = details.location.alt === null ? "" : qsTr(" · %1 m").arg(details.location.alt)
            data.push({name: qsTr("Location"), value: coordinates + altitude})
        }
        if (details.size)
            data.push({name: qsTr("Dimensions"), value: qsTr("%L1 × %L2 pixels").arg(details.size[0]).arg(details.size[1])})
        if (details.format)
            data.push({name: qsTr("Format"), value: details.format})
        if (details.duration !== null)
            data.push({name: qsTr("Duration"), value: qsTr("%L1 s").arg(details.duration / 1000)})
        if (details.poster !== null)
            data.push({name: qsTr("Poster at"), value: qsTr("%L1 s").arg(details.poster / 1000)})
        return data
    }

    ScrollView {
        id: scroll
        anchors.fill: parent
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

        ColumnLayout {
            width: Math.min(1040, scroll.availableWidth - 56)
            x: (scroll.availableWidth - width) / 2
            y: 22
            spacing: 14

            Label {
                text: qsTr("Item details")
                font.pixelSize: 24
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            Label {
                visible: !root.photo
                Layout.fillWidth: true
                color: palette.placeholderText
                wrapMode: Text.WordWrap
                text: {
                    if (root.upgradeRequired)
                        return qsTr("Upgrade the local library in Import to browse your photos and videos.")
                    if (root.view.notice === "outside")
                        return qsTr("The item is outside the selected account.")
                    if (root.view.notice === "missing")
                        return qsTr("The item is no longer in this library.")
                    if (root.view.status === "error")
                        return qsTr("Refresh the timeline to reload item details.")
                    if (root.view.status === "loading")
                        return qsTr("Loading the library timeline…")
                    if (root.view.current)
                        return qsTr("Loading item details…")
                    return qsTr("Select a photo or video in the timeline.")
                }
            }

            Rectangle {
                visible: Boolean(root.photo)
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(220, Math.min(520, scroll.height * 0.58))
                color: palette.base
                border.color: palette.mid
                radius: 8
                clip: true

                Image {
                    id: preview
                    anchors.fill: parent
                    anchors.margins: 10
                    source: root.photo?.image ?? ""
                    cache: false
                    asynchronous: true
                    sourceSize: Qt.size(512, 512)
                    fillMode: Image.PreserveAspectFit
                    Accessible.name: capture.kindText
                }

                Label {
                    objectName: "browsePreviewPlaceholder"
                    anchors.centerIn: parent
                    visible: preview.status !== Image.Ready
                    color: palette.placeholderText
                    text: preview.status === Image.Loading ? qsTr("Loading preview…") : qsTr("Preview unavailable")
                }

                Label {
                    anchors.bottom: parent.bottom
                    anchors.right: parent.right
                    anchors.margins: 10
                    visible: root.photo?.kind === "video"
                    padding: 6
                    text: qsTr("Video poster")
                    background: Rectangle {
                        radius: 4
                        color: palette.alternateBase
                    }
                }
            }

            ColumnLayout {
                visible: Boolean(root.photo)
                Layout.fillWidth: true
                spacing: 8

                Repeater {
                    model: root.detailRows(root.detail, root.captureText)

                    delegate: RowLayout {
                        id: metadata
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 18

                        Label {
                            Layout.preferredWidth: 160
                            Layout.alignment: Qt.AlignTop
                            text: metadata.modelData.name
                            wrapMode: Text.WordWrap
                            color: palette.placeholderText
                        }

                        Label {
                            Layout.fillWidth: true
                            text: metadata.modelData.value
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                    }
                }
            }

            Item {
                implicitHeight: 16
            }
        }
    }
}
