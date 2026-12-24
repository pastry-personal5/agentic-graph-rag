pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

ColumnLayout {
    id: root

    required property var controller
    required property var view

    spacing: 6

    property var geoapify: null

    function refreshGeoapify(): void {
        geoapify = JSON.parse(controller?.geoapifyUsage?.() ?? "null")
    }

    onVisibleChanged: if (visible) refreshGeoapify()
    Component.onCompleted: if (visible) refreshGeoapify()

    Timer {
        interval: 1000
        running: root.visible
        repeat: true
        onTriggered: root.refreshGeoapify()
    }

    ShellCheckBox {
        objectName: "lookUpCapturePlaces"
        text: qsTr("Look up capture places")
        enabled: root.controller !== null && root.view.file !== "busy" && root.view.file !== "newer"
        checked: root.view.lookUpCapturePlaces ?? true
        onToggled: if (!root.controller.setLookUpCapturePlaces(checked))
            checked = Qt.binding(() => root.view.lookUpCapturePlaces ?? true)
    }

    Switch {
        id: originals
        objectName: "showOriginalPhotos"
        text: qsTr("Show original photos in Activity Details")
        enabled: root.controller !== null && root.view.file !== "busy" && root.view.file !== "newer"
        checked: root.view.showOriginalPhotos ?? true
        onToggled: if (!root.controller.setShowOriginalPhotos(checked))
            checked = Qt.binding(() => root.view.showOriginalPhotos ?? true)

        indicator: Rectangle {
            x: originals.leftPadding
            y: (originals.height - height) / 2
            implicitWidth: 34
            implicitHeight: 20
            radius: 10
            color: originals.checked ? originals.palette.accent : originals.palette.button
            border.width: originals.visualFocus ? 2 : 1
            border.color: originals.checked || originals.visualFocus ? originals.palette.accent : originals.palette.placeholderText

            Rectangle {
                x: originals.visualPosition * (parent.width - width - 6) + 3
                anchors.verticalCenter: parent.verticalCenter
                width: 14
                height: 14
                radius: 7
                color: originals.checked ? "#201638" : originals.palette.placeholderText
            }
        }
    }

    Label {
        Layout.topMargin: 12
        text: qsTr("Geoapify usage")
        font.bold: true
        Accessible.role: Accessible.Heading
    }

    Label {
        objectName: "geoapifyCredits"
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        text: (root.geoapify?.available ?? -1) >= 0
            ? qsTr("%L1 of 3,000 credits available in this app · Rolling 24-hour estimate").arg(root.geoapify.available)
            : qsTr("Geoapify usage is unavailable.")
    }

    Label {
        objectName: "geoapifyRetry"
        Layout.fillWidth: true
        visible: text !== ""
        wrapMode: Text.WordWrap
        text: [root.geoapify?.next
            ? qsTr("Next lookup at %1").arg(new Date(root.geoapify.next).toLocaleString(Qt.locale(), Locale.ShortFormat)) : "",
            root.geoapify?.providerRetryUnknown ? qsTr("Geoapify retry time unavailable.") : ""].filter(part => part !== "").join("\n")
    }

    ShellButton {
        text: qsTr("View usage in Geoapify")
        onClicked: Qt.openUrlExternally("https://myprojects.geoapify.com/")
    }
}
