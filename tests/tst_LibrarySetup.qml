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

        function test_passwordIsFocusedMaskedAndCleared() {
            const view = createTemporaryObject(setupComponent, host);
            const password = findChild(view, "neo4jPassword");
            const submitted = observe(view, "passwordSubmitted");
            view.libraryState = "password";
            tryCompare(password, "activeFocus", true);
            compare(password.echoMode, TextInput.Password);
            password.text = "synthetic";
            keyClick(Qt.Key_Return);
            compare(submitted.count, 1);
            compare(submitted.signalArguments[0][0], "synthetic");
            compare(password.text, "");
            view.libraryState = "credentials";
            tryCompare(password, "activeFocus", true);
        }

        function test_passwordHasAnAccessibleName() {
            skip("Deferred to P1-M64");
            const view = createTemporaryObject(setupComponent, host);
            compare(findChild(view, "neo4jPassword").Accessible.name, qsTr("Neo4j password"));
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

        function test_retryClearsUnsubmittedPassword() {
            const view = createTemporaryObject(setupComponent, host);
            const password = findChild(view, "neo4jPassword");
            const button = findChild(view, "retryLibrary");
            const retry = observe(view, "retryRequested");
            verify(password, "Object exists");
            verify(button, "Object exists");
            view.retryRequested.connect(() => view.libraryState = "checking");

            view.libraryState = "password";
            tryCompare(password, "activeFocus", true);
            password.text = "Synthetic-unsubmitted";
            mouseClick(button);
            tryCompare(retry, "count", 1);
            tryCompare(password, "visible", false);
            view.libraryState = "password";
            tryCompare(password, "activeFocus", true);
            compare(password.text, "");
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
