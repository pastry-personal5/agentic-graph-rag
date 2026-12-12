import QtQuick
import AgenticGraphRag

ScaffoldWindow {
    LibraryController {
        id: controller
    }

    LibrarySetup {
        anchors.fill: parent
        libraryState: controller.state
        target: controller.target
        onRetryRequested: controller.retry()
        onPasswordSubmitted: password => controller.submitPassword(password)
        onSetupConfirmed: controller.confirm()
        onSetupCanceled: controller.cancel()
    }

    Timer {
        interval: 15000
        repeat: true
        running: controller.state === "ready"
        onTriggered: controller.checkReady()
    }

    Component.onCompleted: controller.retry()
    onClosing: controller.close()
}
