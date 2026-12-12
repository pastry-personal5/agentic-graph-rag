import QtQuick
import QtTest
import "../qml" as Scaffold

Item {
    id: host

    width: 460
    height: 360

    Component {
        id: viewComponent

        Scaffold.FindPhotos {
            width: 420
            height: 320
            labels: []
            selectedIndex: -1
            hasNext: false
            searchStatus: "idle"
        }
    }

    TestCase {
        name: "FindPhotos"
        when: windowShown

        function test_returnSubmitsFieldValue() {
            const view = createTemporaryObject(viewComponent, host);
            const field = findChild(view, "searchField");
            verify(field, "Object exists");
            const submission = signalSpy(view, "searchRequested");
            field.forceActiveFocus();
            field.text = qsTr("coast");
            keyClick(Qt.Key_Return);
            compare(submission.count, 1);
            compare(submission.signalArguments[0][0], qsTr("coast"));
        }

        function test_selectionAndNextPage() {
            const view = createTemporaryObject(viewComponent, host, {
                labels: [qsTr("Coast"), qsTr("Mountain")],
                searchStatus: "ready",
                hasNext: true
            });
            const results = findChild(view, "searchResults");
            const next = findChild(view, "nextPage");
            const selection = signalSpy(view, "rowSelected");
            const paging = signalSpy(view, "nextRequested");
            tryCompare(results, "count", 2);
            results.forceActiveFocus();
            keyClick(Qt.Key_Down);
            compare(selection.count, 1);
            compare(selection.signalArguments[0][0], 0);
            view.selectedIndex = 0;
            tryCompare(results, "currentIndex", 0);

            mouseClick(next);
            tryCompare(paging, "count", 1);
            view.searchStatus = "loading";
            tryCompare(next, "enabled", false);
            mouseClick(next);
            tryCompare(paging, "count", 1);
            view.searchStatus = "ready";
            view.hasNext = false;
            tryCompare(next, "enabled", false);
        }

        function test_emptyAndFailedStatus() {
            const view = createTemporaryObject(viewComponent, host);
            const status = findChild(view, "searchStatus");
            view.searchStatus = "empty";
            tryCompare(status, "text", qsTr("No matching photos."));
            view.searchStatus = "failed";
            tryCompare(status, "text", qsTr("Search failed. Try again."));
        }

        function test_widePreviewShowsTheSelectedFixturePhoto() {
            const coast = Qt.resolvedUrl("../qml/preview/seongsan.jpg");
            const lighthouse = Qt.resolvedUrl("../qml/preview/lighthouse.jpg");
            const view = createTemporaryObject(viewComponent, host, {
                width: 900,
                labels: [qsTr("Coast"), qsTr("Lighthouse")],
                previewPhotos: {"Coast": coast.toString(), "Lighthouse": lighthouse.toString()},
                selectedIndex: 0,
                searchStatus: "ready"
            });
            const photo = findChild(view, "selectedPreviewPhoto");
            verify(photo, "Object exists");
            tryCompare(photo, "status", Image.Ready);
            compare(photo.source, coast);
            view.selectedIndex = 1;
            tryCompare(photo, "source", lighthouse);
            tryCompare(photo, "status", Image.Ready);
        }

        function signalSpy(target, signalName) {
            const spy = createTemporaryObject(spyComponent, target, {
                target: target,
                signalName: signalName
            });
            verify(spy.valid);
            return spy;
        }

        Component {
            id: spyComponent

            SignalSpy {}
        }
    }
}
