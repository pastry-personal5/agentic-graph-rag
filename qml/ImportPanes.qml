pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

QtObject {
    id: panes

    required property var controller
    required property var history
    required property var activeJobs
    required property var opened
    required property var selection
    required property var issues
    required property var duplicates
    required property var geoapify
    required property bool available
    required property string view
    required property var limitDraft
    required property bool reimportDraft
    required property var followUpDraft
    required property string account
    required property color mutedText
    signal commandRequested(string command, var job)
    signal viewChosen(string view)
    signal exportRequested()
    signal draftLimitEdited(var value)
    signal draftReimportEdited(bool value)
    signal draftFollowUpEdited(var draft)
    signal accountEdited(string account)
    signal statisticsRequested()
    signal detailsRequested(string item)

    readonly property Component importViewBarPane: Component {

        WorkspaceViewBar {
            objectName: "importViewBar"
            Accessible.name: qsTr("Import views")
            selectedView: panes.view
            enabledViews: panes.available
            views: [
                {id: "photos", name: "importPhotosView", label: qsTr("Import Photos"), icon: "icons/import_photos.png"},
                {id: "history", name: "importHistoryView", label: qsTr("Import History"), icon: "icons/import_history.png"},
            ]
            onChosen: view => panes.viewChosen(view)
        }
    }

    readonly property Component importListPane: Component {

        ImportHistory {
            history: panes.history
            jobs: panes.activeJobs.jobs
            openId: panes.opened.id
            deletionAvailable: panes.available
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreRequested: panes.controller.moreHistory()
            onDeleteRequested: id => panes.controller.deleteImportHistory(id)
        }
    }

    readonly property Component importProgressPane: Component {

        ImportProgress {
            job: panes.opened.job
            recent: panes.opened.recent ?? null
            geoapify: panes.geoapify
            issues: panes.issues
            duplicates: panes.duplicates
            chooseError: panes.opened.chooseError ?? ""
            defaultLimit: panes.selection.callLimit ?? 10000
            available: panes.available
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreIssuesRequested: failed => panes.controller.moreIssues(failed)
            onMoreDuplicatesRequested: panes.controller.moreDuplicates()
            onLatestActivityShown: panes.controller.holdRecentActivity()
            onStatisticsRequested: panes.statisticsRequested()
            onDetailsRequested: item => panes.detailsRequested(item)
        }
    }

    readonly property Component importSetupPane: Component {

        ImportSetup {
            setup: panes.selection
            validAccount: address => panes.controller.validAccount(address)
            queueBusy: panes.activeJobs.jobs.some(job => job.state === "running" || job.state === "queued")
            available: panes.available
            limitDraft: panes.limitDraft
            reimportDraft: panes.reimportDraft
            followUpDraft: panes.followUpDraft
            onExportRequested: panes.exportRequested()
            onRecentFolderChosen: path => panes.controller.chooseExport(JSON.stringify([path]))
            onRecentAccountRemoved: address => panes.controller.removeRecentAccount(address)
            onRecentFolderRemoved: path => panes.controller.removeRecentFolder(path)
            onRecentFoldersRefreshRequested: panes.controller.refreshRecentFolders()
            onStartRequested: (account, limit, reimport, followUp) => panes.controller.start(account, limit, reimport, followUp)
            onLimitEdited: value => panes.draftLimitEdited(value)
            onReimportEdited: value => panes.draftReimportEdited(value)
            onFollowUpEdited: draft => panes.draftFollowUpEdited(draft)
            onAccountChanged: panes.accountEdited(account)
            Component.onCompleted: account = panes.account
        }
    }

    readonly property Component importHistoryEmptyPane: Component {

        Label {
            objectName: "importHistoryEmpty"
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: panes.mutedText
            text: panes.history.rows.length > 0 ? qsTr("Select an import to see its progress.")
                : qsTr("No import history yet. Use Import Photos to start an import.")
        }
    }
}
