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
    openPanel: panel

    LibraryController {
        id: controller
    }

    JobController {
        id: jobs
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

    Component.onCompleted: {
        jobs.attach()
        controller.retry()
    }
    onShuttingDownChanged: {
        if (shuttingDown) {
            controller.close()
            jobs.close()
        }
    }
}
