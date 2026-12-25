import QtQuick
import QtQuick.Controls.Fusion
import "google-accounts.js" as GoogleAccounts

/// Confirms ending one job. It keeps the job it was opened for.
Dialog {
    id: root

    /// The current row for that job, or null once it has settled.
    property var job: null
    readonly property bool cancelable: job?.actions?.cancel ?? false
    property string jobId: ""
    property string account: ""
    signal cancelConfirmed(var job)

    function ask(row: var): void {
        jobId = row.id
        account = row.account
        open()
    }

    onCancelableChanged: {
        if (visible && !cancelable)
            close()
    }
    onOpened: keepButton.forceActiveFocus()
    onAccepted: {
        if (cancelable)
            cancelConfirmed(job)
    }

    objectName: "jobCancelSheet"
    parent: Overlay.overlay
    x: Math.round((parent.width - width) / 2)
    y: 64
    width: 440
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    title: qsTr("Cancel this job?")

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
        text: root.job?.kind === "index"
            ? qsTr("The index job for %1 will end and cannot be resumed. Indexed photos stay indexed.")
                .arg(GoogleAccounts.display(root.account) || qsTr("All accounts"))
            : root.job?.kind === "review"
            ? qsTr("The review will end and cannot be resumed. Changes it has already saved stay, and you can undo them.")
            : root.job?.kind === "concepts"
            ? qsTr("Organizing labels will end and cannot be resumed. The concepts found so far are saved.")
            : qsTr("The import for %1 will end and cannot be resumed. Everything it has already saved stays in the library.")
                .arg(GoogleAccounts.display(root.account))
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
    }

    footer: DialogButtonBox {
        background: null
        padding: 12

        ShellButton {
            id: keepButton
            objectName: "keepJobButton"
            text: qsTr("Keep job")
            highlighted: true
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
        }
        ShellButton {
            objectName: "confirmCancelJob"
            text: qsTr("Cancel job")
            DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
        }
    }
}
