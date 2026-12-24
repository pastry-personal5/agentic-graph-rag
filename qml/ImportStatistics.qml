pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Counts, speeds and sizes of the open import.
ScaffoldWindow {
    id: root

    required property var controller
    required property var opened
    readonly property var job: opened.job?.kind === "import" ? opened.job : null
    readonly property bool running: job?.state === "running"
    readonly property var figures: {
        const read = JSON.parse(controller?.statistics ?? "{}")
        return read.id === job?.id ? read : ({ready: false})
    }
    // Everything that changes the figures of an import that isn't running.
    readonly property string shownRun: visible && job ? [job.id, job.generation, job.state].join(" ") : ""
    property real now: Date.now()

    function open(): void {
        // A minimized window is still visible, and raising it does not restore it.
        if (!visible || visibility === Window.Minimized)
            show()
        raise()
        requestActivate()
    }

    /// A figure from the log, which is still being read when `ready` is false.
    function recorded(value: var, format: string, decimals: int): string {
        if (value === null || value === undefined)
            return figures.ready ? qsTr("Not recorded") : qsTr("Reading…")
        return format.arg(Number(value).toLocaleString(Qt.locale(), "f", decimals))
    }

    /// The same for a time in milliseconds.
    function seconds(value: var, format: string, decimals: int): string {
        return recorded(value == null ? null : value / 1000, format, decimals)
    }

    function count(value: var): string {
        // The compiled form of "%L1" does not group the digits of a `var`.
        return Number(value ?? 0).toLocaleString(Qt.locale(), "f", 0)
    }

    objectName: "statisticsWindow"
    title: qsTr("Statistics")
    visible: false
    width: 900
    height: 720
    minimumWidth: 720
    minimumHeight: 480
    onShownRunChanged: {
        now = Date.now()
        if (shownRun !== "")
            controller.loadStatistics()
    }

    JobText { id: words }

    Timer {
        interval: 1000
        repeat: true
        running: root.visible && root.running
        onTriggered: {
            root.now = Date.now()
            root.controller.loadStatistics()
        }
    }

    component Cell: ColumnLayout {
        id: cell
        required property string label
        required property string value

        Layout.fillWidth: true
        Layout.preferredWidth: 150
        Layout.alignment: Qt.AlignTop
        spacing: 3
        Accessible.role: Accessible.StaticText
        Accessible.name: label + ": " + value

        Label {
            Layout.fillWidth: true
            text: cell.label
            color: root.mutedText
            wrapMode: Text.WordWrap
            font.pixelSize: 12
            Accessible.ignored: true
        }
        Label {
            Layout.fillWidth: true
            text: cell.value
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: 17
            Accessible.ignored: true
        }
    }

    component Section: ColumnLayout {
        id: section
        default property alias cells: grid.data
        required property string title
        required property string name
        property string helpText: ""
        property int columns: 4

        Layout.fillWidth: true
        spacing: 6

        RowLayout {
            Layout.preferredHeight: 30
            spacing: 6

            Label {
                text: section.title
                color: root.mutedText
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            InfoHelpButton {
                objectName: section.name + "Help"
                visible: section.helpText !== ""
                text: qsTr("About %1").arg(section.title)
                helpText: section.helpText
            }
        }
        Pane {
            objectName: section.name
            Layout.fillWidth: true
            padding: 16
            background: Rectangle {
                radius: 10
                color: root.palette.alternateBase
                border.color: root.palette.mid
            }
            contentItem: GridLayout {
                id: grid
                columns: section.columns
                uniformCellWidths: true
                columnSpacing: 16
                rowSpacing: 16
            }
        }
    }

    Label {
        objectName: "statisticsEmpty"
        anchors.centerIn: parent
        visible: root.job === null
        text: qsTr("Open an import in Import History to see its statistics.")
        color: root.mutedText
    }

    ScrollView {
        id: scroll
        objectName: "statisticsScroll"
        anchors.fill: parent
        visible: root.job !== null
        contentWidth: availableWidth

        Item {
            width: scroll.availableWidth
            implicitHeight: sections.implicitHeight + 40

            ColumnLayout {
                id: sections
                x: 24
                y: 16
                width: parent.width - 48
                spacing: 14

                Section {
                    name: "importStatistics"
                    title: qsTr("Import")
                    helpText: qsTr("Time since start includes time the import spent stopped. The estimated time remaining is approximate. It covers the entries not yet imported and the items that still need a title and description. Items that already have them in the library are left out.")

                    Cell {
                        objectName: "statisticsProcessed"
                        label: qsTr("Entries processed")
                        value: root.job?.progress ? qsTr("%L1 of %L2").arg(root.job.progress.cursor).arg(root.job.progress.total) : root.count(0)
                    }
                    Cell {
                        label: qsTr("Added to the library")
                        value: root.count(root.job?.progress?.added)
                    }
                    Cell {
                        label: qsTr("Already in the library")
                        value: root.count(root.job?.progress?.reused)
                    }
                    Cell {
                        label: qsTr("Skipped")
                        value: root.count(root.job?.progress?.skipped)
                    }
                    Cell {
                        visible: (root.job?.progress?.suppressed ?? 0) > 0
                        label: qsTr("Previously removed")
                        value: root.count(root.job?.progress?.suppressed)
                    }
                    Cell {
                        objectName: "statisticsProblems"
                        label: qsTr("Problems")
                        value: root.count((root.job?.progress?.failed ?? 0) + (root.job?.calls?.failed ?? 0))
                    }
                    Cell {
                        objectName: "statisticsElapsed"
                        label: qsTr("Time since start")
                        value: root.job?.started ? words.duration((root.job.settled ?? root.now) - root.job.started) : qsTr("Not started")
                    }
                    Cell {
                        objectName: "statisticsRemaining"
                        visible: root.running
                        label: qsTr("Estimated time remaining")
                        value: root.figures.remaining != null ? qsTr("About %1").arg(words.duration(root.figures.remaining))
                            : root.recorded(null, "", 0)
                    }
                }

                Repeater {
                    model: [qsTr("Average speed (Session)"), qsTr("Average speed (1-minute)"),
                        qsTr("Average speed (5-minute)"), qsTr("Average speed (15-minute)")]

                    Section {
                        id: speedSection
                        required property int index
                        required property string modelData
                        readonly property var speed: root.figures.speeds?.[index]
                        readonly property var speedWithoutSleep: root.figures.speedsWithoutSleep?.[index]

                        name: "speedStatistics" + index
                        title: modelData
                        helpText: index > 0 ? "" : qsTr("Session covers the whole import. The other rows cover its last 1, 5 and 15 minutes, up to now or to when it ended. Import counts entries that weren’t already in the library, over their share of the import time. Titles and descriptions counts finished items over the time at least one AI request was running. Both also count the time the import only slept after AI calls, except where marked “without sleep”. Sleep that wasn’t recorded shows “Not recorded”. AI figures cover the last seven days.")

                        Cell {
                            objectName: "statisticsImportSpeed" + speedSection.index
                            label: qsTr("Import")
                            value: root.recorded(speedSection.speed?.entriesPerSecond, qsTr("%1 entries/s"), 1)
                        }
                        Cell {
                            objectName: "statisticsTextSpeed" + speedSection.index
                            label: qsTr("Titles and descriptions")
                            value: root.recorded(speedSection.speed?.itemsPerSecond, qsTr("%1 items/s"), 2)
                        }
                        Cell {
                            objectName: "statisticsImportSpeedWithoutSleep" + speedSection.index
                            label: qsTr("Import (without sleep)")
                            value: root.recorded(speedSection.speedWithoutSleep?.entriesPerSecond, qsTr("%1 entries/s"), 1)
                        }
                        Cell {
                            objectName: "statisticsTextSpeedWithoutSleep" + speedSection.index
                            label: qsTr("Titles and descriptions (without sleep)")
                            value: root.recorded(speedSection.speedWithoutSleep?.itemsPerSecond, qsTr("%1 items/s"), 2)
                        }
                    }
                }

                Repeater {
                    model: [qsTr("Pace (Session average)"), qsTr("Pace (Latest)")]

                    Section {
                        id: paceSection
                        required property int index
                        required property string modelData
                        readonly property var pace: root.figures.paces?.[index]

                        name: "paceStatistics" + index
                        title: modelData
                        helpText: index === 0
                            ? qsTr("The average time for one entry that wasn’t already in the library and for one photo or video, without sleep. Requests that run at the same time make the time per item shorter than the response time. Output tokens per second covers the whole response, including the time the model spends reading the prompt and photo. AI figures cover the last seven days.")
                            : qsTr("Import shows the newest batch with entries that weren’t already in the library. Titles and descriptions shows the photo or video of the newest AI response, with all of its requests. Output tokens per second and Response time show that response alone.")

                        Cell {
                            objectName: "statisticsEntryTime" + paceSection.index
                            label: qsTr("Import")
                            value: root.seconds(paceSection.pace?.entryTime, qsTr("%1 s per entry"), 3)
                        }
                        Cell {
                            objectName: "statisticsItemTime" + paceSection.index
                            label: qsTr("Titles and descriptions")
                            value: root.seconds(paceSection.pace?.itemTime, qsTr("%1 s per item"), 2)
                        }
                        Cell {
                            objectName: "statisticsOutputSpeed" + paceSection.index
                            label: qsTr("Output tokens per second")
                            value: root.recorded(paceSection.pace?.outputTokensPerSecond, qsTr("%1 tok/s"), 1)
                        }
                        Cell {
                            objectName: "statisticsResponseTime" + paceSection.index
                            label: qsTr("Response time")
                            value: root.seconds(paceSection.pace?.responseTime, qsTr("%1 s"), 1)
                        }
                    }
                }

                Section {
                    name: "sleepStatistics"
                    title: qsTr("Average sleep interval")
                    helpText: qsTr("How long the import slept after AI calls, for each finished photo or video. A video adds up the sleep after each of its frames, and parallel requests each count their own. Set the sleep interval in Settings → AI backends → Throttling. AI figures cover the last seven days.")

                    Cell {
                        objectName: "statisticsSleepTime"
                        label: qsTr("Titles and descriptions")
                        value: root.seconds(root.figures.sleepTime, qsTr("%1 s per item"), 1)
                    }
                }

                Section {
                    name: "sizeStatistics"
                    title: qsTr("Average size per request")
                    helpText: qsTr("Input tokens cover the prompt text and image together. Token counts depend on the backend, and only requests that reported them are averaged. These figures cover the last seven days.")

                    Cell {
                        objectName: "statisticsInputTokens"
                        label: qsTr("Input tokens")
                        value: root.recorded(root.figures.inputTokens, "%1", 0)
                    }
                    Cell {
                        label: qsTr("Output tokens")
                        value: root.recorded(root.figures.outputTokens, "%1", 0)
                    }
                    Cell {
                        label: qsTr("Prompt text")
                        value: root.recorded(root.figures.promptBytes, qsTr("%1 bytes"), 0)
                    }
                    Cell {
                        objectName: "statisticsImageBytes"
                        label: qsTr("Image")
                        value: root.recorded(root.figures.imageBytes, qsTr("%1 bytes"), 0)
                    }
                    Cell {
                        label: qsTr("Output text")
                        value: root.recorded(root.figures.outputBytes, qsTr("%1 bytes"), 0)
                    }
                }

                Section {
                    name: "backendStatistics"
                    title: qsTr("Active AI backend")
                    columns: 2
                    helpText: qsTr("Shows the newest request in progress, or the last one used. AI calls used and Call limit count metered calls only. Local AI calls are not counted.")

                    Cell {
                        objectName: "statisticsBackend"
                        label: qsTr("Backend")
                        value: root.figures.backend?.name ?? root.recorded(null, "", 0)
                    }
                    Cell {
                        objectName: "statisticsModel"
                        label: qsTr("Model")
                        value: root.figures.backend?.model ?? root.recorded(null, "", 0)
                    }
                    Cell {
                        objectName: "statisticsEffort"
                        label: qsTr("Reasoning effort")
                        value: root.figures.backend ? words.effortName(root.figures.backend.effort ?? "default") : root.recorded(null, "", 0)
                    }
                    Cell {
                        objectName: "statisticsStatus"
                        label: qsTr("Status")
                        value: root.running && root.figures.working ? qsTr("Working") : qsTr("Idle")
                    }
                    Cell {
                        objectName: "statisticsCalls"
                        label: qsTr("AI calls used")
                        value: root.count(root.job?.calls?.used)
                    }
                    Cell {
                        objectName: "statisticsCallLimit"
                        label: qsTr("Call limit")
                        value: root.count(root.job?.calls?.limit)
                    }
                }
            }
        }
    }
}
