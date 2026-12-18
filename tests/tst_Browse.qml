pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml" as App

Item {
    id: root
    width: 1500
    height: 900

    Component {
        id: browseFixture

        Item {
            width: 1500
            height: 900
            property alias timelineOpen: timelineLoader.active
            property alias stub: controller
            property alias details: detailsPane

            QtObject {
                id: controller
                property string rows: JSON.stringify(Array.from({length: 48}, (_, i) => ({
                    id: "row-" + i, kind: "photo",
                    instant: i < 28 ? 1700000000000 : null, accounts: ["fixture@example.invalid"],
                    localTime: null, image: ""
                })))
                property var state: ({
                    status: "ready", paging: false, changed: false, earlier: true, later: false,
                    accounts: [{id: "a", address: "fixture@example.invalid"}], account: "",
                    viewport: "", offset: 0, focus: "", current: "", scroll: "", scrollEpoch: 0,
                    revealEpoch: 0, selected: {}, count: 0, bulkSelection: false, details: null,
                    removeRevision: "42", libraryEpoch: "1",
                    removal: {busy: false, notice: "", rows: []}
                })
                property string view: JSON.stringify(state)
                property string selectionCommand: ""
                property string keyboardCommand: ""
                property string removalCommand: ""

                function rememberViewport(id, offset) {
                    state.viewport = id
                    state.offset = offset
                }
                function loadMore(older) {}
                function refresh() {}
                function setAccount(id) { update({account: id}) }
                function setOrder(order) { update({order: order}) }
                function select(id, toggle, range) {
                    selectionCommand = [id, toggle, range].join(" ")
                    update({current: id, focus: id, selected: {[id]: true}})
                }
                function step(older, range, focusOnly) {
                    keyboardCommand = [older, range, focusOnly].join(" ")
                }
                function selectAll() { keyboardCommand = "all" }
                function clearSelection() { keyboardCommand = "clear" }
                function requestRemoval(id, revision, epoch) {
                    removalCommand = [id, revision, epoch].join(" ")
                    update({details: null, removal: {busy: false, notice: "", rows: []}})
                }
                function loadRemoved(more) {
                    removalCommand = more ? "more" : "list"
                    update({removal: {busy: false, notice: "", rows: [
                        {id: "first-group", time: 1700000000000, accounts: [
                            {address: "fixture@example.invalid", takeout: true, viewer: false}
                        ]},
                        {id: "second-group", time: 1700000000000, accounts: [
                            {address: "other@example.invalid", takeout: true, viewer: true}
                        ]}
                    ]}})
                }
                function allowReimport(id) {
                    removalCommand = "allow " + id
                    const rows = state.removal.rows.filter(row => row.id !== id)
                    update({removal: {busy: false, notice: "", rows: rows}})
                }
                function update(changes) {
                    state = Object.assign({}, state, changes)
                }
            }

            Loader {
                id: timelineLoader
                width: 340
                height: parent.height
                sourceComponent: App.BrowseTimeline {
                    controller: controller
                }
            }

            App.BrowseDetails {
                id: detailsPane
                x: timelineLoader.width
                width: 1160
                height: parent.height
                controller: controller
                upgradeRequired: false
            }
        }
    }

    TestCase {
        name: "Browse"
        when: windowShown

        function test_descriptionShowsTheSavedPairAsPlainText() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            app.stub.update({details: {
                row: {id: "described", kind: "photo", title: "A labeled bottle",
                    accounts: ["fixture@example.invalid"], instant: null},
                description: "A bottle labeled <茶> (cha).",
                caption: "Source caption", duration: null, poster: null
            }})
            const title = findChild(app.details, "browseGeneratedTitle")
            const description = findChild(app.details, "browseGeneratedDescription")
            tryCompare(title, "text", "A labeled bottle")
            compare(description.text, "A bottle labeled <茶> (cha).")
            compare(description.textFormat, Text.PlainText)
            verify(description.visible)
        }

        function test_capturePlaceShowsServiceAndSourceAttribution() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            app.stub.update({details: {
                row: {id: "located", kind: "photo", accounts: ["fixture@example.invalid"], instant: null},
                capturePlace: "Synthetic City, Country", capturePlaceAttribution: "© OpenStreetMap contributors",
                duration: null, poster: null
            }})
            const provider = findChild(app.details, "capturePlaceProviderCredit")
            tryCompare(provider, "visible", true)
            compare(provider.text, "Powered by Geoapify")
            verify(findChild(app.details, "capturePlaceSourceCredit").visible)
            app.stub.update({details: {
                row: {id: "missing-place", kind: "photo", accounts: ["fixture@example.invalid"], instant: null},
                duration: null, poster: null
            }})
            tryCompare(provider, "visible", false)
        }

        function test_googlePhotosOrderLabelsGapsAndUnverifiedItems() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            const order = findChild(app, "browseOrder")
            tryCompare(order, "currentIndex", 0)
            order.currentIndex = 1
            order.activated(1)
            compare(app.stub.state.order, "viewer")
            app.stub.update({account: "a"})
            const photo = {kind: "photo", instant: null, localTime: null, accounts: ["fixture@example.invalid"], image: ""}
            app.stub.rows = JSON.stringify(["first", "second", "unverified"].map((group, index) =>
                Object.assign({}, photo, {id: "v:" + index, group: group})))
            const list = findChild(app, "browseTimeline")
            tryCompare(list, "count", 3)
            tryVerify(() => list.itemAtIndex(2))
            compare(list.itemAtIndex(1).groupHeading, "Gap · Relative order unknown")
            compare(list.itemAtIndex(2).groupHeading, "Unverified order")
        }

        function test_removalBindsSelectionAndAllowsReimport() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            const photo = {id: "bound", instant: 0, kind: "photo",
                accounts: ["fixture@example.invalid", "other@example.invalid"], image: ""}
            app.stub.update({details: {row: photo, duration: null, poster: null}})
            const remove = findChild(app, "removeFromLibraryAction")
            tryCompare(remove, "enabled", true)
            tryCompare(remove, "visible", true)
            waitForRendering(app)
            mouseClick(remove)
            tryVerify(() => app.details.removalTarget !== null, 1000, "Remove action captured its target")
            tryVerify(() => app.details.confirmation?.opened)
            const confirmationText = Array.from(app.details.confirmation.contentItem.children)
                .filter(item => item.visible && typeof item.text === "string")
                .map(item => item.text).join("\n")
            verify(confirmationText.includes(photo.accounts.join(", ")))
            verify(confirmationText.includes("local information for all listed accounts"))
            verify(confirmationText.includes("The item stays in Google Photos."))
            verify(confirmationText.includes("Older backups can still contain it."))
            const cancel = findChild(app.details.confirmation.footer, "keepLibraryItem")
            verify(cancel)
            tryCompare(cancel, "activeFocus", true)
            mouseClick(cancel)
            tryCompare(app.details, "confirmationOpen", false)
            tryCompare(remove, "activeFocus", true)
            tryCompare(app.stub, "removalCommand", "")
            tryVerify(() => app.details.photo?.id === "bound")

            mouseClick(remove)
            tryVerify(() => app.details.confirmation?.opened)
            // The confirmation keeps the revision and library identity it
            // captured when it opened, even if the view moves on.
            app.stub.update({removeRevision: "43", libraryEpoch: "2"})
            const confirm = findChild(app.details.confirmation.footer, "confirmRemoveLibraryItem")
            verify(confirm)
            mouseClick(confirm)
            tryCompare(app.stub, "removalCommand", "bound 42 1")
            tryCompare(app.details, "confirmationOpen", false)

            mouseClick(findChild(app, "removedItemsAction"))
            tryCompare(app.stub, "removalCommand", "list")
            const list = findChild(app, "removedItemsList")
            verify(!!list, "Object exists")
            tryCompare(list, "count", 2)
            tryVerify(() => list.itemAtIndex(1))
            const allow = findChild(list.itemAtIndex(1), "allowReimportButton")
            verify(!!allow, "Object exists")
            mouseClick(allow)
            tryCompare(app.stub, "removalCommand", "allow second-group")
            tryCompare(list, "count", 1)
            tryVerify(() => list.model[0]?.id === "first-group")
        }

        function test_removedItemsStayReachableWhenTheTimelineIsEmpty() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            app.stub.rows = "[]"
            app.stub.update({status: "empty", details: null})
            const removed = findChild(app, "removedItemsAction")
            verify(!!removed, "Object exists")
            tryCompare(removed, "visible", true)
            tryCompare(removed, "enabled", true)
            mouseClick(removed)
            tryCompare(app.stub, "removalCommand", "list")
            const explanation = findChild(app, "removedItemsExplanation")
            verify(!!explanation, "Object exists")
            tryCompare(explanation, "visible", true)
            verify(explanation.text.includes("eligible for a future import or update"))
            verify(explanation.text.includes("an observation without a known source key can return"))
            app.stub.update({removal: {busy: false, notice: "", more: true, rows: [
                {id: "first-group", time: 1700000000000, accounts: [
                    {address: "fixture@example.invalid", takeout: true, viewer: false}
                ]}
            ]}})
            const more = findChild(app, "moreRemovedItemsAction")
            verify(!!more, "Object exists")
            tryCompare(more, "visible", true)
            mouseClick(more)
            tryCompare(app.stub, "removalCommand", "more")
        }

        function test_pointerAndKeyboardCommandsAreScoped() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            const list = findChild(app, "browseTimeline")
            verify(!!list, "Object exists")
            tryCompare(list, "count", 48)
            const row = list.itemAtIndex(0)
            verify(!!row, "Object exists")
            mouseClick(row, row.width / 2, row.height / 2, Qt.LeftButton, Qt.ControlModifier)
            tryCompare(app.stub, "selectionCommand", "row-0 true false")
            tryCompare(list, "activeFocus", true)
            const second = list.itemAtIndex(1)
            verify(!!second, "Object exists")
            mouseClick(second, second.width / 2, second.height / 2, Qt.LeftButton, Qt.ShiftModifier)
            tryCompare(app.stub, "selectionCommand", "row-1 false true")
            keyClick(Qt.Key_Down, Qt.ShiftModifier)
            compare(app.stub.keyboardCommand, "true true false")
            keyClick(Qt.Key_A, Qt.ControlModifier)
            compare(app.stub.keyboardCommand, "all")
            keyClick(Qt.Key_Escape)
            compare(app.stub.keyboardCommand, "clear")
            const account = findChild(app, "browseAccount")
            verify(!!account, "Object exists")
            account.forceActiveFocus()
            tryCompare(list, "activeFocus", false)
            keyClick(Qt.Key_A, Qt.ControlModifier)
            compare(app.stub.keyboardCommand, "clear")
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Return)
            tryVerify(() => app.stub.state.account === "a")
            keyClick(Qt.Key_A, Qt.ControlModifier)
            compare(app.stub.state.account, "a")
            compare(app.stub.keyboardCommand, "clear")
            app.stub.update({bulkSelection: true, count: 2})
            const clear = findChild(app, "browseClearSelection")
            verify(!!clear, "Object exists")
            mouseClick(clear)
            tryCompare(list, "activeFocus", true)
        }

        function test_itemsAreNamedByTimeAndNeverByFile() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            // Extra values that a library row holds must not reach the screen.
            const photo = {id: "one", filename: "IMG_1.jpg", kind: "video", instant: 0, localTime: null,
                accounts: ["fixture@example.invalid"], image: ""}
            app.stub.rows = JSON.stringify([photo, Object.assign({}, photo, {id: "two", instant: null})])
            const list = findChild(app, "browseTimeline")
            tryCompare(list, "count", 2)
            tryVerify(() => list.itemAtIndex(1))
            compare(findChild(list.itemAtIndex(0), "browseRowTitle").text, "1970-01-01 00:00:00 UTC")
            compare(findChild(list.itemAtIndex(1), "browseRowTitle").text, "Video")
            const rows = app.details.detailRows({row: photo, origin: "sidecar", source: "Photos/IMG_1.jpg.json",
                duration: null, poster: null}, "")
            verify(!JSON.stringify(rows).includes("IMG_1"))
            compare(rows.find(row => row.name === "Capture source").value, "Google Takeout sidecar")
        }

        function test_sharedItemListsEveryAccount() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            const photo = {id: "one", kind: "photo", instant: 0, localTime: null,
                accounts: ["a@example.invalid", "b@example.invalid"], image: ""}
            app.stub.rows = JSON.stringify([photo])
            const list = findChild(app, "browseTimeline")
            tryCompare(list, "count", 1)
            tryVerify(() => list.itemAtIndex(0))
            compare(findChild(list.itemAtIndex(0), "browseRowAccounts").text, "a@example.invalid, b@example.invalid")
            const details = {row: photo, duration: null, poster: null, accountValues: [
                {account: "a@example.invalid", instant: 0, localTime: null, caption: "First"},
                {account: "b@example.invalid", instant: null, localTime: "2026-12-12", caption: null}]}
            const rows = app.details.detailRows(details, "")
            const value = name => rows.find(row => row.name === name)?.value
            compare(value("Source accounts"), "a@example.invalid, b@example.invalid")
            compare(value("Recorded in a@example.invalid"), "1970-01-01 00:00:00 UTC · First")
            compare(value("Recorded in b@example.invalid"), "2026-12-12 (date only)")
        }

        function test_windowReplacementRestoresViewportAndFocus() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            const list = findChild(app, "browseTimeline")
            const filter = findChild(app, "browseAccount")
            verify(!!list, "Object exists")
            verify(!!filter, "Object exists")
            tryCompare(list, "count", 48)
            list.positionViewAtIndex(12, ListView.Beginning)
            list.forceLayout()
            list.contentY += 9
            filter.forceActiveFocus()
            app.stub.update({viewport: "row-12", offset: 9, changed: true})
            app.stub.rows = JSON.stringify(JSON.parse(app.stub.rows).slice(6))
            tryCompare(list, "count", 42)
            tryVerify(() => {
                const item = list.itemAtIndex(6)
                return item && Math.abs(list.contentY - item.y - 9) < 1
            })
            compare(filter.activeFocus, true)
            app.timelineOpen = false
            tryVerify(() => !findChild(app, "browseTimeline"))
            app.timelineOpen = true
            const returned = findChild(app, "browseTimeline")
            verify(!!returned, "Object exists")
            tryVerify(() => {
                const row = returned.itemAtIndex(6)
                return row && Math.abs(returned.contentY - row.y - 9) < 1
            })
        }

        function test_capturePrecisionAndUnavailablePreview() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            let photo = {id: "one", kind: "video",
                instant: null, localTime: "2026-12-12", accounts: ["fixture@example.invalid"], image: ""}
            app.stub.update({details: {row: photo, origin: "embedded", duration: null, poster: null}})
            tryVerify(() => app.details.captureText === "2026-12-12 (date only)")
            const placeholder = findChild(app, "browsePreviewPlaceholder")
            verify(!!placeholder, "Object exists")
            tryCompare(placeholder, "visible", true)
            photo = Object.assign({}, photo, {localTime: "2026-12-12T09:10:00.20"})
            app.stub.update({details: {row: photo, origin: "embedded", duration: null, poster: null}})
            tryVerify(() => app.details.captureText === "2026-12-12 09:10:00.20 (timezone unknown)")
            photo = Object.assign({}, photo, {localTime: null, instant: 0})
            app.stub.update({details: {row: photo, origin: "sidecar", duration: null, poster: null}})
            tryVerify(() => app.details.captureText === "1970-01-01 00:00:00 UTC")
        }
    }
}
