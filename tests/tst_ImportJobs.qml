import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host

    width: 700
    height: 450

    Component {
        id: stub
        StubJobs {}
    }

    Component {
        id: jobText
        App.JobText {}
    }

    Component {
        id: browseStub
        QtObject {
            property string rows: "[]"
            property bool removalBusy: false
            property string view: JSON.stringify({
                status: "ready", accounts: [], scrollEpoch: 0, revealEpoch: 0,
                removal: {busy: removalBusy, rows: []}
            })
            property int refreshes: 0
            property int removedLoads: 0
            property bool historical: false
            property string openedTransfers: ""
            readonly property string transfers: JSON.stringify({job: openedTransfers, status: "ready", account: "job@example.com",
                accounts: [], others: 1, other: null, incoming: true, counted: true, total: 0, clear: 0})
            readonly property string transferRows: JSON.stringify({pairs: [], decisions: []})
            signal removalCommitted(bool restoreFocus)
            signal transfersCommitted()
            function setHistorical(shown) { historical = shown }
            function openTransfers(job) { openedTransfers = job }
            function refresh() { refreshes++ }
            function loadRemoved(more) { removedLoads++ }
        }
    }

    Component {
        id: historicalStub
        QtObject {
            property bool historical: false
            property string view: "{}"
            property string rows: "[]"
            function setHistorical(shown) { historical = shown }
            function poll() {}
            function enter(revision) {}
            function setLayout(force) {}
            function setFilters(json) {}
        }
    }

    TestCase {
        id: test
        name: "ImportJobs"
        when: windowShown
        property var shell: null
        property var component: null
        property var jobs: null

        function init() {
            jobs = createTemporaryObject(stub, host);
            component = Qt.createComponent(Qt.resolvedUrl("../qml/MainWindow.qml"));
            verify(component.status === Component.Ready, component.errorString());
            shell = component.createObject(null, {
                libraryState: "ready", libraryTarget: "http://127.0.0.1:1 · photos",
                jobController: jobs, openPanel: jobs.panel
            });
            verify(!!shell, "Component exists");
            shell.requestActivate();
            tryCompare(shell, "mainWindowActive", true);
            tryCompare(shell, "foregroundRecovery", false);
        }

        function cleanup() {
            if (shell) {
                shell.close();
                shell.destroy();
                shell = null;
            }
            if (component)
                component.destroy();
        }

        function test_updateRefusalExplainsMissingInitialImport() {
            const activity = control("libraryActivity");
            const before = activity.count;
            jobs.refused("import_incomplete");
            tryCompare(activity, "count", before + 1);
            tryVerify(() => activity.itemAtIndex(before)?.message
                      === "Finish the account’s initial import, then start a new update.");
        }

        function test_activityDetailsWindow() {
            const details = shell.activityDetailsWindow;
            const find = name => findChild(details, name);
            const value = name => find(name).value;
            details.open("");
            tryCompare(details, "visible", true);
            compare(find("activityDetailsEmpty").visible, true);
            verify(jobs.calls.includes("showImportItem open "));
            jobs.show(jobs.row("one", "running", {}));
            compare(find("activityDetailsEmpty").visible, false);
            // A drag starts from the size in use.
            tryCompare(find("activityTextDivider"), "value", details.textHeight);
            tryCompare(find("activityColumnDivider"), "value", -details.columnWidth);
            // Before any text, the buttons have nowhere to go.
            const photo = {id: "p1", kind: "photo", instant: null, localTime: "2024-05-01T10:00:00", image: ""};
            jobs.importItem = JSON.stringify({following: true, previous: false, next: false, photo: photo, text: null});
            compare(find("activityTitle").text, "No title or description yet");
            for (const name of ["activityPrevious", "activityNext", "activityLatest"])
                compare(find(name).enabled, false, name);
            compare(value("activityConversion"), "Not recorded");
            compare(value("activityBackend"), "Not recorded");

            const item = {
                following: false, previous: true, next: true, photo: photo,
                text: {id: "t1", title: "A title", description: "word ".repeat(2000)},
                details: {format: "public.jpeg", size: [4000, 3000], capturePlace: "Lisbon", location: null, row: {accounts: ["a@example.com"]}},
                origin: {backend: "oMLX", model: "model", created: 1000},
                requests: {count: 1, responseTime: 2500, conversion: {needed: true, time: 250}, effort: null,
                    size: [2180, 1635], inputTokens: null, outputTokens: 90, promptBytes: 3000, imageBytes: 500000, outputBytes: 900}
            };
            jobs.importItem = JSON.stringify(item);
            compare(find("activityTitle").text, "A title");
            compare(find("activityPlace").text, "Lisbon");
            compare(value("activityConversion"), "250 ms");
            compare(value("activityResponseTime"), Number(2.5).toLocaleString(Qt.locale(), "f", 1) + " s");
            compare(value("activityInputTokens"), "Not recorded");
            compare(value("activityEffort"), "Use backend default");
            compare(value("activitySentSize"), "%L1 × %L2 pixels".arg(2180).arg(1635));
            compare(find("activityRequests").visible, false);
            for (const [name, call] of [["activityPrevious", "previous"], ["activityNext", "next"], ["activityLatest", "latest"]]) {
                compare(find(name).enabled, true, name);
                find(name).clicked();
                compare(jobs.calls[jobs.calls.length - 1], "showImportItem " + call + " ");
            }
            // Reading the text pauses following, and a new item starts at the top.
            const paused = () => jobs.calls.filter(call => call === "pauseImportItem").length;
            const reading = find("activityReading");
            const before = paused();
            tryVerify(() => reading.contentHeight > reading.height);
            reading.contentY = 40;
            compare(paused(), before + 1);
            const video = Object.assign({}, item, {photo: Object.assign({}, photo, {kind: "video"}),
                text: {id: "t2", title: "Other", description: "Short"},
                requests: Object.assign({}, item.requests, {count: 8, conversion: null})});
            jobs.importItem = JSON.stringify(video);
            compare(reading.contentY, 0);
            compare(find("activityConversion").visible, false);
            compare(value("activityRequests"), "8");
            jobs.importItem = JSON.stringify(Object.assign({}, item, {requests: Object.assign({}, item.requests, {conversion: {needed: false}})}));
            compare(value("activityConversion"), "Not needed");

            // The photo opens fitted, and zooms to actual size and back.
            const image = Qt.resolvedUrl("../qml/preview/harbor.jpg").toString();
            const withOriginal = Object.assign({}, item, {original: {source: image, width: 4000, height: 3000}});
            const loads = () => jobs.calls.filter(call => call.startsWith("loadImportPhoto"));
            jobs.importItem = JSON.stringify(withOriginal);
            const viewer = find("activityPhoto");
            tryCompare(viewer, "ready", true);
            compare(find("activityPreview").visible, false);
            compare(find("activityPreviewLabel").visible, false);
            const shown = find("photoImage");
            verify(shown.width <= viewer.width && shown.height <= viewer.height, "fitted");
            tryVerify(() => loads().length > 0 && !loads()[loads().length - 1].startsWith("loadImportPhoto 0 "));
            // Another screen can have another scale, so the size in use is asked for again.
            wait(350); // A load for the opening size can still be due.
            const loadsBefore = loads().length;
            viewer.Screen.devicePixelRatioChanged();
            tryVerify(() => loads().length > loadsBefore);
            const pauses = paused();
            // QtTest spaces its clicks too far apart for a double tap, so call its handler.
            viewer.toggle(viewer.width / 2, viewer.height / 2);
            tryCompare(viewer, "zoomed", true);
            compare(paused(), pauses + 1);
            compare(loads()[loads().length - 1], "loadImportPhoto 0 true");
            compare(shown.width, 4000 / viewer.Screen.devicePixelRatio);
            // The fitted image stays on screen while the full size loads.
            const larger = Qt.resolvedUrl("../qml/preview/trail.jpg").toString();
            jobs.importItem = JSON.stringify(Object.assign({}, item, {original: {source: larger, width: 4000, height: 3000}}));
            compare(shown.status, Image.Loading);
            compare(viewer.visible, true);
            compare(find("activityPreview").visible, false);
            tryCompare(shown, "status", Image.Ready);
            compare(viewer.visible, true);
            // Every edge can be reached.
            viewer.contentX = viewer.contentWidth - viewer.width;
            viewer.contentY = viewer.contentHeight - viewer.height;
            compare(shown.x + shown.width - viewer.contentX, viewer.width);
            compare(shown.y + shown.height - viewer.contentY, viewer.height);
            viewer.zoomTo(10, 0, 0);
            compare(viewer.shownScale, 1);
            viewer.toggle(5, 5);
            compare(viewer.zoomed, false);
            compare(viewer.contentX, 0);
            viewer.forceActiveFocus();
            keyClick(Qt.Key_Space);
            tryCompare(viewer, "zoomed", true);
            // The setting applies to the open window at once.
            details.showOriginals = false;
            compare(viewer.zoomed, false);
            tryVerify(() => loads()[loads().length - 1].endsWith(" false"));
            details.showOriginals = true;
            // Another photo shows its preview again, and opens fitted.
            viewer.toggle(5, 5);
            jobs.importItem = JSON.stringify(video);
            compare(viewer.zoomed, false);
            compare(viewer.visible, false);
            compare(find("activityPreview").visible, true);
            const before2 = loads().length;
            wait(0);
            compare(loads().length, before2, "a video has no original");
            // A photo smaller than its area stays at actual size.
            jobs.importItem = JSON.stringify(Object.assign({}, item, {original: {source: image, width: 100, height: 80}}));
            tryCompare(viewer, "ready", true);
            compare(shown.width, 100 / viewer.Screen.devicePixelRatio);
            viewer.toggle(5, 5);
            compare(viewer.zoomed, false);
            jobs.importItem = JSON.stringify(item);

            // At the minimum size, nothing is hidden, and the last card can be reached.
            details.width = details.minimumWidth;
            details.height = details.minimumHeight;
            tryCompare(details, "width", details.minimumWidth);
            const text = find("activityTextCard");
            const cards = find("activityCards");
            find("activityTextDivider").resized(5000);
            find("activityColumnDivider").resized(-5000);
            tryVerify(() => find("activityPhotoArea").width >= 360 && find("activityPhotoArea").height >= 190);
            tryVerify(() => text.mapToItem(null, 0, text.height).y <= details.height);
            tryVerify(() => cards.mapToItem(null, cards.width, 0).x <= details.width);
            verify(text.width > cards.width + find("activityPhotoArea").width, "the text spans the full width");
            find("activityTextDivider").resized(0);
            find("activityColumnDivider").resized(0);
            tryCompare(text, "height", 120);
            tryCompare(cards, "width", 280);
            const column = cards.contentItem;
            column.contentY = column.contentHeight - column.height;
            const last = find("activityOutputBytes");
            verify(last.mapToItem(cards, 0, last.height).y <= cards.height);

            compare(shell.commandWindow === shell || shell.commandWindow === details, true);
            details.close();
            tryCompare(details, "visible", false);
            compare(jobs.calls[jobs.calls.length - 1], "closeImportItem");
            details.open("t9");
            verify(jobs.calls.includes("showImportItem open t9"));
            shell.close();
            tryCompare(details, "visible", false);
        }

        function test_statisticsWindow() {
            const statistics = shell.statisticsWindow;
            // Repeated rows are found only from the content item.
            const cell = name => findChild(statistics.contentItem, name).value;
            compare(statistics.visible, false);
            statistics.open();
            tryCompare(statistics, "visible", true);
            compare(findChild(statistics, "statisticsEmpty").visible, true);
            compare(jobs.statisticsLoads, 0);

            const started = Date.now() - 3725000;
            const job = jobs.row("one", "running", {generation: 2, started: started, phase: "describing",
                progress: {cursor: 1200, total: 5000, failed: 1, added: 1100, reused: 60, skipped: 40, suppressed: 0},
                calls: {limit: 10000, used: 7, failed: 2, described: 900}});
            jobs.show(job);
            tryVerify(() => jobs.statisticsLoads > 0);
            compare(findChild(statistics, "statisticsEmpty").visible, false);
            compare(cell("statisticsProcessed"), "%L1 of %L2".arg(1200).arg(5000));
            compare(cell("statisticsProblems"), "3");
            compare(cell("statisticsElapsed"), "1 h 2 min");
            compare(cell("statisticsModel"), "Reading…");
            compare(cell("statisticsImportSpeed1"), "Reading…");
            compare(cell("statisticsStatus"), "Idle");

            const speeds = rows => rows.map(speed => ({entriesPerSecond: speed[0], itemsPerSecond: speed[1]}));
            const figures = {id: "one", ready: true, remaining: 125000,
                speeds: speeds([[12.34, 0.5], [20, 0.25], [15, null], [13, 0.4]]),
                speedsWithoutSleep: speeds([[24, 0.75], [30, 0.5], [25, null], [23, 0.6]]), sleepTime: 5000,
                paces: [{entryTime: 81, itemTime: 2000, outputTokensPerSecond: 40, responseTime: 2500},
                    {entryTime: 50, itemTime: 4250, outputTokensPerSecond: null, responseTime: 1500}],
                inputTokens: null, imageBytes: 500000, working: true,
                backend: {name: "oMLX", model: "model-%1", effort: "xhigh"}};
            jobs.statistics = JSON.stringify(figures);
            compare(cell("statisticsRemaining"), "About 2 min 5 s");
            const number = (value, decimals) => Number(value).toLocaleString(Qt.locale(), "f", decimals);
            const title = name => findChild(statistics.contentItem, name).parent.title;
            compare([0, 1, 2, 3].map(row => title("speedStatistics" + row)), ["Average speed (Session)",
                "Average speed (1-minute)", "Average speed (5-minute)", "Average speed (15-minute)"]);
            compare([0, 1, 2, 3].map(row => cell("statisticsImportSpeed" + row)),
                [12.34, 20, 15, 13].map(speed => number(speed, 1) + " entries/s"));
            compare([0, 1, 2, 3].map(row => cell("statisticsTextSpeed" + row)),
                [number(0.5, 2) + " items/s", number(0.25, 2) + " items/s", "Not recorded", number(0.4, 2) + " items/s"]);
            compare([0, 1, 2, 3].map(row => cell("statisticsImportSpeedWithoutSleep" + row)),
                [24, 30, 25, 23].map(speed => number(speed, 1) + " entries/s"));
            compare([0, 1, 2, 3].map(row => cell("statisticsTextSpeedWithoutSleep" + row)),
                [number(0.75, 2) + " items/s", number(0.5, 2) + " items/s", "Not recorded", number(0.6, 2) + " items/s"]);
            compare(cell("statisticsSleepTime"), number(5, 1) + " s per item");
            jobs.statistics = JSON.stringify(Object.assign({}, figures, {sleepTime: 0}));
            compare(cell("statisticsSleepTime"), number(0, 1) + " s per item", "throttling is off");
            jobs.statistics = JSON.stringify(Object.assign({}, figures, {sleepTime: null}));
            compare(cell("statisticsSleepTime"), "Not recorded");
            jobs.statistics = JSON.stringify(figures);
            compare([0, 1].map(row => title("paceStatistics" + row)), ["Pace (Session average)", "Pace (Latest)"]);
            compare([0, 1].map(row => cell("statisticsEntryTime" + row)), [0.081, 0.05].map(time => number(time, 3) + " s per entry"));
            compare([0, 1].map(row => cell("statisticsItemTime" + row)), [2, 4.25].map(time => number(time, 2) + " s per item"));
            compare([0, 1].map(row => cell("statisticsOutputSpeed" + row)), [number(40, 1) + " tok/s", "Not recorded"]);
            compare([0, 1].map(row => cell("statisticsResponseTime" + row)), [number(2.5, 1) + " s", number(1.5, 1) + " s"]);
            compare(cell("statisticsInputTokens"), "Not recorded");
            compare(cell("statisticsImageBytes"), Number(500000).toLocaleString(Qt.locale(), "f", 0) + " bytes");
            compare(cell("statisticsModel"), "model-%1");
            compare(cell("statisticsEffort"), "Extra High");
            compare(cell("statisticsStatus"), "Working");
            // Two cells to a row: Backend and Model, then Reasoning effort and Status.
            const place = name => findChild(statistics.contentItem, name);
            tryVerify(() => place("statisticsEffort").y > place("statisticsBackend").y);
            compare(place("statisticsModel").y, place("statisticsBackend").y);
            compare(place("statisticsStatus").y, place("statisticsEffort").y);
            compare(place("statisticsStatus").x, place("statisticsModel").x);
            verify(place("statisticsCalls").y > place("statisticsEffort").y);
            compare(place("statisticsCallLimit").y, place("statisticsCalls").y);

            // A stopped import has no estimate, and its time stands still.
            jobs.show(Object.assign({}, job, {state: "stopped", settled: started + 60000}));
            compare(cell("statisticsStatus"), "Idle");
            compare(cell("statisticsElapsed"), "1 min 0 s");
            compare(findChild(statistics, "statisticsRemaining").visible, false);
            const loads = jobs.statisticsLoads;
            wait(1100);
            compare(jobs.statisticsLoads, loads, "nothing is read again while nothing runs");

            // Another import never shows these figures.
            jobs.show(jobs.row("two", "done", {started: 1, settled: 2}));
            compare(cell("statisticsModel"), "Reading…");
            jobs.show(jobs.row("three", "done", {kind: "index"}));
            compare(findChild(statistics, "statisticsEmpty").visible, true);

            // The Close command reaches this window, not the main one.
            statistics.requestActivate();
            tryCompare(statistics, "active", true);
            compare(shell.commandWindow, statistics);
            shell.commandWindow.close();
            tryCompare(statistics, "visible", false);
            compare(shell.visible, true);
            statistics.open();
            tryCompare(statistics, "visible", true);
            shell.close();
            tryCompare(statistics, "visible", false);
        }

        // Views create their rows when the window is next polished.
        function control(name) {
            tryVerify(() => findChild(shell.contentItem, name) !== null, 5000, name + " exists");
            return findChild(shell.contentItem, name);
        }

        function within(parent, name) {
            const child = findChild(parent, name);
            verify(!!child, name + " exists");
            return child;
        }

        function click(item) {
            verify(waitForPolish(shell));
            tryVerify(() => item.visible && item.enabled && item.width > 0 && item.height > 0);
            mouseClick(item);
        }

        function lastCall() {
            return jobs.calls[jobs.calls.length - 1];
        }

        function choose(names, error) {
            jobs.setup = JSON.stringify({checking: false, error: error ?? null, folder: names.length === 1, names: names,
                callLimit: 10000, estimate: 0});
        }

        function test_removalRefreshesReportsOutsideBrowse() {
            const browse = createTemporaryObject(browseStub, host)
            shell.browseController = browse
            shell.run("open_import", null)
            tryCompare(shell, "importActive", true)
            browse.removalCommitted(false)
            compare(lastCall(), "refreshReports")
            compare(shell.importActive, true)
            // A removal of the selected item keeps the current destination:
            // completion with Import open never pulls focus back to Browse.
            browse.removalCommitted(true)
            compare(lastCall(), "refreshReports")
            compare(shell.importActive, true)
        }

        function test_bulkRemovalRefresh_data() {
            return [
                {tag: "running", state: "running", removed: 1, refreshes: 0},
                {tag: "nothing removed", state: "done", removed: 0, refreshes: 0},
                {tag: "finished", state: "done", removed: 2, refreshes: 1},
                {tag: "stopped", state: "stopped", removed: 1, refreshes: 1},
                {tag: "canceled", state: "canceled", removed: 1, refreshes: 1},
                {tag: "failed", state: "failed", removed: 1, refreshes: 1}
            ]
        }

        function test_bulkRemovalRefresh(data) {
            const browse = createTemporaryObject(browseStub, host)
            shell.browseController = browse
            shell.run("open_import", null)
            const previousCalls = jobs.calls.length
            jobs.jobChanged(JSON.stringify(jobs.row("bulk", data.state, {
                kind: "remove", analysisProgress: {total: 2, succeeded: data.removed}
            })))
            compare(browse.refreshes, data.refreshes)
            compare(jobs.calls.slice(previousCalls), data.refreshes ? ["refreshReports"] : [])
            compare(browse.removedLoads, 0)
            compare(shell.importActive, true)
        }

        function test_removalRefreshesOpenRemovedItemsAfterBusyOperation_data() {
            return [
                {tag: "single item", bulk: false},
                {tag: "bulk removal", bulk: true}
            ]
        }

        function test_removalRefreshesOpenRemovedItemsAfterBusyOperation(data) {
            const browse = createTemporaryObject(browseStub, host)
            shell.browseController = browse
            shell.run("open_browse", null)
            click(control("removedItemsAction"))
            tryCompare(browse, "removedLoads", 1)
            browse.removalBusy = true
            if (data.bulk) {
                jobs.jobChanged(JSON.stringify(jobs.row("bulk", "done", {
                    kind: "remove", analysisProgress: {total: 2, succeeded: 2}
                })))
                compare(browse.refreshes, 1)
            } else {
                browse.removalCommitted(true)
                compare(lastCall(), "refreshReports")
            }
            compare(browse.removedLoads, 1)
            browse.removalBusy = false
            tryCompare(browse, "removedLoads", 2)
        }

        function test_completedResultsOpenAnalysisSetupWithoutQueuing_data() {
            return [{tag: "import", kind: "import"}, {tag: "foreground update", kind: "update"}]
        }

        function test_completedResultsOpenAnalysisSetupWithoutQueuing(data) {
            const done = jobs.row("done", "done", {
                kind: data.kind, calls: {described: 1, waitingAnalysis: 1, used: 0, reserved: 0}
            })
            jobs.publish([done], [])
            shell.runJob("view_progress", done)
            click(control("goToAnalyzeButton"))
            tryCompare(shell, "analysisActive", true)
            verify(control("analyzeSetup").visible)
            tryCompare(control("analysisAccount"), "activeFocus", true)
            verify(!jobs.calls.some(call => call.startsWith("startAnalysis ")))
        }

        function test_analysisCanFollowAnImport() {
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {
                names: ["export"], followUp: {estimate: 0, webSearch: false}
            }))
            shell.runJob("new_import", null)
            control("importAccountField").text = "me@example.com"
            const start = control("startImportButton")
            const option = control("analyzeWhenDoneCheckbox")
            const limit = control("followUpCallLimitField")
            compare(option.checked, false)
            compare(limit.visible, false)
            click(option)
            tryCompare(limit, "visible", true)
            compare(limit.text, "10000")
            compare(control("followUpWebSearch").text, "Web search: Off")
            compare(control("callLimitField").text, "10000")
            click(limit)
            limit.selectAll()
            keyClick(Qt.Key_0)
            compare(start.enabled, false)
            limit.selectAll()
            keyClick(Qt.Key_7)
            compare(start.enabled, true)

            // The choice stays while other pages are open.
            shell.runJob("new_analysis", null)
            shell.runJob("new_import", null)
            tryVerify(() => control("analyzeWhenDoneCheckbox").checked)
            compare(control("followUpCallLimitField").text, "7")
            click(control("startImportButton"))
            compare(lastCall(), "start me@example.com 10000 true then 7")

            // An unconfirmed start keeps both values, and a confirmed one
            // leaves the option off for the next import.
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {pendingLimit: 10000, pendingFollowUp: 9}))
            tryCompare(control("followUpCallLimitField"), "text", "9")
            verify(control("followUpCallLimitField").readOnly)
            verify(!control("analyzeWhenDoneCheckbox").enabled)
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {pendingLimit: null, pendingFollowUp: null}))
            jobs.started("another")
            shell.runJob("new_import", null)
            tryVerify(() => !control("analyzeWhenDoneCheckbox").checked)
        }

        function test_runsAndTheirFollowUpsLinkToEachOther_data() {
            return [
                {tag: "import", kind: "import", next: "analyze", from: "after import", source: "Added by an import"},
                {tag: "update", kind: "update", next: "analyze", from: "after update", source: "Added by an update"},
                {tag: "analysis", kind: "analyze", next: "review", from: "after analysis", source: "Added by an analysis"},
            ]
        }

        function test_runsAndTheirFollowUpsLinkToEachOther(data) {
            const planned = {kind: data.next, limit: 7, items: null, id: null}
            const extra = {kind: data.kind, calls: {described: 2, waitingAnalysis: 2, used: 0, reserved: 0}, followUp: planned}
            const added = jobs.row("first-follow-up", "queued", {
                kind: data.next, account: "first@example.com", origin: {id: "first", kind: data.kind},
                reviewScope: data.next === "review" ? {selected: true} : null,
                calls: {limit: 7, used: 0, reserved: 0}
            })
            const show = first => {
                jobs.publish([first, added])
                jobs.show(first)
                jobs.openedUpdate = JSON.stringify({id: "first", job: first})
                shell.runJob("view_progress", first)
                tryVerify(() => control("followUpStatus").visible)
            }
            show(jobs.row("first", "stopped", extra))
            compare(control("followUpStatus").text, data.next === "review"
                ? "When this is done, a review job is added with a call limit of 7."
                : "When this is done, an analysis job is added with a call limit of 7.")
            verify(!control("viewFollowUpButton").visible)

            show(jobs.row("first", "done", Object.assign({}, extra, {followUp: Object.assign({}, planned, {items: 0})})))
            compare(control("followUpStatus").text, data.next === "review"
                ? "There was nothing to review, so no job was added."
                : "There was nothing to analyze, so no job was added.")

            show(jobs.row("first", "done", Object.assign({}, extra, {
                followUp: Object.assign({}, planned, {items: 2, id: "first-follow-up"})
            })))
            compare(control("followUpStatus").text, data.next === "review"
                ? "A review job was added for 2 items." : "An analysis job was added for 2 items.")
            verify(!control("goToAnalyzeButton").visible)
            click(control("viewFollowUpButton"))
            tryVerify(() => control("originStatus").visible)
            compare(control("originStatus").text, data.source)
            const words = createTemporaryObject(jobText, host)
            verify(words.title(added).endsWith(data.from))
            verify(words.title(added).includes("first"))
            click(control("viewOriginButton"))
            tryVerify(() => control("followUpStatus").visible)
        }

        function test_analyzeViewBarSwitchesSetupAndHistory() {
            const saved = jobs.row("saved-analysis", "done", {kind: "analyze"})
            jobs.analysisHistory = JSON.stringify({rows: [saved], more: false})
            jobs.publish([saved])
            shell.run("open_analyze", null)
            tryCompare(control("newAnalysisView"), "checked", true)
            verify(control("analyzeSetup").visible)
            compare(control("listPane").active, false)

            click(control("analysisHistoryView"))
            tryCompare(control("analysisHistoryView"), "checked", true)
            verify(control("analysisHistoryEmpty").visible)
            click(control("history-saved-analysis"))
            verify(control("analyzeProgress").visible)

            click(control("newAnalysisView"))
            tryCompare(control("newAnalysisView"), "checked", true)
            verify(control("analyzeSetup").visible)
            verify(!jobs.calls.some(call => call.startsWith("startAnalysis ")))
            click(control("analysisHistoryView"))
            verify(control("analyzeProgress").visible)
        }

        function test_setupExplainsWhatIsMissing() {
            shell.run("open_import", null);
            const start = control("startImportButton");
            const hint = control("startHint");
            compare(start.enabled, false);
            compare(hint.visible, false);
            const exportField = control("exportSummary");
            verify(exportField.visible);
            compare(exportField.text, "");
            compare(exportField.placeholderText, "No export selected");
            for (const name of ["importAccountCard", "importExportCard", "importOptionsCard", "importCallBudgetCard"])
                verify(control(name).visible);
            const accountHelp = control("googleAccountHelp");
            click(accountHelp);
            const accountPopup = accountHelp.popup;
            tryCompare(accountPopup, "visible", true);
            verify(accountPopup.contentItem.text.includes("Gmail name"));
            const exportHelp = control("takeoutExportHelp");
            click(exportHelp);
            const exportPopup = exportHelp.popup;
            tryCompare(exportPopup, "visible", true);
            tryCompare(accountPopup, "visible", false);
            verify(exportPopup.contentItem.text.includes("every ZIP or TGZ part"));
            const optionsHelp = control("importOptionsHelp");
            click(optionsHelp);
            tryCompare(optionsHelp.popup, "visible", true);
            tryCompare(exportPopup, "visible", false);
            compare(optionsHelp.popup.contentItem.text, "Applies to photos removed before this import is queued.");
            const budgetHelp = control("importBudgetHelp");
            click(budgetHelp);
            tryCompare(budgetHelp.popup, "visible", true);
            tryCompare(optionsHelp.popup, "visible", false);
            compare(budgetHelp.popup.contentItem.text, "Remote AI calls count toward this limit. Local AI calls are unmetered.");
            click(budgetHelp);
            click(exportHelp);
            tryCompare(exportPopup, "visible", true);
            click(exportHelp);
            tryCompare(exportPopup, "visible", false);
            const field = control("importAccountField");
            click(field);
            for (const key of "me@example.com")
                keyClick(key);
            compare(field.text, "me@example.com");
            compare(hint.visible, false);

            jobs.panel.answer = JSON.stringify(["/exports/a.zip"]);
            const previous = lastCall();
            control("importSetup").exportRequested();
            compare(lastCall(), previous);
            tryVerify(() => lastCall() === "chooseExport " + jobs.panel.answer);
            for (const code of ["missing_part", "mixed_export", "unsupported_source", "repeated_part", "source_unavailable"]) {
                choose([], code);
                compare(start.enabled, false);
                verify(exportField.visible);
                verify(control("exportError").visible);
                verify(!control("exportError").text.includes("could not continue"), code);
            }
            choose(["a-001.zip", "a-002.zip"]);
            compare(control("exportParts").text, "a-001.zip\na-002.zip");
            compare(exportField.text, "2 parts selected");
            compare(start.enabled, true);
            compare(hint.visible, false);

            jobs.publish([jobs.row("other", "running", {phase: "checking"})]);
            tryCompare(hint, "visible", true);
            compare(start.enabled, true);
            const reimport = control("reimportRemovedPhotos");
            verify(reimport.checked);
            click(reimport);
            verify(!reimport.checked);
            // The draft survives a visit to another destination.
            shell.run("open_browse", null);
            shell.run("open_import", null);
            compare(control("importAccountField").text, "me@example.com");
            compare(control("reimportRemovedPhotos").checked, false);
            click(control("startImportButton"));
            compare(lastCall(), "start me@example.com 10000 false");

            jobs.history = JSON.stringify({rows: [jobs.row("new", "queued", {position: 1})], more: false});
            jobs.started("new");
            tryCompare(control("importAccount"), "text", "new@example.com");
            click(control("importPhotosView"));
            tryCompare(control("importAccountField"), "text", "");
            verify(control("reimportRemovedPhotos").checked);
        }

        function openRecent(name: string): var {
            click(control(name));
            const dialog = findChild(shell, name + "Dialog");
            verify(!!dialog, "Object exists");
            tryCompare(dialog, "opened", true);
            return dialog;
        }

        function test_recentDialogsSelectRemoveAndClearIndependently() {
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {
                names: ["Current export"], folder: true,
                accountHistory: ["owner@gmail.com", "other@example.invalid"],
                folderHistory: ["/first/Takeout", "/second/Takeout", "/third/Export"]
            }));
            shell.run("open_import", null);
            control("importAccountField").text = "owner";

            let dialog = openRecent("recentImportFolders");
            let rows = within(dialog.contentItem, "recentImportFoldersRows");
            tryVerify(() => rows.itemAtIndex(1) !== null);
            click(within(rows.itemAtIndex(1), "recentImportFoldersSelect:1"));
            compare(lastCall(), 'chooseExport ["/second/Takeout"]');
            tryCompare(dialog, "visible", false);
            tryCompare(control("recentImportFolders"), "activeFocus", true);

            for (const [name, remaining] of [["recentImportAccounts", 1], ["recentImportFolders", 2]]) {
                dialog = openRecent(name);
                rows = within(dialog.contentItem, name + "Rows");
                const close = within(dialog.contentItem, name + "Close");
                const clear = within(dialog.contentItem, name + "Clear");
                tryCompare(close, "activeFocus", true);
                tryVerify(() => rows.itemAtIndex(0) !== null);
                click(within(rows.itemAtIndex(0), name + "Remove:0"));
                tryCompare(rows, "count", remaining);
                verify(dialog.opened);
                tryCompare(close, "activeFocus", true);

                const confirmation = findChild(shell, name + "ClearDialog");
                click(clear);
                tryCompare(confirmation, "opened", true);
                keyClick(Qt.Key_Escape);
                tryCompare(confirmation, "visible", false);
                verify(dialog.opened, "Escape closes only the confirmation");
                compare(rows.count, remaining);
                click(clear);
                tryCompare(confirmation, "opened", true);
                click(within(confirmation.footer, name + "CancelClear"));
                tryCompare(confirmation, "visible", false);
                compare(rows.count, remaining);
                click(clear);
                tryCompare(confirmation, "opened", true);
                click(within(confirmation.footer, name + "ConfirmClear"));
                tryCompare(rows, "count", 0);
                tryCompare(clear, "enabled", false);
                verify(within(dialog.contentItem, name + "Empty").visible);
                verify(dialog.opened);
                keyClick(Qt.Key_Escape);
                tryCompare(dialog, "visible", false);
                tryCompare(control(name), "activeFocus", true);
            }
            compare(control("importAccountField").text, "owner");
            compare(control("exportSummary").text, "Current export");
        }

        function test_recentDialogWaitsForRemovalsAndShowsErrors() {
            const setup = extra => {
                jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), extra));
            };
            setup({folderHistory: ["/first/Takeout"], folderHistoryPending: true});
            shell.run("open_import", null);
            const dialog = openRecent("recentImportFolders");
            const part = name => within(dialog.contentItem, "recentImportFolders" + name);
            tryVerify(() => part("Rows").itemAtIndex(0) !== null);
            for (const name of ["Clear", "Select:0", "Remove:0"])
                compare(part(name).enabled, false);
            verify(part("Close").enabled);
            setup({folderHistoryPending: false, folderHistoryError: true});
            tryCompare(part("Error"), "visible", true);
            click(part("Refresh"));
            compare(lastCall(), "refreshRecentFolders");
            click(part("Close"));
            tryCompare(dialog, "visible", false);
        }

        function test_recentFoldersScrollWithinTheirDialog() {
            const folders = Array.from({length: 30}, (_, index) =>
                "/exports/" + "Long export folder name ".repeat(3) + index + "/Takeout");
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {folderHistory: folders}));
            shell.run("open_import", null);
            const dialog = openRecent("recentImportFolders");
            const rows = within(dialog.contentItem, "recentImportFoldersRows");
            tryVerify(() => rows.height > 0 && rows.contentHeight > rows.height);
            verify(dialog.y + dialog.height <= shell.height);
            rows.forceLayout();
            rows.positionViewAtIndex(folders.length - 1, ListView.End);
            tryVerify(() => rows.contentY > rows.originY && rows.itemAtIndex(folders.length - 1) !== null);
            click(within(rows.itemAtIndex(folders.length - 1), "recentImportFoldersSelect:29"));
            compare(lastCall(), "chooseExport " + JSON.stringify([folders[29]]));
        }

        function test_importAccountHistoryCompletesAndKeepsFullAddressesInternally() {
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {
                names: ["export"], accountHistory: ["Alice@gmail.com", "alicia@gmail.com", "owner@example.invalid"]
            }));
            shell.run("open_import", null);
            const field = control("importAccountField");
            const recent = control("recentImportAccounts");
            compare(recent.entries.map(entry => entry.label), ["Alice", "alicia", "owner@example.invalid"]);
            click(field);
            for (const key of "ali")
                keyClick(key);
            tryCompare(control("accountCompletion"), "text", "ce");
            keyClick(Qt.Key_Right);
            compare(field.text, "Alice");
            compare(field.completion, "");
            field.text = "ali";
            field.cursorPosition = 1;
            compare(field.completion, "");
            keyClick(Qt.Key_Right);
            compare(field.cursorPosition, 2);
            compare(field.text, "ali");
            field.selectAll();
            for (const key of "own")
                keyClick(key);
            tryCompare(field, "completion", "owner@example.invalid");
            keyClick(Qt.Key_Tab);
            compare(field.text, "owner@example.invalid");
            const rows = within(openRecent("recentImportAccounts").contentItem, "recentImportAccountsRows");
            tryVerify(() => rows.itemAtIndex(1) !== null);
            click(within(rows.itemAtIndex(1), "recentImportAccountsSelect:1"));
            tryCompare(field, "text", "alicia");
            tryCompare(field, "activeFocus", true);
            field.selectAll();
            for (const key of "Alice@GMAIL.COM")
                keyClick(key);
            click(control("startImportButton"));
            compare(lastCall(), "start Alice@gmail.com 10000 true");
            compare(field.text, "Alice");

            const saved = jobs.row("gmail", "done", {account: "Alice@gmail.com"});
            jobs.history = JSON.stringify({rows: [saved], more: false});
            jobs.publish([saved]);
            shell.runJob("view_progress", saved);
            compare(control("importAccount").text, "Alice");
            compare(control("history-gmail").text, "Alice");
        }

        function test_setupCallLimitWarnsAndUsesTheDefault() {
            shell.run("open_import", null);
            choose(["export"]);
            const field = control("importAccountField");
            field.text = "me@example.com";
            const start = control("startImportButton");
            const limit = control("callLimitField");
            const useDefault = control("useDefaultLimitButton");
            const error = control("callLimitError");
            compare(limit.text, "10000");
            compare(useDefault.visible, false);
            compare(control("callEstimate").text, "No metered AI calls are expected.");
            limit.text = "0";
            compare(start.enabled, false);
            verify(error.visible);
            limit.text = "25";
            compare(start.enabled, true);
            compare(error.visible, false);
            // A known estimate above the limit warns without blocking.
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {estimate: 120}));
            compare(control("callEstimate").text, "At least 120 calls");
            tryCompare(error, "visible", true);
            compare(start.enabled, true);
            click(start);
            compare(lastCall(), "start me@example.com 25 true");
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {estimate: null}));
            compare(control("callEstimate").text, "The calls needed can’t be estimated until the items are known.");
            click(useDefault);
            compare(limit.text, "10000");
            tryCompare(useDefault, "visible", false);
            // An unconfirmed start keeps its limit until it is confirmed.
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {
                pendingLimit: 25, pendingReimport: false
            }));
            tryCompare(limit, "text", "25");
            verify(limit.readOnly);
            verify(field.readOnly);
            verify(!control("reimportRemovedPhotos").enabled);
            verify(!control("reimportRemovedPhotos").checked);
            compare(control("chooseTakeoutExportButton").enabled, false);
            verify(control("callLimitLocked").visible);
            compare(useDefault.visible, false);
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {
                pendingLimit: null, pendingReimport: null
            }));
            tryCompare(limit, "readOnly", false);
            compare(field.readOnly, false);
            verify(control("reimportRemovedPhotos").enabled);
            verify(control("reimportRemovedPhotos").checked);
            compare(control("chooseTakeoutExportButton").enabled, true);
            compare(control("callLimitLocked").visible, false);

            // The saved default reaches a new setup. An earlier job displays
            // the limit it accepted before the preference changed.
            const saved = jobs.row("saved-limit", "stopped", {calls: {limit: 25, reserved: 0, used: 0}});
            jobs.publish([saved]);
            jobs.setup = JSON.stringify(Object.assign(JSON.parse(jobs.setup), {callLimit: 350}));
            tryCompare(limit, "text", "350");
            click(control("startImportButton"));
            compare(lastCall(), "start me@example.com 350 true");
            jobs.show(saved);
            shell.runJob("view_progress", saved);
            tryCompare(control("callLimitField"), "text", "25");
        }

        function test_blockedCapturePlacesOfferAnExplicitSkip() {
            const blocked = jobs.row("blocked", "stopped", {generation: 4, reason: "place_credits",
                actions: {resume: false, cancel: true}});
            jobs.publish([blocked]);
            jobs.show(blocked);
            shell.runJob("view_progress", blocked);
            const skip = control("continueWithoutCapturePlacesButton");
            const previous = lastCall();
            click(skip);
            const keepStopped = control("stopAndResumeLaterButton");
            tryCompare(keepStopped, "activeFocus", true);
            click(keepStopped);
            compare(lastCall(), previous);
            click(skip);
            const newer = Object.assign({}, blocked, {generation: 5});
            jobs.show(newer);
            tryCompare(keepStopped, "visible", false);
            compare(lastCall(), previous);
            jobs.show(blocked);
            click(skip);
            click(control("confirmContinueWithoutCapturePlaces"));
            compare(lastCall(), "continueWithoutCapturePlaces blocked 4");

            const readyToRetry = Object.assign({}, blocked, {actions: {resume: true, cancel: true}});
            jobs.show(readyToRetry);
            click(control("resumeButton"));
            compare(lastCall(), "resume blocked 4");
            jobs.show(jobs.row("blocked", "queued"));
            tryCompare(skip, "visible", false);
        }

        function test_aStoppedJobAtItsLimitTakesAHigherLimit() {
            const stopped = jobs.row("limited", "stopped", {kind: "import", reason: "call_limit",
                calls: {limit: 2, used: 2, reserved: 0, failed: 0, described: 1},
                actions: Object.assign({}, jobs.none, {cancel: true})});
            jobs.publish([stopped]);
            jobs.show(stopped);
            shell.runJob("view_progress", stopped);
            tryVerify(() => control("callUsage") !== null);
            compare(control("callUsage").text, "2 of 2 calls used");
            compare(control("descriptionsWritten").text, "1 description written");
            verify(control("importReason").text.includes("call limit"));
            compare(control("resumeButton").enabled, false);
            const limit = control("callLimitField");
            const save = control("saveLimitButton");
            compare(limit.text, "2");
            compare(save.enabled, false);
            limit.text = "1";
            compare(save.enabled, false);
            verify(control("callLimitError").text.includes("at least 2"));
            limit.text = "3";
            compare(save.enabled, true);
            click(save);
            compare(lastCall(), "setLimit limited 0 3");
        }

        function test_updateViewBarSwitchesSetupAndHistoryAndKeepsTheOpenImport() {
            const imported = jobs.row("import-one", "done");
            const updated = jobs.row("update-one", "stopped", {kind: "update", reason: "viewer_account"});
            jobs.publish([imported, updated]);
            jobs.updateHistory = JSON.stringify({rows: [updated], more: false});
            shell.runJob("view_progress", imported);
            shell.run("open_update_library", null);
            tryCompare(control("newUpdateView"), "checked", true);
            verify(control("updatePrerequisite").visible);
            compare(control("listPane").active, false);

            click(control("updateHistoryView"));
            tryCompare(control("updateHistoryView"), "checked", true);
            verify(control("updateHistoryEmpty").visible);
            click(control("history-update-one"));
            compare(lastCall(), "openUpdate update-one");
            tryVerify(() => shell.selectedJob?.id === "update-one");

            click(control("newUpdateView"));
            tryCompare(control("newUpdateView"), "checked", true);
            compare(shell.selectedJob, null);
            click(control("updateHistoryView"));
            tryVerify(() => shell.selectedJob?.id === "update-one");

            click(control("newUpdateView"));
            shell.runJob("view_progress", updated);
            tryCompare(control("updateHistoryView"), "checked", true);
            tryVerify(() => shell.selectedJob?.id === "update-one");

            click(control("newUpdateView"));
            jobs.startedUpdate(updated.id);
            tryCompare(control("updateHistoryView"), "checked", true);
            tryVerify(() => shell.selectedJob?.id === "update-one");
            compare(JSON.parse(jobs.opened).id, "import-one");
            shell.run("open_import", null);
            tryVerify(() => shell.selectedJob?.id === "import-one");
        }

        function test_controlsFollowTheAvailableActions_data() {
            const shown = (stop, resume, choose, cancel) => [stop, resume, choose, cancel];
            return [
                {tag: "queued", state: "queued", extra: {position: 2}, status: "Queued · 2nd", shown: shown(false, false, false, true), resume: false},
                {tag: "running", state: "running", extra: {phase: "importing", progress: {cursor: 1, total: 4, added: 1, reused: 0, skipped: 0, failed: 0}}, status: "Running · Importing · 25%", shown: shown(true, false, false, true), resume: false},
                {tag: "stopped", state: "stopped", extra: {reason: "owner"}, status: "Stopped", shown: shown(false, true, false, true), resume: true},
                {tag: "source", state: "stopped", extra: {reason: "source_changed", actions: {stop: false, resume: false, cancel: true, choose: true}}, status: "Stopped", shown: shown(false, true, true, true), resume: false},
                {tag: "place credits", state: "stopped", extra: {reason: "place_credits", actions: {stop: false, resume: false, cancel: true, choose: false}}, status: "Stopped", shown: shown(false, true, false, true), resume: false},
                {tag: "place retry", state: "stopped", extra: {reason: "place_limited", actions: {stop: false, resume: true, cancel: true, choose: false}}, status: "Stopped", shown: shown(false, true, false, true), resume: true},
                {tag: "done", state: "done", extra: {}, status: "Done", shown: shown(false, false, false, false), resume: false},
                {tag: "failed", state: "failed", extra: {reason: "source_damaged"}, status: "Failed", shown: shown(false, false, false, false), resume: false},
                {tag: "canceled", state: "canceled", extra: {}, status: "Canceled", shown: shown(false, false, false, false), resume: false}
            ];
        }

        function test_descriptionFailuresCountMediaItems() {
            const job = jobs.row("job", "done", {calls: {described: 2, failed: 1}});
            jobs.history = JSON.stringify({rows: [job], more: false});
            shell.runJob("view_progress", job);
            const failures = within(control("importProgress"), "descriptionFailures");
            verify(failures.visible);
            compare(failures.text, "1 item could not be described");
        }

        function test_controlsFollowTheAvailableActions(data) {
            const job = jobs.row("job", data.state, data.extra);
            jobs.history = JSON.stringify({rows: [job], more: false});
            shell.runJob("view_progress", job);
            const progress = control("importProgress");
            tryCompare(within(progress, "importStatus"), "text", data.status);
            const names = ["stopButton", "resumeButton", "replaceExportButton", "cancelJobButton"];
            names.forEach((name, index) => compare(within(progress, name).visible, data.shown[index], name));
            compare(within(progress, "resumeButton").enabled, data.resume);
            compare(within(progress, "importReason").visible, data.extra.reason !== undefined);
            compare(within(progress, "importProgressBar").visible, data.state === "running");
            verify(control("history-job").highlighted);
        }

        function test_jobControlsNameTheirAccount() {
            skip("Deferred to P1-M64");
            const job = jobs.row("job", "running", {phase: "importing"});
            jobs.history = JSON.stringify({rows: [job], more: false});
            shell.runJob("view_progress", job);
            verify(within(control("importProgress"), "cancelJobButton").Accessible.name.includes("job@example.com"));
        }

        function test_updateSessionsNeverResumeFromTheQueue() {
            jobs.publish([jobs.row("update", "stopped", {kind: "update", reason: "place_limited"})]);
            shell.run("show_jobs", null);
            const resume = within(control("job-update"), "resumeButton");
            tryVerify(() => resume.visible);
            compare(resume.enabled, false);
        }

        function test_focusStaysOnTheJobWhenControlsChange() {
            const running = jobs.row("job", "running", {phase: "importing"});
            jobs.publish([running, jobs.row("next", "queued", {position: 1})]);
            shell.run("show_jobs", null);
            const row = control("job-job");
            const stop = within(row, "stopButton");
            tryVerify(() => stop.visible && stop.width > 0);
            stop.forceActiveFocus();
            keyClick(Qt.Key_Space);
            compare(lastCall(), "stop job 0");

            const stopped = jobs.row("job", "stopped", {reason: "owner", generation: 1});
            jobs.publish([jobs.row("next", "running", {phase: "checking"}), stopped]);
            compare(control("job-job"), row);
            tryCompare(within(row, "resumeButton"), "activeFocus", true);
            keyClick(Qt.Key_Space);
            compare(lastCall(), "resume job 1");
            control("jobList").forceActiveFocus();
            control("jobList").currentIndex = 1;
            keyClick(Qt.Key_Return);
            compare(lastCall(), "open job");
            jobs.publish([]);
            compare(control("jobList").count, 0);
        }

        function test_cancelSheetKeepsItsJob() {
            const job = jobs.row("job", "running", {phase: "importing"});
            const other = jobs.row("other", "queued", {position: 1});
            jobs.publish([job, other]);
            const sheet = findChild(shell, "jobCancelSheet");
            verify(!!sheet, "Sheet exists");
            shell.runJob("cancel_job", job);
            tryCompare(sheet, "opened", true);
            compare(shell.mainCommandsAvailable, false);
            tryCompare(findChild(sheet.footer, "keepJobButton"), "activeFocus", true);
            keyClick(Qt.Key_Escape);
            tryCompare(sheet, "visible", false);
            compare(jobs.calls.length, 0);

            // The job stopped while the sheet was open, so use its new run.
            shell.runJob("cancel_job", job);
            tryCompare(sheet, "opened", true);
            jobs.publish([other, jobs.row("job", "stopped", {generation: 3})]);
            compare(sheet.visible, true);
            click(findChild(sheet.footer, "confirmCancelJob"));
            tryCompare(sheet, "visible", false);
            compare(jobs.calls, ["cancel job 3"]);

            shell.runJob("cancel_job", other);
            tryCompare(sheet, "opened", true);
            jobs.publish([]);
            tryCompare(sheet, "visible", false);
            compare(jobs.calls.length, 1);
        }

        function test_passiveUpdatesKeepTheOwnersPlace() {
            const browse = control("open_browse");
            mouseClick(browse);
            tryCompare(browse, "activeFocus", true);
            const activity = control("libraryActivity");
            const before = activity.count;
            for (const state of ["queued", "running", "done"]) {
                const job = jobs.row("job", state, state === "done"
                    ? {progress: {cursor: 3, total: 3, added: 1, reused: 0, skipped: 2, failed: 2}} : {});
                jobs.publish(state === "done" ? [] : [job],
                    state === "done" ? [{id: "job", kind: "entries", job: job}] : []);
                jobs.jobChanged(JSON.stringify(job));
            }
            compare(activity.count, before + 3);
            compare(activity.model.get(before).jobId, "job");
            compare(control("show_problems").text, "Problems (1)");
            compare(browse.activeFocus, true);
            compare(shell.selectedDestination, 1);
            compare(control("bottomPane").expanded, false);

            shell.libraryState = "unavailable";
            compare(control("show_problems").text, "Problems (2)");
            shell.libraryState = "ready";
            compare(control("show_problems").text, "Problems (1)");

            shell.run("show_problems", null);
            jobs.history = JSON.stringify({rows: [jobs.row("job", "done", {}), jobs.row("old", "done", {})], more: true});
            click(within(control("problem-job"), "viewProblemButton"));
            compare(lastCall(), "open job");
            tryCompare(control("importHistoryList"), "activeFocus", true);
            compare(control("importHistoryList").currentIndex, 0);
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Return);
            compare(lastCall(), "open old");
            click(control("moreHistoryButton"));
            compare(lastCall(), "moreHistory");

            jobs.publish([]);
            compare(control("show_problems").text, "Problems");
        }

        function test_historyUpdatesInPlace() {
            const rows = [];
            for (let index = 0; index < 40; ++index)
                rows.push(jobs.row("job" + index, "done", {}));
            jobs.history = JSON.stringify({rows: rows, more: false});
            shell.run("open_import", null);
            click(control("importHistoryView"));
            const list = control("importHistoryList");
            tryCompare(list, "count", 40);
            list.forceActiveFocus();
            list.currentIndex = 20;
            list.positionViewAtIndex(20, ListView.Beginning);
            list.forceLayout();
            const top = list.indexAt(1, list.contentY + 1);
            rows[3] = jobs.row("job3", "failed", {reason: "source_damaged"});
            jobs.history = JSON.stringify({rows: rows, more: false});
            compare(list.currentIndex, 20);
            compare(list.indexAt(1, list.contentY + 1), top);
            // A new job moves the current row with its job.
            jobs.history = JSON.stringify({rows: [jobs.row("new", "queued", {}), ...rows], more: false});
            compare(list.currentItem.rowId, "job20");
            compare(list.activeFocus, true);
        }

        function test_deleteImportHistoryRequiresConfirmation() {
            const done = jobs.row("finished", "done", {})
            const running = jobs.row("ongoing", "running", {})
            jobs.history = JSON.stringify({rows: [done, running], more: false})
            jobs.publish([running])
            shell.runJob("view_progress", done)
            compare(control("open_import").text, "Import")
            const list = control("importHistoryList")
            tryCompare(list, "count", 2)
            const trash = within(control("history-finished"), "deleteImportHistoryButton")
            const before = lastCall()

            click(trash)
            const sheet = findChild(shell, "deleteImportHistoryDialog")
            verify(!!sheet, "Object exists")
            tryCompare(sheet, "opened", true)
            const keep = within(sheet.footer, "keepImportHistoryEntry")
            click(keep)
            tryCompare(sheet, "visible", false)
            compare(lastCall(), before)
            compare(list.count, 2)

            click(trash)
            tryCompare(sheet, "opened", true)
            const confirm = within(sheet.footer, "confirmDeleteImportHistory")
            click(confirm)
            tryCompare(sheet, "visible", false)
            compare(lastCall(), "deleteImportHistory finished")

            jobs.history = JSON.stringify({rows: [running], more: false})
            jobs.open("")
            jobs.importHistoryDeleted(done.id)
            tryCompare(list, "count", 1)
            compare(shell.importJobId, "")
            verify(control("importHistoryEmpty").visible)
            tryVerify(() => list.itemAtIndex(0)?.rowId === running.id)
        }

        function test_importViewsKeepTheDraftAndSelectedJob() {
            const saved = jobs.row("saved", "stopped")
            jobs.history = JSON.stringify({rows: [saved], more: false})
            jobs.publish([saved])
            shell.run("open_import", null)
            compare(control("open_graph").text, "Traverse")
            compare(control("open_update_library").text, "Update")
            compare(control("importPhotosView").checked, true)
            compare(control("listPane").active, false)
            control("importAccountField").text = "draft@example.com"
            const limit = control("callLimitField")
            limit.text = "245"
            limit.textEdited()
            choose(["draft.zip"])

            click(control("importHistoryView"))
            tryCompare(control("importHistoryView"), "checked", true)
            tryCompare(control("importHistoryEmpty"), "visible", true)
            shell.run("open_search", null)
            click(control("show_jobs"))
            click(within(control("job-saved"), "viewProgressButton"))
            tryCompare(shell, "importJobId", saved.id)
            verify(control("importProgress").visible)
            click(control("importPhotosView"))
            tryCompare(control("importAccountField"), "text", "draft@example.com")
            compare(control("callLimitField").text, "245")
            compare(control("exportSummary").text, "draft.zip")
            compare(shell.selectedJob, null)
            click(control("importHistoryView"))
            tryCompare(shell, "importJobId", saved.id)
            tryCompare(control("history-saved"), "highlighted", true)

            jobs.analysisSetup = JSON.stringify({account: "", estimate: {all: 0, waiting: 0}})
            shell.run("open_analyze", null)
            click(control("goToImportButton"))
            tryCompare(control("importPhotosView"), "checked", true)
            compare(control("importAccountField").text, "draft@example.com")
            click(control("importHistoryView"))
            tryCompare(control("history-saved"), "highlighted", true)
        }

        function test_runningImportKeepsEntryProgressAndRefreshesSavedText() {
            const job = jobs.row("live", "running", {
                phase: "importing", progress: {cursor: 1, total: 4, added: 1, reused: 0, skipped: 0, failed: 0}
            });
            jobs.publish([job]);
            shell.runJob("view_progress", job);
            const pane = control("importProgress");
            const bar = within(pane, "importProgressBar");
            const status = within(pane, "importStatus");
            tryCompare(bar, "value", 0.25);
            const update = (photo, result, described) => {
                const row = Object.assign({}, job, {
                    phase: "describing",
                    progress: Object.assign({}, job.progress, {cursor: 4, added: 4}),
                    calls: {described: described}
                });
                jobs.opened = JSON.stringify({id: job.id, job: row, recent: {
                    photo: {id: photo, kind: photo, image: "", localTime: "2026-01-01"},
                    text: result
                }});
            };
            update("photo", null, 0);
            tryCompare(status, "text", "Running · Writing titles and descriptions · 100%");
            compare(bar.indeterminate, false);
            const title = within(pane, "importRecentTitle");
            tryCompare(title, "text", "No title or description yet");

            const video = {id: "first", title: "Opening frames",
                description: "A long description of the opening frames. ".repeat(90)};
            update("video", video, 1);
            tryCompare(title, "text", video.title);
            const activity = within(pane, "importRecentPhoto");
            compare(activity.Accessible.name, "Video poster image");
            const description = within(pane, "importRecentDescription");
            compare(description.text, video.description);

            description.forceActiveFocus();
            const holds = jobs.activityHolds;
            update("photo", {id: "second", title: "Photo title",
                description: "The saved photo description."}, 2);
            tryCompare(within(pane, "descriptionsWritten"), "text", "2 descriptions written");
            compare(title.text, video.title);
            compare(activity.Accessible.name, "Video poster image");
            compare(jobs.activityHolds, holds);
            const showLatest = within(pane, "importShowLatest");
            verify(showLatest.visible);
            showLatest.clicked();
            tryCompare(title, "text", "Photo title");
            compare(description.text, "The saved photo description.");
            compare(activity.Accessible.name, "Photo");
            compare(jobs.activityHolds, holds + 1);

            // A removal clears the pair even while the owner is reading it.
            description.forceActiveFocus();
            jobs.opened = JSON.stringify({id: job.id, job: job, recent: {photo: null, text: null}});
            tryCompare(title, "text", "No title or description yet");
        }

        function test_importProgressInfoOverlaysAreExclusive() {
            const job = jobs.row("live", "running");
            jobs.publish([job]);
            shell.runJob("view_progress", job);
            const progress = control("importProgressHelp");
            const recent = control("importRecentHelp");
            progress.clicked();
            tryCompare(progress.popup, "visible", true);
            recent.clicked();
            tryCompare(recent.popup, "visible", true);
            tryCompare(progress.popup, "visible", false);
            recent.clicked();
            tryCompare(recent.popup, "visible", false);
        }

        function test_reportCardsScrollIndependentlyDuringPaging() {
            const job = jobs.row("reports", "done");
            const issue = id => ({id, code: "damaged_entry", path: "Folder/Long item " + id});
            const duplicate = id => ({id, kind: "photo", instant: null, image: "", accounts: ["a@example.com"]});
            jobs.history = JSON.stringify({rows: [job], more: false});
            const problems = Array.from({length: 28}, (_, index) => issue("issue-" + index));
            const duplicates = Array.from({length: 24}, (_, index) => duplicate("copy-" + index));
            const showProblems = rows => {
                jobs.issues = JSON.stringify({failed: {rows, more: true}, notices: {rows: [], more: false}});
            };
            showProblems(problems);
            showDuplicates({total: 40, more: true, rows: duplicates});
            shell.runJob("view_progress", job);
            const problemScroll = control("importProblemsCardScroll").contentItem;
            const duplicateScroll = control("importDuplicatesCardScroll").contentItem;
            tryVerify(() => problemScroll.contentHeight > problemScroll.height);
            tryVerify(() => duplicateScroll.contentHeight > duplicateScroll.height);
            problemScroll.contentY = 110;
            duplicateScroll.contentY = 65;
            showProblems([...problems, issue("next")]);
            showDuplicates({total: 40, more: true, rows: [...duplicates, duplicate("next")]});
            tryCompare(problemScroll, "contentY", 110);
            tryCompare(duplicateScroll, "contentY", 65);
        }

        function test_issuesSeparateFailuresFromNotices() {
            const job = jobs.row("job", "done", {progress: {cursor: 3, total: 3, added: 1, reused: 0, skipped: 2, failed: 120}});
            jobs.history = JSON.stringify({rows: [job], more: false});
            jobs.issues = JSON.stringify({
                failed: {rows: [{id: "1", code: "damaged_entry", path: "<b>a.jpg</b>"}], more: true},
                notices: {rows: [], more: false}
            });
            shell.runJob("view_progress", job);
            const failed = control("failedEntries");
            tryCompare(failed, "visible", true);
            compare(failed.title, "Could not be imported (120)");
            compare(control("importNotices").visible, false);
            failed.moreRequested();
            compare(lastCall(), "moreIssues true");
            jobs.opened = JSON.stringify({id: "job", job: job, chooseError: "missing_part"});
            compare(control("importChooseError").visible, true);
        }

        function showDuplicates(page) {
            jobs.duplicates = JSON.stringify(Object.assign({ready: true, total: 0, otherAccounts: 1, more: false, rows: []}, page));
        }

        function test_duplicatesListEveryAccount() {
            const job = jobs.row("job", "done", {calls: {described: 3, waitingAnalysis: 2}});
            jobs.history = JSON.stringify({rows: [job], more: false});
            const dated = {id: "dated", kind: "photo", instant: 0, localTime: null, image: "", filename: "secret.jpg",
                accounts: ["a@example.com", "<b>b@example.com</b>"], differs: true};
            const undated = {id: "undated", kind: "video", instant: null, localTime: null, image: "", filename: "secret.mp4",
                accounts: ["a@example.com", "c@example.com"], differs: false};
            showDuplicates({total: 2, more: true, rows: [dated, undated]});
            shell.runJob("view_progress", job);
            const section = control("importDuplicates");
            tryCompare(section, "visible", true);
            compare(control("descriptionsWritten").text, "3 descriptions written");
            compare(control("waitingForAnalysis").text, "2 waiting for analysis");
            compare(within(section, "duplicatesSummary").text, "2 items in this export are also in another account.");

            const first = control("duplicate-dated");
            compare(within(first, "duplicateTitle").text, "1970-01-01 00:00:00 UTC");
            const accounts = within(first, "duplicateAccounts");
            compare(accounts.text, "a@example.com, <b>b@example.com</b>");
            compare(accounts.textFormat, Text.PlainText);
            compare(within(first, "duplicateDiffers").visible, true);
            compare(within(first, "duplicateDiffers").text, "The accounts recorded different dates or captions.");
            const second = control("duplicate-undated");
            compare(within(second, "duplicateTitle").text, "Video");
            compare(within(second, "duplicateDiffers").visible, false);
            compare(second.Accessible.name, "Video, a@example.com, c@example.com");
            const shown = item => [item.text ?? "", ...Array.from(item.children).map(shown)].join(" ");
            verify(shown(section).includes("a@example.com"));
            compare(shown(section).includes("secret"), false);

            within(section, "moreDuplicatesButton").clicked();
            compare(lastCall(), "moreDuplicates");
            showDuplicates({total: 1, rows: [Object.assign({}, dated,
                {title: "<b>Tea Shop</b>", sourcePath: "/secret/export/secret.jpg"})]});
            compare(within(section, "duplicatesSummary").text, "1 item in this export is also in another account.");
            compare(within(section, "moreDuplicatesButton").visible, false);
            const title = within(control("duplicate-dated"), "duplicateTitle");
            compare(title.text, "<b>Tea Shop</b>");
            compare(title.textFormat, Text.PlainText);
            compare(shown(section).includes("secret"), false);
        }

        function test_finishedJobsOpenTheMovesAndCopiesReview_data() {
            return [{tag: "import"}, {tag: "update"}];
        }

        function test_finishedJobsOpenTheMovesAndCopiesReview(data) {
            const browse = createTemporaryObject(browseStub, host);
            shell.browseController = browse;
            const stopped = jobs.row("job", "stopped", {kind: data.tag});
            const done = jobs.row("job", "done", {kind: data.tag});
            const show = job => {
                if (data.tag === "update")
                    jobs.openedUpdate = JSON.stringify({id: "job", job: job});
                else
                    jobs.show(job);
            };
            jobs.publish([stopped]);
            shell.runJob("view_progress", stopped);
            compare(control("confirmMovesAndCopiesButton").visible, false);
            show(done);
            tryCompare(control("confirmMovesAndCopiesButton"), "visible", true);
            click(control("confirmMovesAndCopiesButton"));
            const review = control("transferConfirmation");
            tryCompare(browse, "openedTransfers", "job");
            tryCompare(control("transferBack"), "activeFocus", true);
            compare(control("transferEmpty").text, "No possible moves or copies found.");

            // Other destinations keep the review open.
            shell.run("open_browse", null);
            shell.run(data.tag === "update" ? "open_update_library" : "open_import", null);
            show(done);
            tryCompare(control("transferBack"), "visible", true);
            const reports = jobs.calls.length;
            browse.transfersCommitted();
            compare(jobs.calls.slice(reports), ["refreshReports"]);
            click(control("transferBack"));
            tryCompare(shell, "transferJob", "");
            tryCompare(control("confirmMovesAndCopiesButton"), "visible", true);
        }

        function test_historicalRecordsApplyToEveryView() {
            const views = ["browseController", "searchController", "similarityController", "graphController", "askController"];
            const browse = createTemporaryObject(browseStub, host);
            shell.browseController = browse;
            const others = views.slice(1).map(name => {
                const view = createTemporaryObject(historicalStub, host);
                shell[name] = view;
                return view;
            });
            shell.run("open_browse", null);
            const notice = findChild(shell.contentItem, "historicalRecordsNotice");
            compare(notice.visible, false);
            shell.run("show_historical_records", null);
            tryCompare(notice, "visible", true);
            verify([browse, ...others].every(view => view.historical));
            shell.run("open_import", null);
            tryCompare(notice, "visible", false);
            shell.run("open_browse", null);
            click(control("hideHistoricalRecords"));
            tryCompare(notice, "visible", false);
            verify([browse, ...others].every(view => !view.historical));
        }

        function test_duplicatesExplainAnEmptyReport() {
            const job = jobs.row("job", "done", {});
            jobs.history = JSON.stringify({rows: [job], more: false});
            shell.runJob("view_progress", job);
            const section = control("importDuplicates");
            compare(section.visible, false);
            showDuplicates({});
            tryCompare(section, "visible", true);
            compare(within(section, "duplicatesSummary").text, "No copies found in other accounts.");
            showDuplicates({otherAccounts: 0});
            compare(within(section, "duplicatesSummary").text, "There is no other imported account to compare.");
            jobs.show(jobs.row("job", "running", {}));
            tryCompare(section, "visible", false);
        }

        function test_upgradeNeedsAConfirmedBackup() {
            jobs.queue = JSON.stringify({state: "upgrade_required", upgradeError: ""});
            shell.run("open_import", null);
            const upgrade = control("upgradeLibraryButton");
            const confirm = control("confirmBackup");
            compare(upgrade.enabled, false);
            compare(confirm.enabled, false);
            compare(control("listPane").active, false);
            verify(control("backupCommands").text.includes("dump photos "));
            jobs.panel.answer = JSON.stringify(["/backup/photos.dump"]);
            click(control("chooseBackupButton"));
            tryCompare(shell, "upgradeBackup", jobs.panel.answer);
            compare(upgrade.enabled, false);
            click(confirm);
            click(upgrade);
            compare(lastCall(), "upgrade " + jobs.panel.answer);
            jobs.queue = JSON.stringify({state: "upgrading", upgradeError: ""});
            compare(upgrade.enabled, false);
            jobs.queue = JSON.stringify({state: "upgrade_required", upgradeError: "backup_required"});
            compare(control("upgradeProblem").visible, true);
            jobs.queue = JSON.stringify({state: "ready", upgradeError: ""});
            tryVerify(() => findChild(shell.contentItem, "importSetup") !== null);
            // Other destinations stay open whatever the queue does.
            jobs.queue = JSON.stringify({state: "in_use", upgradeError: ""});
            compare(findChild(shell.contentItem, "importSetup"), null);
            shell.run("open_browse", null);
            compare(control("workspace").visible, true);
        }
    }
}
