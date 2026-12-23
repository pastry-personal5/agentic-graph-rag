pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    property var geoapify: null

    required property real maximumHeight
    required property string libraryState
    required property var stateMessage
    property var jobs: []
    property var problems: []
    property bool jobsAvailable: true
    property string undoingReview: ""

    readonly property var tabs: [
        {show: "show_activity", label: qsTr("Activity")},
        {show: "show_jobs", label: qsTr("Jobs")},
        {show: "show_problems", label: qsTr("Problems")}
    ]
    readonly property int stripHeight: 34
    readonly property int minimumExpanded: 168
    readonly property real expandedHeight: Math.max(minimumExpanded, Math.min(maximumHeight, requestedHeight))
    readonly property bool checking: libraryState === "" || libraryState === "checking"
    readonly property bool hasProblem: settledState !== "" && settledState !== "ready"
    readonly property int problemCount: problems.length + (hasProblem ? 1 : 0)
    property bool expanded: false
    property int selectedTab: 0
    property real requestedHeight: 222
    property string settledState: ""
    signal commandRequested(string command)
    signal jobCommandRequested(string command, var job)
    signal recoveryRequested()
    signal recheckRequested()

    function recordOutcome(): void {
        const outcome = libraryState
        if (outcome === "" || outcome === "checking" || outcome === settledState)
            return
        settledState = outcome
        const blocked = outcome !== "ready"
        const message = stateMessage(outcome)
        record(blocked, message)
    }

    // A finished job with failures, a failed job, or a stop the owner did not
    // ask for needs attention. Everything else is informational.
    // The last Activity text of each job, so progress counts do not repeat it.
    property var jobMessages: ({})

    function recordJob(row: var): void {
        const attention = row.state === "failed" || (row.progress?.failed ?? 0) > 0 && row.state === "done"
            || row.state === "stopped" && !["owner", "app_closed"].includes(row.reason)
        const message = [words.title(row), words.state(row), words.outcome(row)].filter(part => part !== "").join(" · ")
        if (jobMessages[row.id] === message)
            return
        jobMessages[row.id] = message
        record(attention, message, row.id)
    }

    function refused(code: string): void {
        record(true, words.refused(code))
    }

    function record(attention: bool, message: string, jobId = ""): void {
        activity.record(attention ? qsTr("Needs attention") : qsTr("Info"), message, jobId)
        if (attention)
            root.Accessible.announce(message, Accessible.Polite)
    }

    JobText { id: words }

    function expand(index: int): void {
        selectedTab = index
        expanded = true
    }

    function focusTab(): void {
        tabBar.itemAt(selectedTab)?.forceActiveFocus()
    }

    function collapse(): void {
        if (divider.activeFocus || tabContent.activeFocus || collapseButton.activeFocus)
            focusTab()
        expanded = false
    }

    Component.onCompleted: recordOutcome()
    onLibraryStateChanged: recordOutcome()

    objectName: "bottomPane"
    implicitHeight: expanded ? expandedHeight : stripHeight
    padding: 0
    background: Rectangle {
        color: root.palette.alternateBase

        Rectangle {
            visible: !root.expanded
            width: parent.width
            height: 1
            color: root.palette.mid
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ResizeDivider {
            id: divider
            objectName: "bottomDivider"
            visible: root.expanded
            enabled: visible
            Layout.fillWidth: true
            implicitHeight: 10
            verticalResize: true
            from: root.minimumExpanded
            to: Math.max(from, root.maximumHeight)
            value: root.expandedHeight
            Accessible.name: qsTr("Resize bottom pane")
            onResized: requestedSize => root.requestedHeight = Math.max(from, Math.min(to, requestedSize))
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.minimumHeight: root.stripHeight
            Layout.maximumHeight: root.stripHeight
            Layout.leftMargin: 14
            Layout.rightMargin: 14
            spacing: 8

            TabBar {
                id: tabBar
                objectName: "bottomTabs"
                Layout.fillHeight: true
                implicitHeight: root.stripHeight
                // Size each tab to the strip below its top border.
                // The top padding keeps the hover box below the strip's top line.
                topPadding: 1
                contentHeight: root.stripHeight - 1
                spacing: 4
                currentIndex: root.selectedTab
                background: Item {}
                Accessible.name: qsTr("Bottom pane tabs")

                Repeater {
                    model: root.tabs
                    delegate: TabButton {
                        id: tab
                        required property int index
                        required property var modelData

                        objectName: modelData.show
                        width: implicitWidth
                        implicitWidth: implicitContentWidth + 16
                        text: index === 2 && root.problemCount > 0
                            ? qsTr("%1 (%L2)").arg(modelData.label).arg(root.problemCount) : modelData.label
                        activeFocusOnTab: index === root.selectedTab
                        Accessible.name: text
                        Accessible.selected: index === root.selectedTab
                        Accessible.onPressAction: root.commandRequested(modelData.show)
                        onClicked: root.commandRequested(modelData.show)
                        Keys.onLeftPressed: move(-1)
                        Keys.onRightPressed: move(1)
                        Keys.onReturnPressed: root.commandRequested(modelData.show)

                        function move(step: int): void {
                            const next = (index + step + root.tabs.length) % root.tabs.length
                            root.commandRequested(root.tabs[next].show)
                            tabBar.itemAt(next)?.forceActiveFocus()
                        }

                        contentItem: Label {
                            text: tab.text
                            font.pixelSize: 12
                            color: tab.checked ? tab.palette.text : tab.palette.placeholderText
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            Accessible.ignored: true
                        }

                        background: Rectangle {
                            color: tab.hovered ? tab.palette.dark : "transparent"
                            border.width: tab.activeFocus ? 2 : 0
                            border.color: tab.palette.accent

                            Rectangle {
                                anchors.bottom: parent.bottom
                                width: parent.width
                                height: 2
                                visible: tab.checked
                                color: tab.palette.accent
                            }
                        }
                    }
                }
            }

            Item { Layout.fillWidth: true }

            Rectangle {
                Layout.preferredWidth: 7
                Layout.preferredHeight: 7
                radius: 4
                color: root.checking ? root.palette.accent : root.hasProblem ? "#f0cb93" : "#a1e5c2"
                Accessible.ignored: true
            }

            Label {
                text: root.checking ? qsTr("Checking local library…")
                    : root.hasProblem ? qsTr("Local library needs attention") : qsTr("Library connected")
                color: root.palette.placeholderText
                font.pixelSize: 12
            }

            ShellButton {
                objectName: "recheckLibrary"
                visible: root.libraryState === "ready"
                compact: true
                text: qsTr("Recheck")
                onClicked: root.recheckRequested()
            }

            ShellButton {
                id: collapseButton
                objectName: "collapseBottomPaneButton"
                visible: root.expanded
                compact: true
                text: qsTr("Collapse bottom pane")
                onClicked: root.commandRequested("collapse_bottom_pane")
            }
        }

        FocusScope {
            id: tabContent
            visible: root.expanded
            Layout.fillWidth: true
            Layout.fillHeight: true

            LibraryActivity {
                id: activity
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                visible: root.selectedTab === 0
                onProgressRequested: jobId => root.jobCommandRequested("view_progress", {id: jobId})
            }

            JobList {
                anchors.fill: parent
                anchors.leftMargin: 24
                anchors.rightMargin: 24
                visible: root.selectedTab === 1
                jobs: root.jobs
                geoapify: root.geoapify
                available: root.jobsAvailable
                undoingReview: root.undoingReview
                onCommandRequested: (command, job) => root.jobCommandRequested(command, job)
            }

            ScrollView {
                anchors.fill: parent
                contentWidth: availableWidth
                visible: root.selectedTab === 2

                ColumnLayout {
                    width: parent.width

                    Label {
                        Layout.topMargin: 12
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        textFormat: Text.PlainText
                        visible: root.hasProblem || root.problemCount === 0
                        text: root.hasProblem ? root.stateMessage(root.settledState) : qsTr("No unresolved problems.")
                    }

                    ShellButton {
                        objectName: "recoverFromProblem"
                        Layout.leftMargin: 24
                        visible: root.hasProblem
                        enabled: !root.checking
                        text: qsTr("Go to library setup")
                        onClicked: root.recoveryRequested()
                    }

                    ProblemList {
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        problems: root.problems
                        onCommandRequested: (command, job) => root.jobCommandRequested(command, job)
                    }
                }
            }
        }
    }
}
