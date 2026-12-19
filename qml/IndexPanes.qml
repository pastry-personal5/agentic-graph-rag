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
    required property bool available
    signal commandRequested(string command, var job)
    signal focusRequested()

    readonly property Component listPane: Component {
        ImportHistory {
            indexing: true
            history: panes.history
            jobs: panes.activeJobs.jobs
            openId: panes.jobId
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreRequested: panes.controller.moreIndexHistory()
        }
    }

    readonly property Component setupPane: Component {
        IndexSetup {
            setup: panes.setup
            onEstimateRequested: account => panes.controller.estimateIndex(account)
            onStartRequested: account => panes.controller.startIndex(account)
        }
    }

    readonly property Component progressPane: Component {
        AnalyzeProgress {
            indexing: true
            job: panes.job
            issues: []
            defaultLimit: 0
            available: panes.available
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onFocusLeft: panes.focusRequested()
        }
    }
}
