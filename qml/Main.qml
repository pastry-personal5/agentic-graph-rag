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

    LibraryController {
        id: controller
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

    Component.onCompleted: controller.retry()
    onShuttingDownChanged: {
        if (shuttingDown)
            controller.close()
    }
}
