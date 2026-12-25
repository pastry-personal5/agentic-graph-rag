import QtQuick
import QtTest
import QtQuick.Controls.Fusion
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

    Component {
        id: progressPane
        AnalyzeProgress {
            width: stage.width
            height: stage.height
            defaultLimit: 10000
            available: true
            job: ({id: "one", kind: "analyze", state: "done", analysisProgress: {
                total: 150, succeeded: 49, skipped: 0, failed: 101, triples: 72
            }})
            issues: ({
                more: true,
                rows: Array.from({length: 100}, (_, index) => ({
                    id: String(index), path: "Item " + index,
                    cause: index === 0 ? "invalid_response" : index === 17 ? "evidence_rejected" : null
                }))
            })
        }
    }

    Component { id: starts; SignalSpy { signalName: "startRequested" } }
    Component { id: estimates; SignalSpy { signalName: "estimateRequested" } }
    Component { id: pages; SignalSpy { signalName: "moreIssuesRequested" } }

    TestCase {
        name: "Analyze"
        when: windowShown

        function test_problemDetailsFollowTheClickedRow() {
            const pane = createTemporaryObject(progressPane, stage)
            verify(pane)
            const list = findChild(pane, "analysisProblemsList")
            verify(list)
            tryVerify(() => list.contentHeight > list.height && list.height > 0)
            pane.contentItem.contentY = pane.contentItem.contentHeight - pane.height

            const first = findChild(pane, "analysisFailure-0")
            verify(first)
            mouseClick(first)
            const dialog = findChild(pane, "analysisFailureDetails")
            verify(dialog)
            tryCompare(dialog, "opened", true)
            const explanation = findChild(dialog.contentItem, "analysisFailureExplanation")
            verify(explanation)
            compare(findChild(dialog.contentItem, "analysisFailureItem").text, "Item 0")
            compare(explanation.text, "The AI returned a response the app could not read as an analysis result. No new findings were saved for this item.")
            mouseClick(dialog.standardButton(Dialog.Close))
            tryCompare(first, "activeFocus", true)

            list.positionViewAtIndex(17, ListView.Beginning)
            tryVerify(() => list.itemAtIndex(17) !== null)
            const second = findChild(list.itemAtIndex(17), "analysisFailure-17")
            verify(second)
            mouseClick(second)
            const secondDialog = findChild(pane, "analysisFailureDetails")
            tryCompare(secondDialog, "opened", true)
            compare(findChild(secondDialog.contentItem, "analysisFailureItem").text, "Item 17")
            compare(findChild(secondDialog.contentItem, "analysisFailureExplanation").text,
                "The app could not verify the proposed findings against the saved evidence. No new findings were saved for this item.")
            pane.job = {id: "two", kind: "analyze", state: "done"}
            tryVerify(() => !findChild(pane, "analysisFailureDetails"))
        }

        function test_problemPagingKeepsPositionAndHandlesMissingInvoker() {
            const pane = createTemporaryObject(progressPane, stage, {width: 480})
            verify(pane)
            const list = findChild(pane, "analysisProblemsList")
            const more = findChild(pane, "moreAnalysisProblems")
            const requests = createTemporaryObject(pages, stage, {target: pane})
            tryCompare(list, "count", 100)
            pane.contentItem.contentY = pane.contentItem.contentHeight - pane.height
            list.positionViewAtIndex(17, ListView.Beginning)
            const savedPosition = list.contentY
            tryVerify(() => more.visible && more.enabled)
            mouseClick(more)
            compare(requests.count, 1)

            const firstPage = pane.issues.rows
            pane.issues = {rows: firstPage, more: true, loading: true}
            compare(more.enabled, false)
            pane.issues = {rows: firstPage, more: true, error: true}
            compare(more.text, "Retry problems")
            mouseClick(more)
            compare(requests.count, 2)
            const lastRow = {id: "100", path: "LongUnbrokenTitle".repeat(150), cause: "future_code"}
            pane.issues = {rows: firstPage.concat([lastRow]), more: false}
            tryCompare(list, "count", 101)
            compare(list.contentY, savedPosition)
            verify(!more.visible)

            list.positionViewAtIndex(100, ListView.End)
            tryVerify(() => list.itemAtIndex(100) !== null)
            const button = findChild(list.itemAtIndex(100), "analysisFailure-100")
            verify(button)
            mouseClick(button)
            const dialog = findChild(pane, "analysisFailureDetails")
            tryCompare(dialog, "opened", true)
            compare(findChild(dialog.contentItem, "analysisFailureItem").text, lastRow.path)
            compare(findChild(dialog.contentItem, "analysisFailureExplanation").text,
                "This item could not be analyzed. This run did not record a specific cause.")
            verify(dialog.contentItem.contentHeight > dialog.contentItem.height)
            pane.issues = {rows: firstPage, more: false}
            mouseClick(dialog.standardButton(Dialog.Close))
            tryCompare(list, "activeFocus", true)
        }

        function test_reviewCanFollowAnAnalysis() {
            const pane = createTemporaryObject(setupPane, stage)
            pane.setup = {account: "", reviewMetered: true,
                estimate: {photos: 4, all: 3, waiting: 2, metered: false, accounts: []}}
            const option = findChild(pane, "reviewWhenDoneCheckbox")
            const group = findChild(pane, "reviewFollowUp")
            const limit = findChild(pane, "followUpCallLimitField")
            const button = findChild(pane, "startAnalysis")
            const spy = createTemporaryObject(starts, stage, {target: pane})
            compare(option.checked, false)
            compare(limit.visible, false)
            tryVerify(() => option.height > 0)
            mouseClick(option)
            tryCompare(limit, "visible", true)
            compare(limit.text, "10000")
            compare(findChild(group, "callEstimate").text, "At least 2 calls")
            compare(findChild(group, "followUpWebSearch").visible, false)
            limit.text = "0"
            compare(button.enabled, false)
            limit.text = "1"
            verify(findChild(group, "callLimitError").text.startsWith("The limit is below the estimate"))
            waitForRendering(pane)
            pane.contentItem.contentY = Math.max(0, pane.contentHeight - pane.height)
            mouseClick(button)
            compare(spy.signalArguments[0][3], "1")

            // An unconfirmed start keeps both values.
            pane.setup = {account: "", estimate: pane.estimate, reviewMetered: false,
                pending: {account: "", all: false, limit: 25, followUp: 9}}
            tryCompare(limit, "text", "9")
            verify(limit.readOnly)
            verify(option.checked)
            verify(!option.enabled)
            compare(findChild(group, "callEstimate").text, "No metered AI calls are expected.")
            pane.setup = {account: "", estimate: pane.estimate,
                pending: {account: "", all: false, limit: 25, followUp: null}}
            tryCompare(option, "checked", false)
        }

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

        function test_defaultLimitDraftBelongsToTheSelectedJob() {
            const pane = createTemporaryObject(progressPane, stage, {
                job: {id: "one", kind: "analyze", state: "stopped", calls: {limit: 35}},
                issues: {rows: []}
            })
            verify(pane)
            const field = findChild(pane, "callLimitField")
            const useDefault = findChild(pane, "useDefaultLimitButton")
            compare(field.text, "35")
            tryVerify(() => useDefault.visible && useDefault.width > 0)
            mouseClick(useDefault)
            compare(field.text, "10000")
            pane.job = {id: "one", kind: "analyze", state: "stopped", calls: {limit: 35, used: 1}}
            compare(field.text, "10000")
            pane.job = {id: "two", kind: "analyze", state: "stopped", calls: {limit: 50}}
            compare(field.text, "50")
        }

        function test_emptyScopeShowsItsReason_data() {
            return [
                {tag: "empty library", photos: 0, all: 0, reason: "no items"},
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

        function test_setupSaysWhetherItSearchesTheWeb() {
            const estimate = {photos: 4, all: 3, waiting: 2, metered: true, accounts: []}
            const pane = createTemporaryObject(setupPane, stage, {setup: {account: "", estimate: estimate, webSearch: true}})
            verify(pane)
            const line = findChild(pane, "analysisWebSearch")
            verify(line.text.includes("On"))
            verify(line.text.includes("up to 2 lookups and 1 more AI call per item"))
            pane.setup = {account: "", estimate: estimate, webSearch: false}
            verify(line.text.includes("Off"))
            verify(!line.text.includes("lookups"))
        }

        function test_progressSaysWhyItUsesWikipedia_data() {
            return [
                {tag: "no_key", text: "no Tavily key"},
                {tag: "refused", text: "refused"},
                {tag: "exhausted", text: "no searches left"},
                {tag: "busy", text: "busy"}
            ]
        }

        function test_progressSaysWhyItUsesWikipedia(data) {
            const job = {id: "one", kind: "analyze", state: "running", analysisWebReason: data.tag,
                analysisProgress: {total: 2, succeeded: 0, settled: 0, skipped: 0, failed: 0, triples: 0}}
            const pane = createTemporaryObject(progressPane, stage, {job: job, issues: {rows: []}})
            verify(pane)
            const line = findChild(pane, "analysisWebReason")
            verify(line.visible)
            verify(line.text.includes("Wikipedia"))
            verify(line.text.includes(data.text))
            pane.job = Object.assign({}, job, {analysisWebReason: null})
            verify(!line.visible)
            pane.job = Object.assign({}, job, {state: "done"})
            verify(!line.visible)
        }

        function test_unansweredSearchesHaveTheirOwnStopText() {
            const pane = createTemporaryObject(progressPane, stage, {
                job: {id: "one", kind: "analyze", state: "stopped", reason: "wait:web_search_unavailable"},
                issues: {rows: []}
            })
            verify(pane)
            const text = findChild(pane, "analysisOutcome").text
            verify(text.includes("Web search unavailable"))
            verify(text.includes("turn off web search"))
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
