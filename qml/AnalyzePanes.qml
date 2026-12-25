pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

QtObject {
    id: panes

    property string targetAccount: ""
    required property var controller
    required property string view
    required property var history
    required property var activeJobs
    required property string jobId
    required property var setup
    required property var job
    required property var issues
    required property int defaultLimit
    required property bool available
    signal commandRequested(string command, var job)
    signal importRequested()
    signal focusRequested()
    signal viewChosen(string view)

    readonly property Component analysisViewBarPane: Component {

        WorkspaceViewBar {
            objectName: "analysisViewBar"
            Accessible.name: qsTr("Analyze views")
            selectedView: panes.view
            enabledViews: panes.available
            views: [
                {id: "new", actionId: "new_analysis", name: "newAnalysisView", label: qsTr("New analysis"), icon: "icons/add.png"},
                {id: "history", name: "analysisHistoryView", label: qsTr("Analysis history"), icon: "icons/import_history.png"},
            ]
            onChosen: view => panes.viewChosen(view)
        }
    }

    readonly property Component analysisHistoryEmptyPane: Component {

        Label {
            objectName: "analysisHistoryEmpty"
            padding: 24
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: panes.history.rows.length > 0 ? qsTr("Select an analysis to see its details.")
                : qsTr("No analyses yet.")
        }
    }

    readonly property Component analysisListPane: Component {

        ImportHistory {
            analysis: true
            history: panes.history
            jobs: panes.activeJobs.jobs
            openId: panes.jobId
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreRequested: panes.controller.moreAnalysisHistory()
        }
    }

    readonly property Component analysisSetupPane: Component {

        AnalyzeSetup {
            setup: panes.setup
            selectedAccount: panes.targetAccount
            defaultLimit: panes.defaultLimit
            onEstimateRequested: account => panes.controller.estimateAnalysis(account)
            onStartRequested: (account, all, limit, followUp) => panes.controller.startAnalysis(account, all, limit, followUp)
            onImportRequested: panes.importRequested()
        }
    }

    readonly property Component analysisProgressPane: Component {

        AnalyzeProgress {
            job: panes.job
            issues: panes.issues
            defaultLimit: panes.defaultLimit
            available: panes.available
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreIssuesRequested: panes.controller.moreIssues(true)
            onFocusLeft: panes.focusRequested()
        }
    }
}
