import QtQuick
import QtTest
import "../qml" as Scaffold

Item {
    id: host

    width: 620
    height: 440

    Component {
        id: setupComponent

        Scaffold.LibrarySetup {
            anchors.fill: parent
            libraryState: "checking"
            target: "http://127.0.0.1:17474 · neo4j"
        }
    }

    Component {
        id: spyComponent

        SignalSpy {}
    }

    TestCase {
        name: "LibrarySetup"
        when: windowShown

        function observe(view, signalName) {
            const spy = createTemporaryObject(spyComponent, view, {target: view, signalName});
            verify(spy.valid);
            return spy;
        }

        function test_configProblemsNameTheFileAndOfferRetry() {
            const view = createTemporaryObject(setupComponent, host);
            const retry = observe(view, "retryRequested");
            const button = findChild(view, "retryLibrary");
            for (const state of ["password", "credentials", "endpoint", "settings"]) {
                view.libraryState = "checking";
                view.libraryState = state;
                verify(view.message(state).includes("config/global_config.yaml"), state);
                tryCompare(button, "activeFocus", true);
            }
            mouseClick(button);
            compare(retry.count, 1);
        }

        function test_cancelAndConfirmAreSeparateActions() {
            const view = createTemporaryObject(setupComponent, host);
            const confirmed = observe(view, "setupConfirmed");
            const canceled = observe(view, "setupCanceled");
            view.libraryState = "initialize";
            tryVerify(() => view.confirmation !== null && view.confirmation.opened);
            const dialog = view.confirmation;
            const cancel = findChild(dialog, "cancelLibrarySetup");
            tryCompare(cancel, "activeFocus", true);
            keyClick(Qt.Key_Escape);
            tryCompare(canceled, "count", 1);
            compare(confirmed.count, 0);

            view.libraryState = "checking";
            tryVerify(() => view.confirmation === null);
            view.libraryState = "initialize";
            tryVerify(() => view.confirmation !== null && view.confirmation.opened);
            const newDialog = view.confirmation;
            const confirm = findChild(newDialog, "confirmLibrarySetup");
            compare(confirm.text, qsTr("Initialize Library"));
            mouseClick(confirm);
            tryCompare(confirmed, "count", 1);
            compare(canceled.count, 1);
        }

        function test_blockedStateOffersRetry() {
            const view = createTemporaryObject(setupComponent, host);
            const retry = observe(view, "retryRequested");
            view.libraryState = "peer";
            const button = findChild(view, "retryLibrary");
            tryCompare(button, "activeFocus", true);
            keyClick(Qt.Key_Space);
            compare(retry.count, 1);
        }
    }
}
