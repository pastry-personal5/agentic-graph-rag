pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

Dialog {
    id: root

    required property var currentJob
    property var target: null
    readonly property bool canContinue: target !== null && currentJob?.kind === "import"
        && currentJob.id === target.id && currentJob.state === "stopped" && currentJob.generation === target.generation
        && currentJob.reason === target.reason && (target.reason?.startsWith("place_") ?? false)
    signal skipConfirmed(var job)

    function ask(job: var): void {
        target = job
        if (canContinue)
            open()
    }

    objectName: "capturePlaceSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 500
    padding: 20
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: qsTr("Continue without capture places?")
    onOpened: keepStopped.forceActiveFocus()
    onCanContinueChanged: if (visible && !canContinue) close()
    onAccepted: if (canContinue) skipConfirmed(target)

    background: Rectangle {
        radius: 14
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }

    contentItem: Label {
        text: qsTr("This import will skip the pending and remaining capture-place lookups. It will keep the places and descriptions it already saved.")
        wrapMode: Text.WordWrap
    }

    footer: DialogButtonBox {
        background: null
        padding: 12

        ShellButton {
            id: keepStopped
            objectName: "stopAndResumeLaterButton"
            text: qsTr("Stop and resume later")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        ShellButton {
            objectName: "confirmContinueWithoutCapturePlaces"
            text: qsTr("Continue without capture places")
            enabled: root.canContinue
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
