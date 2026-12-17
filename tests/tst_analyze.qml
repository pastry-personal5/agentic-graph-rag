import QtQuick
import QtTest
import "../qml"

Item {
    id: stage
    width: 800
    height: 620

    Component {
        id: setupPane
        AnalyzeSetup {
            width: stage.width
            height: stage.height
            setup: ({
                account: "",
                estimate: {photos: 4, all: 3, waiting: 2, metered: false, accounts: []}
            })
            defaultLimit: 10000
        }
    }

    Component { id: starts; SignalSpy { signalName: "startRequested" } }
    Component { id: estimates; SignalSpy { signalName: "estimateRequested" } }

    TestCase {
        name: "Analyze"
        when: windowShown

        function test_startsTheSelectedScope() {
            const pane = createTemporaryObject(setupPane, stage)
            verify(pane)
            const button = findChild(pane, "startAnalysis")
            compare(pane.count, 2)
            compare(pane.account, "")
            compare(pane.all, false)

            const all = findChild(pane, "analysisAllItems")
            tryVerify(() => all.visible && all.enabled && all.height > 0)
            mouseClick(all)
            compare(pane.count, 3)

            const spy = createTemporaryObject(starts, stage, {target: pane})
            compare(spy.count, 0)
            mouseClick(button)
            compare(spy.count, 1)
            compare(spy.signalArguments[0][0], "")
            compare(spy.signalArguments[0][1], true)
            compare(spy.signalArguments[0][2], "10000")
        }

        function test_emptyScopeShowsItsReason_data() {
            return [
                {tag: "empty library", photos: 0, all: 0, reason: "no photos"},
                {tag: "missing descriptions", photos: 4, all: 0, reason: "need descriptions"},
                {tag: "already analyzed", photos: 4, all: 3, reason: "have been analyzed"}
            ]
        }

        function test_emptyScopeShowsItsReason(data) {
            const pane = createTemporaryObject(setupPane, stage, {
                setup: {account: "", estimate: {photos: data.photos, all: data.all, waiting: 0}}
            })
            verify(pane)
            verify(!findChild(pane, "startAnalysis").enabled)
            verify(findChild(pane, "analysisEstimate").text.includes(data.reason))
            const all = findChild(pane, "analysisAllItems")
            tryVerify(() => all.visible && all.enabled && all.height > 0)
            mouseClick(all)
            compare(findChild(pane, "startAnalysis").enabled, data.all > 0)
        }

        function test_retriesUnavailableEstimate() {
            const pane = createTemporaryObject(setupPane, stage, {
                setup: {account: "", estimateFailed: true}
            })
            verify(pane)
            compare(findChild(pane, "startAnalysis").enabled, false)
            const retry = findChild(pane, "retryAnalysisEstimate")
            const spy = createTemporaryObject(estimates, stage, {target: pane})
            tryVerify(() => retry.visible && retry.enabled && retry.height > 0)
            mouseClick(retry)
            compare(spy.count, 1)
            compare(spy.signalArguments[0][0], "")
        }

        function test_reopensWithLockedStartChoices() {
            const pane = createTemporaryObject(setupPane, stage, {
                setup: {
                    account: "b",
                    pending: {account: "b", all: true, limit: 37},
                    estimate: {accounts: [{id: "b", address: "b@example.invalid"}]}
                }
            })
            verify(pane)
            compare(findChild(pane, "analysisAccount").currentValue, "b")
            compare(findChild(pane, "analysisAllItems").checked, true)
            const limit = findChild(pane, "callLimitField")
            compare(limit.readOnly, true)
            compare(limit.text, "37")
            const retry = findChild(pane, "startAnalysis")
            const spy = createTemporaryObject(starts, stage, {target: pane})
            tryVerify(() => retry.visible && retry.enabled && retry.height > 0)
            mouseClick(retry)
            compare(spy.count, 1)
            compare(spy.signalArguments[0][0], "b")
            compare(spy.signalArguments[0][1], true)
            compare(spy.signalArguments[0][2], "37")
        }
    }
}
