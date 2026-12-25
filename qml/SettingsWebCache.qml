pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Where saved web searches are, how much they hold, and a way to clear them.
Pane {
    id: root

    required property var controller
    required property color mutedText
    required property color separatorColor

    property var cache: null
    readonly property string phase: cache?.state ?? ""
    readonly property bool busy: phase === "reading" || phase === "clearing"
    /// The last cache that was read, or null.
    readonly property var saved: cache?.saved ?? null
    readonly property int searches: saved?.searches ?? 0
    readonly property int held: saved?.held ?? 0
    readonly property int cleared: cache?.cleared ?? 0
    readonly property bool shown: visible && (Window.window?.visible ?? false)

    function refresh(): void {
        cache = JSON.parse(controller?.webCache?.() ?? "null")
    }

    onShownChanged: {
        if (shown) {
            controller?.readWebCache?.()
            refresh()
        }
    }

    Layout.fillWidth: true
    padding: 16
    background: Rectangle {
        radius: 10
        color: root.palette.base
        border.width: 1
        border.color: root.separatorColor
    }

    Timer {
        id: poll
        interval: 500
        running: root.shown
        repeat: true
        onTriggered: root.refresh()
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 10

        Label {
            text: qsTr("Cache")
            font.bold: true
            font.pixelSize: 15
            Accessible.role: Accessible.Heading
        }

        Label {
            Layout.fillWidth: true
            text: qsTr("The app saves each search and reuses it, so it isn't sent again. Results are kept for 180 days, and searches that found nothing for 30 days.")
            color: root.mutedText
            wrapMode: Text.WordWrap
        }

        GridLayout {
            Layout.fillWidth: true
            visible: root.saved !== null
            columns: 2
            columnSpacing: 18
            rowSpacing: 8

            Label {
                text: qsTr("Size")
            }
            Label {
                objectName: "webCacheSize"
                Layout.fillWidth: true
                text: Qt.locale().formattedDataSize(root.saved?.bytes ?? 0, 1, Locale.DataSizeSIFormat)
            }
            Label {
                text: qsTr("Saved searches")
            }
            Label {
                objectName: "webCacheSearches"
                Layout.fillWidth: true
                text: qsTr("%L1").arg(root.searches)
            }
            Label {
                Layout.alignment: Qt.AlignTop
                text: qsTr("Location")
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4

                // A path has no spaces to wrap at, and can be selected and copied.
                TextEdit {
                    objectName: "webCacheLocation"
                    Layout.fillWidth: true
                    readOnly: true
                    selectByMouse: true
                    text: root.saved?.location ?? ""
                    textFormat: TextEdit.PlainText
                    wrapMode: TextEdit.WrapAnywhere
                    color: root.palette.text
                    selectionColor: root.palette.highlight
                    selectedTextColor: root.palette.highlightedText
                    font: root.font
                    Accessible.name: qsTr("Cache location")
                }
                Label {
                    Layout.fillWidth: true
                    text: qsTr("This folder is the whole library database. Don't delete it to clear the cache.")
                    color: root.mutedText
                    wrapMode: Text.WordWrap
                }
            }
        }

        Label {
            objectName: "webCacheHeld"
            Layout.fillWidth: true
            visible: root.held > 0
            text: qsTr("Searches that an unfinished Analyze job still needs: %L1. Clearing the cache keeps them.").arg(root.held)
            color: root.mutedText
            wrapMode: Text.WordWrap
        }

        Label {
            objectName: "webCacheError"
            Layout.fillWidth: true
            visible: text !== ""
            text: root.phase === "read_failed" ? qsTr("The cache could not be read. Check that the library is open, then open this page again.")
                : root.phase === "clear_failed" ? qsTr("The cache could not be cleared completely. Check that the library is open, then try again.") : ""
            color: "#ff8a8a"
            wrapMode: Text.WordWrap
        }

        ShellButton {
            objectName: "clearWebCache"
            text: qsTr("Clear cache…")
            enabled: !root.busy && root.searches > root.held
            onClicked: confirmation.open()
        }
    }

    // It can't be dismissed, and closes when the work ends.
    Dialog {
        id: progress

        objectName: "webCacheProgressDialog"
        parent: Overlay.overlay
        x: Math.round((parent.width - width) / 2)
        y: 64
        width: 440
        padding: 20
        modal: true
        focus: true
        closePolicy: Popup.NoAutoClose
        visible: root.shown && root.phase === "clearing"

        background: Rectangle {
            radius: 14
            color: root.palette.alternateBase
            border.color: root.palette.mid
        }

        contentItem: ColumnLayout {
            spacing: 12

            Label {
                Layout.fillWidth: true
                text: qsTr("Clearing the web search cache…")
                font.pixelSize: 17
                font.bold: true
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.Heading
            }
            ProgressBar {
                objectName: "webCacheProgress"
                Layout.fillWidth: true
                indeterminate: root.cleared === 0
                from: 0
                to: Math.max(1, root.searches - root.held, root.cleared)
                value: root.cleared
                Accessible.name: qsTr("Clearing the web search cache")
            }
            Label {
                objectName: "webCacheProgressText"
                Layout.fillWidth: true
                text: qsTr("%L1 of %L2 searches cleared").arg(root.cleared).arg(Math.max(root.searches - root.held, root.cleared))
                color: root.mutedText
                wrapMode: Text.WordWrap
            }
        }
    }

    Dialog {
        id: confirmation

        objectName: "clearWebCacheDialog"
        parent: Overlay.overlay
        x: Math.round((parent.width - width) / 2)
        y: 64
        width: 440
        padding: 20
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape
        title: qsTr("Clear the web search cache?")

        onOpened: keepCache.forceActiveFocus()
        onAccepted: {
            root.controller.clearWebCache()
            root.refresh()
            // A quick clear still shows its progress long enough to read.
            poll.restart()
        }

        background: Rectangle {
            radius: 14
            color: root.palette.alternateBase
            border.color: root.palette.mid
        }

        header: Label {
            text: confirmation.title
            padding: 20
            font.pixelSize: 17
            font.bold: true
            Accessible.role: Accessible.Heading

            background: Rectangle {
                anchors.bottom: parent.bottom
                height: 1
                color: root.palette.mid
            }
        }

        contentItem: Label {
            text: qsTr("Analyze will send these searches again when it needs them. That can use Tavily searches and counts toward a job's call limit.\n\nFindings already saved with your photos and videos stay, with their web sources.")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
        }

        footer: DialogButtonBox {
            background: null
            padding: 12

            ShellButton {
                id: keepCache
                objectName: "keepWebCache"
                text: qsTr("Keep cache")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            ShellButton {
                objectName: "confirmClearWebCache"
                text: qsTr("Clear cache")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
    }
}
