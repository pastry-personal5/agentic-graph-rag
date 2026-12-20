import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 700
    height: 450

    Component {
        id: updateSetup
        App.UpdateSetup { width: 600; height: 410; viewer: ({}); accounts: [] }
    }

    Component {
        id: previewBrowse
        QtObject {
            property string view: JSON.stringify({revision: 1, accounts: [{id: "a", address: "one@example.invalid", imported: true}]})
            property var requests: []
            function previewViewerItem(account, item) {
                requests = requests.concat([[account, item]]);
            }
        }
    }

    Component {
        id: connectedSetup
        App.UpdateSetup { width: 600; height: 410; viewer: ({state: "verified", imported: true, kind: "photo", account: "a", item: "one"}) }
    }

    TestCase {
        name: "UpdateSetup"
        when: windowShown

        function test_updateSetupPreviewsTheOpenItemThroughBrowse() {
            const browse = createTemporaryObject(previewBrowse, host);
            const setup = createTemporaryObject(connectedSetup, host, {browseController: browse});
            compare(setup.accounts.length, 1);
            tryCompare(browse, "requests", [["a", "one"]]);
            compare(setup.previewSource, "");

            browse.view = JSON.stringify({revision: 1, accounts: setup.accounts,
                viewerPreview: {account: "a", item: "one", image: "image://browse/one"}});
            compare(setup.previewSource, "image://browse/one");
            setup.viewer = Object.assign({}, setup.viewer, {item: "two"});
            tryCompare(browse, "requests", [["a", "one"], ["a", "two"]]);
            compare(setup.previewSource, "");
        }

        function test_updateSetupRequiresAnImportedAccountAndItem() {
            const setup = createTemporaryObject(updateSetup, host);
            const hint = findChild(setup, "updatePrerequisite");
            compare(setup.eligible, false);
            compare(hint.text, "Finish importing a Google Takeout export first.");

            setup.accounts = [{id: "a", address: "one@example.invalid", imported: true}];
            setup.viewer = {state: "no_item", address: "one@example.invalid"};
            compare(setup.eligible, false);
            compare(hint.text, "Open a photo in the main Google Photos timeline.");
            setup.viewer = {state: "account_not_in_library", address: "other@example.invalid"};
            compare(setup.eligible, false);
            compare(hint.text, "The open Google Photos account needs a completed import.");

            setup.viewer = {state: "account_unclear", kind: "photo", item: "saved", document: 3, route: 5};
            compare(setup.eligible, false);
            compare(hint.text, "Confirm the account that holds the open item.");
            setup.viewer = Object.assign({}, setup.viewer, {confirmedAccount: "a", confirmedAddress: "one@example.invalid"});
            compare(setup.eligible, true);
            compare(hint.text, "");

            setup.targetAccount = "b";
            setup.targetAddress = "two@example.invalid";
            compare(setup.eligible, false);
            verify(hint.text.includes("Finish importing"));
            setup.accounts = setup.accounts.concat([{id: "b", address: "two@example.invalid", imported: true}]);
            compare(setup.eligible, false);
            verify(hint.text.includes("Switch Google Photos to two@example.invalid"));
            setup.viewer = {state: "verified", imported: true, kind: "photo", account: "b"};
            compare(setup.eligible, true);
            compare(hint.text, "");
        }

    }
}
