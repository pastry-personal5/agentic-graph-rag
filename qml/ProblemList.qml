pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Unresolved job problems, in a column inside the Problems tab.
ColumnLayout {
    id: root

    required property var problems
    signal commandRequested(string command, var job)

    onProblemsChanged: rows.sync(problems)
    Component.onCompleted: rows.sync(problems)
    spacing: 0

    JobText { id: words }

    Repeater {
        model: JobRows { id: rows }

        delegate: RowLayout {
            id: row

            required property string rowId
            required property string json
            readonly property var problem: JSON.parse(json)
            readonly property var job: problem.job ?? null

            objectName: "problem-" + rowId
            Layout.fillWidth: true
            Layout.topMargin: 12
            spacing: 12
            Accessible.role: Accessible.ListItem
            Accessible.name: (job ? words.title(job) + ", " : "") + words.problem(problem)

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                Label {
                    Layout.fillWidth: true
                    visible: row.job !== null
                    text: row.job ? words.title(row.job) + " · " + words.state(row.job) : ""
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    text: words.problem(row.problem)
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                }
            }

            ShellButton {
                objectName: "resolveCorrectionMerge"
                actionId: "resolve_correction_merge"
                actionRow: row
                visible: row.job?.reason === "correction_conflict"
                text: qsTr("Resolve corrections…")
                onClicked: root.commandRequested("resolve_correction_merge", row.job)
            }

            ShellButton {
                objectName: "viewProblemButton"
                actionId: "view_progress"
                actionRow: row
                visible: row.job !== null
                text: qsTr("View progress")
                Accessible.name: row.job ? qsTr("%1, %2").arg(text).arg(words.title(row.job)) : text
                onClicked: root.commandRequested("view_progress", row.job)
            }
        }
    }
}
