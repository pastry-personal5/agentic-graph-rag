pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Unresolved job problems, in a column inside the Problems tab.
RowList {
    id: root

    required property var problems
    signal commandRequested(string command, var job)

    onProblemsChanged: rows.sync(problems)
    Component.onCompleted: rows.sync(problems)
    objectName: "problemList"
    Accessible.name: qsTr("Problems")
    model: JobRows { id: rows }

    JobText { id: words }

    delegate: ActionRow {
        id: row

        required property string rowId
        required property string json
        readonly property var problem: JSON.parse(json)
        readonly property var job: problem.job ?? null

        objectName: "problem-" + rowId
        topPadding: 6
        bottomPadding: 6
        leftInset: -8
        rightInset: -8
        Accessible.name: (job ? words.title(job) + ", " : "") + words.problem(problem)

        contentItem: RowLayout {
            spacing: 12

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
