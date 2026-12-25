pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

QtObject {
    id: panes

    required property var controller
    required property string view
    required property var history
    required property var activeJobs
    required property string jobId
    required property var setup
    required property var changes
    required property var job
    required property var issues
    required property int defaultLimit
    required property bool available
    /// Items that Browse or Search passed, or null to choose by filter.
    property var items: null
    signal commandRequested(string command, var job)
    signal analyzeRequested()
    signal importRequested()
    signal focusRequested()
    signal filterRequested()
    signal viewChosen(string view)
    signal undoAllRequested(var job)
    signal browseRequested(string media)

    readonly property Component reviewViewBarPane: Component {

        WorkspaceViewBar {
            objectName: "reviewViewBar"
            Accessible.name: qsTr("Review views")
            selectedView: panes.view
            enabledViews: panes.available
            views: [
                {id: "new", actionId: "new_review", name: "newReviewView", label: qsTr("New review"), icon: "icons/add.png"},
                {id: "history", name: "reviewHistoryView", label: qsTr("Review history"), icon: "icons/import_history.png"},
            ]
            onChosen: view => panes.viewChosen(view)
        }
    }

    readonly property Component reviewHistoryEmptyPane: Component {

        Label {
            objectName: "reviewHistoryEmpty"
            padding: 24
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: panes.changes.shown && !panes.changes.shown.id ? qsTr("The selected change is no longer saved.")
                : panes.history.rows.length > 0 ? qsTr("Select a review to see its details.")
                : qsTr("No reviews yet.")
        }
    }

    readonly property Component reviewListPane: Component {

        ImportHistory {
            review: true
            history: panes.history
            jobs: panes.activeJobs.jobs
            openId: panes.jobId
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreRequested: panes.controller.moreReviewHistory()
        }
    }

    readonly property Component reviewSetupPane: Component {

        ReviewSetup {
            setup: panes.setup
            items: panes.items
            defaultLimit: panes.defaultLimit
            onEstimateRequested: scope => panes.controller.estimateReview(scope)
            onStartRequested: (scope, limit) => panes.controller.startReview(scope, limit)
            onAnalyzeRequested: panes.analyzeRequested()
            onImportRequested: panes.importRequested()
            onFilterRequested: panes.filterRequested()
        }
    }

    readonly property Component reviewProgressPane: Component {

        ReviewProgress {
            job: panes.job
            changes: panes.changes
            issues: panes.issues
            defaultLimit: panes.defaultLimit
            available: panes.available
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreIssuesRequested: panes.controller.moreIssues(true)
            onFocusLeft: panes.focusRequested()
            onUndoAllRequested: panes.undoAllRequested(panes.job)
            onUndoRequested: change => panes.controller.undoReview(panes.job.id, change)
            onKindRequested: kind => panes.controller.openReviewChanges(panes.job.id, kind)
            onMoreChangesRequested: panes.controller.moreReviewChanges()
            onChangeDismissed: panes.controller.showReviewChange("")
            onBrowseRequested: media => panes.browseRequested(media)
        }
    }
}
