import QtCore
import QtQuick
import QtTest
import "../qml"

Item {
    id: host

    width: 700
    height: 450

    Component {
        id: fixtureList
        Item {}
    }

    Component {
        id: fixtureBar
        Item { implicitWidth: 44 }
    }

    StubJobs { id: jobs }
    StubViewer { id: viewer }
    StubSettings { id: settingsStub }

    Component {
        id: actionButtons
        Row {
            property int first: 0
            property int second: 0
            property int lone: 0
            Row {
                id: rowOne
                objectName: "rowOne"
                activeFocusOnTab: true
                ActionTarget { actionId: "undo_transfer"; actionRow: rowOne; onClicked: ++parent.parent.first }
            }
            Row {
                id: rowTwo
                objectName: "rowTwo"
                activeFocusOnTab: true
                ActionTarget { actionId: "undo_transfer"; actionRow: rowTwo; onClicked: ++parent.parent.second }
            }
            ActionTarget { objectName: "lone"; actionId: "review_items"; onClicked: ++parent.lone }
        }
    }

    // Each list has two rows with the same action, and records the row that ran.
    Component {
        id: removedRows
        RemovedItems {
            property string ran: ""
            removal: ({rows: ["one", "two"].map(id => ({id, time: 0, accounts: []}))})
            onAllowRequested: id => ran += id
        }
    }

    Component {
        id: problemRows
        Item {
            property string ran: ""
            ProblemList {
                width: parent.width
                problems: ["one", "two"].map(id => ({id, code: "failed", job: {id, kind: "import", state: "stopped", account: "a@example.invalid"}}))
                onCommandRequested: (command, job) => parent.ran += job.id
            }
        }
    }

    Component {
        id: reviewRows
        ReviewChanges {
            property string ran: ""
            job: ({id: "job", state: "done", kind: "review"})
            available: true
            canUndoAll: false
            showUndoAll: false
            changes: ({job: "job", kind: "", failed: false, rows: ["one", "two"].map(id => ({id, kind: "corrected", current: 1, title: id}))})
            onUndoRequested: change => ran += change
        }
    }

    Component {
        id: activityRows
        LibraryActivity {
            property string ran: ""
            onProgressRequested: id => ran += id
            Component.onCompleted: {
                record("Info", "First", "one")
                record("Info", "Second", "two")
            }
        }
    }

    Component {
        id: detailRows
        BrowseDetails {
            id: details
            property string ran: ""
            reviewAvailable: true
            correctionsAvailable: true
            upgradeRequired: false
            controller: QtObject {
                readonly property string view: JSON.stringify({status: "ready", count: 1, current: "a",
                    details: {row: {id: "a", kind: "photo", instant: null},
                        findings: ["one", "two"].map(id => ({predicate: "depicts", value: id, timestamps: [], change: id})),
                        transfers: ["one", "two"].map(id => ({key: id, link: null, decision: "copy", time: 0, ended: null, seenAgain: false,
                            source: "a@example.invalid", destination: "b@example.invalid"}))}})
                readonly property string transfers: "{}"
                function undoTransfer(key: string): void { details.ran += key }
            }
            onChangeRequested: change => ran += change
        }
    }

    Component {
        id: decisionRows
        GraphInspector {
            property string ran: ""
            reviewAvailable: true
            controller: QtObject {}
            view: ({nodes: [], groups: [], states: {}, selected: "", decisions: ["one", "two"].map(id =>
                ({origin: "review", kind: "depicts", value: id, change: id}))})
            onChangeRequested: change => ran += change
        }
    }

    Component {
        id: evidence
        GraphInspector {
            property string ran: ""
            tab: 1
            reviewAvailable: true
            correctionsAvailable: true
            controller: QtObject {}
            view: ({nodes: [{key: "a", kind: "photo", media: "a", title: "A"}], groups: [], states: {}, selected: "a", selectedEdge: "e",
                evidence: {citations: {rows: [], header: {relation: {kind: "depicts", owner: "a"}, from: {title: "A"}, to: {title: "B"},
                    claim: {id: "claim", origin: "ai", provisional: true, change: "change"}, media: []}}}})
            onChangeRequested: change => ran += change
            onCorrectRequested: (media, claim, source) => ran += media + claim
        }
    }

    Component {
        id: dateTree
        CaptureDateTree {
            id: tree
            property int removals: 0
            width: 260
            height: 300
            view: ({status: "ready", dateNodes: [], bulk: {resolving: false},
                dateTree: [{key: "////", depth: 0, count: 6, leaf: false, account: null, address: null}]})
            controller: QtObject {
                function prepareRemoval(fromTree: bool, summary: string): void { ++tree.removals }
            }
        }
    }

    QtObject {
        id: graphController
        property string view: "{}"
        function enter(revision: string): void {}
        function savePresentation(snapshot: string): void {}
    }

    TestCase {
        id: test
        name: "MainWindow"
        when: windowShown
        property var shell: null
        property var component: null

        function init() {
            component = Qt.createComponent(Qt.resolvedUrl("../qml/MainWindow.qml"));
            verify(component.status === Component.Ready, component.errorString());
            shell = component.createObject(null, {libraryState: "ready", libraryTarget: "", jobController: jobs, openPanel: jobs.panel, viewerController: viewer, graphController: graphController, settingsController: settingsStub});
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

        function control(name) {
            const child = findChild(shell.contentItem, name);
            verify(!!child, "Object exists");
            return child;
        }

        function dragDivider(divider, dx, dy) {
            tryVerify(() => divider.width > 0 && divider.height > 0);
            const item = shell.contentItem;
            const start = divider.mapToItem(item, divider.width / 2, divider.height / 2);
            mousePress(item, start.x, start.y);
            mouseMove(item, start.x + dx, start.y + dy);
            mouseRelease(item, start.x + dx, start.y + dy);
        }

        function test_graphWebsiteDialogBlocksShortcuts() {
            settingsStub.reset();
            settingsStub.setShortcuts("open_browse", '["Ctrl+B"]');
            const photo = {key: "media:harbor", kind: "photo", media: "harbor", account: "a", title: "Harbor", x: 0, y: 0};
            const place = {key: "entity:place", kind: "place", title: "Quayside", x: 185, y: 0};
            const edge = {key: "claim:place", kind: "located_in", from: photo.key, to: place.key};
            const source = {service: "wikipedia", title: "Quayside", address: "https://en.wikipedia.org/wiki/Quayside",
                quote: "The Quayside is in Newcastle", excerpt: "The Quayside is in Newcastle, England.", date: 0, note: false};
            graphController.view = JSON.stringify({root: photo.key, nodes: [photo, place], edges: [edge], selected: photo.key,
                groups: [{key: "outgoing", rows: [edge], more: false}], selectedEdge: edge.key, states: {}, presentationEpoch: 1,
                relationshipNodes: {"media:harbor": photo, "entity:place": place},
                evidence: {citations: {rows: [], web: [source], header: {relation: edge, from: photo, to: place,
                    claim: {id: "place", origin: "ai", provisional: true}, media: []}}}});
            shell.run("open_graph", null);
            const workspace = control("workspace");
            tryCompare(workspace, "destination", "open_graph");
            mouseClick(control("graphEvidenceTab"));
            const evidence = control("graphEvidence");
            tryCompare(evidence, "visible", true);
            findChild(evidence, "webSourceLink").click();
            const dialog = findChild(evidence, "openWebsiteConfirmation");
            verify(!!dialog, "Object exists");
            tryCompare(dialog, "opened", true);

            verify(!shell.handleKey("Ctrl+B", true, false), "The dialog blocks actions");
            compare(workspace.destination, "open_graph");
            compare(shell.settingsAvailable, false);

            findChild(dialog.footer, "cancelOpenWebsite").click();
            tryCompare(shell, "consentOpen", false);
            verify(shell.handleKey("Ctrl+B", true, false));
            tryCompare(workspace, "destination", "open_browse");
            graphController.view = "{}";
            settingsStub.reset();
        }

        function test_shortcutsRunTheirAction() {
            settingsStub.reset();
            const workspace = control("workspace");
            compare(shell.menuShortcut("find_photos"), "Ctrl+F");
            compare(shell.menuShortcut("open_browse"), "");
            verify(!shell.handleKey("Ctrl+B", false, false), "An unbound key passes through");

            settingsStub.setShortcuts("open_browse", '["Ctrl+B", "F5"]');
            compare(shell.menuShortcut("open_browse"), "Ctrl+B");
            verify(shell.handleKey("Ctrl+B", false, false));
            verify(workspace.destination !== "open_browse", "An offer runs nothing");
            verify(shell.handleKey("Ctrl+B", true, false));
            tryCompare(workspace, "destination", "open_browse");
            verify(!shell.handleKey("Ctrl+F", true, false), "This window has no search controller");
            settingsStub.setShortcuts("open_search", '["Ctrl+S"]');
            verify(shell.handleKey("Ctrl+S", true, false));
            tryCompare(workspace, "destination", "open_search");
            verify(shell.handleKey("F5", true, true), "A held key is kept from the view");
            compare(workspace.destination, "open_search");
            verify(shell.handleKey("F5", true, false));
            tryCompare(workspace, "destination", "open_browse");

            settingsStub.setShortcuts("open_search", "[]");
            verify(!shell.handleKey("Ctrl+S", true, false));
            compare(shell.menuShortcut("open_search"), "");
            shell.pickerOpen = true;
            verify(!shell.handleKey("F5", true, false), "A sheet blocks actions");
            shell.pickerOpen = false;
            settingsStub.reset();
        }

        function test_shortcutsClickTheButtonOfTheFocusedRow() {
            const buttons = actionButtons.createObject(shell.contentItem);
            shell.runAction("review_items");
            compare(buttons.lone, 1);
            findChild(buttons, "lone").enabled = false;
            verify(!shell.actionAvailable("review_items"));

            shell.runAction("undo_transfer");
            compare(buttons.first + buttons.second, 0);
            findChild(buttons, "rowTwo").forceActiveFocus();
            shell.runAction("undo_transfer");
            compare(buttons.first, 0);
            compare(buttons.second, 1);
            buttons.destroy();
        }

        function show(fixture) {
            const item = fixture.createObject(shell.contentItem, {width: 600, height: 600, z: 10});
            verify(!!item, "Component exists");
            verify(waitForPolish(shell));
            return item;
        }

        function test_rowShortcutsUseTheCurrentRow_data() {
            return [
                {tag: "removed items", fixture: removedRows, list: "removedItemsList", action: "allow_reimport"},
                {tag: "problems", fixture: problemRows, list: "problemList", action: "view_progress"},
                {tag: "review changes", fixture: reviewRows, list: "reviewChangesList", action: "undo_review_change"},
                {tag: "activity", fixture: activityRows, list: "", action: "view_progress"},
                {tag: "findings", fixture: detailRows, list: "browseVisualFindings", action: "view_review_change"},
                {tag: "transfers", fixture: detailRows, list: "browseTransfers", action: "undo_transfer"},
                {tag: "decisions", fixture: decisionRows, list: "graphDecisionList", action: "view_review_change", open: "graphDecisions"}
            ];
        }

        function test_rowShortcutsUseTheCurrentRow(data) {
            const item = show(data.fixture);
            if (data.open)
                findChild(item, data.open).click();
            const list = data.list ? findChild(item, data.list) : item;
            verify(!!list, "Object exists");
            tryVerify(() => list.itemAtIndex(1)?.width > 0);
            verify(waitForPolish(shell));
            compare(list.activeFocusOnTab, true);
            // Bring the second row on screen, as Item details scrolls.
            list.currentIndex = 1;
            list.forceActiveFocus();
            list.currentIndex = 0;
            control("open_browse").forceActiveFocus();
            verify(!shell.actionAvailable(data.action), "No row is current");

            mouseClick(list.itemAtIndex(1), 6, 6);
            compare(list.itemAtIndex(1).background.border.width, 2);
            shell.runAction(data.action);
            compare(item.ran, "two");
            keyClick(Qt.Key_Up);
            compare(list.itemAtIndex(1).background.border.width < 2, true);
            shell.runAction(data.action);
            compare(item.ran, "twoone");
            item.destroy();
        }

        function test_currentRowScrollsItsPage() {
            const item = show(detailRows);
            item.height = 160;
            verify(waitForPolish(shell));
            const page = findChild(item, "browseDetailsScroll").contentItem;
            const list = findChild(item, "browseVisualFindings");
            compare(page.contentY, 0);
            list.forceActiveFocus();
            keyClick(Qt.Key_Down);
            const row = list.itemAtIndex(1);
            const y = row.mapToItem(page, 0, 0).y;
            verify(y >= 0 && y + row.height <= page.height, "The current row is in view");
            item.destroy();
        }

        function test_evidenceShortcutsUseTheSelectedRelationship() {
            const item = show(evidence);
            control("open_browse").forceActiveFocus();
            shell.runAction("view_review_change");
            compare(item.ran, "change");
            shell.runAction("correct_details");
            compare(item.ran, "changeaclaim");
            item.tab = 0;
            shell.runAction("correct_details");
            compare(item.ran, "changeaclaima");
            item.destroy();
        }

        function test_dateGroupRemovalNeedsFocusInTheTree() {
            const tree = dateTree.createObject(shell.contentItem);
            verify(tree.canRemove, "All accounts is selected by default");
            control("open_browse").forceActiveFocus();
            shell.runAction("remove_selected_from_library");
            compare(tree.removals, 0);
            findChild(tree, "captureDateTree").forceActiveFocus();
            shell.runAction("remove_selected_from_library");
            compare(tree.removals, 1);
            tree.destroy();
        }

        function test_newImportLeavesItsKeyToTheBrowser() {
            shell.runAction("open_import");
            verify(shell.actionAvailable("new_import"));
            shell.runAction("open_google_photos");
            verify(shell.browserOpen);
            verify(!shell.actionAvailable("new_import"));
            shell.runAction("close_google_photos");
            verify(shell.actionAvailable("new_import"));
        }

        function test_destinationAndListWidthRestore() {
            const sidebar = control("open_browse");
            const workspace = control("workspace");
            const divider = control("listDivider");
            const bottom = control("bottomPane");
            compare(divider.visible, false);
            tryCompare(bottom, "width", shell.width);
            shell.destinationList = fixtureList;
            tryCompare(divider, "visible", true);
            compare(bottom.width, shell.width);
            const initial = workspace.listWidth;
            divider.forceActiveFocus();
            keyClick(Qt.Key_Right);
            tryCompare(workspace, "listWidth", initial + 24);
            dragDivider(divider, 60, 0);
            tryCompare(workspace, "listWidth", initial + 84);

            mouseClick(sidebar);
            tryCompare(workspace, "destination", "open_browse");
            compare(workspace.listWidth, initial);
            shell.run("open_search", null);
            compare(workspace.listWidth, initial + 84);

            shell.width = 1750;
            tryCompare(shell, "width", 1750);
            tryVerify(() => workspace.listMaximum > 800);
            divider.forceActiveFocus();
            for (let index = 0; index < 35; ++index)
                keyClick(Qt.Key_Right);
            tryCompare(workspace, "listWidth", workspace.listMaximum);
            const desired = workspace.listWidth;
            shell.width = 1500;
            tryVerify(() => workspace.listMaximum < desired);
            compare(workspace.listWidth, workspace.listMaximum);
            shell.width = 1750;
            tryCompare(workspace, "listWidth", desired);
        }

        function test_sidePanesKeepTheContentPaneUsable() {
            compare(control("navigationSidebar").width, 112);
            const workspace = control("workspace");
            shell.width = 1500;
            tryCompare(shell, "width", 1500);
            for (const name of [...shell.destinations.map(entry => entry.id), "settingsButton"]) {
                const button = control(name);
                tryVerify(() => button.contentItem.width >= button.contentItem.implicitWidth);
            }
            shell.destinationList = fixtureList;
            workspace.sideBar = fixtureBar;
            workspace.sidePanel = fixtureList;
            const side = control("sideDivider");
            tryCompare(side, "visible", true);
            compare(workspace.sideBarWidth, 44);
            tryCompare(workspace, "sideWidth", 200);
            const content = control("contentPane");
            tryVerify(() => content.width >= 520);
            side.forceActiveFocus();
            for (let index = 0; index < 8; ++index)
                keyClick(Qt.Key_Right);
            tryCompare(workspace, "sideWidth", 320);
            compare(JSON.parse(workspace.widths)[workspace.destination + ".side"], 320);
            const list = control("listDivider");
            list.forceActiveFocus();
            for (let index = 0; index < 40; ++index)
                keyClick(Qt.Key_Right);
            tryCompare(workspace, "listWidth", workspace.listMaximum);
            tryVerify(() => content.width >= 519);
            verify(workspace.sideWidth >= workspace.sideMinimum);
        }

        function test_navigationCollapsesAndExpands() {
            const pane = control("navigationSidebar");
            const toggle = control("toggleNavigationSidebar");
            compare(pane.width, 112);
            mouseClick(toggle);
            tryCompare(shell, "navigationCollapsed", true);
            tryCompare(pane, "width", 52);
            mouseClick(control("open_browse"));
            tryCompare(shell, "browseActive", true);
            verify(control("settingsButton").visible);
            mouseClick(toggle);
            tryCompare(pane, "width", 112);
            compare(shell.browseActive, true);
            compare(shell.navigationCollapsed, false);
        }

        function test_browserCoversTheWorkspaceAndRestoresFocus() {
            const workspace = control("workspace");
            const open = control("openGooglePhotosButton");
            shell.destinationList = fixtureList;
            tryVerify(() => workspace.listItem !== null);
            const list = workspace.listItem;
            const divider = control("listDivider");
            divider.forceActiveFocus();
            mouseClick(open);
            tryCompare(shell, "browserOpen", true);
            const browser = control("googlePhotosBrowser");
            compare(workspace.enabled, false);
            compare(workspace.listItem, list);
            compare(open.enabled, false);
            compare(browser.width, workspace.width);
            compare(browser.height, workspace.height);
            const close = control("closeGooglePhotosButton");
            tryCompare(close, "activeFocus", true);
            keyClick(Qt.Key_Space);
            tryCompare(shell, "browserOpen", false);
            compare(workspace.enabled, true);
            compare(workspace.listItem, list);
            tryCompare(divider, "activeFocus", true);
            shell.run("open_google_photos", null);
            compare(control("googlePhotosBrowser"), browser);
        }

        function test_onlyOwnerNavigationClosesTheBrowser() {
            const job = jobs.row("one", "running", {});
            jobs.publish([job]);
            shell.run("open_import", null);
            for (const leave of [() => shell.run("open_import", null), () => shell.run("open_graph", null),
                    () => shell.runJob("view_progress", job), () => shell.runJob("new_import", null),
                    () => shell.libraryState = "unavailable"]) {
                shell.run("open_google_photos", null);
                compare(shell.browserOpen, true);
                compare(control("closeGooglePhotosButton").activeFocus, true);
                leave();
                compare(shell.browserOpen, false);
                compare(control("closeGooglePhotosButton").activeFocus, false);
                tryVerify(() => shell.activeFocusItem !== shell.contentItem);
            }
            compare(shell.openBrowserAvailable, false);
            shell.libraryState = "ready";
            jobs.open("");
            shell.run("open_google_photos", null);
            const close = control("closeGooglePhotosButton");
            tryCompare(close, "activeFocus", true);
            jobs.started("one");
            compare(shell.openedImport.id, "one");
            wait(50);
            compare(shell.browserOpen, true);
            compare(close.activeFocus, true);
            jobs.publish([]);
            jobs.open("");
        }

        function test_bottomPaneBoundsRestoreAndCollapseFocus() {
            const bottom = control("bottomPane");
            const divider = control("bottomDivider");
            compare(bottom.expanded, false);
            mouseClick(control("show_jobs"));
            tryCompare(bottom, "expanded", true);
            tryCompare(bottom, "selectedTab", 1);
            divider.forceActiveFocus();
            const initial = bottom.expandedHeight;
            keyClick(Qt.Key_Up);
            tryCompare(bottom, "expandedHeight", initial + 24);
            dragDivider(divider, 0, -48);
            tryCompare(bottom, "expandedHeight", initial + 72);

            // macOS limits the window to the screen, so use the tallest height it allows up to 1100.
            shell.height = 1100;
            tryVerify(() => shell.height > 900, 5000, "the screen leaves room above the 900-pixel minimum");
            const tall = shell.height;
            for (let i = 0; i < 20; ++i)
                keyClick(Qt.Key_Up);
            tryCompare(bottom, "expandedHeight", bottom.maximumHeight);
            const desired = bottom.requestedHeight;
            shell.height = 900;
            tryCompare(bottom, "expandedHeight", bottom.maximumHeight);
            compare(bottom.requestedHeight, desired);
            shell.height = tall;
            tryCompare(bottom, "expandedHeight", desired);

            shell.run("collapse_bottom_pane", null);
            tryCompare(bottom, "expanded", false);
            tryCompare(control("show_jobs"), "activeFocus", true);
            keyClick(Qt.Key_Right);
            tryCompare(bottom, "selectedTab", 2);
            keyClick(Qt.Key_Right);
            tryCompare(bottom, "selectedTab", 0);
            tryCompare(bottom, "expandedHeight", desired);
        }

        function test_bottomTabsFillTheStrip() {
            const bottom = control("bottomPane");
            for (const name of ["show_activity", "show_jobs", "show_problems"]) {
                const tab = control(name);
                const label = tab.contentItem;
                tryCompare(tab, "height", bottom.stripHeight - 1);
                // Below the strip's 1-pixel top line, which the hover box must not cover.
                compare(tab.mapToItem(bottom, 0, 0).y, 1);
                compare(label.mapToItem(bottom, 0, label.height / 2).y, 1 + tab.height / 2);
            }
        }

        function test_layoutRestoresInTheNextSession() {
            const location = StandardPaths.writableLocation(StandardPaths.TempLocation) + "/agr-layout-" + Date.now() + ".ini";
            const saver = Qt.createComponent(Qt.resolvedUrl("../qml/LayoutSettings.qml"));
            verify(saver.status === Component.Ready, saver.errorString());
            let layout = saver.createObject(null, {shell, location});
            shell.destinationList = fixtureList;
            control("workspace").resizeList(400);
            mouseClick(control("show_problems"));
            tryCompare(shell, "bottomExpanded", true);
            shell.bottomHeight = 300;
            shell.themesFlat = true;
            shell.graphForceLayout = true;
            shell.graphInspectorWidth = 480;
            shell.graphFilters = JSON.stringify({predicates: ["depicts"], categories: ["place"], next: true, similarity: true, concepts: true});
            mouseClick(control("toggleNavigationSidebar"));
            tryCompare(shell, "navigationCollapsed", true);
            // macOS limits the window to the screen, so use the widest it allows up to 1600.
            shell.width = 1600;
            tryVerify(() => shell.width > 1500, 5000, "the screen leaves room above the 1500-pixel minimum");
            const width = shell.width;
            const statistics = shell.statisticsWindow;
            compare(layout.saved.statisticsGeometry.width, 0, "a window that never opened has no saved frame");
            statistics.open();
            statistics.width = 800;
            statistics.height = 600;
            tryCompare(layout.saved.statisticsGeometry, "width", 800);
            statistics.close();
            tryCompare(statistics, "visible", false);
            compare(layout.saved.statisticsGeometry.height, 600);
            const details = shell.activityDetailsWindow;
            details.textHeight = 260;
            details.columnWidth = 410;
            layout.saved.activityGeometry = Qt.rect(100000, 100, 10, 700);
            // Too small, and on a screen that is gone.
            layout.saved.statisticsGeometry = Qt.rect(100000, 100, 810, 10);
            layout.geometry.when = false;
            // A position on a screen that is gone; moving the window would let macOS clamp it.
            layout.saved.geometry = Qt.rect(100000, 100, width, shell.height);
            layout.sync();
            layout.destroy();
            cleanup();

            init();
            layout = saver.createObject(null, {shell, location});
            compare(shell.bottomExpanded, true);
            compare(shell.bottomTab, 2);
            compare(shell.bottomHeight, 300);
            compare(shell.navigationCollapsed, true);
            compare(shell.themesFlat, true);
            compare(shell.graphForceLayout, true);
            compare(shell.graphInspectorWidth, 480);
            compare(JSON.parse(shell.graphFilters), {predicates: ["depicts"], categories: ["place"], next: true, similarity: true, concepts: true});
            tryCompare(control("navigationSidebar"), "width", 52);
            shell.destinationList = fixtureList;
            tryCompare(control("workspace"), "listWidth", 400);
            tryCompare(shell, "width", width);
            verify(shell.x < 100000, "an off-screen position is ignored");
            compare(shell.activityDetailsWindow.textHeight, 260);
            compare(shell.activityDetailsWindow.columnWidth, 410);
            compare(shell.activityDetailsWindow.width, shell.activityDetailsWindow.minimumWidth);
            compare(shell.activityDetailsWindow.height, 700);
            verify(shell.activityDetailsWindow.x < 100000, "an off-screen position is ignored");
            compare(shell.statisticsWindow.visible, false);
            compare(shell.statisticsWindow.width, 810);
            compare(shell.statisticsWindow.height, shell.statisticsWindow.minimumHeight);
            verify(shell.statisticsWindow.x < 100000, "an off-screen position is ignored");
            layout.destroy();
            saver.destroy();
        }

        function test_reportButtonsRestoreMinimizedWindows() {
            for (const report of [shell.statisticsWindow, shell.activityDetailsWindow]) {
                report.open("");
                tryCompare(report, "visibility", Window.Windowed);
                report.showMinimized();
                tryCompare(report, "visibility", Window.Minimized);
                report.open("");
                tryCompare(report, "visibility", Window.Windowed);
                report.close();
                tryCompare(report, "visible", false);
            }
        }

        function test_passiveRecoveryAndRetryHistory() {
            const bottom = control("bottomPane");
            const activity = control("libraryActivity");
            const destination = control("open_browse");
            const setup = control("librarySetup");
            mouseClick(destination);
            tryCompare(destination, "activeFocus", true);
            const before = activity.count;

            shell.libraryTarget = "SyntheticPrivateTarget";
            shell.libraryState = "initialize";
            tryVerify(() => setup.confirmation !== null);
            compare(setup.confirmation.visible, false);
            compare(destination.activeFocus, true);
            compare(bottom.hasProblem, true);
            compare(activity.count, before + 1);
            verify(!activity.model.get(activity.count - 1).message.includes(shell.libraryTarget));

            shell.run("show_problems", null);
            compare(bottom.expanded, true);
            const recovery = control("recoverFromProblem");
            tryCompare(recovery, "visible", true);
            tryVerify(() => recovery.y > 0);
            mouseClick(recovery);
            tryCompare(control("continueLibrarySetup"), "activeFocus", true);
            compare(setup.confirmation.visible, false);

            shell.libraryState = "checking";
            tryCompare(bottom, "hasProblem", true);
            compare(control("recoverFromProblem").enabled, false);
            shell.libraryState = "initialize";
            tryCompare(activity, "count", before + 1);
            shell.libraryState = "unavailable";
            tryCompare(activity, "count", before + 2);
            shell.libraryState = "ready";
            tryCompare(bottom, "hasProblem", false);
            compare(shell.selectedDestination, 1);
            compare(activity.count, before + 3);
        }

        function test_recheckDispatchesForegroundRetry() {
            let retries = 0;
            shell.retryRequested.connect(() => ++retries);
            const recheck = control("recheckLibrary");
            tryVerify(() => recheck.width > 0 && recheck.height > 0);
            mouseClick(recheck);
            tryCompare(shell, "foregroundRecovery", true);
            compare(retries, 1);
        }

        function test_jobSummariesReachTheBottomPane_data() {
            return [
                {tag: "failed", job: {id: "j1", kind: "import", account: "a@example.invalid", state: "failed"}, level: "Needs attention"},
                {tag: "done with failures", job: {id: "j2", kind: "import", account: "a@example.invalid", state: "done", progress: {failed: 2}}, level: "Needs attention"},
                {tag: "stopped by owner", job: {id: "j3", kind: "update", account: "a@example.invalid", state: "stopped", reason: "owner"}, level: "Info"},
                {tag: "stopped by source", job: {id: "j4", kind: "update", account: "a@example.invalid", state: "stopped", reason: "source_missing"}, level: "Needs attention"},
                {tag: "done", job: {id: "j5", kind: "import", account: "a@example.invalid", state: "done"}, level: "Info"},
            ];
        }

        function test_jobSummariesReachTheBottomPane(data) {
            const activity = control("libraryActivity");
            const before = activity.count;
            jobs.jobChanged(JSON.stringify(data.job));
            tryCompare(activity, "count", before + 1);
            const row = activity.model.get(activity.count - 1);
            compare(row.level, data.level);
            compare(row.jobId, data.job.id);
            verify(row.message.startsWith(data.job.kind === "update" ? "Update library · " : "Import · "), row.message);
        }

        function test_refusalsNeedAttention() {
            const activity = control("libraryActivity");
            const before = activity.count;
            jobs.refused("busy");
            tryCompare(activity, "count", before + 1);
            compare(activity.model.get(activity.count - 1).level, "Needs attention");
        }

        function test_activityBoundPreservesReadingPosition() {
            shell.run("show_activity", null);
            const activity = control("libraryActivity");
            tryVerify(() => activity.height > 0);
            for (let index = 0; index < activity.historyLimit + 15; ++index)
                activity.record(qsTr("Info"), String(index));
            compare(activity.count, activity.historyLimit);
            compare(activity.model.get(0).message, "15");
            activity.positionViewAtIndex(50, ListView.Beginning);
            activity.forceLayout();
            const indexBefore = activity.indexAt(1, activity.contentY + 1);
            verify(indexBefore > 0);
            const anchored = activity.model.get(indexBefore).message;
            const position = activity.contentY;
            shell.run("show_jobs", null);
            shell.run("open_browse", null);
            shell.run("show_activity", null);
            compare(activity.contentY, position);
            activity.record(qsTr("Info"), "new");
            const indexAfter = activity.indexAt(1, activity.contentY + 1);
            compare(activity.model.get(indexAfter).message, anchored);
        }

        function test_reviewOpensFromOtherViews() {
            jobs.calls = [];
            shell.reviewSelected(["x", "y"]);
            tryCompare(control("workspace"), "destination", "open_review");
            verify(jobs.calls.includes('estimateReview {"items":["x","y"]}'), jobs.calls.join());
            compare(control("reviewSelectedItems").visible, true);
            control("reviewChooseByFilter").clicked();
            compare(shell.reviewItems, null);
            compare(control("reviewUnreviewedItems").visible, true);

            // View change opens the review that made it.
            const job = {id: "r", kind: "review", generation: 0, account: "", state: "done", reason: null, phase: null, created: 1,
                started: null, reviewScope: {selected: true}, actions: {}, calls: {limit: 5, used: 1}, analysisProgress:
                {total: 1, settled: 1, succeeded: 1, skipped: 0, failed: 0, triples: 1, kept: 0, checked: 2}};
            jobs.reviewHistory = JSON.stringify({rows: [job], more: false});
            shell.run("open_browse", null);
            shell.showReviewChange("c1");
            verify(jobs.calls.includes("showReviewChange c1"));
            compare(control("workspace").destination, "open_browse");
            jobs.reviewChanges = JSON.stringify(Object.assign(JSON.parse(jobs.reviewChanges), {shownId: "c1",
                shown: {id: "c1", job: "r", kind: "added", to: "dog", quotes: [], affected: 1, current: 1}}));
            tryCompare(control("workspace"), "destination", "open_review");
            verify(jobs.calls.includes("openReviewChanges r "));
            tryVerify(() => findChild(shell.contentItem, "reviewShownChange") !== null);

            // The sheet holds the other commands until it closes.
            control("undoAllReviewChanges").clicked();
            tryCompare(shell, "consentOpen", true);
            findChild(shell, "confirmUndoReview").clicked();
            tryCompare(shell, "consentOpen", false);
            verify(jobs.calls.includes("undoReview r "));

            // A stopped review cannot resume until its undo ends.
            const stopped = Object.assign({}, job, {state: "stopped", reason: "owner", actions: {resume: true, cancel: true}});
            jobs.active = JSON.stringify({jobs: [stopped], problems: []});
            shell.run("show_jobs", null);
            const resume = () => findChild(findChild(shell.contentItem, "jobList"), "resumeButton");
            tryVerify(() => resume()?.enabled ?? false);
            for (const [state, enabled] of [["running", false], ["done", true]]) {
                jobs.reviewChanges = JSON.stringify(Object.assign(JSON.parse(jobs.reviewChanges), {undo: {state: state, change: "",
                    job: "r", undone: 1, restored: 1, skipped: 0}}));
                tryCompare(resume(), "enabled", enabled);
            }
            jobs.active = JSON.stringify({jobs: [], problems: []});
        }

        function test_settingsGatesMainCommandsAndDoesNotPresentPassiveConsent() {
            const gear = control("settingsButton");
            const search = control("open_search");
            const graph = control("open_graph");
            const settings = findChild(shell, "settingsWindow");
            verify(!!settings, "Object exists");
            mouseClick(gear);
            tryCompare(settings, "active", true);
            tryCompare(shell, "mainCommandsAvailable", false);
            shell.run("open_graph", null);
            compare(shell.selectedDestination, 0);
            graph.Accessible.toggleAction();
            compare(shell.selectedDestination, 0);
            compare(search.checked, true);
            compare(graph.checked, false);
            shell.run("open_settings", null);
            compare(settings.visible, true);

            const category = findChild(settings.contentItem, "backendSettings");
            verify(!!category, "Object exists");
            mouseClick(category);
            tryCompare(settings, "selectedCategory", "backendSettings");

            shell.libraryState = "password";
            tryCompare(control("retryLibrary"), "visible", true);
            compare(control("retryLibrary").activeFocus, false);
            shell.libraryState = "confirm";
            tryVerify(() => control("librarySetup").confirmation !== null);
            compare(shell.consentOpen, false);

            settings.close();
            tryCompare(shell, "mainWindowActive", true);
            tryCompare(gear, "activeFocus", true);
            compare(graph.enabled, false);
            shell.libraryState = "ready";
            tryCompare(graph, "enabled", true);
            mouseClick(graph);
            tryCompare(shell, "selectedDestination", 2);
            compare(graph.checked, true);
            shell.run("open_settings", gear);
            tryCompare(settings, "visible", true);
            compare(settings.selectedCategory, "backendSettings");
        }
    }
}
