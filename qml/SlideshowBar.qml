pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property bool canStart
    required property bool canResume
    property bool canContinue: true
    required property string resumeSession
    required property var slideshow
    required property var session
    /// The default call limit and estimate for a new update.
    property var calls: ({callLimit: 10000, estimate: 0})
    readonly property bool running: Boolean(slideshow.state)
    readonly property bool paused: slideshow.state === "paused"
    signal startRequested(string seconds, string resume, string limit)
    signal controlRequested(string action)
    signal progressRequested(var session)
    signal analyzeRequested()

    readonly property var liveSession: slideshow.session ?? session
    readonly property var resultSession: root.canResume ? session : liveSession

    JobText { id: words }

    leftPadding: 24
    rightPadding: 24

    RowLayout {
        anchors.fill: parent
        spacing: 12

        Label {
            id: intervalLabel
            visible: !root.running && !root.canResume
            text: qsTr("Slideshow interval")
        }

        TextField {
            id: intervalField
            objectName: "slideshowInterval"
            visible: intervalLabel.visible
            Layout.preferredWidth: 80
            text: "15"
            Accessible.name: intervalLabel.text + " " + qsTr("in seconds")
            validator: RegularExpressionValidator { regularExpression: /[0-9]{1,10}/ }
            readonly property bool validSeconds: acceptableInput && Number(text) > 0 && Number(text) <= 4294967295
        }

        Label { visible: intervalLabel.visible; text: qsTr("seconds") }

        CallLimitField {
            id: limit
            visible: intervalLabel.visible
            // Its estimate wraps instead of pushing Start off the bar.
            Layout.maximumWidth: 340
            defaultLimit: root.calls.callLimit ?? 10000
            estimate: root.calls.estimate ?? -1
        }

        ShellButton {
            objectName: "startSlideshowButton"
            actionId: "start_update"
            visible: !root.running && !root.canResume
            text: qsTr("Start slideshow")
            highlighted: true
            enabled: root.canStart && intervalField.validSeconds && limit.valid
            onClicked: root.startRequested(intervalField.text, "", limit.text)
        }

        ShellButton {
            objectName: "pauseSlideshowButton"
            actionId: "pause_update"
            visible: root.running && !root.paused
            enabled: ["playing", "saving", "downloading", "describing"].includes(root.slideshow.state)
            text: qsTr("Pause slideshow")
            onClicked: root.controlRequested("pause")
        }

        ShellButton {
            objectName: "resumeSlideshowButton"
            actionId: "resume_update"
            visible: root.canResume || root.running && root.paused
            enabled: root.canContinue
            text: qsTr("Resume slideshow")
            onClicked: {
                if (root.running)
                    root.controlRequested("resume")
                else
                    root.startRequested("15", root.resumeSession, String(limit.defaultLimit))
            }
        }

        ShellButton {
            objectName: "stopSlideshowButton"
            actionId: "stop_update"
            visible: root.running
            enabled: root.slideshow.state !== "stopping"
            text: qsTr("Stop slideshow")
            onClicked: root.controlRequested("stop")
        }

        ShellButton {
            visible: !root.running && root.resultSession?.kind === "update"
            text: qsTr("View progress")
            onClicked: root.progressRequested(root.resultSession)
        }

        ShellButton {
            visible: !root.running && root.resultSession?.state === "done" && (root.resultSession?.calls?.waitingAnalysis ?? 0) > 0
            text: qsTr("Go to Analyze")
            onClicked: root.analyzeRequested()
        }

        Label {
            objectName: "slideshowStatus"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: root.running ? qsTr("%1 · %L2 seconds · %L3 visited").arg(words.playbackPhase(root.slideshow.state)).arg(root.slideshow.seconds).arg(root.liveSession?.updateProgress?.processed ?? 0)
                : intervalLabel.visible && !intervalField.validSeconds ? qsTr("Enter a positive whole number of seconds.")
                : ""
        }
    }
}
