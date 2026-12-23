import QtQuick
import QtTest
import QtQuick.Controls.Fusion
import "../qml"

Item {
    id: stage
    width: 900
    height: 700

    readonly property var filter: ({account: "", all: false, from: "", to: ""})
    readonly property var estimate: ({items: 9, eligible: 4, waiting: 2, reviewed: 3, imageless: 0, undated: 0,
        calls: 12, metered: true, accounts: [{id: "a", address: "ann@example.com"}]})

    function change(sequence: int, extra: var): var {
        return Object.assign({id: "c" + sequence, sequence: sequence, kind: "corrected", reason: "Reason " + sequence,
            affected: 1, undone: false, job: "r", item: "m", media: "m", claims: 1, current: 1, title: "Beach",
            predicate: "depicts", from: "cat", to: "dog", observation: "A dog on sand", offset: null,
            quotes: ["dog"], replaced: null}, extra)
    }

    function page(rows: var, extra: var): var {
        return Object.assign({job: "r", kind: "", rows: rows, counts: [["corrected", 2], ["removed", 1]], current: "Beach",
            more: false, loading: false, failed: false, shown: null, shownId: "",
            undo: {state: "", change: "", job: "", undone: 0, restored: 0, skipped: 0}}, extra)
    }

    function job(state: string, extra: var): var {
        return Object.assign({id: "r", kind: "review", generation: 0, account: "", state: state, reason: null, phase: null,
            reviewScope: {all: false, from: null, to: null}, actions: {}, calls: {limit: 50, used: 3, reserved: 0, failed: 0},
            analysisProgress: {total: 10, settled: 4, succeeded: 3, skipped: 0, failed: 1, triples: 3, kept: 2, checked: 31}}, extra)
    }

    Component {
        id: setupPane
        ReviewSetup {
            width: stage.width
            height: stage.height
            setup: ({scope: stage.filter, estimate: stage.estimate})
            defaultLimit: 10000
        }
    }

    Component {
        id: progressPane
        ReviewProgress {
            width: stage.width
            height: stage.height
            defaultLimit: 10000
            available: true
            job: stage.job("running", {})
            changes: stage.page([stage.change(3, {}), stage.change(2, {}), stage.change(1, {})], {})
            issues: ({rows: [], more: false})
        }
    }

    Component { id: undoSheet; ReviewUndoSheet {} }
    Component { id: spy; SignalSpy {} }

    TestCase {
        name: "Review"
        when: windowShown

        function watch(target: var, name: string): var {
            return createTemporaryObject(spy, stage, {target: target, signalName: name})
        }

        function test_startSendsTheShownScope() {
            const pane = createTemporaryObject(setupPane, stage)
            const starts = watch(pane, "startRequested")
            const estimates = watch(pane, "estimateRequested")
            compare(findChild(pane, "reviewEstimate").text, "Matching items: 4")
            verify(findChild(pane, "reviewLeftOut").text.includes("2"))
            verify(findChild(pane, "reviewGoToAnalyze").visible)
            findChild(pane, "startReview").clicked()
            compare(starts.count, 1)
            compare(JSON.parse(starts.signalArguments[0][0]), stage.filter)

            // An older estimate must not enable the new choice.
            findChild(pane, "reviewAllItems").click()
            tryCompare(estimates, "count", 1)
            compare(JSON.parse(estimates.signalArguments[0][0]).all, true)
            compare(findChild(pane, "startReview").enabled, false)
            pane.setup = {scope: JSON.parse(estimates.signalArguments[0][0]), estimate: Object.assign({}, stage.estimate, {eligible: 7})}
            compare(findChild(pane, "reviewEstimate").text, "Matching items: 7")
            compare(findChild(pane, "startReview").enabled, true)
        }

        function test_datesAreChecked_data() {
            return [
                {tag: "format", from: "6/30/2026", to: "", valid: false},
                {tag: "day", from: "2026-02-30", to: "", valid: false},
                {tag: "order", from: "2026-07-01", to: "2026-06-30", valid: false},
                {tag: "range", from: "2026-06-01", to: "2026-06-30", valid: true},
                {tag: "open", from: "", to: "2026-06-30", valid: true}
            ]
        }

        function test_datesAreChecked(row: var) {
            const pane = createTemporaryObject(setupPane, stage)
            const estimates = watch(pane, "estimateRequested")
            findChild(pane, "reviewFrom").text = row.from
            findChild(pane, "reviewTo").text = row.to
            compare(pane.datesValid, row.valid)
            compare(findChild(pane, "reviewDateError").visible, !row.valid)
            if (row.valid) {
                tryVerify(() => estimates.count > 0)
                const scope = JSON.parse(estimates.signalArguments[estimates.count - 1][0])
                compare([scope.from, scope.to], [row.from, row.to])
            } else {
                compare(findChild(pane, "startReview").enabled, false)
                wait(20)
                compare(estimates.count, 0)
            }
        }

        function test_emptySelectionsSayWhy_data() {
            return [
                {tag: "library", estimate: {items: 0, eligible: 0, waiting: 0}, text: "no items", target: "reviewGoToImport"},
                {tag: "analysis", estimate: {items: 5, eligible: 0, waiting: 5}, text: "need analysis", target: "reviewGoToAnalyze"},
                {tag: "reviewed", estimate: {items: 5, eligible: 0, waiting: 0}, text: "have been reviewed", target: ""},
                {tag: "imagery", estimate: {items: 5, eligible: 5, waiting: 0, imageless: 5}, text: "no saved previews", target: "reviewGoToImport"}
            ]
        }

        function test_emptySelectionsSayWhy(row: var) {
            const pane = createTemporaryObject(setupPane, stage, {setup: {scope: stage.filter,
                estimate: Object.assign({}, stage.estimate, row.estimate)}})
            verify(findChild(pane, "reviewEstimate").text.includes(row.text), findChild(pane, "reviewEstimate").text)
            compare(findChild(pane, "startReview").enabled, false)
            for (const name of ["reviewGoToImport", "reviewGoToAnalyze"])
                compare(findChild(pane, name).visible, name === row.target)
        }

        function test_selectedItemsReplaceTheFilters() {
            const pane = createTemporaryObject(setupPane, stage, {items: ["x", "y"],
                setup: {scope: {items: ["x", "y"]}, estimate: Object.assign({}, stage.estimate, {items: 2, eligible: 2})}})
            const filters = watch(pane, "filterRequested")
            const starts = watch(pane, "startRequested")
            verify(findChild(pane, "reviewSelectedItems").text.includes("2"))
            compare(findChild(pane, "reviewUnreviewedItems").visible, false)
            compare(findChild(pane, "reviewFrom").visible, false)
            findChild(pane, "startReview").clicked()
            compare(JSON.parse(starts.signalArguments[0][0]), {items: ["x", "y"]})
            findChild(pane, "reviewChooseByFilter").clicked()
            compare(filters.count, 1)
        }

        function test_anUnconfirmedStartIsRepeatedUnchanged() {
            const scope = {account: "a", all: true, from: "2026-01-01", to: ""}
            const pane = createTemporaryObject(setupPane, stage, {setup: {scope: scope, estimate: {}, pending: {scope: scope, limit: 40}}})
            const starts = watch(pane, "startRequested")
            const start = findChild(pane, "startReview")
            compare(start.text, "Retry start")
            compare(findChild(pane, "reviewAllItems").checked, true)
            compare(findChild(pane, "reviewFrom").text, "2026-01-01")
            start.clicked()
            compare(JSON.parse(starts.signalArguments[0][0]), scope)
        }

        function test_progressCountsWhatWasDone() {
            const pane = createTemporaryObject(progressPane, stage)
            compare(findChild(pane, "reviewedItems").text, "3 of 10 items reviewed")
            compare(findChild(pane, "reviewCheckedTriples").text, "31 triples checked")
            compare(findChild(pane, "reviewCurrentItem").text, "Checking: Beach")
            compare(findChild(pane, "reviewCounts").text, "Corrected: 2 · Removed: 1")
            compare(findChild(pane, "undoAllReviewChanges").visible, false)
            compare(findChild(pane, "reviewTimeLeft").visible, false)
            pane.job = stage.job("done", {})
            compare(findChild(pane, "undoAllReviewChanges").visible, true)
            compare(findChild(pane, "reviewCurrentItem").visible, false)
        }

        function test_theTimeLeftIsMeasuredInThisRun() {
            const pane = createTemporaryObject(progressPane, stage)
            pane.pace = {id: "r", generation: 0, at: Date.now() - 120000, settled: 0, now: Date.now()}
            pane.job = stage.job("running", {analysisProgress: Object.assign({}, pane.job.analysisProgress, {settled: 6})})
            compare(findChild(pane, "reviewTimeLeft").visible, true)
            // Six items took two minutes, so four take about 80 seconds.
            compare(findChild(pane, "reviewTimeLeft").minutes, 2)
            pane.job = stage.job("running", {generation: 1})
            compare(findChild(pane, "reviewTimeLeft").visible, false)
        }

        function test_newChangesKeepTheReadingPosition() {
            const rows = Array.from({length: 40}, (_, index) => stage.change(40 - index, {}))
            const pane = createTemporaryObject(progressPane, stage, {changes: stage.page(rows, {})})
            const list = findChild(pane, "reviewChangesList")
            tryVerify(() => list.height > 0 && list.itemAtIndex(0) !== null)
            list.positionViewAtIndex(15, ListView.Beginning)
            list.contentY += 11
            const at = () => list.indexAt(2, list.contentY + 1)
            const top = rows[at()].id
            const offset = list.contentY - list.itemAtIndex(at()).y
            const newer = [stage.change(43, {}), stage.change(42, {}), stage.change(41, {})].concat(rows)
            pane.changes = stage.page(newer, {})
            tryVerify(() => newer[at()]?.id === top)
            fuzzyCompare(list.contentY - list.itemAtIndex(at()).y, offset, 1)
        }

        function test_undoKeepsFocusOnItsRow() {
            const pane = createTemporaryObject(progressPane, stage, {changes: stage.page([stage.change(2, {}), stage.change(1, {})], {})})
            const undos = watch(pane, "undoRequested")
            const list = findChild(pane, "reviewChangesList")
            tryVerify(() => list.itemAtIndex(0) !== null)
            const row = list.itemAtIndex(0)
            const undo = findChild(row, "undoReviewChange")
            undo.forceActiveFocus()
            undo.clicked()
            compare(undos.signalArguments[0][0], "c2")
            pane.changes = stage.page([stage.change(2, {undone: true, current: 0}), stage.change(1, {})],
                {undo: {state: "done", change: "c2", job: "r", undone: 1, restored: 1, skipped: 0}})
            compare(undo.visible, false)
            compare(findChild(row, "reviewChangeState").text, "Undone")
            verify(findChild(row, "reviewChangeEvidence").activeFocus)
        }

        function test_unavailableUndoSaysWhy_data() {
            return [
                {tag: "owner", replaced: "owner", text: "owner edit"},
                {tag: "review", replaced: "review", text: "later review"},
                {tag: "analysis", replaced: "analysis", text: "newer analysis"},
                {tag: "removed", replaced: "removed", text: "depends on was removed"}
            ]
        }

        function test_unavailableUndoSaysWhy(row: var) {
            const pane = createTemporaryObject(progressPane, stage, {changes: stage.page([stage.change(1, Object.assign({current: 0, replaced: row.replaced}, row.replaced === "removed" ? {from: null, to: null} : {}))], {})})
            const list = findChild(pane, "reviewChangesList")
            tryVerify(() => list.itemAtIndex(0) !== null)
            compare(findChild(list.itemAtIndex(0), "undoReviewChange").visible, false)
            verify(findChild(list.itemAtIndex(0), "reviewChangeState").text.includes(row.text))
            compare(list.itemAtIndex(0).Accessible.name, row.replaced === "removed" ? "Corrected" : "Corrected “cat” to “dog”")
        }

        function test_evidenceAndFilterOpenOnRequest() {
            const pane = createTemporaryObject(progressPane, stage, {changes: stage.page([stage.change(1, {offset: [90, 30]})], {})})
            const list = findChild(pane, "reviewChangesList")
            tryVerify(() => list.itemAtIndex(0) !== null)
            const seen = findChild(list.itemAtIndex(0), "reviewObservation")
            compare(seen.visible, false)
            findChild(list.itemAtIndex(0), "reviewChangeEvidence").clicked()
            compare(seen.visible, true)
            compare(seen.text, "Seen at 3 s: A dog on sand")
            const kinds = watch(pane, "kindRequested")
            const box = findChild(pane, "reviewChangeKind")
            box.currentIndex = 3
            box.activated(3)
            compare(kinds.signalArguments[0][0], "removed")
        }

        function test_theRequestedChangeIsShown() {
            const pane = createTemporaryObject(progressPane, stage, {changes: stage.page([], {shownId: "c9",
                shown: stage.change(9, {kind: "removed", from: "cat"})})})
            const dismissed = watch(pane, "changeDismissed")
            tryVerify(() => findChild(pane, "reviewShownChange") !== null)
            verify(findChild(findChild(pane, "reviewShownChange"), "reviewObservation").visible)
            findChild(pane, "dismissReviewChange").clicked()
            compare(dismissed.count, 1)
        }

        function test_itemsWithoutATitleHaveANeutralName_data() {
            return [
                { tag: "photo", change: { title: "", media_kind: "photo" }, name: "Untitled photo" },
                { tag: "video", change: { title: "", media_kind: "video" }, name: "Untitled video" },
                { tag: "removed", change: { title: "", media: null }, name: "Removed item" }
            ]
        }

        function test_itemsWithoutATitleHaveANeutralName(row: var) {
            const pane = createTemporaryObject(progressPane, stage, {changes: stage.page([stage.change(1, row.change)], {})})
            const list = findChild(pane, "reviewChangesList")
            tryVerify(() => list.itemAtIndex(0) !== null)
            verify(findChild(list.itemAtIndex(0), "reviewChangeItem").text.startsWith(row.name + " · "))
        }

        function test_undoingEverythingNeedsConfirmation() {
            const pane = createTemporaryObject(progressPane, stage, {job: stage.job("done", {})})
            const all = watch(pane, "undoAllRequested")
            findChild(pane, "undoAllReviewChanges").clicked()
            compare(all.count, 1)

            const sheet = createTemporaryObject(undoSheet, stage)
            const confirmed = watch(sheet, "undoConfirmed")
            sheet.ask(pane.job)
            tryCompare(sheet, "opened", true)
            verify(findChild(sheet, "keepReviewChanges").activeFocus)
            keyClick(Qt.Key_Escape)
            tryCompare(sheet, "visible", false)
            compare(confirmed.count, 0)
            sheet.ask(pane.job)
            tryCompare(sheet, "opened", true)
            findChild(sheet, "confirmUndoReview").clicked()
            compare(confirmed.signalArguments[0][0], "r")

            pane.changes = stage.page([stage.change(1, {})], {undo: {state: "running", change: "", job: "r", undone: 2, restored: 2, skipped: 0}})
            compare(findChild(pane, "undoAllReviewChanges").enabled, false)
            verify(findChild(pane, "reviewUndoStatus").text.includes("2 undone"))
            pane.changes = stage.page([stage.change(1, {})], {undo: {state: "done", change: "", job: "r", undone: 3, restored: 3, skipped: 1}})
            verify(findChild(pane, "reviewUndoStatus").text.includes("1."))
        }
    }
}
