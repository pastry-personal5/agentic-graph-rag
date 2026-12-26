pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// Asks for a separate job when a run is done, with its own call limit.
GridLayout {
    id: root

    property alias text: option.text
    property alias optionName: option.objectName
    property string explanation: ""
    required property int defaultLimit
    /// The fewest calls the added job needs, or -1 when it cannot be estimated yet.
    property real estimate: -1
    /// Whether the added job searches the web. Undefined for one that never does.
    property var webSearch: undefined
    property bool available: true
    /// Shows the details in a popover, so the option stays one line high.
    property bool compact: false
    /// The choice while it is being made: null when off, or `{limit}`, where a
    /// null limit is the default.
    property var draft: null
    /// An unconfirmed start keeps the choice it was sent with.
    property bool locked: false
    property var savedLimit: null
    readonly property alias detailsOpen: details.visible
    readonly property bool on: locked ? savedLimit !== null : draft !== null
    readonly property bool valid: !on || limit.valid
    /// What a start sends: the limit, or nothing when the option is off.
    readonly property string value: on ? limit.text : ""
    signal edited(var draft)

    onOnChanged: if (!on) details.close()
    onVisibleChanged: if (!visible) details.close()

    columns: !compact && width >= 640 ? 2 : 1
    columnSpacing: 24
    rowSpacing: 8

    ColumnLayout {
        id: choice
        Layout.fillWidth: true
        Layout.preferredWidth: root.compact ? -1 : 1
        Layout.alignment: Qt.AlignTop
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: root.compact ? detailsButton.implicitHeight : -1
            spacing: 6

            ShellCheckBox {
                id: option
                Layout.fillWidth: true
                leftPadding: 0
                checked: root.on
                enabled: root.available && !root.locked
                onToggled: {
                    root.edited(checked ? {limit: null} : null)
                    if (root.compact && root.on)
                        details.open()
                }
            }
            BitmapButton {
                id: detailsButton
                objectName: "followUpDetailsButton"
                visible: root.compact && root.on
                implicitWidth: 24
                implicitHeight: 24
                padding: 4
                icon.source: "icons/info.png"
                icon.width: 16
                icon.height: 16
                text: qsTr("Follow-up details")
                onClicked: details.visible ? details.close() : details.open()

                Popup {
                    id: details
                    parent: root
                    objectName: "followUpDetails"
                    y: root.height + 6
                    width: 340
                    padding: 16
                    margins: 8
                    focus: true
                    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent

                    background: Rectangle {
                        radius: 10
                        color: details.palette.alternateBase
                        border.color: details.palette.mid
                    }

                    contentItem: ColumnLayout {
                        focus: true
                        Keys.onEscapePressed: {
                            details.close()
                            option.forceActiveFocus()
                        }
                        spacing: 12

                        ColumnLayout { id: limitSlot }
                        ColumnLayout { id: notesSlot }
                    }
                }
            }
        }
    }

    ColumnLayout {
        parent: root.compact ? notesSlot : choice
        Layout.fillWidth: true
        visible: root.on
        spacing: 6

        Label {
            objectName: "followUpExplanation"
            Layout.fillWidth: true
            text: root.explanation
            color: root.palette.placeholderText
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        Label {
            objectName: "followUpWebSearch"
            Layout.fillWidth: true
            visible: typeof root.webSearch === "boolean"
            text: words.webSearch(root.webSearch === true)
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    CallLimitField {
        id: limit
        parent: root.compact ? limitSlot : root
        title: qsTr("Follow-up call limit")
        fieldName: "followUpCallLimitField"
        visible: root.on
        Layout.fillWidth: true
        Layout.preferredWidth: 1
        Layout.alignment: Qt.AlignTop
        adaptive: true
        defaultLimit: root.defaultLimit
        draft: root.draft?.limit ?? null
        estimate: root.estimate
        locked: root.locked
        onEdited: value => root.edited({limit: value})

        Binding on text {
            when: root.locked && root.savedLimit !== null
            value: String(root.savedLimit)
        }
    }

    JobText { id: words }
}
