pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "google-accounts.js" as GoogleAccounts

Pane {
    id: root
    objectName: "statusDashboard"
    required property var coverage
    property string view: "overall"
    property string accountId: ""
    property string sortKey: "address"
    property bool descending: false
    property var jobs: []
    property bool actionsAvailable: true
    readonly property var snapshot: coverage.snapshot ?? null
    readonly property var accounts: snapshot?.accounts ?? []
    readonly property bool ready: actionsAvailable && coverage.actionable === true
    readonly property var metricColumns: [
        {key: "total", label: qsTr("Total"), width: 100},
        {key: "next_transitions", label: qsTr("Next transitions"), width: 138},
        {key: "waiting", label: qsTr("Waiting"), width: 100},
        {key: "described", label: qsTr("Described"), width: 100},
        {key: "analyzed", label: qsTr("Analyzed"), width: 100},
        {key: "analysis_triples", label: qsTr("Analyze triples"), width: 126},
        {key: "web_search_triples", label: qsTr("Web triples"), width: 116},
        {key: "indexed", label: qsTr("Indexed"), width: 142},
        {key: "takeout_photos", label: qsTr("Takeout photos"), width: 132},
        {key: "takeout_videos", label: qsTr("Takeout videos"), width: 132}
    ]
    readonly property var sortedAccounts: accounts.slice().sort((a, b) => {
        if (root.sortKey === "address") {
            const difference = a.address.localeCompare(b.address)
            return (root.descending ? -difference : difference) || a.id.localeCompare(b.id)
        }
        const first = root.metricValue(a, root.sortKey)
        const second = root.metricValue(b, root.sortKey)
        if (first === null || second === null)
            return first === second ? a.id.localeCompare(b.id) : first === null ? 1 : -1
        return (root.descending ? second - first : first - second) || a.id.localeCompare(b.id)
    })
    readonly property var account: accounts.find(row => row.id === accountId) ?? sortedAccounts[0] ?? null
    readonly property var counts: account?.counts ?? ({})
    signal refreshRequested()
    signal viewRequested(string view, string account)
    signal accountRequested(string account)
    signal sortRequested(string key, bool descending)
    signal taskRequested(string task, var account)
    signal progressRequested(var job)

    function metricValue(row: var, key: string): var {
        if (key.startsWith("takeout_"))
            return row.takeout?.counts?.[key.slice("takeout_".length)] ?? null
        return row.counts[key] ?? null
    }

    padding: 22

    function syncAccounts(): void {
        accountModel.sync(sortedAccounts)
        const selected = sortedAccounts.find(row => row.id === accountId)?.id ?? sortedAccounts[0]?.id ?? ""
        if (selected !== accountId)
            accountRequested(selected)
    }
    onSortedAccountsChanged: syncAccounts()
    Component.onCompleted: syncAccounts()

    JobRows { id: accountModel }
    JobText { id: jobText }

    ColumnLayout {
        anchors.fill: parent
        spacing: 13

        RowLayout {
            Layout.fillWidth: true
            Label {
                text: root.view === "overall" ? qsTr("Overall") : qsTr("Per-account")
                font.pixelSize: 27
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            Item { Layout.fillWidth: true }
            Label {
                text: root.coverage.state === "loading" ? qsTr("Loading coverage…")
                    : root.coverage.state === "refreshing" ? qsTr("Updating coverage…")
                    : root.coverage.state === "stale" ? qsTr("Coverage may be out of date")
                    : root.coverage.state === "unavailable" ? qsTr("Coverage is unavailable") : ""
                color: palette.placeholderText
            }
            Label {
                visible: root.snapshot !== null && Boolean(root.coverage.updated)
                text: qsTr("Updated %1").arg(new Date(root.coverage.updated ?? 0).toLocaleTimeString())
                color: palette.placeholderText
            }
            ShellButton {
                objectName: "refreshStatusButton"
                text: qsTr("Refresh")
                enabled: !["loading", "refreshing"].includes(root.coverage.state)
                onClicked: root.refreshRequested()
            }
        }

        Label {
            visible: root.snapshot !== null && !root.actionsAvailable
            text: qsTr("Task setup is unavailable until the job queue is ready.")
            wrapMode: Text.WordWrap
        }

        BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: root.coverage.state === "loading" && !root.snapshot
            running: visible
        }

        Label {
            visible: !root.snapshot && root.coverage.state === "unavailable"
            text: qsTr("Try refreshing coverage after reconnecting to the library.")
            wrapMode: Text.WordWrap
        }

        Label {
            visible: root.snapshot !== null && root.accounts.length === 0
            text: qsTr("No accounts yet. Open Import Photos to add your library.")
            wrapMode: Text.WordWrap
        }

        ScrollView {
            id: table
            objectName: "statusOverallTable"
            visible: root.snapshot !== null && root.view === "overall"
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: Math.max(availableWidth, root.metricColumns.reduce(
                (width, column) => width + column.width + summaryRow.columnSpacing,
                summaryRow.accountColumnWidth + summaryRow.actionsColumnWidth + summaryRow.columnSpacing + 2 * summaryRow.padding))
            contentHeight: availableHeight
            ScrollBar.horizontal.policy: ScrollBar.AsNeeded
            ScrollBar.vertical.policy: ScrollBar.AlwaysOff

            ColumnLayout {
                id: tableContent
                width: table.contentWidth
                height: table.availableHeight
                spacing: 2

                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: summaryRow.padding
                    Layout.rightMargin: summaryRow.padding
                    spacing: summaryRow.columnSpacing
                    Repeater {
                        model: [{key: "address", label: qsTr("Account"), width: summaryRow.accountColumnWidth}].concat(root.metricColumns)
                        ShellButton {
                            required property var modelData
                            required property int index
                            objectName: "statusSort_" + modelData.key
                            Layout.fillWidth: index === 0
                            Layout.minimumWidth: modelData.width
                            Layout.preferredWidth: modelData.width
                            quiet: true
                            captionAlignment: index === 0 ? Text.AlignLeft : Text.AlignRight
                            text: modelData.label + (root.sortKey === modelData.key ? root.descending ? " ↓" : " ↑" : "")
                            onClicked: root.sortRequested(modelData.key, root.sortKey === modelData.key && !root.descending)
                        }
                    }
                    Label {
                        Layout.preferredWidth: summaryRow.actionsColumnWidth
                        text: qsTr("Actions")
                    }
                }

                StatusTableRow {
                    id: summaryRow
                    Layout.fillWidth: true
                    summary: true
                    row: ({id: "", address: "", counts: root.snapshot?.unique ?? {}})
                    columns: root.metricColumns
                    metricValue: root.metricValue
                }

                Label {
                    Layout.fillWidth: true
                    Layout.maximumWidth: table.availableWidth
                    Layout.topMargin: 6
                    Layout.bottomMargin: 9
                    text: qsTr("Shared items count once in each account and once in the unique library. Next transitions count verified Google Photos slideshow links. Analyze triples count current effective findings, and web triples are those that cite a web page. Takeout counts show each account’s latest recorded scan.")
                    color: palette.placeholderText
                    wrapMode: Text.WordWrap
                }

                ScrollView {
                    id: accountRows
                    objectName: "statusAccountRows"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: availableWidth
                    contentHeight: rowsLayout.implicitHeight
                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                    ColumnLayout {
                        id: rowsLayout
                        width: accountRows.availableWidth
                        spacing: 2
                        Repeater {
                            model: accountModel
                            StatusTableRow {
                                required property string json
                                row: JSON.parse(json)
                                columns: root.metricColumns
                                metricValue: root.metricValue
                                ready: root.ready
                                Layout.fillWidth: true
                                onDetailsRequested: account => root.viewRequested("account", account)
                                onTaskRequested: (task, account) => root.taskRequested(task, account)
                            }
                        }
                    }
                }
            }
        }

        ComboBox {
            id: accountChoice
            objectName: "statusAccountSelector"
            visible: root.view === "account" && root.account !== null
            Layout.preferredWidth: 350
            model: GoogleAccounts.displayRows(root.accounts)
            textRole: "address"
            valueRole: "id"
            currentIndex: root.accounts.findIndex(row => row.id === root.account?.id)
            Accessible.name: qsTr("Account")
            onActivated: root.accountRequested(String(currentValue))
        }

        ScrollView {
            id: cards
            objectName: "statusAccountCards"
            visible: root.view === "account" && root.account !== null
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            contentHeight: details.implicitHeight
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            GridLayout {
                id: details
                width: cards.availableWidth
                columns: width >= 780 ? 2 : 1
                columnSpacing: 14
                rowSpacing: 14

                StatusCard {
                    objectName: "statusLibraryCard"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    Layout.alignment: Qt.AlignTop
                    heading: qsTr("Library")
                    rows: [[qsTr("Total"), root.counts.total ?? 0],
                        [qsTr("Photos"), root.counts.photos ?? 0],
                        [qsTr("Videos"), (root.counts.total ?? 0) - (root.counts.photos ?? 0)],
                        [qsTr("Next transitions"), root.counts.next_transitions ?? 0],
                        [qsTr("Waiting"), root.counts.waiting ?? 0],
                        [qsTr("Fully processed"), (root.counts.total ?? 0) - (root.counts.waiting ?? 0)],
                        [qsTr("Import only"), root.counts.import_only ?? 0],
                        [qsTr("Update only"), root.counts.update_only ?? 0],
                        [qsTr("Both sources"), root.counts.both ?? 0],
                        [qsTr("Unknown source"), root.counts.unknown_source ?? 0],
                        [qsTr("Takeout photo files"), root.account?.takeout?.counts?.photos ?? "—"],
                        [qsTr("Takeout video files"), root.account?.takeout?.counts?.videos ?? "—"],
                        [qsTr("Other Takeout files"), root.account?.takeout?.counts?.other ?? "—"],
                        [qsTr("Takeout scanned"), root.account?.takeout
                            ? new Date(root.account.takeout.scanned_ms).toLocaleString(Qt.locale(), Locale.ShortFormat)
                            : qsTr("No recorded scan")]]
                }
                StatusCard {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    Layout.alignment: Qt.AlignTop
                    heading: qsTr("Descriptions and places")
                    showProgress: true
                    completed: root.counts.described ?? 0
                    total: root.counts.total ?? 0
                    rows: [[qsTr("Waiting"), total - completed],
                        [qsTr("Missing current text evidence"), root.counts.missing_text ?? 0],
                        [qsTr("Saved place"), root.counts.saved_place ?? 0],
                        [qsTr("Place unavailable"), root.counts.unavailable_place ?? 0],
                        [qsTr("Place skipped"), root.counts.skipped_place ?? 0],
                        [qsTr("Place pending"), root.counts.pending_place ?? 0],
                        [qsTr("Place outcome unverified"), root.counts.unknown_place ?? 0]]
                    StatusActions {
                        account: root.account ?? {id: "", address: "", counts: {}}
                        ready: root.ready
                        analyzeAction: false
                        indexAction: false
                        onRequested: (task, account) => root.taskRequested(task, account)
                    }
                }
                StatusCard {
                    objectName: "statusAnalysisCard"
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    Layout.alignment: Qt.AlignTop
                    heading: qsTr("Analysis")
                    showProgress: true
                    completed: root.counts.analyzed ?? 0
                    total: root.counts.total ?? 0
                    rows: [[qsTr("Waiting"), total - completed],
                        [qsTr("Eligible for Analyze"), root.counts.analysis_eligible ?? 0],
                        [qsTr("Needs description evidence"), total - completed - (root.counts.analysis_eligible ?? 0)],
                        [qsTr("Analyzed with zero triples"), root.counts.zero_triples ?? 0],
                        [qsTr("Analyze triples"), root.counts.analysis_triples ?? 0],
                        [qsTr("Web-search triples"), root.counts.web_search_triples ?? 0]]
                    StatusActions {
                        account: root.account ?? {id: "", address: "", counts: {}}
                        ready: root.ready
                        sourceActions: false
                        indexAction: false
                        onRequested: (task, account) => root.taskRequested(task, account)
                    }
                }
                StatusCard {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    Layout.alignment: Qt.AlignTop
                    heading: qsTr("Indexing")
                    showProgress: true
                    unit: qsTr("photos")
                    completed: root.counts.indexed ?? 0
                    total: root.counts.photos ?? 0
                    rows: [[qsTr("Waiting"), total - completed],
                        [qsTr("Eligible for Index"), root.counts.index_eligible ?? 0],
                        [qsTr("Needs compatible thumbnail"), total - completed - (root.counts.index_eligible ?? 0)]]
                    StatusActions {
                        account: root.account ?? {id: "", address: "", counts: {}}
                        ready: root.ready
                        sourceActions: false
                        analyzeAction: false
                        onRequested: (task, account) => root.taskRequested(task, account)
                    }
                }

                Label {
                    Layout.columnSpan: details.columns
                    Layout.fillWidth: true
                    text: qsTr("Waiting counts distinct unfinished items. Stage counts can overlap.")
                    wrapMode: Text.WordWrap
                    color: palette.placeholderText
                }

                Repeater {
                    model: root.jobs.filter(job => root.account && ["import", "update", "analyze", "review", "index"].includes(job.kind)
                        && (!job.reviewScope?.selected || job.origin) && (job.account === root.account.address || job.account === ""))
                    RowLayout {
                        required property var modelData
                        Layout.columnSpan: details.columns
                        Layout.fillWidth: true
                        Label {
                            objectName: "statusJob_" + modelData.id
                            Layout.fillWidth: true
                            text: {
                                const summary = qsTr("%1 · %2").arg(jobText.title(modelData)).arg(jobText.status(modelData))
                                const reason = jobText.reason(modelData)
                                return reason ? summary + "\n" + reason : summary
                            }
                            wrapMode: Text.WordWrap
                        }
                        ShellButton {
                            objectName: "statusProgress_" + modelData.id
                            enabled: root.actionsAvailable
                            text: qsTr("View progress")
                            onClicked: root.progressRequested(modelData)
                        }
                    }
                }
            }
        }
    }
}
