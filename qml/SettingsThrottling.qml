pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// How fast a job sends AI calls: the pause after each, and how many at once.
Pane {
    id: root

    required property var view
    required property var controller
    required property color mutedText
    required property color separatorColor

    readonly property string throttle: view.throttle ?? "0"
    readonly property bool auto: throttle === "auto"
    readonly property int parallelRequests: view.parallelRequests ?? 1
    /// The last seconds shown, restored when Seconds is chosen again after Auto.
    property string seconds: "0"
    // Compares throttle itself: auto may not have updated when this runs.
    onThrottleChanged: if (throttle !== "auto") seconds = throttle
    Component.onCompleted: if (throttle !== "auto") seconds = throttle

    Layout.fillWidth: true
    padding: 16
    background: Rectangle {
        radius: 10
        color: root.palette.base
        border.width: 1
        border.color: root.separatorColor
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 10

        Label {
            text: qsTr("Throttling")
            font.bold: true
            font.pixelSize: 15
            Accessible.role: Accessible.Heading
        }

        RowLayout {
            spacing: 10

            Label {
                id: intervalLabel
                text: qsTr("Sleep interval")
            }

            ComboBox {
                objectName: "throttleModeBox"
                Layout.preferredWidth: 140
                model: [qsTr("Auto"), qsTr("Seconds")]
                currentIndex: root.auto ? 0 : 1
                Accessible.name: intervalLabel.text
                onActivated: index => root.controller?.setThrottle(index === 0 ? "auto" : root.seconds)
            }

            ShellField {
                id: secondsField
                objectName: "throttleSecondsField"
                Layout.preferredWidth: 100
                visible: !root.auto
                text: root.seconds
                inputMethodHints: Qt.ImhDigitsOnly
                Accessible.name: qsTr("Sleep interval in seconds")
                onTextEdited: root.controller?.setThrottle(text)
            }
        }

        Label {
            objectName: "throttleError"
            Layout.fillWidth: true
            visible: text !== ""
            color: "#ff8a8a"
            wrapMode: Text.WordWrap
            text: root.view.throttleError === "throttle"
                ? qsTr("Enter a whole number of seconds from 0 to 3,600.")
                : root.view.throttleError === "save" ? qsTr("The sleep interval could not be saved.") : ""
        }

        Label {
            Layout.fillWidth: true
            text: root.auto
                ? qsTr("After each AI call for titles, descriptions, and analysis, a job sleeps for half the time the call took.")
                : qsTr("After each AI call for titles, descriptions, and analysis, a job sleeps for this many seconds. 0 turns throttling off.")
            color: root.mutedText
            wrapMode: Text.WordWrap
        }

        RowLayout {
            spacing: 10

            Label {
                id: parallelLabel
                text: qsTr("Parallel requests")
            }

            ComboBox {
                objectName: "parallelRequestsBox"
                Layout.preferredWidth: 100
                model: [1, 2, 3, 4]
                currentIndex: root.parallelRequests - 1
                Accessible.name: parallelLabel.text
                onActivated: index => {
                    root.controller?.setParallelRequests(index + 1)
                    // A failed save leaves the saved value unchanged.
                    currentIndex = Qt.binding(() => root.parallelRequests - 1)
                }
            }
        }

        Label {
            objectName: "parallelRequestsError"
            Layout.fillWidth: true
            visible: root.view.parallelRequestsFailed ?? false
            color: "#ff8a8a"
            wrapMode: Text.WordWrap
            text: qsTr("The number of parallel requests could not be saved.")
        }

        Label {
            Layout.fillWidth: true
            text: qsTr("How many AI calls a job sends at once for titles, descriptions, and analysis. The sleep interval applies to each one separately. A running import uses a change from its next batch. Analyze uses it the next time a job starts or resumes.")
            color: root.mutedText
            wrapMode: Text.WordWrap
        }
    }
}
