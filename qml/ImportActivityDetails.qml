pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// One item of the open import: its photo, metadata, and generated text.
ScaffoldWindow {
    id: root

    required property var controller
    required property var opened
    readonly property var job: opened.job?.kind === "import" ? opened.job : null
    readonly property var item: JSON.parse(controller?.importItem ?? "{}")
    readonly property var photo: item.photo ?? null
    readonly property var saved: item.text ?? null
    readonly property var details: item.details ?? null
    readonly property var requests: item.requests ?? null
    readonly property string itemId: saved?.id ?? photo?.id ?? ""
    readonly property bool video: photo?.kind === "video"
    /// Off limits the photo to the size that Describe uses.
    property bool showOriginals: true
    readonly property var original: item.original ?? null
    /// The sizes the owner chose. A smaller window limits only the sizes in use.
    property real textHeight: 180
    property real columnWidth: 320
    readonly property real textLimit: Math.max(120, body.height - 200 - 2 * 8 - toolbar.height)
    readonly property real columnLimit: Math.max(280, body.width - 360 - 8)
    readonly property real shownTextHeight: Math.max(120, Math.min(textLimit, textHeight))
    readonly property real shownColumnWidth: Math.max(280, Math.min(columnLimit, columnWidth))

    function open(shownItem: string): void {
        if (!visible) {
            show()
            controller.showImportItem("open", shownItem)
        } else if (visibility === Window.Minimized) {
            // Raising a minimized window does not restore it.
            show()
        }
        raise()
        requestActivate()
    }

    /// The export is read only for the size in use.
    function loadPhoto(): void {
        if (visible && photo && !video)
            controller.loadImportPhoto(viewer.zoomed ? 0
                : Math.ceil(Math.max(viewer.width, viewer.height) * Screen.devicePixelRatio), showOriginals)
    }

    function recorded(value: var, format: string): string {
        return value === null || value === undefined ? qsTr("Not recorded")
            : format.arg(Number(value).toLocaleString(Qt.locale(), "f", 0))
    }

    function elapsed(milliseconds: var): string {
        if (milliseconds === null || milliseconds === undefined)
            return qsTr("Not recorded")
        return milliseconds < 1000 ? qsTr("%L1 ms").arg(Math.round(milliseconds))
            : qsTr("%1 s").arg(Number(milliseconds / 1000).toLocaleString(Qt.locale(), "f", 1))
    }

    objectName: "activityDetailsWindow"
    title: qsTr("Activity Details")
    visible: false
    width: 1200
    height: 820
    minimumWidth: 900
    minimumHeight: 640
    onClosing: controller?.closeImportItem()
    onItemChanged: Qt.callLater(loadPhoto)
    onShowOriginalsChanged: {
        viewer.fit()
        Qt.callLater(loadPhoto)
    }
    onItemIdChanged: {
        viewer.fit()
        reading.contentY = 0
        const column = cards.contentItem as Flickable
        if (column)
            column.contentY = 0
    }

    JobText { id: words }
    BrowseCapture { id: captured; photo: root.photo }

    component Fact: ColumnLayout {
        id: fact
        required property string label
        required property string value

        Layout.fillWidth: true
        spacing: 2
        Accessible.role: Accessible.StaticText
        Accessible.name: label + ": " + value

        Label {
            Layout.fillWidth: true
            text: fact.label
            color: root.mutedText
            wrapMode: Text.WordWrap
            font.pixelSize: 12
            Accessible.ignored: true
        }
        Label {
            Layout.fillWidth: true
            text: fact.value
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }
    }

    component Card: ProgressCard {
        Layout.fillWidth: true
        headingSize: 14
        padding: 14
    }

    Label {
        objectName: "activityDetailsEmpty"
        anchors.centerIn: parent
        visible: root.job === null
        text: qsTr("Open an import in Import History to see its photos.")
        color: root.mutedText
    }

    ColumnLayout {
        id: body
        anchors.fill: parent
        anchors.margins: 16
        visible: root.job !== null
        spacing: 0

        RowLayout {
            id: toolbar
            Layout.fillWidth: true
            Layout.bottomMargin: 12
            spacing: 8

            Item { Layout.fillWidth: true }
            ShellButton {
                objectName: "activityPrevious"
                text: qsTr("Previous")
                enabled: root.item.previous ?? false
                onClicked: root.controller.showImportItem("previous", "")
            }
            ShellButton {
                objectName: "activityNext"
                text: qsTr("Next")
                enabled: root.item.next ?? false
                onClicked: root.controller.showImportItem("next", "")
            }
            ShellButton {
                objectName: "activityLatest"
                Layout.leftMargin: 16
                text: qsTr("Latest")
                enabled: root.saved !== null && !root.item.following
                onClicked: root.controller.showImportItem("latest", "")
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Rectangle {
                objectName: "activityPhotoArea"
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 10
                color: root.sidebarSurface
                border.color: root.separatorColor

                Image {
                    id: preview
                    objectName: "activityPreview"
                    anchors.fill: parent
                    anchors.margins: 8
                    visible: !viewer.ready
                    source: root.photo?.image ?? ""
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    cache: false
                    Accessible.role: Accessible.Graphic
                    Accessible.name: root.video ? qsTr("Video poster image") : qsTr("Photo")
                }
                PhotoViewer {
                    id: viewer
                    objectName: "activityPhoto"
                    anchors.fill: parent
                    anchors.margins: 8
                    photo: root.original
                    onZoomedIn: {
                        root.controller.pauseImportItem()
                        root.loadPhoto()
                    }
                    onSizeSettled: root.loadPhoto()
                }
                Label {
                    anchors.centerIn: parent
                    visible: preview.visible && preview.status !== Image.Ready
                    text: !root.photo ? qsTr("No photo processed yet")
                        : preview.status === Image.Loading ? qsTr("Loading preview…") : qsTr("Preview unavailable")
                }
                Label {
                    objectName: "activityPreviewLabel"
                    anchors.left: parent.left
                    anchors.bottom: parent.bottom
                    anchors.margins: 14
                    visible: preview.visible && preview.status === Image.Ready
                    padding: 5
                    text: root.video ? qsTr("Poster image") : qsTr("Preview")
                    font.pixelSize: 12
                    background: Rectangle {
                        radius: 5
                        color: root.color
                        opacity: 0.85
                    }
                }
            }

            ResizeDivider {
                objectName: "activityColumnDivider"
                Layout.fillHeight: true
                Layout.preferredWidth: 8
                verticalResize: false
                // The column is to the right, so moving right makes it narrower.
                from: -root.columnLimit
                to: -280
                value: -root.shownColumnWidth
                // A Slider keeps a value that it limited to an earlier range.
                onFromChanged: value = Qt.binding(() => -root.shownColumnWidth)
                Accessible.name: qsTr("Details width")
                onResized: size => root.columnWidth = Math.max(280, Math.min(root.columnLimit, -size))
            }

            ScrollView {
                id: cards
                objectName: "activityCards"
                Layout.preferredWidth: root.shownColumnWidth
                Layout.fillHeight: true
                contentWidth: availableWidth

                ColumnLayout {
                    width: cards.availableWidth
                    spacing: 10

                    Card {
                        title: qsTr("Capture date")
                        Label {
                            objectName: "activityCapture"
                            Layout.fillWidth: true
                            text: root.details?.ownerCapture ?? captured.detailText
                            wrapMode: Text.Wrap
                        }
                        Label {
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.details?.ownerCapture ? qsTr("Owner correction · authoritative")
                                : root.details?.origin === "sidecar" ? qsTr("Google Takeout sidecar")
                                : root.details?.origin === "viewer" ? qsTr("Google Photos")
                                : root.details?.origin ? qsTr("Embedded metadata") : ""
                            color: root.mutedText
                            wrapMode: Text.Wrap
                        }
                    }
                    Card {
                        title: qsTr("Place")
                        Label {
                            objectName: "activityPlace"
                            Layout.fillWidth: true
                            text: root.details?.capturePlace ?? (root.details?.location
                                ? qsTr("%1°, %2°").arg(root.details.location.lat).arg(root.details.location.lon)
                                : qsTr("No place recorded"))
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                        Label {
                            Layout.fillWidth: true
                            visible: Boolean(root.details?.capturePlace)
                            text: root.details?.ownerPlace ? qsTr("Owner correction · authoritative")
                                : qsTr("Powered by Geoapify · © OpenStreetMap contributors")
                            color: root.mutedText
                            wrapMode: Text.Wrap
                            font.pixelSize: 11
                        }
                    }
                    Card {
                        title: qsTr("File")
                        Fact {
                            label: qsTr("Format")
                            value: root.details?.format ?? qsTr("Not recorded")
                        }
                        Fact {
                            objectName: "activityDimensions"
                            label: qsTr("Dimensions")
                            value: root.details?.size
                                ? qsTr("%L1 × %L2 pixels").arg(root.details.size[0]).arg(root.details.size[1])
                                : qsTr("Not recorded")
                        }
                        Fact {
                            label: (root.details?.row?.accounts?.length ?? 0) > 1 ? qsTr("Source accounts") : qsTr("Source account")
                            value: root.details?.row?.accounts?.map(GoogleAccounts.display).join(", ") ?? qsTr("Not recorded")
                        }
                    }
                    Card {
                        title: qsTr("Timing")
                        helpName: "activityTimingHelp"
                        helpText: qsTr("Photo conversion is the time spent converting or resizing the photo for the model. Title and description is the time the model took, in total for all frames of a video. Timings are kept for seven days.")
                        Fact {
                            objectName: "activityConversion"
                            visible: !root.video
                            label: qsTr("Photo conversion")
                            value: root.requests?.conversion?.needed === false ? qsTr("Not needed")
                                : root.elapsed(root.requests?.conversion?.time)
                        }
                        Fact {
                            objectName: "activityResponseTime"
                            label: qsTr("Title and description")
                            value: root.elapsed(root.requests?.responseTime)
                        }
                    }
                    Card {
                        title: qsTr("Inference")
                        Fact {
                            objectName: "activityBackend"
                            label: qsTr("Backend")
                            value: root.item.origin?.backend ?? qsTr("Not recorded")
                        }
                        Fact {
                            objectName: "activityModel"
                            label: qsTr("Model")
                            value: root.item.origin?.model ?? qsTr("Not recorded")
                        }
                        Fact {
                            objectName: "activityEffort"
                            label: qsTr("Reasoning effort")
                            value: root.requests ? words.effortName(root.requests.effort ?? "default") : qsTr("Not recorded")
                        }
                        Fact {
                            label: qsTr("Generated")
                            value: root.item.origin ? words.when(root.item.origin.created) : qsTr("Not recorded")
                        }
                        Fact {
                            objectName: "activityRequests"
                            visible: root.video
                            label: qsTr("Requests")
                            value: root.recorded(root.requests?.count, "%1")
                        }
                        Fact {
                            objectName: "activitySentSize"
                            label: qsTr("Image sent")
                            value: root.requests?.size
                                ? qsTr("%L1 × %L2 pixels").arg(root.requests.size[0]).arg(root.requests.size[1])
                                : qsTr("Not recorded")
                        }
                        Fact {
                            objectName: "activityInputTokens"
                            label: qsTr("Input tokens")
                            value: root.recorded(root.requests?.inputTokens, "%1")
                        }
                        Fact {
                            label: qsTr("Output tokens")
                            value: root.recorded(root.requests?.outputTokens, "%1")
                        }
                        Fact {
                            label: qsTr("Prompt text")
                            value: root.recorded(root.requests?.promptBytes, qsTr("%1 bytes"))
                        }
                        Fact {
                            objectName: "activityImageBytes"
                            label: qsTr("Image")
                            value: root.recorded(root.requests?.imageBytes, qsTr("%1 bytes"))
                        }
                        Fact {
                            objectName: "activityOutputBytes"
                            label: qsTr("Output text")
                            value: root.recorded(root.requests?.outputBytes, qsTr("%1 bytes"))
                        }
                    }
                }
            }
        }

        ResizeDivider {
            objectName: "activityTextDivider"
            Layout.fillWidth: true
            Layout.preferredHeight: 8
            verticalResize: true
            from: 120
            to: root.textLimit
            value: root.shownTextHeight
            onToChanged: value = Qt.binding(() => root.shownTextHeight)
            Accessible.name: qsTr("Title and description height")
            onResized: size => root.textHeight = Math.max(120, Math.min(root.textLimit, size))
        }

        Pane {
            objectName: "activityTextCard"
            Layout.fillWidth: true
            Layout.preferredHeight: root.shownTextHeight
            Layout.minimumHeight: root.shownTextHeight
            Layout.maximumHeight: root.shownTextHeight
            padding: 14
            background: Rectangle {
                radius: 10
                color: root.palette.alternateBase
                border.color: root.palette.mid
            }
            contentItem: ColumnLayout {
                spacing: 6

                Label {
                    objectName: "activityTitle"
                    Layout.fillWidth: true
                    text: root.saved?.title ?? qsTr("No title or description yet")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    maximumLineCount: 2
                    wrapMode: Text.Wrap
                    font.pointSize: 15
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: availableWidth
                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                    Flickable {
                        id: reading
                        objectName: "activityReading"
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        contentWidth: width
                        contentHeight: description.implicitHeight
                        onContentYChanged: {
                            if (contentY > 0)
                                root.controller.pauseImportItem()
                        }

                        TextArea {
                            id: description
                            objectName: "activityDescription"
                            width: Math.max(0, reading.width - 12)
                            text: root.saved?.description ?? ""
                            textFormat: TextEdit.PlainText
                            wrapMode: TextEdit.Wrap
                            readOnly: true
                            selectByMouse: true
                            background: null
                            Accessible.name: qsTr("Generated description")
                            onPressed: root.controller.pauseImportItem()
                        }
                    }
                }
            }
        }
    }
}
