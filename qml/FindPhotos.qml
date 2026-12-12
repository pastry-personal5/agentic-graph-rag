pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

GridLayout {
    id: root

    required property list<string> labels
    required property int selectedIndex
    required property bool hasNext
    required property string searchStatus
    property var previewPhotos: ({})

    signal searchRequested(string query)
    signal nextRequested()
    signal rowSelected(int index)

    function focusQuery(): void {
        queryField.forceActiveFocus()
    }

    function photoSource(label: string): string {
        return root.previewPhotos[label] ?? ""
    }

    readonly property bool loading: root.searchStatus === "loading"
    readonly property bool wide: width >= 680
    readonly property string selectedLabel: labels[selectedIndex] ?? ""
    readonly property string selectedPhoto: photoSource(selectedLabel)

    columns: wide ? 2 : 1
    columnSpacing: 0
    rowSpacing: 0

    ColumnLayout {
        Layout.row: 0
        Layout.column: root.wide ? 1 : 0
        Layout.fillWidth: true
        Layout.fillHeight: root.wide
        Layout.margins: root.wide ? 28 : 16
        spacing: 16

        Label {
            text: qsTr("Find photos")
            font.pixelSize: 30
            font.bold: true
            Accessible.role: Accessible.Heading
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 8

            Label {
                text: qsTr("Search photos")
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                ShellField {
                    id: queryField

                    objectName: "searchField"
                    Layout.fillWidth: true
                    focus: true
                    placeholderText: qsTr("Search photos")
                    Accessible.name: placeholderText
                    Accessible.searchEdit: true
                    onAccepted: root.searchRequested(queryField.text)
                }

                ShellButton {
                    objectName: "searchButton"
                    text: qsTr("Search")
                    highlighted: true
                    onClicked: root.searchRequested(queryField.text)
                }
            }
        }

        Label {
            visible: root.wide && root.selectedLabel !== ""
            Layout.fillWidth: true
            text: root.selectedLabel
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            font.pixelSize: 24
            font.bold: true
            Accessible.role: Accessible.Heading
        }

        Item {
            id: previewArea
            visible: root.wide && root.selectedPhoto !== ""
            Layout.fillWidth: true
            Layout.fillHeight: true

            Rectangle {
                width: Math.min(previewArea.width, previewArea.height)
                height: width
                radius: 12
                color: palette.button
                border.color: palette.mid

                Image {
                    objectName: "selectedPreviewPhoto"
                    anchors.fill: parent
                    anchors.margins: 5
                    source: root.selectedPhoto
                    sourceSize.width: 512
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    Accessible.ignored: true
                }
            }
        }

        Item {
            visible: root.wide && root.selectedPhoto === ""
            Layout.fillHeight: true
        }
    }

    Pane {
        Layout.row: root.wide ? 0 : 1
        Layout.column: 0
        Layout.preferredWidth: root.wide ? Math.min(340, root.width * 0.34) : root.width
        Layout.fillWidth: !root.wide
        Layout.fillHeight: true
        padding: 0

        background: Rectangle {
            color: palette.base

            Rectangle {
                anchors.top: parent.top
                anchors.right: parent.right
                width: root.wide ? 1 : parent.width
                height: root.wide ? parent.height : 1
                color: palette.mid
            }
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 22
                Layout.bottomMargin: 14
                Layout.leftMargin: 18
                Layout.rightMargin: 18
                spacing: 10

                Label {
                    visible: root.wide
                    text: qsTr("Search results")
                    font.pixelSize: 17
                    font.bold: true
                    Accessible.role: Accessible.Heading
                }

                Label {
                    id: statusLabel

                    objectName: "searchStatus"
                    Layout.fillWidth: true
                    color: palette.placeholderText
                    font.pixelSize: 13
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
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: palette.mid
            }

            ListView {
                id: results

                objectName: "searchResults"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.margins: 10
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
                    thumbnail: root.photoSource(modelData)
                    highlighted: result.index === root.selectedIndex
                    keyboardSelection: highlighted && results.activeFocus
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

            ShellButton {
                objectName: "nextPage"
                Layout.alignment: Qt.AlignRight
                Layout.rightMargin: 10
                Layout.bottomMargin: 10
                text: qsTr("Next page")
                enabled: root.hasNext && !root.loading
                onClicked: root.nextRequested()
            }
        }
    }
}
