pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

/// What a review changed, newest first, with undo.
DetailCard {
    id: root
    objectName: "reviewChanges"

    required property var job
    required property var changes
    required property bool available
    required property bool canUndoAll
    required property bool showUndoAll
    readonly property bool current: changes.job === job?.id
    readonly property var undo: changes.undo?.job === job?.id ? changes.undo : null
    readonly property bool undoing: changes.undo?.state === "running"
    /// The change that Browse or Traverse asked for.
    readonly property var shown: changes.shown?.job === job?.id ? changes.shown : null
    signal undoAllRequested()
    signal undoRequested(string change)
    signal kindRequested(string kind)
    signal moreRequested()
    signal dismissed()
    signal browseRequested(string media)

    readonly property var rows: current ? changes.rows ?? [] : []
    onRowsChanged: update()
    Component.onCompleted: update()

    /// Rows arrive above the ones being read, so keep the top row in place.
    function update(): void {
        const index = list.contentY > list.originY + 1 ? list.indexAt(2, list.contentY + 1) : -1
        const top = index < 0 ? "" : changeRows.get(index).rowId
        const offset = index < 0 ? 0 : list.contentY - (list.itemAtIndex(index)?.y ?? list.contentY)
        changeRows.sync(rows)
        if (top === "")
            return
        const now = rows.findIndex(row => row.id === top)
        if (now < 0)
            return
        list.forceLayout()
        list.positionViewAtIndex(now, ListView.Beginning)
        list.contentY += offset
        list.returnToBounds()
    }

    JobText { id: words }
    JobRows { id: changeRows }

    contentItem: ColumnLayout {
        spacing: 10

        RowLayout {
            Layout.fillWidth: true

            Label {
                Layout.fillWidth: true
                text: qsTr("Changes (%L1)").arg(root.job?.analysisProgress?.triples ?? 0)
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            ComboBox {
                id: kind
                objectName: "reviewChangeKind"
                Layout.preferredWidth: 190
                visible: (root.job?.analysisProgress?.triples ?? 0) > 0
                textRole: "text"
                valueRole: "value"
                model: [{value: "", text: qsTr("All changes")}]
                    .concat(words.reviewKinds.map(kind => ({value: kind, text: words.reviewKind(kind)})))
                currentIndex: root.current ? Math.max(0, words.reviewKinds.indexOf(root.changes.kind) + 1) : 0
                Accessible.name: qsTr("Kind of change")
                onActivated: root.kindRequested(String(currentValue))
            }
            ShellButton {
                objectName: "undoAllReviewChanges"
                actionId: "undo_review"
                visible: root.showUndoAll
                enabled: root.canUndoAll
                text: qsTr("Undo all changes…")
                onClicked: root.undoAllRequested()
            }
        }

        Label {
            objectName: "reviewUndoStatus"
            Layout.fillWidth: true
            visible: text !== ""
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.StaticText
            text: !root.undo ? ""
                : root.undo.state === "failed" ? qsTr("The library did not confirm the undo. Try it again.")
                : root.undo.state === "running" && root.undo.change === "" ? qsTr("Undoing changes… %L1 undone").arg(root.undo.undone)
                : root.undo.state !== "done" ? ""
                : root.undo.change === "" ? qsTr("Changes undone: %L1. Triples kept because newer edits replaced them: %L2.")
                    .arg(root.undo.undone).arg(root.undo.skipped)
                : root.undo.undone > 0 && root.undo.skipped > 0
                    ? qsTr("Triples restored: %L1. Kept because newer edits replaced them: %L2.").arg(root.undo.restored).arg(root.undo.skipped)
                : root.undo.undone === 0 ? qsTr("A newer edit replaced this change, so nothing was undone.") : ""
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.shown !== null
            spacing: 6

            Label {
                text: qsTr("Selected change")
                font.weight: Font.DemiBold
            }
            Loader {
                Layout.fillWidth: true
                active: root.shown !== null
                sourceComponent: ChangeRow {
                    objectName: "reviewShownChange"
                    change: root.shown
                    expanded: true
                }
            }
            ShellButton {
                objectName: "dismissReviewChange"
                compact: true
                text: qsTr("Close")
                Accessible.name: qsTr("Close the selected change")
                onClicked: root.dismissed()
            }
        }

        ListView {
            id: list
            objectName: "reviewChangesList"
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 460)
            visible: count > 0
            clip: true
            spacing: 6
            boundsBehavior: Flickable.StopAtBounds
            activeFocusOnTab: count > 0 || activeFocus
            keyNavigationEnabled: true
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Review changes")
            model: changeRows
            ScrollBar.vertical: ScrollBar {}
            /// Rows that show their evidence, by change ID.
            property var open: ({})
            delegate: ChangeRow {
                id: entry
                required property string rowId
                required property string json
                objectName: "reviewChange-" + rowId
                width: Math.max(0, list.width - 16)
                change: JSON.parse(json)
                expanded: list.open[rowId] === true
                onExpandedRequested: value => list.open = Object.assign({}, list.open, {[entry.rowId]: value})
            }
        }

        Label {
            objectName: "reviewChangesState"
            Layout.fillWidth: true
            visible: list.count === 0 || root.changes.failed
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: root.changes.failed ? qsTr("The changes could not be loaded.")
                : !root.current || root.changes.loading ? qsTr("Loading changes…")
                : root.changes.kind !== "" ? qsTr("There are no changes of this kind.")
                : ["done", "canceled", "failed"].includes(root.job?.state) ? qsTr("This review made no changes.")
                : qsTr("Changes appear here as they are saved.")
        }

        ShellButton {
            objectName: "moreReviewChanges"
            visible: root.current && Boolean(root.changes.failed || root.changes.more)
            enabled: !root.changes.loading
            text: root.changes.failed ? qsTr("Retry changes") : qsTr("Show more")
            onClicked: root.moreRequested()
        }
    }

    component ChangeRow: ActionRow {
        id: row

        required property var change
        property bool expanded: false
        readonly property string itemName: change.title
            || (!change.media ? qsTr("Removed item")
                : change.media_kind === "video" ? qsTr("Untitled video") : qsTr("Untitled photo"))
        readonly property bool undoable: change.undone !== true && change.current > 0
        signal expandedRequested(bool value)

        padding: 10
        Accessible.name: words.reviewChange(change)
        background: Rectangle {
            radius: 8
            color: row.palette.base
            border.width: row.current ? 2 : 1
            border.color: row.current ? row.palette.accent : row.palette.mid
        }

        onUndoableChanged: {
            // The button is about to go. Stay on this row.
            if (!undoable && undoButton.activeFocus)
                details.forceActiveFocus()
        }

        contentItem: ColumnLayout {
            spacing: 4

            Label {
                Layout.fillWidth: true
                text: words.reviewChange(row.change)
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "reviewChangeItem"
                Layout.fillWidth: true
                text: [row.itemName,
                    row.change.predicate ? GraphLabels.relation(row.change.predicate) : "",
                    row.change.kind === "merged" ? qsTr("Items affected: %L1").arg(row.change.affected) : ""]
                    .filter(part => part !== "").join(" · ")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: palette.placeholderText
            }
            Label {
                Layout.fillWidth: true
                visible: Boolean(row.change.reason)
                text: row.change.reason ?? ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: row.expanded
                spacing: 4

                Repeater {
                    model: row.change.quotes ?? []
                    Label {
                        required property string modelData
                        Layout.fillWidth: true
                        text: qsTr("“%1”").arg(modelData)
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                }
                Label {
                    objectName: "reviewObservation"
                    Layout.fillWidth: true
                    visible: Boolean(row.change.observation)
                    text: row.change.offset
                        ? qsTr("Seen at %L1 s: %2").arg(Math.round(10 * row.change.offset[0] / row.change.offset[1]) / 10).arg(row.change.observation ?? "")
                        : qsTr("Seen in the image: %1").arg(row.change.observation ?? "")
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: palette.placeholderText
                }
            }

            Flow {
                Layout.fillWidth: true
                spacing: 6

                ShellButton {
                    id: details
                    objectName: "reviewChangeEvidence"
                    compact: true
                    text: row.expanded ? qsTr("Hide evidence") : qsTr("Show evidence")
                    Accessible.name: qsTr("%1, %2").arg(text).arg(words.reviewChange(row.change))
                    onClicked: {
                        const value = !row.expanded
                        row.expandedRequested(value)
                        if (row.expanded !== value)
                            row.expanded = value
                    }
                }
                ShellButton {
                    objectName: "reviewChangeBrowse"
                    visible: Boolean(row.change.media)
                    compact: true
                    text: qsTr("Show in Browse")
                    Accessible.name: qsTr("%1, %2").arg(text).arg(row.itemName)
                    onClicked: root.browseRequested(row.change.media)
                }
                ShellButton {
                    id: undoButton
                    objectName: "undoReviewChange"
                    actionId: "undo_review_change"
                    actionRow: row
                    visible: row.undoable
                    enabled: root.available && !root.undoing
                    compact: true
                    text: qsTr("Undo")
                    Accessible.name: qsTr("Undo, %1").arg(words.reviewChange(row.change))
                    onClicked: root.undoRequested(row.change.id)
                }
                Label {
                    objectName: "reviewChangeState"
                    visible: !row.undoable
                    height: details.height
                    verticalAlignment: Text.AlignVCenter
                    text: row.change.undone ? qsTr("Undone")
                        : row.change.replaced === "owner" ? qsTr("Can't be undone: an owner edit replaced it.")
                        : row.change.replaced === "review" ? qsTr("Can't be undone: a later review change replaced it.")
                        : row.change.replaced === "removed" ? qsTr("Can't be undone: an item it depends on was removed.")
                        : qsTr("Can't be undone: a newer analysis replaced it.")
                }
            }
        }
    }
}
