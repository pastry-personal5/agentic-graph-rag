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
