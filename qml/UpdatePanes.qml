pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion

QtObject {
    id: panes

    property string targetAccount: ""
    property string targetAddress: ""
    required property var controller
    required property var browseController
    required property var viewerController
    required property string view
    required property var history
    required property var activeJobs
    required property var opened
    required property var slideshow
    required property var geoapify
    required property int defaultLimit
    required property bool available
    signal commandRequested(string command, var job)
    signal openBrowserRequested()
    signal viewChosen(string view)

    readonly property Component updateViewBarPane: Component {

        WorkspaceViewBar {
            objectName: "updateViewBar"
            Accessible.name: qsTr("Update views")
            selectedView: panes.view
            enabledViews: panes.available
            views: [
                {id: "new", actionId: "new_update", name: "newUpdateView", label: qsTr("New update"), icon: "icons/add.png"},
                {id: "history", name: "updateHistoryView", label: qsTr("Update history"), icon: "icons/import_history.png"},
            ]
            onChosen: view => panes.viewChosen(view)
        }
    }

    readonly property Component updateHistoryEmptyPane: Component {

        Label {
            objectName: "updateHistoryEmpty"
            padding: 24
            wrapMode: Text.WordWrap
            color: palette.placeholderText
            text: panes.history.rows.length > 0 ? qsTr("Select an update to see its details.")
                : qsTr("No updates yet.")
        }
    }

    readonly property Component updateListPane: Component {

        ImportHistory {
            update: true
            history: panes.history
            jobs: panes.activeJobs.jobs
            openId: panes.opened.id
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreRequested: panes.controller.moreUpdateHistory()
        }
    }

    readonly property Component updateSetupPane: Component {

        UpdateSetup {
            targetAccount: panes.targetAccount
            targetAddress: panes.targetAddress
            browseController: panes.browseController
            viewer: JSON.parse(panes.viewerController?.view ?? "{}")
            onOpenBrowserRequested: panes.openBrowserRequested()
            onConfirmRequested: (account, document) => panes.viewerController?.confirmAccount(account, document)
        }
    }

    readonly property Component updateProgressPane: Component {

        UpdateProgress {
            job: panes.opened.job
            playback: panes.slideshow.session?.id === panes.opened.id && job?.state === "running"
                ? panes.slideshow.state ?? "" : ""
            geoapify: panes.geoapify
            defaultLimit: panes.defaultLimit
            available: panes.available
            confirmed: panes.opened.confirmed ?? ({rows: []})
            likely: panes.opened.likely ?? ({rows: []})
            failed: panes.opened.failed ?? ({rows: []})
            notices: panes.opened.notices ?? ({rows: []})
            onCommandRequested: (command, job) => panes.commandRequested(command, job)
            onMoreCopiesRequested: likely => panes.controller.moreUpdateCopies(likely)
            onMoreIssuesRequested: failed => panes.controller.moreViewerIssues(failed)
        }
    }
}
