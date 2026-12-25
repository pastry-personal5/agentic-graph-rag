import QtQuick

/// Stands in for the job controller. It records commands and changes nothing.
QtObject {
    id: root

    property string queue: JSON.stringify({state: "ready", upgradeError: ""})
    property string active: JSON.stringify({jobs: [], problems: []})
    property string history: JSON.stringify({rows: [], more: false})
    property string opened: JSON.stringify({id: "", job: null, chooseError: null})
    property string indexSetup: JSON.stringify({account: "", accounts: [], total: 3, indexed: 2, eligible: 1, unavailable: 0, modelConfigured: true})
    property string indexHistory: JSON.stringify({rows: [], more: false})
    property string analysisSetup: JSON.stringify({account: "", estimate: {photos: 2, all: 2, waiting: 1, metered: false}})
    property string analysisHistory: JSON.stringify({rows: [], more: false})
    property string conceptsSetup: JSON.stringify({estimate: {waiting: {labels: 90, known: 10, calls: 2}, all: {labels: 200, known: 0, calls: 5}, metered: true},
        estimateFailed: false, pending: null})
    property string conceptsHistory: JSON.stringify({rows: [], more: false})
    property string reviewSetup: JSON.stringify({scope: null, estimate: {}, estimateFailed: false, pending: null})
    property string reviewHistory: JSON.stringify({rows: [], more: false})
    property string reviewChanges: JSON.stringify({job: "", kind: "", rows: [], counts: [], more: false, loading: false, failed: false,
        shown: null, shownId: "", undo: {state: "", change: "", job: "", undone: 0, restored: 0, skipped: 0}})
    property string updateHistory: JSON.stringify({rows: [], more: false})
    property string openedUpdate: JSON.stringify({id: "", job: null})
    property string issues: JSON.stringify({failed: {rows: [], more: false}, notices: {rows: [], more: false}})
    property string duplicates: JSON.stringify({ready: false, total: 0, otherAccounts: 0, more: false, rows: []})
    property string setup: JSON.stringify({checking: false, error: null, folder: false, names: [], callLimit: 10000, estimate: 0})
    property var calls: []
    signal jobChanged(string job)
    signal started(string id)
    signal startedUpdate(string id)
    signal startedAnalysis(string id)
    signal startedIndex(string id)
    signal startedReview(string id)
    signal startedConcepts(string id)
    signal importHistoryDeleted(string id)
    signal refused(string code)

    readonly property var none: ({stop: false, resume: false, cancel: false, choose: false})

    function row(id: string, state: string, extra: var): var {
        return Object.assign({
            id: id, kind: "import", generation: 0, account: id + "@example.com", state: state, reason: null,
            created: 1, started: null, settled: null, folder: true, names: ["export"],
            position: null, phase: null, progress: null,
            actions: Object.assign({}, none, {
                queued: {cancel: true}, running: {stop: true, cancel: true}, stopped: {resume: true, cancel: true}
            }[state])
        }, extra)
    }

    function publish(jobs: var, problems: var): void {
        active = JSON.stringify({jobs: jobs, problems: problems ?? []})
    }

    function show(job: var): void {
        opened = JSON.stringify({id: job.id, job: job, chooseError: null})
    }

    function call(...args): void { calls = [...calls, args.join(" ")] }
    function validAccount(address: string): bool { return /^[^\s@]+(?:@[^\s@]+)?$/.test(address.trim()) }
    function chooseExport(paths: string): void { call("chooseExport", paths) }
    function removeRecentAccount(address: string): void {
        call("removeRecentAccount", address)
        const value = JSON.parse(setup)
        value.accountHistory = address === "" ? [] : value.accountHistory.filter(entry => entry !== address)
        setup = JSON.stringify(value)
    }
    function removeRecentFolder(path: string): void {
        call("removeRecentFolder", path)
        const value = JSON.parse(setup)
        value.folderHistory = path === "" ? [] : value.folderHistory.filter(entry => entry !== path)
        setup = JSON.stringify(value)
    }
    function refreshRecentFolders(): void { call("refreshRecentFolders") }
    function replaceExport(id: string, generation: int, paths: string): void { call("replaceExport", id, generation, paths) }
    function start(address: string, limit: string, reimport: bool, followUp: string): void {
        call("start", address.includes("@") ? address : address + "@gmail.com", limit, reimport, ...added(followUp))
    }
    function setLimit(id: string, generation: int, limit: string): void { call("setLimit", id, generation, limit) }
    function stop(id: string, generation: int): void { call("stop", id, generation) }
    function resume(id: string, generation: int): void { call("resume", id, generation) }
    function continueWithoutCapturePlaces(id: string, generation: int): void { call("continueWithoutCapturePlaces", id, generation) }
    function cancel(id: string, generation: int): void { call("cancel", id, generation) }
    function moreHistory(): void { call("moreHistory") }
    function deleteImportHistory(id: string): void { call("deleteImportHistory", id) }
    function estimateIndex(account: string): void { call("estimateIndex", account) }
    function startIndex(account: string): void { call("startIndex", account) }
    function moreIndexHistory(): void { call("moreIndexHistory") }
    function estimateAnalysis(account: string): void { call("estimateAnalysis", account) }
    function startAnalysis(account: string, all: bool, limit: string, followUp: string): void {
        call("startAnalysis", account, all, limit, ...added(followUp))
    }
    /// The limit of the job to add when a run is done, if one was asked for.
    function added(followUp: string): var { return followUp === "" ? [] : ["then", followUp] }
    function moreAnalysisHistory(): void { call("moreAnalysisHistory") }
    function estimateConcepts(): void { call("estimateConcepts") }
    function startConcepts(all: bool, limit: string): void { call("startConcepts", all, limit) }
    function moreConceptsHistory(): void { call("moreConceptsHistory") }
    function estimateReview(scope: string): void {
        call("estimateReview", scope)
        reviewSetup = JSON.stringify(Object.assign(JSON.parse(reviewSetup), {scope: JSON.parse(scope)}))
    }
    function startReview(scope: string, limit: string): void { call("startReview", scope, limit) }
    function moreReviewHistory(): void { call("moreReviewHistory") }
    function openReviewChanges(job: string, kind: string): void {
        call("openReviewChanges", job, kind)
        reviewChanges = JSON.stringify(Object.assign(JSON.parse(reviewChanges), {job: job, kind: kind}))
    }
    function moreReviewChanges(): void { call("moreReviewChanges") }
    function showReviewChange(id: string): void { call("showReviewChange", id) }
    function undoReview(job: string, change: string): void { call("undoReview", job, change) }
    function moreUpdateHistory(): void { call("moreUpdateHistory") }
    function moreUpdateCopies(likely: bool): void { call("moreUpdateCopies", likely) }
    function moreViewerIssues(failed: bool): void { call("moreViewerIssues", failed) }
    function refreshReports(): void { call("refreshReports") }
    property string statistics: JSON.stringify({id: "", ready: false})
    property int statisticsLoads: 0
    function loadStatistics(): void { statisticsLoads += 1 }
    property string importItem: JSON.stringify({following: true, previous: false, next: false})
    function showImportItem(step: string, id: string): void { call("showImportItem", step, id) }
    function loadImportPhoto(side: int, originals: bool): void { call("loadImportPhoto", side, originals) }
    function pauseImportItem(): void { call("pauseImportItem") }
    function closeImportItem(): void { call("closeImportItem") }
    property int activityHolds: 0
    function holdRecentActivity(): void { activityHolds += 1 }
    function openUpdate(id: string): void {
        call("openUpdate", id)
        openedUpdate = JSON.stringify({id: id, job: JSON.parse(active).jobs.find(job => job.id === id) ?? null})
    }
    function moreIssues(failed: bool): void { call("moreIssues", failed) }
    function moreDuplicates(): void { call("moreDuplicates") }
    function upgrade(paths: string): void { call("upgrade", paths) }
    function open(id: string): void {
        call("open", id)
        const job = [...JSON.parse(active).jobs, ...JSON.parse(history).rows, ...JSON.parse(indexHistory).rows, ...JSON.parse(reviewHistory).rows].find(job => job.id === id)
        opened = JSON.stringify({id: id, job: job ?? null, chooseError: null})
    }

    /// Replaces the system open panel.
    property QtObject panel: QtObject {
        property string answer: "[]"
        property int folderRequests: 0
        function choose(oneFile: bool, message: string, prompt: string): string { return answer }
        function chooseFolder(message: string, prompt: string): string {
            folderRequests += 1
            return answer
        }
    }
}
