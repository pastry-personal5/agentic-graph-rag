pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ScrollView {
    id: root

    property var geoapify: null
    required property var job
    required property var issues
    required property var duplicates
    required property string chooseError
    property bool available: true
    property int defaultLimit: 10000
    readonly property bool running: job.state === "running"
    readonly property bool measured: job.phase === "importing" && (job.progress?.total ?? 0) > 0
    signal commandRequested(string command, var job)
    signal moreIssuesRequested(bool failed)
    signal moreDuplicatesRequested()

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
            Layout.preferredWidth: 190
            Layout.maximumWidth: 190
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
                font.pixelSize: 13
            }
        }
        ShellButton {
            visible: list.page.more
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
            x: 45
            y: 27
            width: Math.min(760, parent.width - 90)
            spacing: 18

            Label {
                id: heading
                text: qsTr("Import progress")
                font.pixelSize: 30
                font.bold: true
                Accessible.role: Accessible.Heading
            }

            Pane {
                id: card
                Layout.fillWidth: true
                padding: 24
                background: Rectangle {
                    radius: 10
                    color: card.palette.alternateBase
                    border.color: card.palette.mid
                }

                ColumnLayout {
                    width: card.availableWidth
                    spacing: 10

                    Label {
                        objectName: "importAccount"
                        Layout.fillWidth: true
                        text: GoogleAccounts.display(root.job.account)
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                    }
                    Label {
                        objectName: "importStatus"
                        Layout.fillWidth: true
                        text: words.status(root.job)
                    }
                    ProgressBar {
                        objectName: "importProgressBar"
                        Layout.fillWidth: true
                        visible: root.running
                        indeterminate: !root.measured
                        palette.highlight: card.palette.accent
                        value: root.measured ? root.job.progress.cursor / root.job.progress.total : 0
                        Accessible.name: qsTr("Import progress")
                    }
                    Label {
                        objectName: "importReason"
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: words.outcome(root.job)
                        textFormat: Text.PlainText
                        wrapMode: Text.WordWrap
                        color: root.job.state === "done" ? card.palette.text : "#f0cb93"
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

                    JobCalls {
                        Layout.fillWidth: true
                        job: root.job
                        defaultLimit: root.defaultLimit
                        available: root.available
                        onAnalyzeRequested: root.commandRequested("new_analysis", null)
                        onLimitRequested: limit => root.commandRequested("set_limit", Object.assign({}, root.job, {limit: limit}))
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
                        objectName: "continueWithoutCapturePlacesButton"
                        visible: root.job.state === "stopped" && (root.job.reason?.startsWith("place_") ?? false)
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

                    Fact {
                        Layout.topMargin: 10
                        label: root.job.folder ? qsTr("Export folder") : qsTr("Export parts")
                        value: root.job.names.join("\n")
                    }
                    Fact {
                        visible: root.job.started !== null
                        label: qsTr("Started")
                        value: words.when(root.job.started)
                    }
                    Fact {
                        visible: root.job.progress !== null
                        label: qsTr("Checkpoint")
                        value: qsTr("%L1 of %L2 entries").arg(root.job.progress?.cursor ?? 0).arg(root.job.progress?.total ?? 0)
                    }
                    Fact {
                        visible: root.job.progress !== null
                        label: qsTr("Added to the library")
                        value: qsTr("%L1").arg(root.job.progress?.added ?? 0)
                    }
                    Fact {
                        visible: root.job.progress !== null
                        label: qsTr("Already in the library")
                        value: qsTr("%L1").arg(root.job.progress?.reused ?? 0)
                    }
                    Fact {
                        visible: root.job.progress !== null
                        label: qsTr("Skipped")
                        value: qsTr("%L1").arg(root.job.progress?.skipped ?? 0)
                    }
                    Fact {
                        visible: (root.job.progress?.suppressed ?? 0) > 0
                        label: qsTr("Previously removed")
                        value: qsTr("%L1").arg(root.job.progress?.suppressed ?? 0)
                    }
                }
            }

            ImportDuplicates {
                objectName: "importDuplicates"
                Layout.fillWidth: true
                visible: root.job.state === "done" && root.duplicates.ready
                page: root.duplicates
                onMoreRequested: root.moreDuplicatesRequested()
            }
            IssueList {
                objectName: "failedEntries"
                title: qsTr("Could not be imported (%L1)").arg(root.job.progress?.failed ?? page.rows.length)
                page: root.issues.failed
                onMoreRequested: root.moreIssuesRequested(true)
            }
            IssueList {
                objectName: "importNotices"
                title: qsTr("Notices")
                page: root.issues.notices
                onMoreRequested: root.moreIssuesRequested(false)
            }
        }
    }
}
