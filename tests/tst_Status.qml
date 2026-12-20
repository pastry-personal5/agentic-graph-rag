import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 1200
    height: 800

    readonly property var accountA: { return {id:"a",address:"a@example.invalid",imported:true,takeout:{counts:{photos:100,videos:7,other:2},scanned_ms:1000},counts:{
        total:3,photos:2,waiting:3,described:1,analyzed:2,analysis_triples:4,web_search_triples:null,indexed:1,missing_text:1,
        saved_place:0,unavailable_place:1,skipped_place:0,pending_place:1,unknown_place:1,
        analysis_eligible:0,zero_triples:1,index_eligible:1,import_only:0,update_only:0,both:1,unknown_source:2
    }} }
    readonly property var accountB: { return {id:"b",address:"b@example.invalid",imported:true,counts:{
        total:12,photos:10,waiting:2,described:11,analyzed:11,analysis_triples:17,web_search_triples:null,indexed:9,missing_text:1,
        saved_place:12,unavailable_place:0,skipped_place:0,pending_place:0,unknown_place:0,
        analysis_eligible:1,zero_triples:1,index_eligible:1,import_only:0,update_only:1,both:0,unknown_source:11
    }} }
    readonly property var coverageData: { return {state:"ready",updated:1,snapshot:{
        accounts:[accountA,accountB],unique:Object.assign({},accountA.counts,{analysis_triples:21})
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
            compare(findChild(dashboard, "statusMetric_web_search_triples_unique").text, "—")
            compare(findChild(dashboard, "statusMetric_analysis_triples_b").text, "17")
            compare(findChild(dashboard, "statusMetric_web_search_triples_b").text, "—")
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
            const analysis = findChild(dashboard, "statusAnalysisCard")
            verify(analysis)
            compare(analysis.rows.find(row => row[0] === "Analyze triples")[1], 17)
            compare(analysis.rows.find(row => row[0] === "Web-search triples")[1], "Planned (M21)")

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
            browse.view = JSON.stringify({coverage:Object.assign({},host.coverageData,{state:"stale"})})
            shell.run("open_status", null)
            const button = findChild(shell.contentItem,"status_index_a")
            verify(button)
            compare(button.enabled,false)
            browse.view = JSON.stringify({coverage:host.coverageData})
            tryVerify(() => findChild(shell.contentItem,"status_index_a").enabled)
        }
    }
}
