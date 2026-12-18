pragma ComponentBehavior: Bound

import QtQuick

QtObject {
    id: panes

    required property var controller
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
            defaultLimit: panes.defaultLimit
            onEstimateRequested: account => panes.controller.estimateAnalysis(account)
            onStartRequested: (account, all, limit) => panes.controller.startAnalysis(account, all, limit)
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
