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
            property alias timeline: timelineLoader.item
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
                    removal: {busy: false, notice: "", rows: []},
                    order: "capture", dateNodes: [],
                    bulk: {resolving: false, count: null, elsewhere: 0, summary: ""},
                    dateTree: []
                })
                property string view: JSON.stringify(state)
                property string selectionCommand: ""
                property string keyboardCommand: ""
                property string removalCommand: ""
                property string transfers: "{}"
                property string transferCommand: ""
                function undoTransfer(key) { transferCommand = "undo " + key }
                function retryTransfers() { transferCommand = "retry" }
                property var dateCommands: []
                property string bulkCommand: ""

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
                function selectAll() {
                    keyboardCommand = "all"
                    const selected = {}
                    for (const row of JSON.parse(rows))
                        selected[row.id] = true
                    update({allSelected: true, bulkSelection: true, count: null, selected})
                }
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
                function selectDateNodes(keys) {
                    dateCommands = dateCommands.concat([keys])
                    update({dateNodes: JSON.parse(keys)})
                }
                function prepareRemoval(fromTree, summary) {
                    bulkCommand = ["prepare", fromTree, summary].join(" ")
                    update({bulk: {resolving: false, count: 1240, elsewhere: 312, summary: summary}})
                }
                function confirmRemoval() {
                    bulkCommand = "confirm"
                    update({bulk: {resolving: false, count: null, elsewhere: 0, summary: ""}})
                }
                function cancelRemoval() {
                    bulkCommand = "cancel"
                    update({bulk: {resolving: false, count: null, elsewhere: 0, summary: ""}})
                }
                function update(changes) {
                    state = Object.assign({}, state, changes)
                }
            }

            App.BrowsePanes {
                id: panes
                controller: controller
                view: controller.state
                upgradeRequired: false
            }

            Loader {
                id: viewBarLoader
                width: 44
                height: parent.height
                sourceComponent: panes.browseViewBarPane
            }

            Loader {
                active: panes.showingRemoved
                x: viewBarLoader.width
                width: parent.width - x
                height: parent.height
                sourceComponent: panes.removedItemsPane
            }

            Loader {
                id: timelineLoader
                x: viewBarLoader.width
                visible: !panes.showingRemoved
                width: 340
                height: parent.height
                sourceComponent: App.BrowseTimeline {
                    controller: controller
                }
            }

            App.BrowseDetails {
                id: detailsPane
                x: timelineLoader.x + timelineLoader.width
                visible: !panes.showingRemoved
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

        function test_videoFindingsShowTimestampLines() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            app.stub.update({details: {
                row: {id: "video", kind: "video", title: "A white box",
                    accounts: ["fixture@example.invalid"], instant: null},
                description: "Window 1 shows a white box.", duration: 8000, poster: 0,
                findings: [
                    {predicate: "depicts", value: "white box", timestamps: ["0:01", "0:02.340"]},
                    {predicate: "captured_on", value: "2026-05-04", timestamps: []}
                ]
            }})
            tryVerify(() => findChild(app.details, "browseFinding0") !== null)
            const visual = findChild(app.details, "browseFinding0")
            const metadata = findChild(app.details, "browseFinding1")
            compare(findChild(visual, "browseFindingText").text, "white box")
            const stamps = findChild(visual, "browseFindingTimestamps")
            verify(stamps.visible)
            compare(stamps.text, "Seen at 0:01, 0:02.340")
            compare(stamps.textFormat, Text.PlainText)
            compare(findChild(metadata, "browseFindingText").text, "Analysis finding: 2026-05-04")
            verify(!findChild(metadata, "browseFindingTimestamps").visible)

            app.details.width = 360
            app.stub.update({details: Object.assign({}, app.stub.state.details, {
                findings: [{predicate: "depicts", value: "white box",
                    timestamps: ["0:00.340", "0:01.340", "0:02.340", "0:03.340",
                        "0:04.340", "0:05.340", "0:06.340", "0:07.340"]}]
            })})
            tryVerify(() => findChild(app.details, "browseFindingTimestamps")?.lineCount > 1)
        }

        function test_ownerFindingsSayWhatTheOwnerDid() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            const finding = extra => Object.assign({predicate: "depicts", value: "canoe", timestamps: [], owner: true}, extra)
            app.stub.update({details: {
                row: {id: "p", kind: "photo", accounts: ["fixture@example.invalid"], instant: null}, duration: null, poster: null,
                findings: [finding({}), finding({restored: true}), finding({restored: true, rejected: true})]
            }})
            tryVerify(() => findChild(app.details, "browseFinding2") !== null)
            compare([0, 1, 2].map(i => findChild(findChild(app.details, "browseFinding" + i), "browseFindingOwner").text),
                ["Owner correction · authoritative", "Restored by you", "Rejected by owner"])
        }

        function test_webFindingsShowTheirSource() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            const source = {service: "wikipedia", title: "Musée <b>d’Orsay</b>", address: "https://fr.wikipedia.org/wiki/Orsay",
                quote: "Orsay is a museum in Paris", excerpt: "The Orsay is a museum in Paris, France.", date: Date.UTC(2026, 11, 24, 12), note: false}
            app.stub.update({details: {
                row: {id: "poster", kind: "photo", accounts: ["fixture@example.invalid"], instant: null}, duration: null, poster: null,
                findings: [
                    {predicate: "depicts", value: "Orsay", timestamps: [], web: [Object.assign({}, source, {service: "tavily", note: true})]},
                    {predicate: "located_in", value: "Paris", subject: "Orsay", timestamps: [], web: [source]},
                    {predicate: "made_by", value: "Nintendo", subject: "Game Boy", timestamps: [], owner: true}
                ]
            }})
            tryVerify(() => findChild(app.details, "browseFinding2") !== null)
            const [shown, link, maker] = [0, 1, 2].map(i => findChild(app.details, "browseFinding" + i))
            compare(findChild(link, "browseFindingText").text, "Orsay is located in Paris")
            compare(findChild(maker, "browseFindingText").text, "Game Boy is made by Nintendo")
            compare(findChild(maker, "webSource"), null)

            const quote = findChild(link, "webSourceQuote")
            compare(quote.text, "“Orsay is a museum in Paris”")
            compare(findChild(shown, "webSourceQuote").text, "Background: “Orsay is a museum in Paris”")
            const heading = findChild(link, "webSourceTitle")
            verify(heading.text.startsWith("Musée <b>d’Orsay</b> · "), heading.text)
            verify(heading.text.includes("2026") || heading.text.includes("26"), heading.text)
            for (const part of ["webSourceQuote", "webSourceTitle", "webSourceExcerpt", "webSourceAddress"])
                compare(findChild(link, part).textFormat, Text.PlainText)
            compare(findChild(link, "webSourceAddress").text, source.address)
            const tip = findChild(link, "webSourceLink").tip
            verify(tip.text.includes("<b>"), tip.text)
            compare(tip.contentItem.textFormat, Text.PlainText)
            const excerpt = findChild(link, "webSourceExcerpt")
            compare(excerpt.visible, false)
            findChild(link, "webSourceContext").click()
            tryCompare(excerpt, "visible", true)
            compare(excerpt.text, source.excerpt)

            // Only Wikipedia needs the licence. Both links ask before they open.
            compare(findChild(shown, "webLicenceLink").visible, false)
            for (const [button, address] of [["webSourceLink", source.address],
                    ["webLicenceLink", "https://creativecommons.org/licenses/by-sa/4.0/"]]) {
                const opener = findChild(link, button)
                compare(opener.visible, true)
                tryVerify(() => findChild(app.details, "openWebsiteConfirmation") === null)
                opener.click()
                const dialog = findChild(app.details, "openWebsiteConfirmation")
                tryCompare(dialog, "opened", true)
                compare(dialog.destination, address)
                compare(app.details.confirmationOpen, true)
                mouseClick(findChild(dialog.footer, "cancelOpenWebsite"))
                tryCompare(app.details, "confirmationOpen", false)
            }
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
            compare(provider.text, "Open website for Powered by Geoapify")
            verify(waitForPolish(app))
            mouseClick(provider)
            const dialog = findChild(app.details, "openWebsiteConfirmation")
            tryCompare(dialog, "opened", true)
            compare(dialog.destination, "https://www.geoapify.com/")
            mouseClick(findChild(dialog.footer, "cancelOpenWebsite"))
            tryCompare(app.details, "confirmationOpen", false)
            tryCompare(provider, "activeFocus", true)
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
            const account = findChild(app, "browseAccount")
            compare(account.visible, false)
            app.stub.update({order: "viewer", account: "a"})
            tryCompare(account, "visible", true)
            compare(findChild(app, "removeSelectedButton").visible, true)
            const photo = {kind: "photo", instant: null, localTime: null, accounts: ["fixture@example.invalid"], image: ""}
            app.stub.rows = JSON.stringify(["first", "second", "unverified"].map((group, index) =>
                Object.assign({}, photo, {id: "v:" + index, group: group})))
            const list = findChild(app, "browseTimeline")
            tryCompare(list, "count", 3)
            tryVerify(() => list.itemAtIndex(2))
            compare(list.itemAtIndex(1).groupHeading, "Gap · Relative order unknown")
            compare(list.itemAtIndex(2).groupHeading, "Unverified order")
        }

        function test_hiddenRecordsShowOneGapInGooglePhotosOrder() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            app.stub.update({order: "viewer", account: "a"})
            const photo = {kind: "photo", instant: null, localTime: null, accounts: ["fixture@example.invalid"], image: "", group: "first"}
            app.stub.rows = JSON.stringify([Object.assign({id: "v:0"}, photo),
                Object.assign({}, photo, {id: "g:v:1", kind: "gap", accounts: [], hiddenCount: 1204}),
                Object.assign({id: "v:2", historical: true}, photo)])
            const list = findChild(app, "browseTimeline")
            tryCompare(list, "count", 3)
            tryVerify(() => list.itemAtIndex(2))
            const gap = list.itemAtIndex(1)
            compare(findChild(gap, "browseHiddenRecords").text, "1,204 historical records hidden")
            tryCompare(gap, "height", 44)
            app.stub.selectionCommand = ""
            verify(waitForPolish(root.Window.window))
            mouseClick(gap)
            compare(app.stub.selectionCommand, "")
            compare(findChild(list.itemAtIndex(0), "historicalRecordBadge").visible, false)
            compare(findChild(list.itemAtIndex(2), "historicalRecordBadge").text, "Historical record")
        }

        function test_detailsShowMovementHistoryAndUndo() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            const row = {id: "old", kind: "photo", accounts: ["old@example.invalid"], instant: null,
                historical: true, historicalAccounts: ["old@example.invalid"]}
            // Two columns keep the whole history inside the window.
            app.details.searchMode = true
            const move = {key: "k", decision: "move", time: 1700000000000, ended: null, seenAgain: true,
                source: "old@example.invalid", destination: "new@example.invalid", link: "new", outgoing: true}
            app.stub.update({notice: "hidden", details: {row: row, duration: null, poster: null, returns: 1, transfers: [move]}})
            const card = findChild(app.details, "browseMovement")
            tryCompare(card, "visible", true)
            tryVerify(() => findChild(card, "browseTransferText") !== null)
            compare(findChild(card, "browseTransferText").value, "Moved to new@example.invalid")
            compare(findChild(card, "browseSeenAgain").text, "Seen again in old@example.invalid")
            compare(findChild(app.details, "historicalRecordBadge").text, "Historical record")

            const reveal = createTemporaryObject(revealSpy, root, {target: app.details})
            verify(waitForPolish(root.Window.window))
            mouseClick(findChild(app.details, "showHistoricalRecords"))
            tryCompare(reveal, "count", 1)
            compare(Array.from(reveal.signalArguments[0]), ["old", "", true])
            mouseClick(findChild(card, "openTransferLink"))
            tryCompare(reveal, "count", 2)
            compare(Array.from(reveal.signalArguments[1]), ["new", "", false])

            const undo = findChild(card, "undoTransfer")
            compare(undo.enabled, false)
            app.details.correctionsAvailable = true
            tryCompare(undo, "enabled", true)
            verify(waitForPolish(root.Window.window))
            mouseClick(undo)
            tryCompare(app.stub, "transferCommand", "undo k")
            app.stub.transfers = JSON.stringify({status: "error", progress: {undo: true}})
            tryCompare(findChild(card, "retryUndo"), "visible", true)
            verify(waitForPolish(root.Window.window))
            mouseClick(findChild(card, "retryUndo"))
            tryCompare(app.stub, "transferCommand", "retry")

            const remove = findChild(app.details, "removeFromLibraryAction")
            const correct = findChild(app.details, "correctDetailsAction")
            tryVerify(() => remove.x > correct.x && correct.width > 0)
            mouseClick(remove)
            tryCompare(app.details, "confirmationOpen", true)
            verify(findChild(app.details.confirmation.contentItem, "removeReturns").text.includes("1 historical record becomes current"))
            app.details.confirmation.reject()

            // An identical file is one record, so the history names both accounts.
            app.stub.update({notice: "", details: {row: Object.assign({}, row, {historical: false}), duration: null, poster: null,
                transfers: [Object.assign({}, move, {link: null, ended: 1700000001000})]}})
            tryVerify(() => findChild(card, "browseTransferText")?.value === "Moved from old@example.invalid to new@example.invalid")
            compare(findChild(card, "undoTransfer").visible, false)
            compare(findChild(card, "openTransferLink").visible, false)
            compare(findChild(app.details, "historicalRecordBadge").text, "Historical record in old@example.invalid")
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

        function test_newSelectionResetsDetailsScroll() {
            const app = createTemporaryObject(browseFixture, root)
            verify(app)
            const row = {id: "first", kind: "photo", instant: null}
            const details = {row, description: "Fixture description. ".repeat(300)}
            app.stub.update({current: row.id, count: 1, details})
            const scroll = findChild(app.details, "browseDetailsScroll")
            tryVerify(() => scroll.contentHeight > scroll.height + 200)
            const viewport = scroll.contentItem
            viewport.contentY = 200

            app.stub.update({details: Object.assign({}, details, {caption: "Updated caption"})})
            compare(viewport.contentY, 200)
            const next = Object.assign({}, row, {id: "second"})
            app.stub.update({current: next.id, details: Object.assign({}, details, {row: next})})
            tryCompare(viewport, "contentY", viewport.originY)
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
            app.stub.update({order: "viewer"})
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
            app.stub.update({count: 2})
            const clear = findChild(app, "browseMoreMenu").itemAt(1)
            compare(clear.objectName, "browseMenuClearSelection")
            tryCompare(clear, "enabled", true)
            app.stub.keyboardCommand = ""
            clear.triggered()
            compare(app.stub.keyboardCommand, "clear")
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
                duration: null, poster: null})
            verify(!JSON.stringify(rows).includes("IMG_1"))
            compare(rows.find(row => row.name === "Capture source").value, "Google Takeout sidecar")
        }

        function test_sharedItemListsEveryAccount() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            const photo = {id: "one", kind: "photo", instant: 0, localTime: null,
                accounts: ["a@gmail.com", "b@example.invalid"], image: ""}
            app.stub.rows = JSON.stringify([photo])
            const list = findChild(app, "browseTimeline")
            tryCompare(list, "count", 1)
            tryVerify(() => list.itemAtIndex(0))
            compare(list.itemAtIndex(0).accounts, "a, b@example.invalid")
            const details = {row: photo, duration: null, poster: null, accountValues: [
                {account: "a@gmail.com", instant: 0, localTime: null, caption: "First"},
                {account: "b@example.invalid", instant: null, localTime: "2026-12-12", caption: null}]}
            const rows = app.details.detailRows(details)
            const value = name => rows.find(row => row.name === name)?.value
            compare(value("Source accounts"), "a, b@example.invalid")
            compare(value("Recorded in a"), "1970-01-01 00:00:00 UTC · First")
            compare(value("Recorded in b@example.invalid"), "2026-12-12 (date only)")
        }

        function test_windowReplacementRestoresViewportAndFocus() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            app.stub.update({order: "viewer"})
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

        function test_dateTreeSelectsTheUnionOfNodes() {
            const tree = createTemporaryObject(dateTreeFixture, root)
            verify(!!tree, "Component exists")
            const stub = tree.stub
            const list = findChild(tree, "captureDateTree")
            // Every node starts expanded under All accounts.
            tryCompare(list, "count", 5)
            const row = key => findChild(list, "dateNode:" + key)
            tryVerify(() => row("//2019///"))
            compare(tree.tree.label(stub.state.dateTree[5]), Qt.locale().standaloneMonthName(2, Locale.LongFormat))
            verify(row("////").selected)
            mouseClick(row("//2019///"))
            compare(stub.dateCommands.pop(), JSON.stringify(["//2019///"]))
            mouseClick(row("//2021///"), 20, 10, Qt.LeftButton, Qt.ControlModifier)
            compare(stub.dateCommands.pop(), JSON.stringify(["//2019///", "//2021///"]))
            tryVerify(() => row("//2021///").selected && row("//2019///").selected)
            // Command-click deselects again, and Shift-click selects the shown range.
            mouseClick(row("//2021///"), 20, 10, Qt.LeftButton, Qt.ControlModifier)
            compare(stub.dateCommands.pop(), JSON.stringify(["//2019///"]))
            mouseClick(row("////unknown"), 20, 10, Qt.LeftButton, Qt.ShiftModifier)
            compare(stub.dateCommands.pop(), JSON.stringify(["//2021///", "//2019///", "////unknown"]))
            // Option-clicking a disclosure triangle opens every node inside it.
            mouseClick(findChild(row("//2019///"), "disclosure"), 5, 5, Qt.LeftButton, Qt.AltModifier)
            tryCompare(list, "count", 7)
            compare(stub.dateCommands.length, 0)
            mouseClick(findChild(row("//2019///"), "disclosure"))
            tryCompare(list, "count", 5)
            // Selecting All accounts again shows the whole library.
            mouseClick(row("////"))
            compare(stub.dateCommands.pop(), "[]")

            stub.update({dateNodes: ["//2019/3//", "a////unknown"]})
            const more = findChild(tree, "dateGroupsMoreButton")
            verify(!!more)
            mouseClick(more)
            const menu = findChild(tree, "dateGroupsMoreMenu")
            tryCompare(menu, "visible", true)
            const remove = menu.itemAt(0)
            tryCompare(remove, "enabled", true)
            compare(remove.text, "Remove selected from library…")
            mouseClick(remove)
            compare(stub.bulkCommand, "prepare true March 2019, fixture@example.invalid · Unknown capture time"
                .replace("March", Qt.locale().standaloneMonthName(2, Locale.LongFormat)))
        }

        function test_moreMenuAndBulkConfirmation() {
            const app = createTemporaryObject(browseFixture, root)
            verify(!!app, "Component exists")
            const menu = findChild(app, "browseMoreMenu")
            verify(!!menu, "Menu exists")
            const all = menu.itemAt(0)
            compare(menu.itemAt(3).objectName, "browseMenuReviewSelected")
            const remove = menu.itemAt(4)
            compare(remove.objectName, "browseMenuRemoveSelected")
            compare(remove.enabled, false)
            tryCompare(all, "enabled", true)
            all.triggered()
            compare(app.stub.keyboardCommand, "all")
            tryCompare(findChild(app, "browseSelectedCount"), "text", "All items selected · counting…")
            tryCompare(findChild(app, "browseBulkDetails"), "text", "All items selected")
            const list = findChild(app, "browseTimeline")
            tryVerify(() => list.itemAtIndex(1)?.selected)
            verify(findChild(list.itemAtIndex(1), "browseSelectionMark").visible)
            app.stub.update({count: 48})
            tryCompare(findChild(app, "browseSelectedCount"), "text", "All 48 selected")
            tryCompare(remove, "enabled", true)
            remove.triggered()
            compare(app.stub.bulkCommand, "prepare false ")
            const timeline = app.timeline
            tryVerify(() => timeline.confirmationOpen)
            const sheet = timeline.bulkSheet
            compare(sheet.title, "Remove 1,240 items from library?".replace("1,240", Number(1240).toLocaleString(Qt.locale(), "f", 0)))
            const elsewhere = findChild(sheet, "removeElsewhere")
            verify(elsewhere.visible)
            verify(elsewhere.text.includes("also in other accounts"))
            const cancel = findChild(sheet.footer, "keepLibraryItem")
            tryCompare(cancel, "activeFocus", true)
            // Return chooses Cancel, the default button.
            keyClick(Qt.Key_Return)
            tryCompare(app.stub, "bulkCommand", "cancel")
            app.stub.bulkCommand = ""
            remove.triggered()
            tryVerify(() => timeline.confirmationOpen)
            mouseClick(findChild(timeline.bulkSheet.footer, "keepLibraryItem"))
            tryCompare(app.stub, "bulkCommand", "cancel")
            remove.triggered()
            tryVerify(() => timeline.confirmationOpen)
            const confirm = findChild(timeline.bulkSheet.footer, "confirmRemoveLibraryItem")
            mouseClick(confirm)
            tryCompare(app.stub, "bulkCommand", "confirm")
            tryVerify(() => !timeline.confirmationOpen)
        }

        function test_viewBarSwitchesViews() {
            const bar = createTemporaryObject(viewBarFixture, root)
            verify(!!bar, "Component exists")
            const capture = findChild(bar, "browseByCaptureTime")
            const viewer = findChild(bar, "browseByGooglePhotosOrder")
            verify(capture.checked)
            compare(viewer.Accessible.name, "Browse by Google Photos order")
            mouseClick(viewer)
            compare(bar.chosenOrder, "viewer")
            // The checked view follows the controller, not the click.
            verify(capture.checked && !viewer.checked)
            bar.order = "viewer"
            verify(viewer.checked && !capture.checked)
        }

        function themeShell() {
            const browse = createTemporaryObject(themeStub, root)
            const search = createTemporaryObject(themeStub, root)
            const themes = createTemporaryObject(themeStub, root)
            const shell = createTemporaryObject(themeShellFixture, null, {
                browseController: browse, searchController: search, themeController: themes
            })
            shell.requestActivate()
            tryCompare(shell, "mainCommandsAvailable", true)
            shell.run("open_browse", null)
            const click = item => {
                verify(waitForPolish(shell))
                mouseClick(item)
            }
            const button = findChild(shell.contentItem, "browseByTheme")
            click(button)
            tryCompare(shell, "themesActive", true)
            verify(button.checked)
            return {shell, click, browse, search, themes, find: name => findChild(shell.contentItem, name)}
        }

        function test_themeStatesExplainThemselves_data() {
            return [
                {tag: "loading", text: "Loading themes…"},
                {tag: "failed", text: "Themes could not be loaded.", retry: true},
                {tag: "libraryEmpty", text: "The library has no photos or videos yet."},
                {tag: "undescribed", text: "Items need descriptions before they can be analyzed for themes."},
                {tag: "unanalyzed", waiting: 3, analyze: true,
                    text: "Nothing is analyzed yet. Analyze finds the themes, activities and things in saved descriptions."},
                {tag: "noShared", text: "No themes shared by two or more items."},
                {tag: "noMatch", filter: "x", clear: true, text: "No matching themes."},
                {tag: "ready", waiting: 1240, analyze: true, text: ""},
                {tag: "unavailable", waiting: 3, text: "Themes are unavailable until the library is ready."}
            ]
        }

        function test_themeStatesExplainThemselves(data) {
            const window = themeShell()
            window.themes.setThemes({status: data.tag, waiting: data.waiting ?? 0, filter: data.filter ?? ""}, {})
            tryCompare(window.find("themesStatus"), "text", data.text)
            compare(window.find("retryThemes").visible, data.retry === true)
            compare(window.find("analyzeThemes").visible, data.analyze === true)
            compare(window.find("clearThemeFilter").visible, data.clear === true)
            compare(window.find("themeFilter").enabled, data.tag !== "unavailable")
            compare(window.find("liveSearchStatus").text, "Select a theme.")
            if (data.tag === "ready")
                compare(window.find("themesWaiting").text, "%L1 items waiting for analysis".arg(1240))
            if (data.retry) {
                window.click(window.find("retryThemes"))
                compare(window.themes.invocation, "retry")
            }
        }

        function test_choosingAThemeShowsItsItems() {
            const window = themeShell()
            const themes = window.themes
            compare(window.browse.invocation, "", "the capture order stays")
            const known = [{key: "garden", name: "Garden", items: 42}, {key: "sea", name: "Sea", items: 2}]
            themes.setThemes({rows: known}, {})
            const list = window.find("themeList")
            tryCompare(list, "count", 2)
            tryVerify(() => list.itemAtIndex(0) !== null)
            window.click(list.itemAtIndex(0))
            compare(themes.invocation, "theme garden")
            themes.rows = themes.items(0, 60)
            themes.setThemes({rows: known, key: "garden", name: "Garden", items: 42}, {status: "ready"})
            tryCompare(window.find("liveSearchResults"), "count", 60)
            compare(window.find("resultsHeading").text, "“Garden”")
            compare(window.find("themeItemCount").text, "42 items")
            verify(!window.find("searchAccount").visible && !window.find("searchField").visible)
            keyClick(Qt.Key_Down)
            compare(themes.invocation, "theme sea")

            // Select All goes to the list that has the focus.
            const results = window.find("liveSearchResults")
            results.forceActiveFocus()
            tryCompare(window.shell, "searchHasFocus", true)
            compare(window.shell.resultController, themes)

            // A refresh with a new first item keeps the row at the top.
            const top = list => {
                const index = list.indexAt(2, list.contentY + 1)
                return [JSON.parse(themes.rows)[index]?.id, Math.round(list.contentY - (list.itemAtIndex(index)?.y ?? 0))].join(" ")
            }
            results.positionViewAtIndex(30, ListView.Beginning)
            results.contentY += 20
            compare(top(results), "item-30 20")
            themes.rows = themes.items(-1, 60)
            compare(results.count, 61)
            compare(top(results), "item-30 20")

            // Leaving the view and coming back keeps the position.
            for (const [index, row] of [[31, "item-30 20"], [0, "item--1 20"]]) {
                const list = window.find("liveSearchResults")
                list.positionViewAtIndex(index, ListView.Beginning)
                list.contentY += 20
                compare(top(list), row)
                window.click(window.find("browseByCaptureTime"))
                tryCompare(window.shell, "themesActive", false)
                window.click(window.find("browseByTheme"))
                tryVerify(() => window.find("liveSearchResults")?.count === 61)
                tryVerify(() => top(window.find("liveSearchResults")) === row)
            }

            themes.rows = "[]"
            themes.setThemes({name: "Garden", rows: [{key: "sea", name: "Sea", items: 2}]}, {status: "gone"})
            tryCompare(window.find("liveSearchStatus"), "text", "“Garden” no longer has items to show.")
            tryCompare(window.find("themeList"), "activeFocus", true)
        }

        readonly property var conceptRows: [
            {key: "concept:plant", name: "Plants", items: 9, disclosure: "open"},
            {key: "concept:tree", name: "Trees", items: 5, depth: 1, disclosure: "closed"},
            {key: "fern", name: "fern", items: 2, depth: 1},
            {key: "sky", name: "sky", items: 2}]

        function test_conceptsOpenAndCloseWithoutSelecting() {
            const window = themeShell()
            const themes = window.themes
            themes.setThemes({rows: conceptRows}, {})
            const list = window.find("themeList")
            tryCompare(list, "count", 4)
            tryVerify(() => list.itemAtIndex(3) !== null)
            verify(waitForPolish(window.shell))
            const mark = index => findChild(list.itemAtIndex(index), "disclosure")
            compare([0, 1, 2, 3].map(index => mark(index).text), ["▾", "▸", "", ""])
            verify(mark(1).mapToItem(list, 0, 0).x > mark(0).mapToItem(list, 0, 0).x, "contents are indented")
            window.click(mark(1))
            compare(themes.invocation, "toggle concept:tree")
            window.click(list.itemAtIndex(1))
            compare(themes.invocation, "theme concept:tree")

            // Right opens or steps in, and Left closes or steps out.
            const press = (chosen, key) => {
                themes.setThemes({rows: conceptRows, key: chosen, name: chosen, items: 5}, {status: "ready"})
                themes.invocation = ""
                list.forceActiveFocus()
                keyClick(key)
                return themes.invocation
            }
            compare(press("concept:tree", Qt.Key_Right), "toggle concept:tree")
            compare(press("concept:plant", Qt.Key_Right), "theme concept:tree")
            compare(press("concept:plant", Qt.Key_Left), "toggle concept:plant")
            compare(press("fern", Qt.Key_Left), "theme concept:plant")
            compare(press("sky", Qt.Key_Left), "")

            window.click(window.find("themeFlat"))
            compare(themes.invocation, "flat true")
            verify(window.shell.themesFlat)
            themes.setThemes({flat: true, rows: [{key: "sky", name: "sky", items: 2}]}, {})
            verify(window.find("themeFlat").checked && !window.find("themeTree").checked)
            window.click(window.find("themeTree"))
            compare(themes.invocation, "flat false")
        }

        function test_organizeOpensSetupAndRuns() {
            const window = themeShell()
            const shell = window.shell
            jobs.calls = []
            window.themes.setThemes({unplaced: 90, rows: conceptRows}, {})
            tryCompare(window.find("labelsWaiting"), "text", "90 labels have no concept yet")
            window.click(window.find("organizeLabels"))
            tryVerify(() => window.find("conceptsSetup") !== null)
            verify(jobs.calls.includes("estimateConcepts"))
            compare(window.find("conceptsEstimate").text, "90 labels in 2 batches")
            window.click(window.find("allLabels"))
            compare(window.find("conceptsEstimate").text, "200 labels in 5 batches")
            window.click(window.find("startConcepts"))
            verify(jobs.calls.some(call => call.startsWith("startConcepts true ")), jobs.calls.join())

            // A start and **View progress** both open the run.
            const run = jobs.row("run", "running", {kind: "concepts", account: "", conceptsAll: true, phase: "organizing",
                calls: {limit: 9, used: 1, reserved: 0, failed: 0},
                analysisProgress: {total: 200, succeeded: 40, settled: 40, skipped: 0, failed: 0}})
            jobs.publish([run])
            jobs.startedConcepts("run")
            tryVerify(() => window.find("conceptsStatus").visible)
            compare(window.find("conceptsStatus").text, "Running · Organizing labels")
            window.click(window.find("closeConceptsSetup"))
            tryVerify(() => window.find("conceptsSetup") === null)
            shell.runJob("view_progress", run)
            tryVerify(() => window.find("conceptsSetup") !== null)
            jobs.calls = []
            window.click(window.find("stopButton"))
            compare(jobs.calls.join(), "stop run 0")

            shell.runJob("cancel_job", run)
            tryCompare(findChild(shell, "jobCancelSheet"), "opened", true)
            compare(findChild(shell, "jobCancelSheet").contentItem.text,
                "Organizing labels will end and cannot be resumed. The concepts found so far are saved.")
            keyClick(Qt.Key_Escape)
            tryCompare(findChild(shell, "jobCancelSheet"), "visible", false)

            // Another destination opens its own job, so coming back opens the run again.
            shell.run("open_analyze", null)
            jobs.calls = []
            shell.run("open_browse", null)
            verify(jobs.calls.includes("open run"), jobs.calls.join())

            // A refresh that moves the chosen theme into its concept keeps the run.
            window.themes.setThemes({rows: conceptRows, key: "concept:tree", name: "Trees", items: 5}, {status: "ready"})
            verify(window.find("conceptsSetup") !== null)
            // Choosing a theme takes its place, even the one that is already chosen.
            const list = window.find("themeList")
            tryVerify(() => list.itemAtIndex(1) !== null)
            window.click(list.itemAtIndex(1))
            tryVerify(() => window.find("conceptsSetup") === null)
            window.themes.setThemes({rows: conceptRows}, {})
            compare(window.find("labelsWaiting").visible, false)
            verify(window.find("organizeLabels").visible, "all labels can be placed again")
            jobs.queue = JSON.stringify({state: "upgrade_required", upgradeError: ""})
            verify(!window.find("organizeLabels").enabled)
            jobs.queue = JSON.stringify({state: "ready", upgradeError: ""})
            jobs.publish([])
        }

        function test_conceptsSetupExplainsWhatItNeeds() {
            const pane = createTemporaryObject(conceptsFixture, root)
            const part = name => findChild(pane, name)
            const start = part("startConcepts")
            const show = (waiting, metered) => pane.setup = {pending: null, estimateFailed: false,
                estimate: {waiting, all: {labels: 9, known: 0, calls: 1}, metered}}
            compare(part("conceptsEstimate").text, "Counting labels…")
            verify(!start.enabled)
            show({labels: 0, known: 0, calls: 0}, true)
            compare(part("conceptsEstimate").text, "No labels are waiting.")
            verify(!start.enabled)
            show({labels: 1, known: 1, calls: 0}, null)
            compare(part("conceptsEstimate").text, "1 label, all with a known concept")
            verify(start.enabled, "known labels need no model")
            show({labels: 90, known: 10, calls: 2}, null)
            verify(!start.enabled && part("retryConceptsEstimate").visible)
            compare(part("conceptsModel").text, "Choose a backend and model for Organize labels in Settings.")
            pane.task = {id: "place_concepts", model: "tiny"}
            show({labels: 90, known: 10, calls: 2}, true)
            compare(part("conceptsModel").text, "Model: tiny")
            compare(part("callEstimate").text, "At least 2 calls")
            verify(start.enabled)
            pane.setup = {estimate: null, estimateFailed: true, pending: null}
            verify(!start.enabled && part("retryConceptsEstimate").visible)
            pane.setup = {estimate: null, estimateFailed: false, pending: {all: true, limit: 30}}
            verify(start.enabled && !part("allLabels").enabled)
            compare(start.text, "Retry start")

            pane.job = jobs.row("late", "stopped", {kind: "concepts", conceptsAll: false, reason: "call_limit",
                calls: {limit: 2, used: 2, reserved: 0, failed: 40},
                analysisProgress: {total: 90, succeeded: 40, settled: 80, skipped: 0, failed: 40}})
            pane.issues = {rows: [{cause: "invalid_response"}, {cause: "invalid_response"}]}
            compare(part("conceptsProgress").text, "40 of 90 labels placed")
            compare(part("conceptsFailures").text, "Could not place 40 labels.
The AI returned a response that did not give each label one listed concept.")
            verify(part("callLimitField") !== null && part("saveLimitButton") !== null)
            pane.history = {rows: [pane.job], more: true}
            verify(!part("conceptsRun-late").enabled && part("moreConceptsHistory").visible)
        }

        function test_changingAConceptSavesItOrNone() {
            const window = themeShell()
            const themes = window.themes
            const show = changes => themes.setThemes(Object.assign({rows: conceptRows, key: "fern", name: "fern", items: 2,
                concept: false, names: [{key: "fern", name: "fern", placement: "plant"}], placing: ""}, changes), {status: "ready"})
            show({key: "concept:tree", name: "Trees", concept: true, names: []})
            const change = window.find("changeConcept")
            verify(!change.visible && !window.find("searchForTheme").visible)
            show({})
            tryCompare(change, "visible", true)
            window.click(change)
            // The topmost item holds both the content and the popup overlay.
            let top = window.shell.contentItem
            while (top.parent)
                top = top.parent
            const part = name => findChild(top, name)
            verify(window.shell.consentOpen, "the sheet opened")
            tryVerify(() => part("conceptList")?.activeFocus === true)
            verify(!window.shell.mainCommandsAvailable)
            compare(part("conceptList").count, 5)
            const names = ["", "plant", "tree", "nature", "water"]
            // Each opening builds a new sheet.
            const row = id => part("conceptList").itemAtIndex(names.indexOf(id))
            tryVerify(() => row("water") !== null)
            verify(waitForPolish(window.shell))
            verify(row("plant").selected)
            verify(!part("saveConcept").enabled, "nothing has changed")

            // Arrows skip a group, which can't hold a theme.
            keyClick(Qt.Key_Down)
            verify(row("tree").selected)
            keyClick(Qt.Key_Down)
            verify(row("water").selected)
            mouseClick(row("nature"))
            verify(row("water").selected)
            mouseClick(part("saveConcept"))
            compare(themes.invocation, "place fern water")
            show({placing: "saving"})
            verify(!part("saveConcept").enabled)
            show({placing: "failed"})
            verify(part("conceptError").visible)
            mouseClick(row(""))
            keyClick(Qt.Key_Return)
            compare(themes.invocation, "place fern ")
            show({placing: "saving"})
            show({placing: "saved"})
            tryCompare(window.shell, "mainCommandsAvailable", true)

            // An earlier error is not shown again.
            show({placing: "failed", names: [{key: "fern", name: "fern", placement: null}]})
            window.click(change)
            tryVerify(() => part("conceptList")?.activeFocus === true)
            verify(!part("conceptError").visible && !part("saveConcept").enabled)
            show({key: "", name: "", names: []})
            tryCompare(window.shell, "mainCommandsAvailable", true)
            show({})
            window.click(change)
            tryVerify(() => part("conceptList")?.activeFocus === true)
            keyClick(Qt.Key_Escape)
            tryCompare(window.shell, "mainCommandsAvailable", true)

            // A concept offers the names that joined it, one at a time.
            show({key: "concept:tree", name: "Trees", concept: true, names: [
                {key: "tree", name: "tree", placement: "tree"}, {key: "나무", name: "나무", placement: "tree"}]})
            tryCompare(change, "visible", true)
            verify(!window.find("searchForTheme").visible)
            window.click(change)
            tryVerify(() => part("conceptList")?.activeFocus === true)
            const choice = part("conceptName")
            tryVerify(() => row("water") !== null)
            verify(choice.visible && row("tree").selected)
            choice.currentIndex = 1
            choice.activated(1)
            mouseClick(row("water"))
            mouseClick(part("saveConcept"))
            compare(themes.invocation, "place 나무 water")
            show({key: "concept:tree", name: "Trees", concept: true, names: [{key: "tree", name: "tree", placement: "tree"}]})
            tryCompare(window.shell, "mainCommandsAvailable", true)
        }

        function test_themeControlsShowTheirValues() {
            const window = themeShell()
            const known = [{key: "garden", name: "Garden", items: 42}, {key: "sea", name: "Sea", items: 2}]
            window.themes.setThemes({kind: "activity", rows: known}, {}, {account: "b"})
            window.click(window.find("browseByCaptureTime"))
            tryCompare(window.shell, "themesActive", false)
            window.click(window.find("browseByTheme"))
            tryCompare(window.shell, "themesActive", true)
            compare(window.find("themeKind").currentText, "Activities")
            compare(window.find("themeAccount").currentText, "b@example.invalid")

            // A new account that sorts first moves the chosen one down.
            const accounts = ["0", "a", "b"].map(id => ({id, address: id + "@example.invalid"}))
            window.themes.setThemes({rows: known}, {}, {account: "b", accounts})
            compare(window.find("themeAccount").currentText, "b@example.invalid")
        }

        function test_themeListShowsFocusWhenTheFilterHidesTheChoice() {
            const window = themeShell()
            const known = [{key: "garden", name: "Garden", items: 42}, {key: "sea", name: "Sea", items: 2}]
            window.themes.setThemes({key: "lake", name: "Lake", items: 3, filter: "a", rows: known}, {})
            const list = window.find("themeList")
            tryVerify(() => list.itemAtIndex(1) !== null)
            list.forceActiveFocus()
            tryCompare(list, "activeFocus", true)
            verify(list.itemAtIndex(0).focused)
            verify(!list.itemAtIndex(1).focused)
            keyClick(Qt.Key_Down)
            compare(window.themes.invocation, "theme garden")
        }

        function test_themeCommandsLeaveTheView() {
            const window = themeShell()
            window.themes.rows = window.themes.items(0, 2)
            window.themes.setThemes({key: "garden", name: "Garden", items: 2, waiting: 3, updating: true},
                {status: "ready"}, {account: "a", count: 2, changed: true, removeRevision: "4"})
            verify(window.find("themesUpdating").visible)
            verify(!window.find("searchBulkReview").enabled && !window.find("searchBulkRemove").enabled)
            window.click(window.find("searchForTheme"))
            compare(window.search.invocation, "search Garden a")
            compare(window.shell.searchDraft, "Garden")
            verify(window.shell.searchActive)
            window.shell.run("open_browse", null)
            verify(window.shell.themesActive, "Browse returns to Themes")
            window.click(window.find("analyzeThemes"))
            verify(window.shell.analysisActive)
            compare(window.shell.analysisTarget, "a")
            window.shell.revealInBrowse("row", "")
            verify(window.shell.browseActive && !window.shell.themesActive)
            compare(window.browse.invocation, "reveal row")
        }

        function test_removalJobsAreNamedByTheirRanges() {
            const words = createTemporaryObject(jobWordsFixture, root)
            compare(words.title({kind: "remove", removeSummary: "2019", analysisProgress: {total: 5}}),
                "Remove from library · 2019")
            compare(words.title({kind: "remove", removeSummary: "", analysisProgress: {total: 5}}),
                "Remove from library · 5 items")
            compare(words.title({kind: "remove", removeSummary: ""}), "Remove from library")
            compare(words.status({kind: "remove", state: "running", phase: "removing",
                analysisProgress: {total: 5, succeeded: 2, skipped: 1}}), "Running · Removing from library · 3 of 5 done")
            compare(words.reason({reason: "library_changed"}).length > 0, true)
        }

        function test_accountConflictReasonShowsBothInputsAndMatchedValues() {
            const words = createTemporaryObject(jobWordsFixture, root)
            const message = words.reason({
                reason: "account_conflict",
                sourcePath: "/exports/takeout",
                reasonDetail: JSON.stringify({
                    guiInput: "pastry.personal8",
                    accountYamlInput: "another.person@gmail.com",
                    guiMatch: "pastry.personal8",
                    accountYamlMatch: "another.person"
                })
            })
            verify(message.includes("pastry.personal8"))
            verify(message.includes("another.person@gmail.com"))
            verify(message.includes("matched as “another.person”"))
        }

        function test_accountConflictWithoutDetailsKeepsTheGenericExportMessage() {
            const words = createTemporaryObject(jobWordsFixture, root)
            const message = words.reason({
                reason: "account_conflict",
                sourcePath: "/exports/takeout.zip"
            })
            verify(message.includes("The export names a different Google account"))
            verify(!message.includes("account.yaml"))
        }
    }

    Component {
        id: dateTreeFixture

        Item {
            width: 260
            height: 600
            property alias stub: tree.stubController
            property alias tree: tree

            App.CaptureDateTree {
                id: tree
                property QtObject stubController: QtObject {
                    property var state: ({})
                    property var dateCommands: []
                    property string bulkCommand: ""
                    function selectDateNodes(keys) {
                        dateCommands = dateCommands.concat([keys])
                        update({dateNodes: JSON.parse(keys)})
                    }
                    function prepareRemoval(fromTree, summary) { bulkCommand = ["prepare", fromTree, summary].join(" ") }
                    function update(changes) { state = Object.assign({}, state, changes) }
                    Component.onCompleted: state = {status: "ready", dateNodes: [], bulk: {resolving: false},
                        dateTree: root.browseDateRows}
                }
                anchors.fill: parent
                controller: stubController
                view: stubController.state
            }
        }
    }

    readonly property var browseDateRows: [
        {key: "////", depth: 0, count: 6, leaf: false, account: null, address: null},
        {key: "//2021///", depth: 1, count: 1, leaf: false, account: null, year: 2021},
        {key: "//2021/3//", depth: 2, count: 1, leaf: false, account: null, year: 2021, month: 3},
        {key: "//2021/3/1/", depth: 3, count: 1, leaf: true, account: null, year: 2021, month: 3, day: 1},
        {key: "//2019///", depth: 1, count: 3, leaf: false, account: null, year: 2019},
        {key: "//2019/3//", depth: 2, count: 3, leaf: false, account: null, year: 2019, month: 3},
        {key: "//2019/3/14/", depth: 3, count: 3, leaf: true, account: null, year: 2019, month: 3, day: 14},
        {key: "////unknown", depth: 1, count: 2, leaf: true, account: null, unknown: true},
        {key: "a////", depth: 0, count: 2, leaf: false, account: "a", address: "fixture@example.invalid"},
        {key: "a////unknown", depth: 1, count: 2, leaf: true, account: "a", address: "fixture@example.invalid", unknown: true}
    ]

    Component {
        id: viewBarFixture

        App.BrowseViewBar {
            property string chosenOrder: ""
            height: 200
            order: "capture"
            onChosen: order => chosenOrder = order
        }
    }

    StubJobs { id: jobs }

    Component {
        id: themeShellFixture

        App.MainWindow {
            width: 1500
            height: 900
            libraryState: "ready"
            libraryTarget: ""
            jobController: jobs
            openPanel: jobs.panel
        }
    }

    Component {
        id: conceptsFixture

        App.ConceptsSetup {
            width: 900
            height: 800
            setup: ({estimate: null, estimateFailed: false, pending: null})
            history: ({rows: [], more: false})
            job: null
            issues: ({rows: []})
            task: null
            defaultLimit: 100
            available: true
        }
    }

    Component {
        id: themeStub

        QtObject {
            signal removalCommitted(bool restoreFocus)
            property var state: ({status: "ready", order: "capture", account: "", libraryEpoch: "1",
                accounts: [{id: "a", address: "a@example.invalid"}, {id: "b", address: "b@example.invalid"}],
                selected: {}, focus: "", current: "", scroll: "", scrollEpoch: 0, revealEpoch: 0, viewport: "", offset: 0,
                removal: {busy: false, rows: []}, bulk: {count: null}, dateTree: [], dateNodes: [],
                search: {status: "idle", themes: {status: "ready", kind: "", filter: "", rows: [], waiting: 0}}})
            readonly property string view: JSON.stringify(state)
            property string rows: "[]"
            property string invocation: ""

            function items(from, to) {
                return JSON.stringify(Array.from({length: to - from}, (_, i) => ({
                    id: "item-" + (from + i), kind: "photo", instant: null, localTime: null, image: "", accounts: []
                })))
            }
            function setThemes(themes, search, changes) {
                state = Object.assign({}, state, changes, {search: Object.assign({status: "idle"}, search, {
                    themes: Object.assign({status: "ready", kind: "", filter: "", waiting: 0}, themes, {
                        rows: (themes.rows ?? []).map(row => Object.assign({depth: 0, disclosure: ""}, row))})
                })})
            }
            function chooseTheme(key) { invocation = "theme " + key }
            function toggleConcept(key) { invocation = "toggle " + key }
            function setThemesFlat(flat) { invocation = "flat " + flat }
            function placeTheme(name, concept) { invocation = "place " + name + " " + concept }
            function concepts() {
                return JSON.stringify([{id: "plant", name: "Plants", group: false, depth: 0},
                    {id: "tree", name: "Trees", group: false, depth: 1}, {id: "nature", name: "Nature", group: true, depth: 0},
                    {id: "water", name: "Water", group: false, depth: 1}])
            }
            function searchFor(text, account) { invocation = "search " + text + " " + account }
            function setOrder(order) { invocation = "order " + order }
            function reveal(id, account) { invocation = "reveal " + id }
            function retrySearch(details) { invocation = "retry" }
            function rememberViewport(id, offset) {}
            function loadMore(older) {}
            function refresh() {}
            function poll() {}
        }
    }

    Component {
        id: revealSpy

        SignalSpy { signalName: "revealRequested" }
    }

    Component {
        id: jobWordsFixture

        App.JobText {}
    }
}
