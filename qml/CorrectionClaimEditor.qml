pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

ColumnLayout {
    id: root

    required property var claim
    property bool editable: true
    readonly property string operation: operations.currentValue ?? ""
    signal edited(var change)

    function updateDraft(): void {
        const id = claim.id
        switch (operation) {
        case "replace":
            edited({Replace: {claim: id, value: value.text.trim()}})
            break
        case "reject":
            edited({Reject: {claim: id}})
            break
        case "rename":
            edited({Rename: {claim: id, entity: claim.entity, revision: claim.entity_revision, name: value.text.trim()}})
            break
        case "separate":
            edited({Separate: {claim: id, entity: claim.entity}})
            break
        default:
            edited(null)
        }
    }

    RowLayout {
        Layout.fillWidth: true

        Label {
            Layout.fillWidth: true
            font.weight: Font.DemiBold
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            objectName: "correctionClaim-" + root.claim.id
            text: (root.claim.subject ? qsTr("%1 · ").arg(root.claim.subject) : "")
                + qsTr("%1 · %2").arg(GraphLabels.relation(root.claim.predicate)).arg(root.claim.value)
        }

        ComboBox {
            id: operations
            objectName: "correctionClaimOperation"
            enabled: root.editable
            Accessible.name: qsTr("Edit finding %1").arg(root.claim.value)
            model: [{label: qsTr("Keep"), value: ""}, {label: qsTr("Replace"), value: "replace"}]
                .concat(root.claim.rejected ? [] : [{label: qsTr("Reject"), value: "reject"}])
                .concat(!root.claim.rejected && root.claim.entity ? [
                    {label: qsTr("Rename entity"), value: "rename"},
                    {label: qsTr("Separate occurrence"), value: "separate"}
                ] : [])
            textRole: "label"
            valueRole: "value"
            onActivated: {
                value.text = root.claim.value
                root.updateDraft()
                if (value.visible)
                    value.forceActiveFocus()
            }
        }
    }

    Label {
        visible: root.claim.owner || root.claim.rejected
        Layout.fillWidth: true
        text: !root.claim.owner ? qsTr("Removed by review") : root.claim.rejected ? qsTr("Rejected by owner")
            : root.claim.restored ? qsTr("Restored by you") : qsTr("Owner correction · authoritative")
        color: palette.placeholderText
    }

    Label {
        Layout.fillWidth: true
        visible: text !== ""
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        text: root.operation === "rename" ? qsTr("Rename this entity in %Ln linked item(s).", "", root.claim.links)
            : root.operation === "separate" ? qsTr("Create a separate identity for this occurrence.") : ""
    }

    TextField {
        id: value
        objectName: "correctionClaimValue"
        Layout.fillWidth: true
        visible: root.operation === "replace" || root.operation === "rename"
        enabled: root.editable
        maximumLength: 120
        text: root.claim.value
        Accessible.name: root.operation === "rename" ? qsTr("Entity name") : qsTr("Replacement value")
        onTextEdited: root.updateDraft()
    }
}
