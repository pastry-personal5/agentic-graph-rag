pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

/// **Confirm moves and copies** for the items of a finished import or update.
Item {
    id: root

    required property var controller
    required property string jobId
    /// Why the library doesn't accept decisions now.
    property string unavailable: ""
    /// The selection and scroll position, which outlive this screen.
    property var place: ({})
    signal backRequested()
    signal placeSaved(var place)

    readonly property var review: JSON.parse(controller.transfers)
    readonly property bool decided: review.decided === true
    readonly property var progress: review.progress ?? null
    readonly property bool canDecide: unavailable === "" && progress === null && !review.freezing
    readonly property var otherAccounts: [{id: "", address: qsTr("All other accounts")}]
        .concat(GoogleAccounts.displayRows(review.accounts ?? []))
    readonly property string account: GoogleAccounts.display(review.account ?? "")
    readonly property string otherAccount: otherAccounts.find(row => row.id === (review.other ?? ""))?.address ?? ""
    readonly property var chosen: rows.filter(row => selected[keyOf(row)]).map(keyOf)
    readonly property bool confirmationOpen: (sheetLoader.item as Dialog)?.visible ?? false
    property var rows: []
    property var selected: ({})
    property bool restoring: false

    objectName: "transferConfirmation"

    function keyOf(row: var): string {
        return row.key ?? row.id
    }

    function selectable(row: var): bool {
        return !row.matches || row.matches[0]?.clear === true
    }

    function choose(key: string, chosen: bool): void {
        const next = Object.assign({}, selected)
        if (chosen)
            next[key] = true
        else
            delete next[key]
        selected = next
        savePlace()
    }

    function focusFirst(): void {
        back.forceActiveFocus()
    }

    /// The first row in view, or null before the list has a size.
    function anchor(): var {
        const top = list.contentY + 1
        // The top edge can fall between two rows.
        const index = Math.max(list.indexAt(4, top), list.indexAt(4, top + list.spacing))
        const item = list.itemAtIndex(index)
        return item ? {key: keyOf(rows[index]), index: index, offset: list.contentY - item.y} : null
    }

    function savePlace(): void {
        const first = restoring || rows.length === 0 ? null : anchor()
        if (first)
            placeSaved({job: jobId, decided: decided, selected: selected, anchor: first})
    }

    /// Show new rows without moving the ones the owner is looking at.
    function updateRows(): void {
        const sameList = place.job === jobId && place.decided === decided
        const keep = rows.length > 0 ? anchor() : sameList ? place.anchor : null
        const shown = rows.length === 0 && sameList ? place.selected ?? {} : selected
        const data = JSON.parse(controller.transferRows)
        restoring = true
        rows = decided ? data.decisions : data.pairs
        const left = {}
        for (const row of rows)
            if (shown[keyOf(row)] && selectable(row))
                left[keyOf(row)] = true
        // An empty list is still loading, so its selection can come back.
        selected = rows.length > 0 ? left : shown
        list.forceLayout()
        if (keep && rows.length > 0) {
            const found = rows.findIndex(row => keyOf(row) === keep.key)
            const index = found >= 0 ? found : Math.min(keep.index, rows.length - 1)
            list.positionViewAtIndex(index, ListView.Beginning)
            list.forceLayout()
            const item = list.itemAtIndex(index)
            if (item && found >= 0)
                list.contentY = Math.max(list.originY, Math.min(item.y + keep.offset,
                    Math.max(list.originY, list.originY + list.contentHeight - list.height)))
        }
        restoring = false
        savePlace()
    }

    function showDecided(show: bool): void {
        if (show === decided)
            return
        rows = []
        selected = {}
        placeSaved({})
        controller.showDecided(show)
        updateRows()
    }

    function changeView(other: string, incoming: bool): void {
        rows = []
        selected = {}
        placeSaved({})
        controller.setTransferView(other, incoming)
    }

    function reasonText(evidence: string): string {
        switch (evidence) {
        case "identical": return qsTr("Both accounts hold the same file.")
        case "bytes": return qsTr("The stored files are identical.")
        case "details": return qsTr("The filenames, dimensions and capture times match.")
        case "resized": return qsTr("The filenames and capture times match. The size differs.")
        case "reshaped": return qsTr("The filenames and capture times match. The shape differs or is unknown.")
        default: return qsTr("The capture times and shapes match. The filenames differ or are unknown.")
        }
    }

    function resultText(result: var): string {
        if (!result)
            return ""
        const parts = [result.undo ? qsTr("%L1 undone").arg(result.recorded) : qsTr("%L1 recorded").arg(result.recorded)]
        if (result.skipped > 0)
            parts.push(qsTr("%L1 skipped because the library changed").arg(result.skipped))
        if (result.left > 0)
            parts.push(qsTr("%L1 not processed because you stopped").arg(result.left))
        return parts.join(" · ")
    }

    function emptyText(): string {
        if (review.status === "error")
            return ""
        if (review.status === "missing")
            return qsTr("This import or update has no finished items to compare.")
        if (review.status !== "ready")
            return qsTr("Looking for possible moves and copies…")
        if (decided)
            return review.decidedTotal === null ? qsTr("Loading decisions…") : qsTr("No decisions for these accounts.")
        if (review.others === 0)
            return qsTr("There is no other imported account to compare.")
        return review.counted && review.total === 0 ? qsTr("No possible moves or copies found.")
            : qsTr("Looking for possible moves and copies…")
    }

    Component.onCompleted: {
        controller.openTransfers(jobId)
        updateRows()
    }

    Connections {
        target: root.controller
        function onTransferRowsChanged(): void { root.updateRows() }
    }

    Loader {
        id: sheetLoader
        active: Boolean(root.review.sheet)
        onLoaded: (item as TransferConfirmationSheet).open()
        sourceComponent: TransferConfirmationSheet {
            batch: root.review.sheet ?? ({undo: false, count: 0, corrected: 0})
            from: root.review.incoming ? root.otherAccount : root.account
            to: root.review.incoming ? root.account : root.otherAccount
            onDecided: decision => {
                list.forceActiveFocus()
                root.controller.confirmTransfers(decision)
            }
            onCanceled: {
                list.forceActiveFocus()
                root.controller.cancelTransfers()
            }
        }
    }

    component AccountChoice: ComboBox {
        id: choice

        Layout.fillWidth: true
        Layout.maximumWidth: 280
        implicitHeight: 36
        leftPadding: 12
        rightPadding: 28
        model: root.otherAccounts
        textRole: "address"
        valueRole: "id"
        currentIndex: Math.max(0, root.otherAccounts.findIndex(row => row.id === (root.review.other ?? "")))
        enabled: root.review.status === "ready" && root.progress === null
        onActivated: root.changeView(currentValue, root.review.incoming)
        contentItem: Label {
            text: choice.displayText
            textFormat: Text.PlainText
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
        background: Rectangle {
            radius: 8
            color: choice.down || choice.hovered ? choice.palette.dark : choice.palette.button
            border.width: choice.activeFocus ? 2 : 1
            border.color: choice.activeFocus ? choice.palette.accent : choice.palette.mid
        }
    }

    component AccountName: Label {
        Layout.fillWidth: true
        Layout.maximumWidth: Math.ceil(implicitWidth)
        text: root.account
        textFormat: Text.PlainText
        elide: Text.ElideMiddle
        font.weight: Font.DemiBold
    }

    component ListTab: TabButton {
        id: tab

        width: implicitWidth + 24
        implicitHeight: 34
        contentItem: Label {
            text: tab.text
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            font.weight: tab.checked ? Font.DemiBold : Font.Normal
        }
        background: Rectangle {
            radius: 7
            color: tab.checked ? tab.palette.highlight : "transparent"
            border.width: tab.activeFocus ? 2 : 0
            border.color: tab.palette.accent
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 20
        anchors.leftMargin: 24
        anchors.rightMargin: 24
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Label {
                Layout.fillWidth: true
                text: qsTr("Confirm moves and copies")
                wrapMode: Text.WordWrap
                font.pixelSize: 24
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            ShellButton {
                id: back
                objectName: "transferBack"
                text: qsTr("Back to progress")
                onClicked: root.backRequested()
            }
        }

        Label {
            Layout.fillWidth: true
            text: qsTr("Record what you already moved or copied in Google Photos. Nothing changes there.")
            wrapMode: Text.WordWrap
            color: palette.placeholderText
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10

            Label { text: qsTr("From") }
            AccountChoice {
                objectName: "transferFrom"
                visible: root.review.incoming === true
                Accessible.name: qsTr("From account")
            }
            AccountName { visible: !root.review.incoming }
            Label { text: qsTr("To") }
            AccountChoice {
                objectName: "transferTo"
                visible: !root.review.incoming
                Accessible.name: qsTr("To account")
            }
            AccountName { visible: root.review.incoming === true }
            ShellButton {
                objectName: "swapTransferAccounts"
                text: qsTr("Swap")
                Accessible.name: qsTr("Swap accounts")
                enabled: root.review.status === "ready" && root.progress === null
                onClicked: root.changeView(root.review.other ?? "", !root.review.incoming)
            }
            Item { Layout.fillWidth: true }
        }

        Flow {
            Layout.fillWidth: true
            spacing: 10

            TabBar {
                id: tabs
                background: null
                spacing: 4
                currentIndex: root.decided ? 1 : 0

                ListTab {
                    objectName: "transfersToReview"
                    text: qsTr("To review")
                    onClicked: root.showDecided(false)
                }
                ListTab {
                    objectName: "transfersDecided"
                    text: qsTr("Decided")
                    onClicked: root.showDecided(true)
                }
            }
            Label {
                objectName: "transferCounts"
                height: 34
                verticalAlignment: Text.AlignVCenter
                visible: root.review.status === "ready"
                text: root.decided ? (root.review.decidedTotal === null ? "" : qsTr("Decisions: %L1").arg(root.review.decidedTotal))
                    : (root.review.counted ? qsTr("Items with matches: %L1 · Clear: %L2") : qsTr("Items with matches so far: %L1 · Clear: %L2"))
                        .arg(root.review.total ?? 0).arg(root.review.clear ?? 0)
            }
            ShellButton {
                objectName: "confirmSelectedTransfers"
                visible: !root.decided
                enabled: root.canDecide && root.chosen.length > 0
                text: qsTr("Confirm selected…")
                onClicked: root.controller.prepareTransfers(JSON.stringify(root.chosen))
            }
            ShellButton {
                objectName: "confirmClearTransfers"
                visible: !root.decided
                // The total includes matches that aren't in the list yet.
                enabled: root.canDecide && root.review.counted === true && root.review.clear > 0
                actionId: "confirm_clear_transfers"
                text: qsTr("Confirm all clear matches…")
                onClicked: root.controller.prepareTransfers("null")
            }
            ShellButton {
                objectName: "undoSelectedTransfers"
                actionId: "undo_transfer"
                visible: root.decided
                enabled: root.canDecide && root.chosen.length > 0
                text: qsTr("Undo selected…")
                onClicked: root.controller.prepareUndo(JSON.stringify(root.chosen))
            }
            ShellButton {
                objectName: "undoAllTransfers"
                visible: root.decided
                enabled: root.canDecide && root.review.decidedTotal > 0
                text: qsTr("Undo all…")
                onClicked: root.controller.prepareUndo("null")
            }
        }

        Label {
            objectName: "transferUnavailable"
            Layout.fillWidth: true
            visible: root.unavailable !== ""
            text: root.unavailable
            wrapMode: Text.WordWrap
            color: "#f0cb93"
        }

        RowLayout {
            Layout.fillWidth: true
            visible: root.review.status === "error"
            spacing: 10

            Label {
                objectName: "transferError"
                Layout.fillWidth: true
                text: root.progress ? qsTr("The library could not confirm the change. Trying again never records a decision twice.")
                    : qsTr("The possible moves and copies could not be read.")
                wrapMode: Text.WordWrap
                color: "#f0cb93"
            }
            ShellButton {
                objectName: "retryTransfers"
                text: qsTr("Try again")
                onClicked: root.controller.retryTransfers()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: root.progress !== null && !root.progress.single
            spacing: 10

            Label {
                objectName: "transferProgress"
                text: root.progress?.stopping ? qsTr("Stopping…")
                    : (root.progress?.undo ? qsTr("Undoing: %L1 of %L2") : qsTr("Recording: %L1 of %L2"))
                        .arg(root.progress?.done ?? 0).arg(root.progress?.total ?? 0)
            }
            ProgressBar {
                Layout.fillWidth: true
                value: root.progress ? root.progress.done / root.progress.total : 0
                Accessible.name: qsTr("Decisions processed")
            }
            ShellButton {
                objectName: "stopTransfers"
                text: qsTr("Stop")
                enabled: !root.progress?.stopping
                onClicked: root.controller.stopTransfers()
            }
        }

        Label {
            objectName: "transferResult"
            Layout.fillWidth: true
            visible: text !== ""
            text: root.resultText(root.review.result)
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.StatusBar
            Accessible.name: text
        }

        ListView {
            id: list
            objectName: "transferList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 12
            model: root.rows
            boundsBehavior: Flickable.StopAtBounds
            activeFocusOnTab: count > 0 || activeFocus
            Accessible.role: Accessible.List
            Accessible.name: root.decided ? qsTr("Decided moves and copies") : qsTr("Possible moves and copies")
            ScrollBar.vertical: ScrollBar {}
            Keys.onUpPressed: flick(0, 700)
            Keys.onDownPressed: flick(0, -700)
            onMovementEnded: root.savePlace()
            onContentYChanged: if (!moving) root.savePlace()

            delegate: DetailCard {
                id: card

                required property var modelData
                required property int index
                // A row outlives a change of list for a moment, so it reads only its own data.
                readonly property string key: root.keyOf(modelData)

                objectName: "transfer-" + key
                width: ListView.view.width - 14
                Accessible.role: Accessible.ListItem

                contentItem: ColumnLayout {
                    spacing: 12

                    Loader {
                        Layout.fillWidth: true
                        active: !card.modelData.matches
                        visible: active
                        sourceComponent: TransferDecision {
                            decision: card.modelData
                            selected: root.selected[card.key] === true
                            available: root.canDecide
                            onSelectionRequested: chosen => root.choose(card.key, chosen)
                            onUndoRequested: root.controller.undoTransfer(card.key)
                        }
                    }

                    Repeater {
                        model: card.modelData.matches ?? []

                        delegate: TransferPair {
                            required property var modelData
                            required property int index

                            Layout.fillWidth: true
                            match: modelData
                            source: root.review.incoming ? modelData.other : card.modelData.item
                            destination: root.review.incoming ? card.modelData.item : modelData.other
                            reason: root.reasonText(modelData.evidence)
                            several: card.modelData.matches.length > 1
                            selected: root.selected[card.key] === true
                            available: root.canDecide
                            onSelectionRequested: chosen => root.choose(card.key, chosen)
                            onDecided: decision => root.controller.decideTransfer(card.modelData.id,
                                modelData.other.id, modelData.other.accountId, decision)
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: card.modelData.more === true
                        text: qsTr("This item has more matches. The closest %L1 are shown.").arg(card.modelData.matches?.length ?? 0)
                        wrapMode: Text.WordWrap
                        color: palette.placeholderText
                    }
                }
            }

            footer: Item {
                width: ListView.view.width
                height: more.visible ? more.height + 24 : 12

                ShellButton {
                    id: more
                    objectName: "moreTransfers"
                    y: 12
                    visible: root.rows.length > 0 && (root.decided ? root.review.decidedMore : root.review.more) === true
                    text: qsTr("Show more")
                    onClicked: root.controller.moreTransfers()
                }
            }

            Label {
                objectName: "transferEmpty"
                anchors.centerIn: parent
                width: parent.width - 40
                visible: list.count === 0
                text: root.emptyText()
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: palette.placeholderText
            }
        }
    }
}
