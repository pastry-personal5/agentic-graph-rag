pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property list<string> labels
    required property int selectedIndex
    required property bool hasNext
    required property string searchStatus

    signal searchRequested(string query)
    signal nextRequested()
    signal rowSelected(int index)

    readonly property bool loading: root.searchStatus === "loading"

    anchors.margins: 24
    spacing: 12

    Label {
        text: qsTr("Find photos")
        font.pointSize: 22
        font.bold: true
        Accessible.role: Accessible.Heading
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        TextField {
            id: queryField

            objectName: "searchField"
            Layout.fillWidth: true
            focus: true
            placeholderText: qsTr("Search photos")
            Accessible.name: qsTr("Search photos")
            Accessible.searchEdit: true
            onAccepted: root.searchRequested(queryField.text)
        }

        Button {
            objectName: "searchButton"
            text: qsTr("Search")
            onClicked: root.searchRequested(queryField.text)
        }
    }

    Label {
        id: statusLabel

        objectName: "searchStatus"
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
        text: {
            switch (root.searchStatus) {
            case "loading":
                return qsTr("Searching…");
            case "ready":
                return results.count === 1 ? qsTr("1 result shown") : qsTr("%1 results shown").arg(results.count);
            case "empty":
                return qsTr("No matching photos.");
            case "failed":
                return qsTr("Search failed. Try again.");
            default:
                return qsTr("Search synthetic photo records.");
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: 6
        color: results.palette.base
        border.width: results.activeFocus ? 2 : 0
        border.color: "#87b4ff"

        ListView {
            id: results

            objectName: "searchResults"
            anchors.fill: parent
            anchors.margins: 4
            activeFocusOnTab: results.count > 0
            clip: true
            spacing: 4
            model: root.labels
            currentIndex: root.selectedIndex
            keyNavigationEnabled: false
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Photo results")

            Keys.onDownPressed: {
                if (root.selectedIndex + 1 < results.count)
                    root.rowSelected(root.selectedIndex + 1);
            }
            Keys.onUpPressed: {
                if (results.count > 0)
                    root.rowSelected(root.selectedIndex < 0 ? results.count - 1 : Math.max(0, root.selectedIndex - 1));
            }

            delegate: PhotoResult {
                id: result

                width: results.width
                highlighted: result.index === root.selectedIndex
                onClicked: {
                    results.forceActiveFocus(Qt.MouseFocusReason);
                    root.rowSelected(result.index);
                }
            }
            ScrollBar.vertical: ScrollBar {
                Accessible.name: qsTr("Photo results scroll bar")
                Accessible.ignored: results.contentHeight <= results.height
            }
        }
    }

    Button {
        objectName: "nextPage"
        Layout.alignment: Qt.AlignRight
        text: qsTr("Next page")
        enabled: root.hasNext && !root.loading
        onClicked: root.nextRequested()
    }
}
