import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 1200
    height: 800

    readonly property var accountA: { return {id:"a",address:"a@example.invalid",imported:true,takeout:{counts:{photos:100,videos:7,other:2},scanned_ms:1000},counts:{
        total:3,next_transitions:2,photos:2,waiting:3,described:1,analyzed:2,analysis_triples:4,web_search_triples:1,indexed:1,missing_text:1,
        saved_place:0,unavailable_place:1,skipped_place:0,pending_place:1,unknown_place:1,
        analysis_eligible:0,zero_triples:1,index_eligible:1,import_only:0,update_only:0,both:1,unknown_source:2
    }} }
    readonly property var accountB: { return {id:"b",address:"b@example.invalid",imported:true,counts:{
        total:12,next_transitions:1,photos:10,waiting:2,described:11,analyzed:11,analysis_triples:17,web_search_triples:3,indexed:9,missing_text:1,
        saved_place:12,unavailable_place:0,skipped_place:0,pending_place:0,unknown_place:0,
        analysis_eligible:1,zero_triples:1,index_eligible:1,import_only:0,update_only:1,both:0,unknown_source:11
    }} }
    readonly property var coverageData: { return {state:"ready",actionable:true,updated:1,snapshot:{
        accounts:[accountA,accountB],unique:Object.assign({},accountA.counts,{analysis_triples:21,next_transitions:3})
    }} }

    StubJobs { id: jobs }
    StubViewer { id: viewer }
    QtObject {
        id: browse
        property string view: JSON.stringify({coverage:host.coverageData})
        property string correction: "{}"
        signal recoveryRequested()
        signal removalCommitted(bool restoreFocus)
        function refreshStatus(force: bool): void {}
    }
    Component {
        id: fixture
        App.MainWindow {
            libraryState: "ready"
            libraryTarget: ""
            jobController: jobs
            openPanel: jobs.panel
            browseController: browse
            viewerController: viewer
        }
    }
    TestCase {
        name: "Status"
        when: windowShown

        function init() {
            browse.view = JSON.stringify({coverage: host.coverageData})
            jobs.publish([])
        }

        function test_sortAndAccountRoutes() {
            const shell = createTemporaryObject(fixture, null)
            verify(shell)
            shell.requestActivate()
            tryVerify(() => shell.mainCommandsAvailable)
            shell.run("open_status", null)
            tryVerify(() => shell.statusActive)
            const dashboard = findChild(shell.contentItem, "statusDashboard")
            verify(dashboard)
            compare(findChild(dashboard, "statusMetric_analysis_triples_unique").text, "21")
            compare(findChild(dashboard, "statusMetric_web_search_triples_unique").text, "1")
            compare(findChild(dashboard, "statusMetric_analysis_triples_b").text, "17")
            compare(findChild(dashboard, "statusMetric_web_search_triples_b").text, "3")
            const nextTotal = findChild(dashboard, "statusMetric_next_transitions_unique")
            compare(nextTotal.text, "3")
            compare(nextTotal.Accessible.name, "Next transitions, 3")
            compare(findChild(dashboard, "statusMetric_next_transitions_a").text, "2")
            compare(findChild(dashboard, "statusMetric_next_transitions_b").text, "1")
            compare(dashboard.sortedAccounts[0].id, "a")
            const nextSort = findChild(dashboard, "statusSort_next_transitions")
            nextSort.clicked()
            compare(nextSort.text, "Next transitions ↑")
            compare(dashboard.sortedAccounts[0].id, "b")
            nextSort.clicked()
            compare(nextSort.text, "Next transitions ↓")
            compare(dashboard.sortedAccounts[0].id, "a")
            dashboard.sortRequested("total", true)
            compare(dashboard.sortedAccounts[0].id, "b")
            findChild(dashboard, "statusSort_analysis_triples").clicked()
            compare(dashboard.sortedAccounts[0].id, "a")
            findChild(dashboard, "statusSort_analysis_triples").clicked()
            compare(dashboard.sortedAccounts[0].id, "b")
            dashboard.sortRequested("takeout_photos", true)
            compare(dashboard.sortedAccounts[0].id, "a")
            compare(dashboard.sortedAccounts[1].id, "b")
            dashboard.sortRequested("takeout_photos", false)
            compare(dashboard.sortedAccounts[0].id, "a")
            dashboard.viewRequested("account", "b")
            compare(shell.statusAccount, "b")
            compare(dashboard.account.id, "b")
            verify(findChild(dashboard, "statusAccountCards").visible)
            const library = findChild(dashboard, "statusLibraryCard")
            compare(library.rows.find(row => row[0] === "Next transitions")[1], 1)
            const analysis = findChild(dashboard, "statusAnalysisCard")
            verify(analysis)
            compare(analysis.rows.find(row => row[0] === "Analyze triples")[1], 17)
            compare(analysis.rows.find(row => row[0] === "Web-search triples")[1], 3)

            jobs.calls = []
            dashboard.taskRequested("analyze", host.accountB)
            tryVerify(() => shell.analysisActive)
            verify(jobs.calls.includes("estimateAnalysis b"))
            verify(!jobs.calls.some(call => call.startsWith("start")))

            shell.run("open_status", null)
            const refreshed = findChild(shell.contentItem, "statusDashboard")
            refreshed.taskRequested("index", host.accountA)
            tryVerify(() => shell.indexActive)
            verify(jobs.calls.includes("estimateIndex a"))

            shell.run("open_status", null)
            findChild(shell.contentItem, "statusDashboard").taskRequested("update", host.accountB)
            tryVerify(() => shell.updateActive)
            compare(shell.updateTarget, "b")
            verify(!jobs.calls.some(call => call.startsWith("start")))

            shell.run("open_status", null)
            findChild(shell.contentItem, "statusDashboard").taskRequested("import", host.accountA)
            tryVerify(() => shell.importActive)
            compare(shell.importAccount, "a@example.invalid")
            verify(!jobs.calls.some(call => call.startsWith("start")))
        }

        function test_staleCoverageDisablesTaskButtons() {
            const shell = createTemporaryObject(fixture, null)
            shell.requestActivate()
            tryVerify(() => shell.mainCommandsAvailable)
            browse.view = JSON.stringify({coverage:Object.assign({},host.coverageData,{state:"stale",actionable:false})})
            shell.run("open_status", null)
            const button = findChild(shell.contentItem,"status_index_a")
            verify(button)
            compare(button.enabled,false)
            browse.view = JSON.stringify({coverage:host.coverageData})
            tryVerify(() => findChild(shell.contentItem,"status_index_a").enabled)
            const dashboard = findChild(shell.contentItem, "statusDashboard")
            const table = findChild(dashboard, "statusOverallTable")
            dashboard.taskRequested("analyze", host.accountA)
            verify(shell.statusActive)
            browse.view = JSON.stringify({coverage:{state:"unavailable", snapshot:null}})
            verify(!table.visible)
            browse.view = JSON.stringify({coverage:{state:"loading", snapshot:null}})
            verify(!table.visible)
            const zero = {}
            for (const key of Object.keys(host.accountA.counts))
                zero[key] = 0
            browse.view = JSON.stringify({coverage:{state:"ready", snapshot:{
                accounts: [], unique: zero
            }}})
            tryVerify(() => table.visible)
            compare(findChild(table, "statusMetric_total_unique").text, "0")
            compare(findChild(table, "statusMetric_next_transitions_unique").text, "0")
            dashboard.viewRequested("account", "")
            verify(!findChild(dashboard, "statusAccountSelector").visible)
            verify(!findChild(dashboard, "statusAccountCards").visible)
        }

        function test_refreshKeepsRowsAndScope() {
            const moreAccounts = Array.from({length: 30}, (_, i) => Object.assign({}, host.accountB, {
                id: "extra-" + i, address: "extra-" + i + "@example.invalid"
            }))
            const starting = Object.assign({}, host.coverageData.snapshot, {
                accounts: [host.accountA, host.accountB].concat(moreAccounts)
            })
            browse.view = JSON.stringify({coverage: Object.assign({}, host.coverageData, {snapshot: starting})})
            const shell = createTemporaryObject(fixture, null)
            shell.requestActivate()
            tryVerify(() => shell.mainCommandsAvailable)
            shell.run("open_status", null)
            const dashboard = findChild(shell.contentItem, "statusDashboard")
            const table = findChild(dashboard, "statusOverallTable")
            const action = findChild(dashboard, "status_index_a")
            verify(action)
            const flickable = table.contentItem
            const rows = findChild(dashboard, "statusAccountRows").contentItem
            const summary = findChild(dashboard, "statusMetric_total_unique")
            const pinnedY = summary.mapToItem(dashboard, 0, 0).y
            action.forceActiveFocus()
            verify(action.activeFocus)
            rows.contentY = 50
            compare(summary.mapToItem(dashboard, 0, 0).y, pinnedY)
            flickable.contentX = 100
            const refreshed = Object.assign({}, host.coverageData.snapshot, {
                accounts: [Object.assign({}, host.accountA, {
                    counts: Object.assign({}, host.accountA.counts, {total: 4})
                }), host.accountB].concat(moreAccounts)
            })
            browse.view = JSON.stringify({coverage: Object.assign({}, host.coverageData, {snapshot: refreshed})})
            tryCompare(findChild(dashboard, "statusMetric_total_a"), "text", "4")
            compare(findChild(dashboard, "status_index_a"), action)
            verify(action.activeFocus)
            compare(flickable.contentX, 100)
            compare(rows.contentY, 50)
            dashboard.viewRequested("account", "b")
            compare(dashboard.account.id, "b")
            dashboard.sortRequested("address", true)
            compare(dashboard.account.id, "b")
            browse.view = JSON.stringify({coverage: {state: "refreshing", actionable: false, snapshot: refreshed}})
            compare(dashboard.account.id, "b")
            jobs.calls = []
            dashboard.taskRequested("index", host.accountB)
            verify(shell.statusActive)
            compare(jobs.calls.length, 0)
            browse.view = JSON.stringify({coverage:{state:"ready", actionable: true, snapshot: {
                accounts: [host.accountA, moreAccounts[0]], unique: refreshed.unique
            }}})
            tryCompare(dashboard, "accountId", moreAccounts[0].id)
            dashboard.taskRequested("index", host.accountB)
            verify(shell.statusActive)
            compare(jobs.calls.length, 0)
        }

        function test_scopeHandoffKeepsUnconfirmedStart() {
            const shell = createTemporaryObject(fixture, null)
            shell.requestActivate()
            tryVerify(() => shell.mainCommandsAvailable)
            const originalAnalysis = jobs.analysisSetup
            const originalIndex = jobs.indexSetup
            try {
                const accounts = [host.accountA, host.accountB]
                jobs.analysisSetup = JSON.stringify({account: "a", estimate: {accounts: accounts},
                    pending: {account: "a", all: true, limit: 37}})
                jobs.indexSetup = JSON.stringify({account: "b", accounts: accounts, pending: {account: "b"}})
                jobs.calls = []
                shell.run("open_status", null)
                findChild(shell.contentItem, "statusDashboard").taskRequested("analyze", host.accountB)
                tryVerify(() => shell.analysisActive)
                const analyze = findChild(shell.contentItem, "analyzeSetup")
                compare(analyze.account, "a")
                compare(analyze.all, true)
                compare(findChild(analyze, "callLimitField").text, "37")
                verify(jobs.calls.includes("estimateAnalysis a"))
                shell.run("open_status", null)
                findChild(shell.contentItem, "statusDashboard").taskRequested("index", host.accountA)
                tryVerify(() => shell.indexActive)
                compare(findChild(shell.contentItem, "indexSetup").account, "b")
                verify(jobs.calls.includes("estimateIndex b"))
                verify(!jobs.calls.some(call => call.startsWith("start")))
            } finally {
                jobs.analysisSetup = originalAnalysis
                jobs.indexSetup = originalIndex
            }
        }

        function test_progressUsesSelectedJobId() {
            const shell = createTemporaryObject(fixture, null)
            shell.requestActivate()
            tryVerify(() => shell.mainCommandsAvailable)
            jobs.publish([
                jobs.row("paused-index", "stopped", {kind: "index", account: host.accountA.address, reason: "index_model"}),
                jobs.row("all-analysis", "queued", {kind: "analyze", account: ""}),
                jobs.row("a-update", "stopped", {kind: "update", account: host.accountA.address}),
                jobs.row("other-update", "stopped", {kind: "update", account: host.accountB.address}),
                jobs.row("a-follow-up", "stopped", {kind: "review", account: host.accountA.address,
                    reviewScope: {selected: true}, origin: {id: "a", kind: "analyze"}}),
                jobs.row("chosen", "stopped", {kind: "review", account: "", reviewScope: {selected: true}})
            ])
            shell.run("open_status", null)
            const dashboard = findChild(shell.contentItem, "statusDashboard")
            dashboard.viewRequested("account", "a")
            verify(findChild(dashboard, "statusProgress_paused-index"))
            verify(findChild(dashboard, "statusProgress_all-analysis"))
            verify(!findChild(dashboard, "statusProgress_other-update"))
            verify(findChild(dashboard, "statusProgress_a-follow-up"))
            verify(!findChild(dashboard, "statusProgress_chosen"))
            verify(findChild(dashboard, "statusJob_paused-index").text.includes("DINOv2 model is unavailable"))
            compare(findChild(dashboard, "statusJob_all-analysis").text, "Analyze · All accounts · Queued")
            jobs.calls = []
            const removed = jobs.row("removed-update", "stopped", {kind: "update", account: host.accountA.address})
            dashboard.progressRequested(removed)
            verify(shell.statusActive)
            verify(!jobs.calls.includes("openUpdate removed-update"))
            findChild(dashboard, "statusProgress_a-update").clicked()
            tryVerify(() => shell.updateActive)
            verify(jobs.calls.includes("openUpdate a-update"))
            verify(!jobs.calls.some(call => /^(start|resume|stop|cancel)/.test(call)))
        }
    }
}
