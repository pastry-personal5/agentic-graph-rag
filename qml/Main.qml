import QtQuick
import AgenticGraphRag

MainWindow {
    id: root

    libraryState: controller.state
    libraryTarget: controller.target
    onRetryRequested: controller.retry()
    onPasswordSubmitted: password => controller.submitPassword(password)
    onSetupConfirmed: controller.confirm()
    onSetupCanceled: controller.cancel()
    jobController: jobs
    browseController: browse
    openPanel: panel
    readonly property string browseLibrary: controller.browseLibrary
    onBrowseLibraryChanged: browse.bind(browseLibrary)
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

    MainMenu {
        shell: root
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
        running: root.browseActive && root.browseLibrary !== "" && !root.shuttingDown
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
