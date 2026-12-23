import QtQuick
import QtQuick.Controls.Fusion

/// Confirms undoing every change of one review.
Dialog {
    id: root

    property string jobId: ""
    property real count: 0
    signal undoConfirmed(string job)

    function ask(job: var): void {
        jobId = job.id
        count = job.analysisProgress?.triples ?? 0
        open()
    }

    onOpened: keepButton.forceActiveFocus()
    onAccepted: undoConfirmed(jobId)

    objectName: "reviewUndoSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 440
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: qsTr("Undo all changes?")

    padding: 20
    background: Rectangle {
        radius: 14
        color: root.palette.alternateBase
        border.color: root.palette.mid
    }

    header: Label {
        text: root.title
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
        text: qsTr("This review made %L1 changes. Undoing restores the earlier triples and keeps them through later analyses and reviews. Newer edits are kept.")
            .arg(root.count)
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
    }

    footer: DialogButtonBox {
        background: null
        padding: 12

        ShellButton {
            id: keepButton
            objectName: "keepReviewChanges"
            text: qsTr("Keep changes")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        ShellButton {
            objectName: "confirmUndoReview"
            text: qsTr("Undo all changes")
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
