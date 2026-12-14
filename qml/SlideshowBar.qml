pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

Pane {
    id: root

    required property bool qualified
    required property bool canStart
    required property bool canResume
    required property string resumeSession
    required property var slideshow
    required property var session
    readonly property bool running: Boolean(slideshow.state)
    readonly property bool paused: slideshow.state === "paused"
    signal startRequested(string seconds, string resume)
    signal controlRequested(string action)
    signal progressRequested(var session)

    function playbackMessage(): string {
        switch (slideshow.state) {
        case "pausing": return qsTr("Pausing…")
        case "paused": return qsTr("Paused")
        case "stopping": return qsTr("Stopping…")
        case "downloading": return qsTr("Downloading photo…")
        case "saving": return qsTr("Saving slide…")
        default: return qsTr("Playing")
        }
    }

    leftPadding: 24
    rightPadding: 24

    RowLayout {
        anchors.fill: parent
        spacing: 12

        Label {
            id: intervalLabel
            visible: root.qualified && !root.running && !root.canResume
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

        ShellButton {
            objectName: "startSlideshowButton"
            visible: !root.running && !root.canResume
            text: qsTr("Start slideshow")
            highlighted: true
            enabled: root.qualified && root.canStart && intervalField.validSeconds
            onClicked: root.startRequested(intervalField.text, "")
        }

        ShellButton {
            objectName: "pauseSlideshowButton"
            visible: root.running && !root.paused
            enabled: ["playing", "saving", "downloading"].includes(root.slideshow.state)
            text: qsTr("Pause slideshow")
            onClicked: root.controlRequested("pause")
        }

        ShellButton {
            objectName: "resumeSlideshowButton"
            visible: root.canResume || root.running && root.paused
            enabled: root.qualified
            text: qsTr("Resume slideshow")
            onClicked: {
                if (root.running)
                    root.controlRequested("resume")
                else
                    root.startRequested("15", root.resumeSession)
            }
        }

        ShellButton {
            objectName: "stopSlideshowButton"
            visible: root.running
            enabled: root.slideshow.state !== "stopping"
            text: qsTr("Stop slideshow")
            onClicked: root.controlRequested("stop")
        }

        ShellButton {
            visible: !root.running && root.session?.kind === "update"
            text: qsTr("View progress")
            onClicked: root.progressRequested(root.session)
        }

        Label {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: !root.qualified ? qsTr("Automatic updates are unavailable while live Google Photos playback is being verified.")
                : root.running ? qsTr("%1 · %L2 seconds · %L3 saved").arg(root.playbackMessage()).arg(root.slideshow.seconds).arg(root.session?.updateProgress?.processed ?? 0)
                : intervalLabel.visible && !intervalField.validSeconds ? qsTr("Enter a positive whole number of seconds.")
                : ""
        }
    }
}
