pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts

/// A job's call limit, the calls it needs, and **Use default**. The
/// controller checks the value again.
ColumnLayout {
    id: root

    required property int defaultLimit
    /// The fewest calls the job needs, or -1 when it cannot be estimated yet.
    property real estimate: 0
    /// Calls already used and reserved. A lower limit is refused.
    property real spent: 0
    property bool showEstimate: true
    property bool prominentEstimate: false
    property bool adaptive: false
    readonly property bool compact: adaptive && width < 320
    /// The limit can't change, as while an unconfirmed start keeps it.
    property bool locked: false
    /// Names the job in accessible names, when this belongs to one.
    property string owner: ""
    property var draft: null
    property alias title: name.text
    property alias fieldName: field.objectName
    property alias text: field.text
    readonly property real fieldHeight: field.height
    readonly property bool valid: /^[0-9]{1,8}$/.test(text) && Number(text) >= Math.max(1, spent)
        && Number(text) <= 10000000
    readonly property bool belowEstimate: valid && estimate > 0 && Number(text) < estimate
    signal accepted()
    signal edited(var value)

    function label(text: string): string {
        return owner === "" ? text : qsTr("%1, %2").arg(text).arg(owner)
    }

    spacing: 6

    GridLayout {
        Layout.fillWidth: root.adaptive
        columns: root.compact ? 2 : 3
        columnSpacing: 10
        rowSpacing: 6

        Label {
            id: name
            text: qsTr("Call limit")
            font.weight: Font.DemiBold
        }
        ShellField {
            id: field
            objectName: "callLimitField"
            Layout.preferredWidth: 140
            Layout.fillWidth: root.adaptive
            Layout.maximumWidth: 140
            text: root.draft ?? String(root.defaultLimit)
            inputMethodHints: Qt.ImhDigitsOnly
            readOnly: root.locked
            Accessible.name: root.label(name.text)
            onAccepted: root.accepted()
            onTextEdited: root.edited(text)
        }
        ShellButton {
            objectName: "useDefaultLimitButton"
            Layout.columnSpan: root.compact ? 2 : 1
            visible: !root.locked && field.text !== String(root.defaultLimit)
            text: qsTr("Use default")
            Accessible.name: root.label(text)
            onClicked: {
                field.text = Qt.binding(() => root.draft ?? String(root.defaultLimit))
                root.edited(null)
            }
        }
    }

    Label {
        objectName: "callEstimate"
        visible: root.showEstimate
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        font.pixelSize: root.prominentEstimate ? 14 : 12
        font.weight: root.prominentEstimate ? Font.DemiBold : Font.Normal
        color: root.prominentEstimate ? root.palette.text : root.palette.placeholderText
        text: root.estimate === 0 ? qsTr("No metered AI calls are expected.")
            : root.estimate < 0 ? qsTr("The calls needed can’t be estimated until the items are known.")
            : qsTr("At least %L1 calls").arg(root.estimate)
    }

    Label {
        objectName: "callLimitLocked"
        visible: root.locked
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        font.pixelSize: 12
        color: root.palette.placeholderText
        text: qsTr("The limit can’t change until this start is confirmed.")
    }

    Label {
        objectName: "callLimitError"
        Layout.fillWidth: true
        visible: text !== ""
        wrapMode: Text.WordWrap
        font.pixelSize: 12
        color: "#f0cb93"
        text: !root.valid && root.spent > 0 && /^[0-9]{1,8}$/.test(root.text) && Number(root.text) <= 10000000
            ? qsTr("Enter at least %L1, the calls already used and reserved.").arg(root.spent)
            : !root.valid ? qsTr("Enter a whole number from 1 to 10,000,000.")
            : root.belowEstimate ? qsTr("The limit is below the estimate. The job stops when it reaches the limit.")
            : ""
    }
}
