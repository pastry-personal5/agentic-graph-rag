pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls.Fusion
import QtQuick.Layouts
import "graph-labels.js" as GraphLabels

ColumnLayout {
    id: root

    required property var claims
    property bool editable: true
    signal edited(var claim)

    function clearDraft(): void {
        predicate.currentIndex = 0
        value.clear()
    }

    function updateDraft(): void {
        const kind = predicate.currentValue
        edited(kind ? {Add: {predicate: kind.predicate, kind: kind.kind, value: value.text.trim(),
            subject: kind.predicate === "took_place_at" ? subject.currentValue ?? null : null}} : null)
    }

    ComboBox {
        id: predicate
        objectName: "correctionNewPredicate"
        Layout.fillWidth: true
        enabled: root.editable
        Accessible.name: qsTr("Type of new finding")
        textRole: "label"
        valueRole: "type"
        model: [
            {label: qsTr("Add a finding…"), type: null},
            {label: qsTr("Depicts a thing"), type: {predicate: "depicts", kind: "thing"}},
            {label: qsTr("Depicts people"), type: {predicate: "depicts", kind: "people"}},
            {label: GraphLabels.relation("shows_activity"), type: {predicate: "shows_activity", kind: "activity"}},
            {label: GraphLabels.relation("taken_during"), type: {predicate: "taken_during", kind: "event"}},
            {label: GraphLabels.relation("taken_at"), type: {predicate: "taken_at", kind: "place"}},
            {label: GraphLabels.relation("took_place_at"), type: {predicate: "took_place_at", kind: "place"}},
            {label: GraphLabels.relation("captured_on"), type: {predicate: "captured_on", kind: "date"}},
            {label: GraphLabels.relation("has_theme"), type: {predicate: "has_theme", kind: "theme"}}
        ]
        onActivated: root.updateDraft()
    }

    ComboBox {
        id: subject
        Layout.fillWidth: true
        enabled: root.editable
        visible: predicate.currentValue?.predicate === "took_place_at"
        Accessible.name: qsTr("Event")
        textRole: "value"
        valueRole: "entity"
        model: root.claims.filter(claim => !claim.rejected && claim.kind === "event")
        onActivated: root.updateDraft()
    }

    TextField {
        id: value
        objectName: "correctionNewValue"
        Layout.fillWidth: true
        enabled: root.editable
        visible: Boolean(predicate.currentValue)
        Accessible.name: qsTr("New finding value")
        placeholderText: predicate.currentValue?.kind === "date" ? qsTr("YYYY-MM-DD") : ""
        maximumLength: 120
        onTextEdited: root.updateDraft()
    }
}
