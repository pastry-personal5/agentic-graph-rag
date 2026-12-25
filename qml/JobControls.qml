pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// The commands that a job accepts now.
GridLayout {
    id: root

    required property var job
    property bool available: true
    /// The buttons wrap to fit this width.
    property real room: 560
    /// The list row these controls belong to, if any.
    property Item actionRow: null
    readonly property bool hasFocus: buttons.some(button => button.activeFocus)
    readonly property list<ShellButton> buttons: [stop, resume, choose, cancel]
    signal commandRequested(string command, var job)
    /// The focused control disappeared and no other is left.
    signal focusLeft()

    function focusFirst(): bool {
        const next = buttons.find(button => button.visible && button.enabled)
        next?.forceActiveFocus()
        return next !== undefined
    }

    // Hide and show together, so focus can move before it is lost.
    function sync(): void {
        const actions = job?.actions ?? {}
        const shown = [actions.stop, actions.resume || job?.state === "stopped", actions.choose, actions.cancel]
        const focused = buttons.findIndex(button => button.activeFocus)
        // Update sessions resume from their saved item in the browser, not the queue.
        resume.allowed = (actions.resume ?? false) && job?.kind !== "update"
        const usable = index => shown[index] && (index !== 1 || resume.allowed)
        buttons.forEach((button, index) => {
            if (shown[index])
                button.visible = true
        })
        if (focused >= 0 && !usable(focused)) {
            const next = buttons.findIndex((button, index) => usable(index))
            if (next >= 0)
                buttons[next].forceActiveFocus()
            else
                focusLeft()
        }
        buttons.forEach((button, index) => button.visible = shown[index] ?? false)
    }

    JobText { id: words }

    function label(action: string): string {
        if (job?.kind === "remove")
            return qsTr("%1, removal from library").arg(action)
        if (job?.kind === "concepts")
            return qsTr("%1, organizing labels").arg(action)
        if (job?.kind === "index")
            return qsTr("%1, indexing for %2").arg(action).arg(GoogleAccounts.display(job.account) || qsTr("All accounts"))
        if (job?.kind === "analyze")
            return qsTr("%1, analysis for %2").arg(action).arg(GoogleAccounts.display(job.account) || qsTr("All accounts"))
        if (job?.kind === "review")
            return qsTr("%1, review for %2").arg(action).arg(words.subject(job))
        return job?.kind === "update" ? qsTr("%1, update for %2").arg(action).arg(GoogleAccounts.display(job.account))
            : qsTr("%1, import for %2").arg(action).arg(GoogleAccounts.display(job?.account))
    }

    columns: Math.max(1, Math.min(4, Math.floor(room / 140)))
    columnSpacing: 8
    rowSpacing: 8
    onJobChanged: sync()
    Component.onCompleted: sync()

    ShellButton {
        id: stop
        objectName: "stopButton"
        text: qsTr("Stop")
        enabled: root.available
        Accessible.name: root.label(text)
        onClicked: root.commandRequested("stop_job", root.job)
    }
    ShellButton {
        id: resume
        property bool allowed: false
        objectName: "resumeButton"
        text: qsTr("Resume")
        enabled: root.available && allowed
        Accessible.name: root.label(text)
        onClicked: root.commandRequested("resume_job", root.job)
    }
    ShellButton {
        id: choose
        objectName: "replaceExportButton"
        actionId: "replace_export"
        actionRow: root.actionRow
        text: qsTr("Choose Export…")
        enabled: root.available
        Accessible.name: root.label(text)
        onClicked: root.commandRequested("replace_export", root.job)
    }
    ShellButton {
        id: cancel
        objectName: "cancelJobButton"
        text: qsTr("Cancel job…")
        enabled: root.available
        Accessible.name: root.label(text)
        onClicked: root.commandRequested("cancel_job", root.job)
    }
}
