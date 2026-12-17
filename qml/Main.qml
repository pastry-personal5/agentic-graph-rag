import QtQuick
import AgenticGraphRag

MainWindow {
    id: root

    libraryState: controller.state
    libraryTarget: controller.target
    onRetryRequested: controller.retry()
    onSetupConfirmed: controller.confirm()
    onSetupCanceled: controller.cancel()
    jobController: jobs
    browseController: browse
    openPanel: panel
    viewerController: viewer
    settingsController: settingsController
    readonly property string browseAccounts: JSON.stringify(JSON.parse(browse.view).accounts)
    onBrowseAccountsChanged: viewer.setLibrary(browseLibrary, browseAccounts)
    readonly property string browseLibrary: controller.browseLibrary
    onBrowseLibraryChanged: {
        browse.bind(browseLibrary)
        viewer.setLibrary(browseLibrary, browseAccounts)
    }
    onImportUpgradeChanged: {
        if (!importUpgrade && libraryState === "ready")
            controller.checkReady()
    }

    LibraryController {
        id: controller
    }

    JobController {
        id: jobs
    }

    BrowseController {
        id: browse
        onRecoveryRequested: controller.checkReady()
    }

    OpenPanel {
        id: panel
    }

    ViewerController {
        id: viewer
    }

    SettingsController {
        id: settingsController
    }

    MainMenu {
        shell: root
    }

    LayoutSettings {
        shell: root
        location: settingsController.layoutLocation
    }

    Timer {
        interval: 15000
        repeat: true
        running: controller.state === "ready"
        onTriggered: controller.checkReady()
    }

    Timer {
        interval: 1500
        repeat: true
        triggeredOnStart: true
        running: (root.browseActive || root.updateActive || root.browserOpen) && root.browseLibrary !== "" && !root.shuttingDown
        onTriggered: browse.poll()
    }

    Component.onCompleted: {
        jobs.attach()
        controller.retry()
    }
    onShuttingDownChanged: {
        if (shuttingDown) {
            browse.bind("")
            controller.close()
            jobs.close()
        }
    }
}
