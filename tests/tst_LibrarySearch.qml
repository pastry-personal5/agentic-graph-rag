import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 700
    height: 450

    StubJobs { id: jobs }

    Component {
        id: searchStub
        QtObject {
            property var state: ({search: {status: "idle"}, account: "", accounts: [
                {id: "a", address: "alpha@example.invalid"},
                {id: "b", address: "beta@example.invalid"}
            ], count: 0, selected: {}, focus: "", removal: {busy: false}, bulk: {count: null}})
            readonly property string view: JSON.stringify(state)
            property string rows: "[]"
            property string invocation: ""

            function update(changes) {
                state = Object.assign({}, state, changes)
            }
            function findSimilar(media, account) { invocation = "similar " + media + " " + account }
            function poll() {}
            function submitSearch(text) { invocation = "submit " + text }
            function loadMore(older) { invocation = "next " + older }
            function retrySearch(details) { invocation = details ? "retry details" : "retry" }
            function setAccount(account) { invocation = "scope " + account }
            function prepareRemoval(tree, summary) {
                invocation = "prepare " + tree
                update({bulk: {count: 2, elsewhere: 1, summary: summary}})
            }
            function confirmRemoval() {
                invocation = "confirm"
                update({bulk: {count: null}})
            }
            function cancelRemoval() {
                invocation = "cancel"
                update({bulk: {count: null}})
            }
        }
    }

    Component {
        id: shellFixture
        App.MainWindow {
            libraryState: "ready"
            libraryTarget: ""
            jobController: jobs
            openPanel: jobs.panel
        }
    }

    TestCase {
        name: "LibrarySearch"
        when: windowShown

        function test_liveRouteKeepsTheDraftAndPagedResults() {
            const search = createTemporaryObject(searchStub, host)
            const shell = createTemporaryObject(shellFixture, null, {searchController: search})
            shell.requestActivate()
            tryCompare(shell, "findAvailable", true)
            shell.run("open_browse", null)
            shell.run("find_photos", null)
            const field = findChild(shell.contentItem, "searchField")
            tryCompare(field, "activeFocus", true)
            keyClick(Qt.Key_T)
            keyClick(Qt.Key_E)
            keyClick(Qt.Key_A)
            keyClick(Qt.Key_Return)
            compare(search.invocation, "submit tea")
            compare(shell.searchDraft, "tea")
            const row = {id: "one", title: "Tea", accounts: [], kind: "video", image: "", localTime: null, instant: null}
            search.rows = JSON.stringify([row])
            search.update({search: {status: "ready", more: true}})
            tryCompare(findChild(shell.contentItem, "liveSearchResults"), "count", 1)
            const next = findChild(shell.contentItem, "searchNextPage")
            mouseClick(next)
            compare(search.invocation, "next true")
            search.update({search: {status: "failed", more: true, detailFailed: true}})
            tryCompare(next, "text", "Retry")
            tryCompare(findChild(shell.contentItem, "liveSearchResults"), "count", 1)
            mouseClick(next)
            compare(search.invocation, "retry")
            const retryDetails = findChild(shell.contentItem, "searchRetryDetails")
            mouseClick(retryDetails)
            compare(search.invocation, "retry details")
            shell.run("open_browse", null)
            shell.run("find_photos", null)
            tryCompare(findChild(shell.contentItem, "searchField"), "text", "tea")
            tryCompare(findChild(shell.contentItem, "liveSearchResults"), "count", 1)
        }

        function test_similarityRestoresPreviousTextResults() {
            const search = createTemporaryObject(searchStub, host)
            const similar = createTemporaryObject(searchStub, host)
            const shell = createTemporaryObject(shellFixture, null, {
                searchController: search, similarityController: similar, searchDraft: "Tea"
            })
            verify(shell)
            shell.requestActivate()
            const row = {id: "tea", title: "Tea", accounts: [], kind: "photo", image: ""}
            search.rows = JSON.stringify([row])
            search.update({search: {status: "ready"}})
            similar.update({search: {status: "empty", similar: {reason: "anchorUnindexed",
                source: row, coverage: {total: 1, indexed: 0}}}})
            shell.showSimilar("tea", "a")
            tryCompare(similar, "invocation", "similar tea a")
            const back = findChild(shell.contentItem, "backToSearch")
            tryVerify(() => back && back.visible && back.enabled)
            back.click()
            tryCompare(shell, "similarityActive", false)
            tryCompare(findChild(shell.contentItem, "searchField"), "text", "Tea")
            tryCompare(findChild(shell.contentItem, "liveSearchResults"), "count", 1)
        }

        function test_similarityScopeAndAvailability() {
            const text = createTemporaryObject(searchStub, host)
            const similar = createTemporaryObject(searchStub, host)
            const shell = createTemporaryObject(shellFixture, null, {
                searchController: text, similarityController: similar
            })
            verify(shell)
            const source = {id: "anchor", title: "", instant: 1234567890000,
                localTime: null, kind: "photo", image: "", accounts: []}
            shell.showSimilar("anchor", "")
            const states = [
                ["anchorMissing", "The source photo is no longer available."],
                ["anchorUnindexed", "The source photo needs indexing."],
                ["indexPopulating", "The similarity index is being built."],
                ["indexUnavailable", "The similarity index is unavailable."]
            ]
            for (const state of states) {
                similar.update({search: {status: "empty", similar: {source: source,
                    reason: state[0], coverage: {total: 3, indexed: 1}}}})
                tryCompare(findChild(shell.contentItem, "liveSearchStatus"), "text", state[1])
            }
            const retry = findChild(shell.contentItem, "searchNextPage")
            tryVerify(() => retry.visible && retry.enabled)
            retry.click()
            compare(similar.invocation, "retry")
            const account = findChild(shell.contentItem, "searchAccount")
            account.currentIndex = 2
            account.activated(2)
            compare(similar.invocation, "scope b")
            similar.update({search: {status: "empty", similar: {source: source, approximate: true}}})
            tryCompare(findChild(shell.contentItem, "liveSearchStatus"), "text", "No similar photos were retrieved.")
            similar.update({search: {status: "empty", similar: {source: source, approximate: false}}})
            tryCompare(findChild(shell.contentItem, "liveSearchStatus"), "text", "No similar photos in the indexed photos.")
            similar.update({search: {status: "empty", similar: {source: source, coverage: {indexed: 0, total: 3}}}})
            tryCompare(findChild(shell.contentItem, "liveSearchStatus"), "text", "No photos are indexed in this account scope.")
            similar.update({search: {status: "failed", similar: {source: source}}})
            tryCompare(retry, "text", "Retry")
        }

        function test_askReferenceRoutesPhotoAndVideoAndRestoresBasicSearch() {
            const search = createTemporaryObject(searchStub, host)
            const ask = createTemporaryObject(searchStub, host)
            const shell = createTemporaryObject(shellFixture, null, {
                searchController: search, askController: ask, searchDraft: "Tea"
            })
            verify(shell)
            shell.requestActivate()
            for (const kind of ["photo", "video"]) {
                const row = {id:kind, title:"Tea " + kind, accounts:[{id:"a",address:"alpha@example.invalid"}],
                    kind:kind, image:"", localTime:null, instant:null}
                search.rows = JSON.stringify([row])
                search.update({search:{status:"ready"}, account:"a", count:1, current:kind,
                    details:{row:row,findings:[]}})
                const action = findChild(shell.contentItem, "askAboutItem")
                tryVerify(() => action && action.visible && action.enabled)
                action.click()
                tryCompare(shell, "searchMode", "ask")
                compare(shell.askReference.id, kind)
                compare(shell.askReference.accounts, ["a"])
                shell.askDraft = "Where was it taken?"
                shell.askAccount = "b"
                tryCompare(findChild(shell.contentItem,"askSend"), "enabled", false)
                shell.chooseSearchMode("basic")
                tryCompare(findChild(shell.contentItem,"searchField"), "text", "Tea")
                tryCompare(findChild(shell.contentItem,"liveSearchResults"), "count", 1)
                compare(search.state.account, "a")
                shell.chooseSearchMode("ask")
                tryCompare(findChild(shell.contentItem,"questionField"), "text", "Where was it taken?")
                compare(shell.askReference.id, kind)
                shell.chooseSearchMode("basic")
                tryCompare(shell,"searchMode","basic")
            }
        }

        function test_bulkRemovalOpensTheSharedConfirmation() {
            const search = createTemporaryObject(searchStub, host)
            const shell = createTemporaryObject(shellFixture, null, {searchController: search})
            shell.requestActivate()
            tryCompare(shell, "findAvailable", true)
            search.update({count: 2, removeRevision: "1"})
            const remove = findChild(shell.contentItem, "searchBulkRemove")
            tryCompare(remove, "enabled", true)
            mouseClick(remove)
            tryCompare(search, "invocation", "prepare false")
            tryCompare(shell, "consentOpen", true)
            const bulk = findChild(shell.contentItem, "searchBulkConfirmation")
            const confirm = findChild(bulk.item.footer, "confirmRemoveLibraryItem")
            verify(!!confirm)
            mouseClick(confirm)
            tryCompare(search, "invocation", "confirm")
            tryCompare(shell, "consentOpen", false)
        }
    }
}
