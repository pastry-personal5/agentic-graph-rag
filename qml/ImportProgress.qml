pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ScrollView {
    id: root

    property var geoapify: null
    required property var job
    required property var recent
    required property var issues
    required property var duplicates
    required property string chooseError
    property bool available: true
    property int defaultLimit: 10000
    readonly property bool running: job?.state === "running"
    readonly property bool measured: words.measuresImportEntries(job)
    readonly property bool wide: availableWidth >= 920
    readonly property bool reportColumns: availableWidth >= 680
    readonly property int knownFailures: (job?.progress?.failed ?? 0) + (job?.calls?.failed ?? 0)
    signal commandRequested(string command, var job)
    signal moreIssuesRequested(bool failed)
    signal moreDuplicatesRequested()
    signal latestActivityShown()
    signal statisticsRequested()
    signal detailsRequested(string item)

    function focusControls(): void {
        if (!controls.focusFirst())
            heading.forceActiveFocus()
    }

    objectName: "importProgress"
    contentWidth: availableWidth

    JobText { id: words }

    component Fact: RowLayout {
        id: fact
        required property string label
        required property string value

        Layout.fillWidth: true
        spacing: 12
        Accessible.role: Accessible.StaticText
        Accessible.name: label + ": " + value

        Label {
            Layout.fillWidth: true
            Layout.preferredWidth: 150
            Layout.maximumWidth: 150
            Layout.alignment: Qt.AlignTop
            wrapMode: Text.WordWrap
            text: fact.label
            color: palette.placeholderText
            Accessible.ignored: true
        }
        Label {
            Layout.fillWidth: true
            Layout.preferredWidth: 400
            text: fact.value
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            Accessible.ignored: true
        }
    }

    component IssueList: ColumnLayout {
        id: list
        required property string title
        required property var page
        signal moreRequested()

        Layout.fillWidth: true
        visible: page.rows.length > 0
        spacing: 6

        Label {
            text: list.title
            font.weight: Font.DemiBold
            font.pointSize: 11
            Accessible.role: Accessible.Heading
        }
        Repeater {
            model: list.page.rows

            delegate: Label {
                required property var modelData

                Layout.fillWidth: true
                text: modelData.path ? words.issue(modelData.code) + "\n" + modelData.path : words.issue(modelData.code)
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.pointSize: 11
            }
        }
        ShellButton {
            visible: list.page.more
            font.pointSize: 11
            text: qsTr("Show more")
            Accessible.name: qsTr("%1, %2").arg(text).arg(list.title)
            onClicked: list.moreRequested()
        }
    }

    Item {
        width: parent.width
        implicitHeight: content.implicitHeight + 54

        ColumnLayout {
            id: content
            x: (parent.width - width) / 2
            y: 27
            width: Math.min(1170, parent.width - 48)
            spacing: 18

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                Label {
                    id: heading
                    Layout.fillWidth: true
                    text: qsTr("Import progress")
                    font.pixelSize: 30
                    font.bold: true
                    elide: Text.ElideRight
                    Accessible.role: Accessible.Heading
                }
                ShellButton {
                    objectName: "importStatisticsButton"
                    text: qsTr("Statistics")
                    onClicked: root.statisticsRequested()
                }
                ShellButton {
                    objectName: "importActivityDetailsButton"
                    text: qsTr("Activity Details")
                    onClicked: root.detailsRequested(activity.saved?.id ?? "")
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: root.wide ? 2 : 1
                rowSpacing: 16
                columnSpacing: 16

                ProgressCard {
                    id: card
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredWidth: 385
                    title: qsTr("Progress")
                    helpName: "importProgressHelp"
                    helpText: qsTr("The bar counts committed export entries. A full bar can still be followed by titles, descriptions, or export verification.")
                    onInfoOpening: {
                        activity.closeInfo()
                        usage.closeInfo()
                    }

                    Label {
                        objectName: "importAccount"
                        Layout.fillWidth: true
                        text: GoogleAccounts.display(root.job?.account ?? "")
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                    }
                    Label {
                        objectName: "importStatus"
                        Layout.fillWidth: true
                        text: root.job ? words.status(root.job) : ""
                    }
                    ProgressBar {
                        objectName: "importProgressBar"
                        Layout.fillWidth: true
                        visible: root.running
                        indeterminate: !root.measured
                        palette.highlight: card.palette.accent
                        value: root.measured ? root.job.progress.cursor / root.job.progress.total : 0
                        Accessible.name: qsTr("Export entries processed")
                    }
                    Label {
                        objectName: "importReason"
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: root.job ? words.outcome(root.job) : ""
                        textFormat: Text.PlainText
                        wrapMode: Text.WordWrap
                        color: root.job?.state === "done" ? card.palette.text : "#f0cb93"
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: words.placeRetry(root.job, root.geoapify)
                        wrapMode: Text.WordWrap
                    }
                    Label {
                        objectName: "importChooseError"
                        Layout.fillWidth: true
                        visible: root.chooseError !== ""
                        text: qsTr("The new selection was not used. %1").arg(words.exportProblem(root.chooseError))
                        textFormat: Text.PlainText
                        wrapMode: Text.WordWrap
                        color: "#f0cb93"
                    }

                    Fact {
                        Layout.topMargin: 10
                        label: root.job?.folder ? qsTr("Export folder") : qsTr("Export parts")
                        value: root.job?.names?.join("\n") ?? ""
                    }
                    Fact {
                        visible: root.job?.started != null
                        label: qsTr("Started")
                        value: root.job?.started ? words.when(root.job.started) : ""
                    }
                    Fact {
                        visible: Boolean(root.job?.progress)
                        label: qsTr("Entries processed")
                        value: qsTr("%L1 of %L2 entries").arg(root.job?.progress?.cursor ?? 0).arg(root.job?.progress?.total ?? 0)
                    }
                    Fact {
                        visible: Boolean(root.job?.progress)
                        label: qsTr("Added to the library")
                        value: qsTr("%L1").arg(root.job?.progress?.added ?? 0)
                    }
                    Fact {
                        visible: Boolean(root.job?.progress)
                        label: qsTr("Already in the library")
                        value: qsTr("%L1").arg(root.job?.progress?.reused ?? 0)
                    }
                    Fact {
                        visible: Boolean(root.job?.progress)
                        label: qsTr("Skipped")
                        value: qsTr("%L1").arg(root.job?.progress?.skipped ?? 0)
                    }
                    Fact {
                        visible: (root.job?.progress?.suppressed ?? 0) > 0
                        label: qsTr("Previously removed")
                        value: qsTr("%L1").arg(root.job?.progress?.suppressed ?? 0)
                    }
                    Fact {
                        visible: (root.job?.progress?.failed ?? 0) > 0
                        label: qsTr("Problems")
                        value: qsTr("%L1").arg(root.job?.progress?.failed ?? 0)
                    }
                    JobControls {
                        id: controls
                        room: card.availableWidth
                        job: root.job
                        available: root.available
                        onCommandRequested: (command, job) => root.commandRequested(command, job)
                        onFocusLeft: heading.forceActiveFocus()
                    }
                    ShellButton {
                        objectName: "confirmMovesAndCopiesButton"
                        actionId: "confirm_moves_and_copies"
                        visible: root.job?.state === "done"
                        enabled: root.available
                        text: qsTr("Confirm moves and copies…")
                        onClicked: root.commandRequested("confirm_moves_and_copies", root.job)
                    }
                    ShellButton {
                        objectName: "continueWithoutCapturePlacesButton"
                        actionId: "continue_without_capture_places"
                        visible: root.job?.state === "stopped" && (root.job.reason?.startsWith("place_") ?? false)
                        enabled: root.available
                        text: qsTr("Continue without capture places…")
                        onClicked: root.commandRequested("continue_without_capture_places", root.job)
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: root.running
                        text: qsTr("You can resume a stopped job. The next queued job runs in the meantime.")
                        color: card.palette.placeholderText
                        wrapMode: Text.WordWrap
                        font.pixelSize: 12
                    }

                }

                ImportRecentActivity {
                    id: activity
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredWidth: 475
                    Layout.rowSpan: root.wide ? 2 : 1
                    jobId: root.job?.id ?? ""
                    recent: root.recent
                    onLatestShown: root.latestActivityShown()
                    onInfoOpening: {
                        card.closeInfo()
                        usage.closeInfo()
                    }
                }

                ProgressCard {
                    id: usage
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredWidth: 385
                    title: qsTr("AI Usage")
                    helpName: "importUsageHelp"
                    helpText: qsTr("The limit applies to metered AI calls. Descriptions written counts the items with a saved title and description.")
                    onInfoOpening: {
                        card.closeInfo()
                        activity.closeInfo()
                    }

                    JobCalls {
                        Layout.fillWidth: true
                        job: root.job
                        defaultLimit: root.defaultLimit
                        available: root.available
                        onAnalyzeRequested: root.commandRequested("new_analysis", null)
                        onProgressRequested: job => root.commandRequested("view_progress", job)
                        onLimitRequested: limit => root.commandRequested("set_limit", Object.assign({}, root.job, {limit: limit}))
                    }
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: root.reportColumns ? 2 : 1
                rowSpacing: 16
                columnSpacing: 16

                ProgressReportCard {
                    objectName: "importProblemsCard"
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredWidth: 400
                    visible: root.issues.failed.rows.length > 0 || root.issues.notices.rows.length > 0
                    title: root.knownFailures > 0 ? qsTr("Problems (%L1)").arg(root.knownFailures) : qsTr("Problems")
                    reportKey: root.job?.id ?? ""

                    IssueList {
                        id: failedEntries
                        objectName: "failedEntries"
                        title: (root.job?.calls?.failed ?? 0) > 0
                            ? qsTr("Items with errors (%L1)").arg(root.knownFailures)
                            : qsTr("Could not be imported (%L1)").arg(root.knownFailures || page.rows.length)
                        page: root.issues.failed
                        onMoreRequested: root.moreIssuesRequested(true)
                    }
                    IssueList {
                        id: importNotices
                        objectName: "importNotices"
                        title: qsTr("Notices")
                        page: root.issues.notices
                        onMoreRequested: root.moreIssuesRequested(false)
                    }
                }

                ProgressReportCard {
                    objectName: "importDuplicatesCard"
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    Layout.preferredWidth: 400
                    visible: root.job?.state === "done" && root.duplicates.ready
                    title: root.duplicates.total > 0 ? qsTr("Duplicates (%L1)").arg(root.duplicates.total)
                        : qsTr("Duplicates")
                    reportKey: root.job?.id ?? ""

                    ImportDuplicates {
                        objectName: "importDuplicates"
                        Layout.fillWidth: true
                        page: root.duplicates
                        showHeading: false
                        onMoreRequested: root.moreDuplicatesRequested()
                    }
                }
            }
        }
    }
}
