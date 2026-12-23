pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml" as App

Item {
    id: root

    width: 900
    height: 800

    Component {
        id: fixture

        Item {
            id: app

            property alias stub: stub
            property alias review: review
            property var place: ({})

            width: 900
            height: 800

            QtObject {
                id: stub

                property var state: ({
                    job: "job", status: "loading", account: "new@example.invalid", accounts: [], others: null, other: null,
                    incoming: true, counted: false, total: 0, clear: 0, more: false, decided: false, decidedTotal: null,
                    decidedMore: false, freezing: false, sheet: null, progress: null, result: null
                })
                property var data: ({pairs: [], decisions: []})
                property string transfers: JSON.stringify(state)
                property string transferRows: JSON.stringify(data)
                property var calls: []

                function update(changes: var): void { state = Object.assign({}, state, changes) }
                function call(...args): void { calls = [...calls, args.join(" ")] }
                function openTransfers(job: string): void { call("open", job) }
                function setTransferView(other: string, incoming: bool): void {
                    call("view", other, incoming)
                    update({other: other || null, incoming: incoming})
                }
                function showDecided(decided: bool): void { call("decided", decided); update({decided: decided}) }
                function moreTransfers(): void { call("more") }
                function decideTransfer(item: string, other: string, account: string, decision: string): void {
                    call("decide", item, other, account, decision)
                }
                function prepareTransfers(items: string): void { call("prepare", items) }
                function prepareUndo(keys: string): void { call("prepareUndo", keys) }
                function undoTransfer(key: string): void { call("undo", key) }
                function confirmTransfers(decision: string): void { call("confirm", decision); update({sheet: null}) }
                function cancelTransfers(): void { call("cancel"); update({sheet: null}) }
                function stopTransfers(): void { call("stop") }
                function retryTransfers(): void { call("retry") }
            }

            App.TransferConfirmation {
                id: review
                anchors.fill: parent
                controller: stub
                jobId: "job"
                place: app.place
                onPlaceSaved: place => app.place = place
            }
        }
    }

    TestCase {
        id: test
        name: "TransferConfirmation"
        when: windowShown

        function init() { failOnWarning(/TypeError/) }

        function side(id: string, account: string, extra: var): var {
            return Object.assign({id: id, kind: "photo", instant: 1700000000000, localTime: null, image: "", title: null,
                account: account, accountId: account, size: [4032, 3024], duration: null, movedTo: null,
                historical: false, historicalAccounts: [], accounts: [account]}, extra)
        }

        function pair(id: string, clear: bool, extra: var): var {
            return {id: id, more: false, item: side(id, "new@example.invalid", {}),
                matches: [Object.assign({other: side("old-" + id, "old@example.invalid", {}), evidence: "details", clear: clear,
                    similarity: 0.98}, extra)]}
        }

        function decision(key: string, extra: var): var {
            return Object.assign({key: key, decision: "move", time: 1700000000000, seenAgain: false,
                source: side("s" + key, "old@example.invalid", {historical: true}),
                destination: side("d" + key, "new@example.invalid", {})}, extra)
        }

        function open(state: var, data: var): var {
            const app = createTemporaryObject(fixture, root)
            verify(!!app, "Component exists")
            compare(last(app), "open job")
            app.stub.update(Object.assign({status: "ready", others: 1, counted: true,
                accounts: [{id: "old", address: "old@example.invalid"}]}, state))
            app.stub.data = Object.assign({pairs: [], decisions: []}, data)
            verify(waitForPolish(root.Window.window))
            return app
        }

        function control(parent: var, name: string): var {
            tryVerify(() => findChild(parent, name) !== null, 5000)
            return findChild(parent, name)
        }

        function openSheet(app: var): var {
            const sheet = findChild(root.Window.window, "transferConfirmationSheet")
                ?? findChild(app.review, "transferConfirmationSheet")
            return sheet?.opened ? sheet : null
        }

        function last(app: var): string { return app.stub.calls[app.stub.calls.length - 1] }

        function shown(item: var): string {
            return [item.text ?? "", ...Array.from(item.children).map(shown)].join(" ")
        }

        function test_emptyStatesSayWhy_data() {
            return [
                {tag: "loading", state: {status: "loading", counted: false}, text: "Looking for possible moves and copies…"},
                {tag: "counting", state: {counted: false}, text: "Looking for possible moves and copies…"},
                {tag: "no matches", state: {}, text: "No possible moves or copies found."},
                {tag: "one account", state: {others: 0}, text: "There is no other imported account to compare."},
                {tag: "no decisions", state: {decided: true, decidedTotal: 0}, text: "No decisions for these accounts."}
            ]
        }

        function test_emptyStatesSayWhy(data: var) {
            const app = open(data.state, {})
            const empty = control(app.review, "transferEmpty")
            tryCompare(empty, "visible", true)
            compare(empty.text, data.text)
        }

        function test_pairsShowBothSidesAndTheEvidence() {
            const video = pair("b", false, {evidence: "resized", similarity: null})
            video.matches.push(Object.assign({}, video.matches[0], {other: side("other-b", "old@example.invalid", {movedTo: "third@example.invalid"})}))
            video.more = true
            const app = open({total: 2, clear: 1}, {pairs: [pair("a", true, {}), video]})
            const first = control(app.review, "transfer-a")
            // The items came to the job's account, so the match is the source.
            compare(control(control(first, "transferSource"), "transferAccount").text, "old@example.invalid")
            compare(control(control(first, "transferDestination"), "transferAccount").text, "new@example.invalid")
            verify(shown(first).includes("4,032 × 3,024 pixels"))
            compare(control(first, "transferEvidence").text,
                "The filenames, dimensions and capture times match. · Visual similarity: 0.980")
            const second = control(app.review, "transfer-b")
            verify(control(second, "transferEvidence").text.includes("Not indexed · Several items could match."))
            verify(shown(second).includes("Already moved to third@example.invalid"))
            verify(shown(second).includes("This item has more matches. The closest 2 are shown."))
            compare(control(second, "selectTransfer").visible, false)
            mouseClick(control(first, "moveTransfer"))
            tryVerify(() => last(app) === "decide a old-a old@example.invalid move")
            mouseClick(control(first, "distinctTransfer"))
            tryVerify(() => last(app) === "decide a old-a old@example.invalid distinct")

            mouseClick(control(app.review, "swapTransferAccounts"))
            tryVerify(() => last(app) === "view  false")
            tryCompare(control(app.review, "transferTo"), "visible", true)
        }

        function test_allClearMatchesWaitForTheTotal() {
            const app = open({counted: false, total: 1, clear: 1}, {pairs: [pair("a", true, {})]})
            const all = control(app.review, "confirmClearTransfers")
            compare(all.enabled, false)
            compare(control(app.review, "transferCounts").text, "Items with matches so far: 1 · Clear: 1")
            app.stub.update({counted: true, total: 4812, clear: 4800})
            tryCompare(all, "enabled", true)
            compare(control(app.review, "transferCounts").text, "Items with matches: 4,812 · Clear: 4,800")
            mouseClick(all)
            tryVerify(() => last(app) === "prepare null")
        }

        function test_selectionOpensASheetThatCancelsByDefault() {
            const app = open({total: 2, clear: 2}, {pairs: [pair("a", true, {}), pair("b", true, {})]})
            const confirm = control(app.review, "confirmSelectedTransfers")
            compare(confirm.enabled, false)
            mouseClick(control(control(app.review, "transfer-a"), "selectTransfer"))
            tryCompare(confirm, "enabled", true)
            mouseClick(confirm)
            tryVerify(() => last(app) === 'prepare ["a"]')

            for (const choice of ["cancel", "copy", "move", "undo"]) {
                app.stub.update({sheet: {undo: choice === "undo", count: 1240, corrected: 3}})
                tryCompare(app.review, "confirmationOpen", true)
                // The last sheet can outlive its closing for a moment.
                tryVerify(() => openSheet(app) !== null)
                const sheet = openSheet(app)
                compare(sheet.title, choice === "undo" ? "Undo 1,240 decisions?" : "Confirm 1,240 clear matches?")
                verify(findChild(sheet.contentItem, "transferAccounts").text.includes("To: new@example.invalid"))
                verify(findChild(sheet.contentItem, "transferCorrections").text.startsWith("3 sources"))
                tryCompare(findChild(sheet.footer, "cancelTransfers"), "activeFocus", true)
                if (choice === "cancel")
                    keyClick(Qt.Key_Return)
                else
                    mouseClick(findChild(sheet.footer, choice + "Transfers"))
                tryVerify(() => last(app) === (choice === "cancel" ? "cancel" : "confirm " + choice))
                tryCompare(app.review, "confirmationOpen", false)
            }
        }

        function test_progressStopsAndReportsWhatHappened() {
            const app = open({total: 1, clear: 1}, {pairs: [pair("a", true, {})]})
            app.stub.update({progress: {undo: false, done: 200, total: 1240, single: false, stopping: false}})
            tryCompare(control(app.review, "transferProgress"), "text", "Recording: 200 of 1,240")
            compare(control(app.review, "moveTransfer").enabled, false)
            verify(waitForPolish(root.Window.window))
            mouseClick(control(app.review, "stopTransfers"))
            tryVerify(() => last(app) === "stop")
            app.stub.update({progress: null, result: {undo: false, recorded: 390, skipped: 10, left: 840}})
            tryCompare(control(app.review, "transferResult"), "text",
                "390 recorded · 10 skipped because the library changed · 840 not processed because you stopped")
        }

        function test_failureKeepsTheRowsAndRetries() {
            const app = open({total: 1, clear: 1}, {pairs: [pair("a", true, {})]})
            app.stub.update({status: "error"})
            tryCompare(control(app.review, "transferError"), "visible", true)
            compare(control(app.review, "transferList").count, 1)
            verify(waitForPolish(root.Window.window))
            mouseClick(control(app.review, "retryTransfers"))
            tryVerify(() => last(app) === "retry")
        }

        function test_decisionsAreOffWithAReason() {
            const app = open({total: 1, clear: 1}, {pairs: [pair("a", true, {})]})
            app.review.unavailable = "Upgrade first."
            tryCompare(control(app.review, "transferUnavailable"), "text", "Upgrade first.")
            for (const name of ["moveTransfer", "copyTransfer", "distinctTransfer", "selectTransfer", "confirmClearTransfers"])
                compare(control(app.review, name).enabled, false)
        }

        function test_decidedListUndoesOneSomeOrAll() {
            const app = open({decided: true, decidedTotal: 2}, {decisions: [decision("k2", {seenAgain: true}), decision("k1", {})]})
            const first = control(app.review, "transfer-k2")
            compare(control(first, "decisionSeenAgain").text, "Seen again in old@example.invalid")
            compare(control(control(app.review, "transfer-k1"), "decisionSeenAgain").visible, false)
            verify(shown(first).includes("Historical record"))
            mouseClick(control(first, "undoDecision"))
            tryVerify(() => last(app) === "undo k2")
            const some = control(app.review, "undoSelectedTransfers")
            compare(some.enabled, false)
            const box = control(first, "selectDecision")
            mouseClick(box, 10, box.height / 2)
            tryCompare(some, "enabled", true)
            mouseClick(some)
            tryVerify(() => last(app) === 'prepareUndo ["k2"]')
            mouseClick(control(app.review, "undoAllTransfers"))
            tryVerify(() => last(app) === "prepareUndo null")
        }

        // The rows of the list being left outlive the change for a moment.
        function test_switchingListsKeepsEachRowComplete() {
            const app = open({total: 1, clear: 1, decidedTotal: 1}, {pairs: [pair("p1", true, {})], decisions: [decision("k1", {})]})
            control(app.review, "transfer-p1")
            mouseClick(control(app.review, "transfersDecided"))
            control(app.review, "transfer-k1")
            mouseClick(control(app.review, "transfersToReview"))
            control(app.review, "transfer-p1")
        }

        function test_refreshAndReturnKeepSelectionAndScroll() {
            const pairs = Array.from({length: 40}, (_, index) => pair("p" + index, true, {}))
            const app = open({total: 40, clear: 40}, {pairs: pairs})
            const list = control(app.review, "transferList")
            app.review.choose("p12", true)
            list.positionViewAtIndex(12, ListView.Beginning)
            list.forceLayout()
            list.contentY += 30
            tryVerify(() => app.place.anchor?.key === "p12")
            const offset = app.place.anchor.offset

            // The first pair was decided, so the list is one row shorter.
            app.stub.data = {pairs: pairs.slice(1), decisions: []}
            tryCompare(list, "count", 39)
            compare(app.place.anchor.key, "p12")
            compare(app.place.anchor.offset, offset)

            app.review.destroy()
            const again = reviewFixture.createObject(app, {controller: app.stub, place: app.place})
            verify(!!again, "Component exists")
            const returned = control(again, "transferList")
            tryVerify(() => returned.count === 39 && returned.height > 0)
            tryVerify(() => again.anchor()?.key === "p12")
            compare(again.chosen, ["p12"])
        }
    }

    Component {
        id: reviewFixture

        App.TransferConfirmation {
            width: 900
            height: 800
            jobId: "job"
        }
    }
}
