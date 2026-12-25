pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

ScrollView {
    id: root
    objectName: "reviewSetup"

    required property var setup
    required property int defaultLimit
    /// Exact items from Browse or Search. The filters are hidden while set.
    property var items: null
    property string selectedAccount: ""
    readonly property var pending: setup.pending ?? null
    readonly property bool selected: pending ? Boolean(pending.scope.items) : items !== null
    readonly property string account: pending?.scope?.account ?? selectedAccount
    readonly property bool all: pending ? pending.scope.all === true : allItems.checked
    readonly property bool datesValid: valid(from.text) && valid(to.text)
        && (from.text === "" || to.text === "" || from.text <= to.text)
    readonly property var scope: pending ? pending.scope : items !== null ? ({items: items})
        : ({account: account, all: all, from: from.text, to: to.text})
    // The keys are in the order that the controller returns them.
    readonly property string scopeText: JSON.stringify(scope)
    readonly property var estimate: setup.estimate ?? ({})
    readonly property var accounts: [{id: "", address: qsTr("All accounts")}].concat(estimate.accounts ?? [])
    /// The estimate belongs to an earlier choice until the controller answers.
    readonly property bool known: datesValid && JSON.stringify(setup.scope ?? null) === scopeText
        && typeof estimate.eligible === "number"
    readonly property real count: known ? estimate.eligible : -1
    readonly property real reviewable: known ? estimate.eligible - estimate.imageless : 0
    signal estimateRequested(string scope)
    signal startRequested(string scope, string limit)
    signal analyzeRequested()
    signal importRequested()
    signal filterRequested()

    contentWidth: availableWidth
    contentHeight: content.implicitHeight + 52
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    function valid(day: string): bool {
        if (day === "")
            return true
        if (!/^\d{4}-\d{2}-\d{2}$/.test(day))
            return false
        const date = new Date(day + "T00:00:00Z")
        return !isNaN(date.getTime()) && date.toISOString().slice(0, 10) === day
    }

    function focusFirst(): void {
        if (pending || selected)
            start.forceActiveFocus()
        else
            unreviewedItems.forceActiveFocus()
    }

    function requestEstimate(): void {
        if (datesValid)
            estimateRequested(scopeText)
    }

    onScopeTextChanged: Qt.callLater(requestEstimate)
    Component.onCompleted: {
        if (pending?.scope?.all === true)
            allItems.checked = true
        requestEstimate()
    }

    ColumnLayout {
        id: content

        x: (root.availableWidth - width) / 2
        y: 26
        width: Math.max(0, Math.min(root.availableWidth - 52, 740))
        spacing: 14

        Label {
            text: qsTr("New review")
            font.pixelSize: 27
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }

        GridLayout {
            Layout.fillWidth: true
            columns: width >= 710 ? 2 : 1
            columnSpacing: 14
            rowSpacing: 14

            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                contentItem: ColumnLayout {
                    Label {
                        text: qsTr("Items")
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }

                    Label {
                        objectName: "reviewSelectedItems"
                        Layout.fillWidth: true
                        visible: root.selected
                        text: qsTr("Selected items: %L1").arg(root.scope.items?.length ?? 0)
                        wrapMode: Text.WordWrap
                    }
                    ShellButton {
                        objectName: "reviewChooseByFilter"
                        visible: root.selected && !root.pending
                        text: qsTr("Choose by filter")
                        onClicked: {
                            root.filterRequested()
                            Qt.callLater(root.focusFirst)
                        }
                    }

                    ButtonGroup { id: choice }

                    RadioButton {
                        id: unreviewedItems
                        objectName: "reviewUnreviewedItems"
                        visible: !root.selected
                        text: qsTr("Not reviewed")
                        checked: true
                        enabled: !root.pending
                        ButtonGroup.group: choice
                    }
                    RadioButton {
                        id: allItems
                        objectName: "reviewAllItems"
                        visible: !root.selected
                        text: qsTr("All analyzed items")
                        enabled: !root.pending
                        ButtonGroup.group: choice
                    }

                    Label {
                        id: accountLabel
                        visible: !root.selected
                        text: qsTr("Account")
                        font.weight: Font.DemiBold
                    }
                    ComboBox {
                        objectName: "reviewAccount"
                        visible: !root.selected
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        model: GoogleAccounts.displayRows(root.accounts)
                        textRole: "address"
                        valueRole: "id"
                        currentIndex: root.accounts.findIndex(row => row.id === root.account)
                        enabled: !root.pending
                        Accessible.name: accountLabel.text
                        onActivated: root.selectedAccount = String(currentValue)
                    }

                    Label {
                        visible: !root.selected
                        text: qsTr("Capture dates (optional)")
                        font.weight: Font.DemiBold
                    }
                    GridLayout {
                        Layout.fillWidth: true
                        visible: !root.selected
                        columns: 2
                        columnSpacing: 10

                        Label { id: fromLabel; text: qsTr("From") }
                        Label { id: toLabel; text: qsTr("To") }
                        ShellField {
                            id: from
                            objectName: "reviewFrom"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            enabled: !root.pending
                            text: root.pending?.scope?.from ?? ""
                            placeholderText: qsTr("YYYY-MM-DD")
                            Accessible.name: qsTr("From capture date")
                            Accessible.description: placeholderText
                        }
                        ShellField {
                            id: to
                            objectName: "reviewTo"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            enabled: !root.pending
                            text: root.pending?.scope?.to ?? ""
                            placeholderText: qsTr("YYYY-MM-DD")
                            Accessible.name: qsTr("To capture date")
                            Accessible.description: placeholderText
                        }
                    }
                    Label {
                        objectName: "reviewDateError"
                        Layout.fillWidth: true
                        visible: !root.selected && !root.datesValid
                        text: root.valid(from.text) && root.valid(to.text) ? qsTr("From must not be later than To.")
                            : qsTr("Enter dates as year, month and day, such as 2026-06-30.")
                        wrapMode: Text.WordWrap
                    }
                }
            }

            DetailCard {
                Layout.alignment: Qt.AlignTop
                Layout.preferredWidth: 1
                contentItem: ColumnLayout {
                    Label {
                        text: qsTr("AI calls")
                        font.weight: Font.DemiBold
                        Accessible.role: Accessible.Heading
                    }
                    CallLimitField {
                        id: limit
                        Layout.fillWidth: true
                        adaptive: true
                        defaultLimit: root.pending?.limit ?? root.defaultLimit
                        locked: Boolean(root.pending)
                        showEstimate: root.known && typeof root.estimate.metered === "boolean"
                        estimate: !root.known ? -1 : root.estimate.metered === true ? root.estimate.calls : 0
                        onAccepted: start.clicked()
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Each photo uses one call. A video uses one for each saved frame.")
                        wrapMode: Text.WordWrap
                        color: palette.placeholderText
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: root.count > 0 && typeof root.estimate.metered !== "boolean"
                        text: qsTr("The call estimate is unavailable. Check Review graph triples in Settings.")
                        wrapMode: Text.WordWrap
                    }
                }
            }
        }

        DetailCard {
            contentItem: ColumnLayout {
                spacing: 8

                Label {
                    text: qsTr("Ready to start")
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }
                Label {
                    objectName: "reviewEstimate"
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: root.setup.estimateFailed ? qsTr("The item estimate is unavailable.")
                        : !root.datesValid ? qsTr("Correct the capture dates to see the matching items.")
                        : !root.known ? qsTr("Checking items…")
                        : root.reviewable > 0 ? qsTr("Matching items: %L1").arg(root.count)
                        : root.count > 0 ? qsTr("The matching items have no saved previews. Import their export again to restore them.")
                        : root.estimate.items === 0 ? qsTr("There are no items in this selection.")
                        : root.estimate.waiting === root.estimate.items ? qsTr("The items in this selection need analysis before a review.")
                        : root.selected ? qsTr("The selected items can't be reviewed.")
                        : qsTr("All analyzed items in this selection have been reviewed. Choose All analyzed items to review them again.")
                }
                Label {
                    objectName: "reviewLeftOut"
                    Layout.fillWidth: true
                    visible: root.known && text !== ""
                    wrapMode: Text.WordWrap
                    text: [root.estimate.waiting > 0 ? qsTr("Waiting for analysis and left out: %L1").arg(root.estimate.waiting) : "",
                        root.reviewable > 0 && root.estimate.imageless > 0
                            ? qsTr("Without a saved preview, reported as problems: %L1").arg(root.estimate.imageless) : "",
                        !root.selected && (from.text !== "" || to.text !== "") && root.estimate.undated > 0
                            ? qsTr("Without a capture date and left out: %L1").arg(root.estimate.undated) : ""]
                        .filter(line => line !== "").join("\n")
                }
                Label {
                    Layout.fillWidth: true
                    text: qsTr("Fixes are applied automatically. Owner corrections are kept, and you can undo every change. The review backend receives saved previews of the images.")
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: width >= 460 ? 3 : 1

                    ShellButton {
                        id: start
                        objectName: "startReview"
                        actionId: "start_review"
                        text: root.pending ? qsTr("Retry start") : qsTr("Start review")
                        highlighted: true
                        enabled: Boolean(root.pending) || (root.reviewable > 0 && limit.valid)
                        onClicked: if (enabled) root.startRequested(root.scopeText, limit.text)
                    }
                    ShellButton {
                        objectName: "retryReviewEstimate"
                        visible: root.setup.estimateFailed ?? false
                        text: qsTr("Retry estimate")
                        onClicked: root.requestEstimate()
                    }
                    ShellButton {
                        objectName: "reviewGoToAnalyze"
                        visible: root.known && root.estimate.waiting > 0
                        text: qsTr("Go to Analyze")
                        onClicked: root.analyzeRequested()
                    }
                    ShellButton {
                        objectName: "reviewGoToImport"
                        visible: root.known && root.reviewable === 0
                            && (root.count > 0 || (!root.selected && root.estimate.items === 0))
                        text: qsTr("Go to Import")
                        onClicked: root.importRequested()
                    }
                }
            }
        }
    }
}
