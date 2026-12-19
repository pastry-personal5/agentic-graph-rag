import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 720
    height: 480

    Component {
        id: setupPane
        App.IndexSetup {
            width: host.width
            height: host.height
        }
    }

    StubJobs { id: jobs }

    Component {
        id: shellFixture
        App.MainWindow {
            libraryState: "ready"
            libraryTarget: ""
            jobController: jobs
            openPanel: jobs.panel
        }
    }

    Component {
        id: starts
        SignalSpy { signalName: "startRequested" }
    }

    TestCase {
        name: "IndexSetup"
        when: windowShown

        function test_indexNavigationAndJobControls() {
            const shell = createTemporaryObject(shellFixture, null)
            verify(shell)
            shell.requestActivate()
            tryVerify(() => shell.mainCommandsAvailable)
            jobs.calls = []
            shell.run("open_index", null)
            tryVerify(() => shell.indexActive)
            const start = findChild(shell.contentItem, "startIndexingButton")
            tryVerify(() => start && start.enabled && start.visible)
            start.click()
            verify(jobs.calls.includes("startIndex "))
            const running = jobs.row("index-job", "running", {kind: "index", account: "",
                analysisProgress: {total: 3, succeeded: 1, skipped: 0, failed: 0, settled: 1}})
            jobs.publish([running])
            jobs.startedIndex(running.id)
            tryVerify(() => shell.indexJobId === running.id && !!findChild(shell.contentItem, "indexProgress"))
            const stop = findChild(shell.contentItem, "stopButton")
            tryVerify(() => stop && stop.visible)
            stop.click()
            verify(jobs.calls.includes("stop index-job 0"))
            const stopped = jobs.row("index-job", "stopped", {kind: "index", account: "",
                analysisProgress: running.analysisProgress})
            jobs.publish([stopped])
            shell.run("open_search", null)
            shell.runJob("view_progress", stopped)
            tryVerify(() => shell.indexActive && shell.indexJobId === stopped.id)
            const resume = findChild(shell.contentItem, "resumeButton")
            tryVerify(() => resume && resume.visible && resume.enabled)
            resume.click()
            verify(jobs.calls.includes("resume index-job 0"))
            const cancel = findChild(shell.contentItem, "cancelJobButton")
            tryVerify(() => cancel && cancel.visible && cancel.enabled)
            cancel.click()
            const sheet = findChild(shell, "jobCancelSheet")
            tryCompare(sheet, "opened", true)
            verify(sheet.contentItem.text.includes("Indexed photos stay indexed"))
            const confirm = findChild(sheet.footer, "confirmCancelJob")
            confirm.click()
            tryCompare(sheet, "visible", false)
            verify(jobs.calls.includes("cancel index-job 0"))
        }

        function test_startRequiresConfiguredModelAndEligiblePhotos() {
            const account = {id: "one", address: "one@example.invalid"}
            const setup = {account: "one", accounts: [account], total: 3,
                indexed: 1, eligible: 1, unavailable: 1, modelConfigured: false}
            const pane = createTemporaryObject(setupPane, host, {setup: setup})
            verify(pane)
            const button = findChild(pane, "startIndexingButton")
            verify(button)
            compare(button.enabled, false)
            compare(findChild(pane, "indexAccount").currentValue, "one")
            const start = createTemporaryObject(starts, host, {target: pane})

            pane.setup = Object.assign({}, setup, {modelConfigured: true})
            tryVerify(() => button.enabled && button.height > 0)
            mouseClick(button)
            compare(start.count, 1)
            compare(start.signalArguments[0][0], "one")

            pane.setup = Object.assign({}, setup, {modelConfigured: true, eligible: 0})
            compare(button.enabled, false)
        }
    }
}
