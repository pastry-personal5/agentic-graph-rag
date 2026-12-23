pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

DetailCard {
    id: root

    required property string jobId
    property bool review: false
    required property var page
    required property real count
    readonly property var rows: page.rows ?? []
    readonly property bool hasProblems: count > 0 || rows.length > 0
    property var selectedIssue: null

    signal moreRequested()

    onJobIdChanged: selectedIssue = null
    onVisibleChanged: if (!visible) selectedIssue = null
    onRowsChanged: problemRows.sync(rows)
    Component.onCompleted: problemRows.sync(rows)

    function restoreProblemFocus(issue: var): void {
        Qt.callLater(() => {
            if (!root.visible || root.jobId !== issue.jobId || root.selectedIssue)
                return
            list.contentY = issue.scroll
            list.returnToBounds()
            const index = root.rows.findIndex(row => row.id === issue.id)
            if (index >= 0 && issue.invoker?.visible) {
                issue.invoker.forceActiveFocus()
                return
            }
            if (index >= 0) {
                list.positionViewAtIndex(index, ListView.Contain)
                list.forceLayout()
            }
            const row = index >= 0 ? (list.itemAtIndex(index) as ProblemRow) : null
            if (row)
                row.focusDetails()
            else
                list.forceActiveFocus()
        })
    }

    JobText { id: words }

    function failure(cause: var, detailed: bool): string {
        return review ? words.reviewFailure(cause, detailed) : words.analysisFailure(cause, detailed)
    }
    JobRows { id: problemRows }

    contentItem: ColumnLayout {
        Label {
            text: root.count > 0 ? qsTr("Problems (%L1)").arg(root.count) : qsTr("Problems")
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        ListView {
            id: list
            objectName: "analysisProblemsList"
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 240)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            activeFocusOnTab: count > 0
            Accessible.role: Accessible.List
            Accessible.name: root.review ? qsTr("Review problems") : qsTr("Analysis problems")
            model: problemRows
            ScrollBar.vertical: ScrollBar {}
            delegate: ProblemRow {
                width: Math.max(0, list.width - 16)
            }
        }

        Label {
            Layout.fillWidth: true
            visible: list.count === 0 || Boolean(root.page.error)
            text: root.page.error ? qsTr("The problems could not be loaded.")
                : root.page.loading ? qsTr("Loading problems…") : qsTr("No item details are available.")
            wrapMode: Text.WordWrap
        }

        ShellButton {
            objectName: "moreAnalysisProblems"
            visible: Boolean(root.page.error || (list.count > 0 && (root.page.more || root.page.loading)))
            enabled: !root.page.loading
            text: root.page.error ? qsTr("Retry problems")
                : root.page.loading ? qsTr("Loading more…") : qsTr("Show more")
            onClicked: root.moreRequested()
        }
    }

    component ProblemRow: RowLayout {
        id: row
        required property string rowId
        required property string json
        readonly property var issue: JSON.parse(json)
        readonly property string itemTitle: issue.path || qsTr("Untitled item")
        spacing: 12

        function focusDetails(): void {
            details.forceActiveFocus()
        }

        ColumnLayout {
            Layout.fillWidth: true
            Label {
                Layout.fillWidth: true
                text: row.itemTitle
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
            }
            Label {
                Layout.fillWidth: true
                text: root.failure(row.issue.cause ?? row.issue.code, false)
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                color: palette.placeholderText
            }
        }

        ShellButton {
            id: details
            objectName: "analysisFailure-" + row.rowId
            text: qsTr("View details")
            Accessible.name: qsTr("View failure details for %1").arg(row.itemTitle)
            onClicked: root.selectedIssue = {id: row.rowId, jobId: root.jobId,
                itemTitle: row.itemTitle, cause: row.issue.cause ?? row.issue.code, scroll: list.contentY, invoker: details}
        }
    }

    Loader {
        active: root.selectedIssue !== null
        onLoaded: (item as Dialog).open()
        sourceComponent: Dialog {
            id: dialog
            objectName: "analysisFailureDetails"
            parent: root.Overlay.overlay
            anchors.centerIn: parent
            width: Math.max(0, Math.min(520, (parent?.width ?? 560) - 40))
            palette: root.palette
            padding: 16
            modal: true
            focus: true
            closePolicy: Popup.CloseOnEscape
            title: qsTr("Failure details")
            standardButtons: Dialog.Close

            onClosed: {
                const issue = root.selectedIssue
                root.selectedIssue = null
                if (issue)
                    root.restoreProblemFocus(issue)
            }

            contentItem: ScrollView {
                id: body
                contentWidth: availableWidth
                implicitHeight: Math.min(detailsBody.implicitHeight, 240)
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                ColumnLayout {
                    id: detailsBody
                    width: body.availableWidth
                    spacing: 8
                    Label {
                        objectName: "analysisFailureItem"
                        Layout.fillWidth: true
                        font.weight: Font.DemiBold
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        text: root.selectedIssue?.itemTitle ?? ""
                    }
                    Label {
                        objectName: "analysisFailureExplanation"
                        Layout.fillWidth: true
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        text: root.selectedIssue ? root.failure(root.selectedIssue.cause, true) : ""
                    }
                }
            }
        }
    }
}
